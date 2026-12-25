//! Structured document editing: cursor/selection, text and atomic-element
//! insertion/deletion, block splitting/merging, inline style toggling, and
//! undo/redo history.
//!
//! Each block's inline runs project onto a flat UTF-8 string where every
//! [`Inline::Element`] occupies one [`ELEMENT_PLACEHOLDER`] (`\u{200B}`, 3 UTF-8
//! bytes). That gives every embedded element a distinct byte offset before and
//! after it so Parley hit-testing, cursor movement, and range selection treat
//! embedded elements as indivisible atomic units.

use crate::model::{Block, BlockKind, ElementId, Inline, StyleId, TextStyle};

/// Zero-width space used in flattened block text to reserve one atomic cluster
/// for each [`Inline::Element`].
pub const ELEMENT_PLACEHOLDER: char = '\u{200B}';
/// UTF-8 byte length of [`ELEMENT_PLACEHOLDER`].
pub const ELEMENT_PLACEHOLDER_LEN: usize = ELEMENT_PLACEHOLDER.len_utf8();

/// A cursor endpoint addressed by block index and UTF-8 byte offset within that
/// block's flattened text representation.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct DocCursor {
    pub block: usize,
    pub offset: usize,
}

/// An anchor/focus selection range across blocks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DocSelection {
    pub anchor: DocCursor,
    pub focus: DocCursor,
}

impl DocSelection {
    pub fn collapsed(cursor: DocCursor) -> Self {
        Self {
            anchor: cursor,
            focus: cursor,
        }
    }

    pub fn is_collapsed(&self) -> bool {
        self.anchor == self.focus
    }

    pub fn ordered(&self) -> (DocCursor, DocCursor) {
        if self.anchor <= self.focus {
            (self.anchor, self.focus)
        } else {
            (self.focus, self.anchor)
        }
    }
}

/// Which built-in character style flag to toggle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StyleToggle {
    Bold,
    Italic,
    Mark,
    Strikeout,
}

/// Flattens a block's inline runs into the UTF-8 string fed to Parley, along
/// with each element's byte offset in that string.
pub fn flatten_block(block: &Block) -> (String, Vec<(usize, ElementId)>) {
    let mut text = String::new();
    let mut elements = Vec::new();
    for inline in &block.content {
        match inline {
            Inline::Text { content, .. } => text.push_str(content),
            Inline::Element { id } => {
                elements.push((text.len(), *id));
                text.push(ELEMENT_PLACEHOLDER);
            }
        }
    }
    (text, elements)
}

/// Byte length of `block` in its flattened representation.
pub fn block_byte_len(block: &Block) -> usize {
    block
        .content
        .iter()
        .map(|inline| match inline {
            Inline::Text { content, .. } => content.len(),
            Inline::Element { .. } => ELEMENT_PLACEHOLDER_LEN,
        })
        .sum()
}

/// Editable multi-block rich-text document with undo/redo.
#[derive(Debug, Clone)]
pub struct EditorDocument {
    pub blocks: Vec<Block>,
    pub selection: DocSelection,
    pub active_style: TextStyle,
    undo_stack: Vec<(Vec<Block>, DocSelection)>,
    redo_stack: Vec<(Vec<Block>, DocSelection)>,
}

impl EditorDocument {
    pub fn new(mut blocks: Vec<Block>) -> Self {
        if blocks.is_empty() {
            blocks.push(Block {
                kind: "paragraph",
                content: Vec::new(),
            });
        }
        let mut doc = Self {
            blocks,
            selection: DocSelection::collapsed(DocCursor {
                block: 0,
                offset: 0,
            }),
            active_style: TextStyle::default(),
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
        };
        doc.sync_active_style();
        doc
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn current_block_kind(&self) -> BlockKind {
        self.blocks
            .get(self.selection.focus.block)
            .map(|b| b.kind)
            .unwrap_or("paragraph")
    }

    pub fn set_cursor(&mut self, cursor: DocCursor, extend: bool) {
        let clamped = self.clamp_cursor(cursor);
        if extend {
            self.selection.focus = clamped;
        } else {
            self.selection = DocSelection::collapsed(clamped);
        }
        self.sync_active_style();
    }

    pub fn select_all(&mut self) {
        let last_block = self.blocks.len().saturating_sub(1);
        let last_offset = block_byte_len(&self.blocks[last_block]);
        self.selection = DocSelection {
            anchor: DocCursor {
                block: 0,
                offset: 0,
            },
            focus: DocCursor {
                block: last_block,
                offset: last_offset,
            },
        };
        self.sync_active_style();
    }

    pub fn move_left(&mut self, extend: bool) {
        if !extend && !self.selection.is_collapsed() {
            let (start, _) = self.selection.ordered();
            self.selection = DocSelection::collapsed(start);
            self.sync_active_style();
            return;
        }
        let focus = self.selection.focus;
        let next = if focus.offset > 0 {
            let (flat, _) = flatten_block(&self.blocks[focus.block]);
            let prev = prev_char_boundary(&flat, focus.offset);
            DocCursor {
                block: focus.block,
                offset: prev,
            }
        } else if focus.block > 0 {
            let b = focus.block - 1;
            DocCursor {
                block: b,
                offset: block_byte_len(&self.blocks[b]),
            }
        } else {
            focus
        };
        self.set_cursor(next, extend);
    }

    pub fn move_right(&mut self, extend: bool) {
        if !extend && !self.selection.is_collapsed() {
            let (_, end) = self.selection.ordered();
            self.selection = DocSelection::collapsed(end);
            self.sync_active_style();
            return;
        }
        let focus = self.selection.focus;
        let len = block_byte_len(&self.blocks[focus.block]);
        let next = if focus.offset < len {
            let (flat, _) = flatten_block(&self.blocks[focus.block]);
            let next_off = next_char_boundary(&flat, focus.offset);
            DocCursor {
                block: focus.block,
                offset: next_off,
            }
        } else if focus.block + 1 < self.blocks.len() {
            DocCursor {
                block: focus.block + 1,
                offset: 0,
            }
        } else {
            focus
        };
        self.set_cursor(next, extend);
    }

    pub fn move_to_block_start(&mut self, extend: bool) {
        let next = DocCursor {
            block: self.selection.focus.block,
            offset: 0,
        };
        self.set_cursor(next, extend);
    }

    pub fn move_to_block_end(&mut self, extend: bool) {
        let b = self.selection.focus.block;
        let next = DocCursor {
            block: b,
            offset: block_byte_len(&self.blocks[b]),
        };
        self.set_cursor(next, extend);
    }

    pub fn insert_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        self.push_undo();
        self.delete_selection_internal();

        let style = self.active_style.to_style_id();
        let normalized = text.replace("\r\n", "\n").replace('\r', "\n");
        let mut parts = normalized.split('\n').peekable();
        while let Some(part) = parts.next() {
            if !part.is_empty() {
                let pos = self.selection.focus;
                insert_inline_at(
                    &mut self.blocks[pos.block],
                    pos.offset,
                    Inline::Text {
                        content: part.to_owned(),
                        style,
                    },
                );
                let new_pos = DocCursor {
                    block: pos.block,
                    offset: pos.offset + part.len(),
                };
                self.selection = DocSelection::collapsed(new_pos);
            }
            if parts.peek().is_some() {
                self.split_block_internal();
            }
        }
        self.sync_active_style();
    }

    pub fn insert_element(&mut self, id: ElementId) {
        self.push_undo();
        self.delete_selection_internal();
        let pos = self.selection.focus;
        insert_inline_at(
            &mut self.blocks[pos.block],
            pos.offset,
            Inline::Element { id },
        );
        self.selection = DocSelection::collapsed(DocCursor {
            block: pos.block,
            offset: pos.offset + ELEMENT_PLACEHOLDER_LEN,
        });
        self.sync_active_style();
    }

    pub fn split_block(&mut self) {
        self.push_undo();
        self.delete_selection_internal();
        self.split_block_internal();
        self.sync_active_style();
    }

    pub fn delete_backward(&mut self) {
        if !self.selection.is_collapsed() {
            self.push_undo();
            self.delete_selection_internal();
            self.sync_active_style();
            return;
        }
        let pos = self.selection.focus;
        if pos.offset > 0 {
            self.push_undo();
            let (flat, _) = flatten_block(&self.blocks[pos.block]);
            let prev = prev_char_boundary(&flat, pos.offset);
            delete_range_in_block(&mut self.blocks[pos.block], prev, pos.offset);
            self.selection = DocSelection::collapsed(DocCursor {
                block: pos.block,
                offset: prev,
            });
            self.sync_active_style();
        } else if pos.block > 0 {
            self.push_undo();
            let removed = self.blocks.remove(pos.block);
            let prev_idx = pos.block - 1;
            let join_offset = block_byte_len(&self.blocks[prev_idx]);
            self.blocks[prev_idx].content.extend(removed.content);
            normalize_block(&mut self.blocks[prev_idx]);
            self.selection = DocSelection::collapsed(DocCursor {
                block: prev_idx,
                offset: join_offset,
            });
            self.sync_active_style();
        }
    }

    pub fn delete_forward(&mut self) {
        if !self.selection.is_collapsed() {
            self.push_undo();
            self.delete_selection_internal();
            self.sync_active_style();
            return;
        }
        let pos = self.selection.focus;
        let len = block_byte_len(&self.blocks[pos.block]);
        if pos.offset < len {
            self.push_undo();
            let (flat, _) = flatten_block(&self.blocks[pos.block]);
            let next = next_char_boundary(&flat, pos.offset);
            delete_range_in_block(&mut self.blocks[pos.block], pos.offset, next);
            self.sync_active_style();
        } else if pos.block + 1 < self.blocks.len() {
            self.push_undo();
            let next_block = self.blocks.remove(pos.block + 1);
            self.blocks[pos.block].content.extend(next_block.content);
            normalize_block(&mut self.blocks[pos.block]);
            self.sync_active_style();
        }
    }

    pub fn toggle_style(&mut self, toggle: StyleToggle) {
        if self.selection.is_collapsed() {
            flip_style(&mut self.active_style, toggle);
            return;
        }
        self.push_undo();
        let (start, end) = self.selection.ordered();
        let enable = !self.range_has_style(start, end, toggle);

        for b_idx in start.block..=end.block {
            let b_len = block_byte_len(&self.blocks[b_idx]);
            let r_start = if b_idx == start.block {
                start.offset
            } else {
                0
            };
            let r_end = if b_idx == end.block {
                end.offset
            } else {
                b_len
            };
            apply_style_in_block(&mut self.blocks[b_idx], r_start, r_end, toggle, enable);
        }
        set_style_flag(&mut self.active_style, toggle, enable);
    }

    pub fn set_block_kind(&mut self, kind: BlockKind) {
        let (start, end) = self.selection.ordered();
        let changed = (start.block..=end.block).any(|b| self.blocks[b].kind != kind);
        if !changed {
            return;
        }
        self.push_undo();
        for b in start.block..=end.block {
            self.blocks[b].kind = kind;
        }
    }

    pub fn undo(&mut self) -> bool {
        let Some((blocks, selection)) = self.undo_stack.pop() else {
            return false;
        };
        let current = (std::mem::replace(&mut self.blocks, blocks), self.selection);
        self.redo_stack.push(current);
        self.selection = selection;
        self.sync_active_style();
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some((blocks, selection)) = self.redo_stack.pop() else {
            return false;
        };
        let current = (std::mem::replace(&mut self.blocks, blocks), self.selection);
        self.undo_stack.push(current);
        self.selection = selection;
        self.sync_active_style();
        true
    }

    fn push_undo(&mut self) {
        self.undo_stack.push((self.blocks.clone(), self.selection));
        if self.undo_stack.len() > 200 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    fn clamp_cursor(&self, cursor: DocCursor) -> DocCursor {
        let block = cursor.block.min(self.blocks.len().saturating_sub(1));
        let (flat, _) = flatten_block(&self.blocks[block]);
        let mut offset = cursor.offset.min(flat.len());
        while offset > 0 && !flat.is_char_boundary(offset) {
            offset -= 1;
        }
        DocCursor { block, offset }
    }

    fn delete_selection_internal(&mut self) {
        if self.selection.is_collapsed() {
            return;
        }
        let (start, end) = self.selection.ordered();
        if start.block == end.block {
            delete_range_in_block(&mut self.blocks[start.block], start.offset, end.offset);
        } else {
            let start_len = block_byte_len(&self.blocks[start.block]);
            delete_range_in_block(&mut self.blocks[start.block], start.offset, start_len);
            delete_range_in_block(&mut self.blocks[end.block], 0, end.offset);
            let tail = std::mem::take(&mut self.blocks[end.block].content);
            self.blocks[start.block].content.extend(tail);
            normalize_block(&mut self.blocks[start.block]);
            self.blocks.drain((start.block + 1)..=end.block);
        }
        self.selection = DocSelection::collapsed(start);
    }

    fn split_block_internal(&mut self) {
        let pos = self.selection.focus;
        let (left, right) = split_inlines_at(&self.blocks[pos.block].content, pos.offset);
        let next_kind = if self.blocks[pos.block].kind != "paragraph" && right.is_empty() {
            "paragraph"
        } else {
            self.blocks[pos.block].kind
        };
        self.blocks[pos.block].content = left;
        normalize_block(&mut self.blocks[pos.block]);
        let mut new_block = Block {
            kind: next_kind,
            content: right,
        };
        normalize_block(&mut new_block);
        self.blocks.insert(pos.block + 1, new_block);
        self.selection = DocSelection::collapsed(DocCursor {
            block: pos.block + 1,
            offset: 0,
        });
    }

    fn sync_active_style(&mut self) {
        let pos = self.selection.focus;
        let Some(block) = self.blocks.get(pos.block) else {
            return;
        };
        let mut cursor_off = 0usize;
        let mut found = None;
        for inline in &block.content {
            match inline {
                Inline::Text { content, style } => {
                    let end = cursor_off + content.len();
                    if pos.offset >= cursor_off && pos.offset <= end {
                        found = Some(TextStyle::from_style_id(*style));
                        if pos.offset > cursor_off {
                            break;
                        }
                    }
                    cursor_off = end;
                }
                Inline::Element { .. } => {
                    cursor_off += ELEMENT_PLACEHOLDER_LEN;
                }
            }
        }
        if let Some(style) = found {
            self.active_style = style;
        }
    }

    fn range_has_style(&self, start: DocCursor, end: DocCursor, toggle: StyleToggle) -> bool {
        let mut saw_text = false;
        for b_idx in start.block..=end.block {
            let block = &self.blocks[b_idx];
            let b_len = block_byte_len(block);
            let r_start = if b_idx == start.block {
                start.offset
            } else {
                0
            };
            let r_end = if b_idx == end.block {
                end.offset
            } else {
                b_len
            };
            let mut off = 0usize;
            for inline in &block.content {
                match inline {
                    Inline::Text { content, style } => {
                        let next = off + content.len();
                        if next > r_start && off < r_end {
                            saw_text = true;
                            let st = TextStyle::from_style_id(*style);
                            if !has_style_flag(st, toggle) {
                                return false;
                            }
                        }
                        off = next;
                    }
                    Inline::Element { .. } => {
                        off += ELEMENT_PLACEHOLDER_LEN;
                    }
                }
            }
        }
        saw_text
    }
}

fn has_style_flag(style: TextStyle, toggle: StyleToggle) -> bool {
    match toggle {
        StyleToggle::Bold => style.bold,
        StyleToggle::Italic => style.italic,
        StyleToggle::Mark => style.mark,
        StyleToggle::Strikeout => style.strikeout,
    }
}

fn set_style_flag(style: &mut TextStyle, toggle: StyleToggle, value: bool) {
    match toggle {
        StyleToggle::Bold => style.bold = value,
        StyleToggle::Italic => style.italic = value,
        StyleToggle::Mark => style.mark = value,
        StyleToggle::Strikeout => style.strikeout = value,
    }
}

fn flip_style(style: &mut TextStyle, toggle: StyleToggle) {
    let next = !has_style_flag(*style, toggle);
    set_style_flag(style, toggle, next);
}

fn prev_char_boundary(s: &str, offset: usize) -> usize {
    let mut i = offset.min(s.len()).saturating_sub(1);
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn next_char_boundary(s: &str, offset: usize) -> usize {
    let mut i = (offset + 1).min(s.len());
    while i < s.len() && !s.is_char_boundary(i) {
        i += 1;
    }
    i
}

fn split_inlines_at(content: &[Inline], offset: usize) -> (Vec<Inline>, Vec<Inline>) {
    let mut left = Vec::new();
    let mut right = Vec::new();
    let mut pos = 0usize;

    for inline in content {
        match inline {
            Inline::Text {
                content: text,
                style,
            } => {
                let end = pos + text.len();
                if end <= offset {
                    left.push(inline.clone());
                } else if pos >= offset {
                    right.push(inline.clone());
                } else {
                    let split = offset - pos;
                    let (a, b) = text.split_at(split);
                    if !a.is_empty() {
                        left.push(Inline::Text {
                            content: a.to_owned(),
                            style: *style,
                        });
                    }
                    if !b.is_empty() {
                        right.push(Inline::Text {
                            content: b.to_owned(),
                            style: *style,
                        });
                    }
                }
                pos = end;
            }
            Inline::Element { .. } => {
                let end = pos + ELEMENT_PLACEHOLDER_LEN;
                if end <= offset {
                    left.push(inline.clone());
                } else {
                    right.push(inline.clone());
                }
                pos = end;
            }
        }
    }

    (left, right)
}

fn insert_inline_at(block: &mut Block, offset: usize, item: Inline) {
    let (mut left, right) = split_inlines_at(&block.content, offset);
    left.push(item);
    left.extend(right);
    block.content = left;
    normalize_block(block);
}

fn delete_range_in_block(block: &mut Block, start: usize, end: usize) {
    if start >= end {
        return;
    }
    let (mut left, _) = split_inlines_at(&block.content, start);
    let (_, right) = split_inlines_at(&block.content, end);
    left.extend(right);
    block.content = left;
    normalize_block(block);
}

fn apply_style_in_block(
    block: &mut Block,
    start: usize,
    end: usize,
    toggle: StyleToggle,
    enable: bool,
) {
    if start >= end {
        return;
    }
    let (left, rest) = split_inlines_at(&block.content, start);
    let (mut mid, right) = split_inlines_at(&rest, end - start);
    for inline in &mut mid {
        if let Inline::Text { style, .. } = inline {
            let mut decoded = TextStyle::from_style_id(*style);
            set_style_flag(&mut decoded, toggle, enable);
            let custom_bits: StyleId = *style & !((1 << TextStyle::RESERVED_BITS) - 1);
            *style = decoded.to_style_id() | custom_bits;
        }
    }
    let mut out = left;
    out.extend(mid);
    out.extend(right);
    block.content = out;
    normalize_block(block);
}

fn normalize_block(block: &mut Block) {
    let mut merged: Vec<Inline> = Vec::with_capacity(block.content.len());
    for inline in std::mem::take(&mut block.content) {
        match inline {
            Inline::Text { content, style } => {
                if content.is_empty() {
                    continue;
                }
                if let Some(Inline::Text {
                    content: prev,
                    style: prev_style,
                }) = merged.last_mut()
                {
                    if *prev_style == style {
                        prev.push_str(&content);
                        continue;
                    }
                }
                merged.push(Inline::Text { content, style });
            }
            el @ Inline::Element { .. } => merged.push(el),
        }
    }
    block.content = merged;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(s: &str) -> Inline {
        Inline::Text {
            content: s.to_owned(),
            style: 0,
        }
    }

    #[test]
    fn inserts_deletes_and_undoes_japanese_and_atomic_elements() {
        let mut doc = EditorDocument::new(vec![Block {
            kind: "paragraph",
            content: vec![text("あ"), Inline::Element { id: 7 }, text("い")],
        }]);
        // Move past "あ" (3 bytes) and element (3 bytes)
        doc.move_right(false);
        assert_eq!(doc.selection.focus.offset, "あ".len());
        doc.move_right(false);
        assert_eq!(
            doc.selection.focus.offset,
            "あ".len() + ELEMENT_PLACEHOLDER_LEN
        );

        // Backspace deletes the entire atomic element in one step
        doc.delete_backward();
        assert_eq!(doc.blocks[0].content, vec![text("あい")]);

        // Undo restores the element
        assert!(doc.undo());
        assert_eq!(
            doc.blocks[0].content,
            vec![text("あ"), Inline::Element { id: 7 }, text("い")]
        );
    }

    #[test]
    fn splits_and_merges_blocks_cleanly() {
        let mut doc = EditorDocument::new(vec![Block {
            kind: "heading",
            content: vec![text("HelloWorld")],
        }]);
        doc.set_cursor(
            DocCursor {
                block: 0,
                offset: 5,
            },
            false,
        );
        doc.split_block();
        assert_eq!(doc.blocks.len(), 2);
        assert_eq!(doc.blocks[0].content, vec![text("Hello")]);
        assert_eq!(doc.blocks[1].content, vec![text("World")]);

        doc.delete_backward();
        assert_eq!(doc.blocks.len(), 1);
        assert_eq!(doc.blocks[0].content, vec![text("HelloWorld")]);
    }

    #[test]
    fn toggles_bold_over_selection_range() {
        let mut doc = EditorDocument::new(vec![Block {
            kind: "paragraph",
            content: vec![text("abcde")],
        }]);
        doc.set_cursor(
            DocCursor {
                block: 0,
                offset: 1,
            },
            false,
        );
        doc.set_cursor(
            DocCursor {
                block: 0,
                offset: 4,
            },
            true,
        );
        doc.toggle_style(StyleToggle::Bold);

        let bold = TextStyle {
            bold: true,
            ..TextStyle::default()
        }
        .to_style_id();
        assert_eq!(
            doc.blocks[0].content,
            vec![
                text("a"),
                Inline::Text {
                    content: "bcd".into(),
                    style: bold
                },
                text("e"),
            ]
        );
    }
}
