//! Element snapshots: the visible element tree of a scene, flattened in
//! traversal order, with resolved geometry.

use std::collections::HashMap;
use std::fmt::Write as _;
use std::ops::ControlFlow;

use i_slint_backend_testing::{ElementHandle, ElementRoot, LayoutKind};
use slint::ComponentHandle;

use crate::internals;

/// One visible element with its resolved geometry (logical px, window
/// coordinates).
#[derive(Debug, Clone, PartialEq)]
pub struct ElementSnapshot {
    /// Stable label: the qualified id (`ActionButton::layout`) when the
    /// element has one, otherwise `TypeName#n` (n-th unnamed of that type).
    pub label: String,
    /// Qualified id, if the element has one.
    pub id: Option<String>,
    pub type_name: String,
    pub bases: Vec<String>,
    pub layout: Option<LayoutKind>,
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub opacity: f32,
    /// `accessible-role`, `None` when the element has no role.
    pub accessible_role: Option<String>,
    /// `accessible-label`, `None` when empty.
    pub accessible_label: Option<String>,
    /// Whether this element holds keyboard focus.
    pub focused: bool,
    /// The area clipping ancestors leave visible (window coordinates),
    /// `None` when nothing clips the element.
    pub clip: Option<(f32, f32, f32, f32)>,
    /// Pointer state, for `TouchArea`s.
    pub touch: Option<TouchState>,
    /// Border width (logical px), when the element draws a border.
    pub border_width: Option<f32>,
    /// Shown in a popup over the window (a menu, a tooltip), so it is not
    /// part of what it happens to cover.
    pub in_popup: bool,
}

/// A `TouchArea`'s state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TouchState {
    pub enabled: bool,
    /// A press landed on it and has not been released.
    pub pressed: bool,
}

/// Whether rect `inner` lies within rect `outer` (inclusive, `(x, y, w, h)`).
pub(crate) fn rect_contains(outer: (f32, f32, f32, f32), inner: (f32, f32, f32, f32)) -> bool {
    const EPS: f32 = 0.01;
    inner.0 >= outer.0 - EPS
        && inner.1 >= outer.1 - EPS
        && inner.0 + inner.2 <= outer.0 + outer.2 + EPS
        && inner.1 + inner.3 <= outer.1 + outer.3 + EPS
}

/// Item types that can take keyboard focus.
pub const FOCUSABLE_TYPES: &[&str] = &["FocusScope", "TextInput"];

/// Item types that react to the pointer.
pub const POINTER_TYPES: &[&str] = &["TouchArea"];

impl ElementSnapshot {
    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }

    pub fn is_empty(&self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }

    /// Whether the element is or inherits `type_name`.
    pub fn is_a(&self, type_name: &str) -> bool {
        self.type_name == type_name || self.bases.iter().any(|b| b == type_name)
    }

    /// Whether the element is what `selector` names: its qualified id
    /// (`IoErrorBanner::close-btn`) or its type, inherited types included
    /// (`ActionButton`).
    pub fn matches(&self, selector: &str) -> bool {
        self.id.as_deref() == Some(selector) || self.is_a(selector)
    }

    /// Whether the element is `entry` or lies inside the component `entry`
    /// names: an element label (`PaneHost::grip`) matches itself, a
    /// component name (`ResizeEdges`) every `ResizeEdges::...` element.
    pub fn is_part_of(&self, entry: &str) -> bool {
        self.label == entry
            || self
                .label
                .strip_prefix(entry)
                .is_some_and(|rest| rest.starts_with("::"))
    }

    /// Whether the element can take keyboard focus or react to the pointer.
    pub fn is_interactive(&self) -> bool {
        FOCUSABLE_TYPES
            .iter()
            .chain(POINTER_TYPES)
            .any(|t| self.is_a(t))
    }

    /// Whether `other` lies within this element's rect (inclusive).
    pub fn contains(&self, other: &ElementSnapshot) -> bool {
        rect_contains(
            (self.x, self.y, self.width, self.height),
            (other.x, other.y, other.width, other.height),
        )
    }

    /// The part of the element that can be seen: its rect intersected with
    /// its clip. Zero-sized when clipped away entirely.
    pub fn visible_rect(&self) -> (f32, f32, f32, f32) {
        let rect = (self.x, self.y, self.width, self.height);
        match self.clip {
            Some(clip) => internals::intersect(rect, clip),
            None => rect,
        }
    }

    /// The element's center, in window coordinates.
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.width / 2.0, self.y + self.height / 2.0)
    }
}

pub(crate) fn snapshot<C: ComponentHandle>(root: &C) -> Vec<ElementSnapshot> {
    let mut out = Vec::new();
    let mut unnamed_counts = HashMap::<String, usize>::new();
    root.root_element().visit_descendants(|e: ElementHandle| {
        let type_name = e.type_name().map(|s| s.to_string()).unwrap_or_default();
        let id = e.id().map(|s| s.to_string()).filter(|s| !s.is_empty());
        let label = match &id {
            Some(id) => id.clone(),
            None => {
                let n = unnamed_counts.entry(type_name.clone()).or_default();
                *n += 1;
                format!("{type_name}#{n}")
            }
        };
        let pos = e.absolute_position();
        let size = e.size();
        let role = e
            .accessible_role()
            .map(|r| format!("{r:?}"))
            .filter(|r| r != "None");
        out.push(ElementSnapshot {
            label,
            id,
            type_name,
            bases: e
                .bases()
                .map(|b| b.map(|s| s.to_string()).collect())
                .unwrap_or_default(),
            layout: e.layout_kind(),
            x: pos.x,
            y: pos.y,
            width: size.width,
            height: size.height,
            opacity: e.computed_opacity(),
            accessible_role: role,
            accessible_label: e
                .accessible_label()
                .map(|s| s.to_string())
                .filter(|s| !s.is_empty()),
            focused: false,
            clip: None,
            touch: None,
            border_width: None,
            in_popup: false,
        });
        ControlFlow::<()>::Continue(())
    });
    for (type_name, id, (x, y, width, height)) in internals::popup_roots(root.window()) {
        let id = Some(id).filter(|s| !s.is_empty());
        let label = match &id {
            Some(id) => id.clone(),
            None => {
                let n = unnamed_counts.entry(type_name.clone()).or_default();
                *n += 1;
                format!("{type_name}#{n}")
            }
        };
        out.push(ElementSnapshot {
            label,
            id,
            type_name,
            bases: Vec::new(),
            layout: None,
            x,
            y,
            width,
            height,
            opacity: 1.0,
            accessible_role: None,
            accessible_label: None,
            focused: false,
            clip: None,
            touch: None,
            border_width: None,
            in_popup: true,
        });
    }
    mark_focused(&mut out, internals::focused_item(root.window()));
    attach_clips(&mut out, &internals::item_clips(root.window()));
    out
}

/// Gives each element the clip of the item it belongs to (same rect, type
/// and id) and moves elements inside popups into window coordinates.
/// Items of the window's own tree are preferred when both trees match.
fn attach_clips(elements: &mut [ElementSnapshot], items: &[internals::ItemClip]) {
    for e in elements.iter_mut() {
        let (x, y, w, h) = (e.x, e.y, e.width, e.height);
        let matches = |i: &&internals::ItemClip| {
            (i.rect.0 - x).abs() < 0.01
                && (i.rect.1 - y).abs() < 0.01
                && (i.rect.2 - w).abs() < 0.01
                && (i.rect.3 - h).abs() < 0.01
                && i.elements.iter().any(|(type_name, id)| {
                    *type_name == e.type_name && id.as_str() == e.id.as_deref().unwrap_or("")
                })
        };
        let item = items
            .iter()
            .filter(matches)
            .min_by_key(|i| i.offset != (0.0, 0.0));
        let Some(item) = item else {
            continue;
        };
        let (dx, dy) = item.offset;
        e.in_popup |= item.offset != (0.0, 0.0);
        e.x += dx;
        e.y += dy;
        e.clip = item.clip.map(|(cx, cy, cw, ch)| (cx + dx, cy + dy, cw, ch));
        e.touch = item
            .touch
            .map(|(enabled, pressed)| TouchState { enabled, pressed });
        e.border_width = item.border;
    }
}

/// Marks the element that is the focused item: same rect, and same type
/// and id as one of the elements merged into that item. Marks nothing
/// rather than guessing when no element matches.
fn mark_focused(elements: &mut [ElementSnapshot], focused: Option<internals::FocusedItem>) {
    let Some(focused) = focused else {
        return;
    };
    let (x, y, w, h) = focused.rect;
    let index = elements.iter().position(|e| {
        (e.x - x).abs() < 0.01
            && (e.y - y).abs() < 0.01
            && (e.width - w).abs() < 0.01
            && (e.height - h).abs() < 0.01
            && focused.elements.iter().any(|(type_name, id)| {
                *type_name == e.type_name && id.as_str() == e.id.as_deref().unwrap_or("")
            })
    });
    if let Some(i) = index {
        elements[i].focused = true;
    }
}

/// Renders snapshots as stable, diff-friendly text (one element per line).
pub fn to_text(elements: &[ElementSnapshot]) -> String {
    let mut s = String::new();
    for e in elements {
        let _ = write!(
            s,
            "{} {} ({}, {}) {}x{}",
            e.label, e.type_name, e.x, e.y, e.width, e.height
        );
        if let Some(layout) = e.layout {
            let _ = write!(s, " layout={layout:?}");
        }
        if let Some(role) = &e.accessible_role {
            let _ = write!(s, " role={role}");
        }
        if let Some(label) = &e.accessible_label {
            let _ = write!(s, " label={label:?}");
        }
        if e.focused {
            s.push_str(" focused");
        }
        if e.touch.is_some_and(|t| t.pressed) {
            s.push_str(" pressed");
        }
        if e.opacity < 1.0 {
            let _ = write!(s, " opacity={}", e.opacity);
        }
        s.push('\n');
    }
    s
}
