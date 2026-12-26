//! Built-in rules. Each is generic; the host names its own design-system
//! specifics (token hints, widget names) when configuring them.

use std::collections::HashSet;
use std::path::{Component, Path, PathBuf};

use crate::lint::{Finding, Rule};
use crate::syntax::{BindingNode, ElementNode, SourceFile, TokenKind};

const LAYOUTS: [&str; 2] = ["HorizontalLayout", "VerticalLayout"];
const PADDINGS: [&str; 5] = [
    "padding",
    "padding-left",
    "padding-right",
    "padding-top",
    "padding-bottom",
];

/// Non-zero `px` literals bound to the given properties (e.g. spacing and
/// padding, which should come from design tokens).
pub struct LengthLiterals {
    name: String,
    properties: Vec<String>,
    declarations: bool,
    hint: String,
}

impl LengthLiterals {
    pub fn new(
        name: impl Into<String>,
        properties: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        Self {
            name: name.into(),
            properties: properties.into_iter().map(Into::into).collect(),
            declarations: true,
            hint: String::new(),
        }
    }

    /// What to use instead, appended to the message.
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = hint.into();
        self
    }

    /// Also check `property <length> name: ...;` defaults (default true).
    pub fn declarations(mut self, check: bool) -> Self {
        self.declarations = check;
        self
    }
}

impl Rule for LengthLiterals {
    fn name(&self) -> &str {
        &self.name
    }

    fn check(&self, file: &SourceFile, _: &[SourceFile], findings: &mut Vec<Finding>) {
        file.walk(|element, _| {
            let declarations = if self.declarations {
                element.declarations.as_slice()
            } else {
                &[]
            };
            for binding in element.bindings.iter().chain(declarations) {
                if !self.properties.contains(&binding.name) {
                    continue;
                }
                if let Some(px) = binding
                    .tokens
                    .iter()
                    .find(|t| t.px().is_some_and(|v| v != 0.0))
                {
                    findings.push(Finding::new(
                        self,
                        file,
                        px.line,
                        format!(
                            "`{}: {}` uses a raw `{}` literal{}",
                            binding.name,
                            binding.text,
                            px.text,
                            hint(&self.hint)
                        ),
                    ));
                }
            }
        });
    }
}

/// Fractional `px` literals (`0.5px`): they land between device pixels at
/// scale 1 and blur.
pub struct FractionalPx;

impl Rule for FractionalPx {
    fn name(&self) -> &str {
        "fractional-px"
    }

    fn check(&self, file: &SourceFile, _: &[SourceFile], findings: &mut Vec<Finding>) {
        for token in &file.tokens {
            if token.px().is_some_and(|v| v.fract() != 0.0) {
                findings.push(Finding::new(
                    self,
                    file,
                    token.line,
                    format!("fractional `{}` (use whole pixels)", token.text),
                ));
            }
        }
    }
}

/// `x:` / `y:` halving a length outside `round()` / `floor()` / `ceil()`:
/// centering on an odd size lands on a half pixel.
pub struct RoundedCentering;

impl Rule for RoundedCentering {
    fn name(&self) -> &str {
        "rounded-centering"
    }

    fn check(&self, file: &SourceFile, _: &[SourceFile], findings: &mut Vec<Finding>) {
        file.walk(|element, _| {
            for binding in &element.bindings {
                if (binding.name == "x" || binding.name == "y") && has_unrounded_half(binding) {
                    findings.push(Finding::new(
                        self,
                        file,
                        binding.line,
                        format!(
                            "`{}: {}` halves without rounding (wrap in `round((...) / 1px) * 1px`)",
                            binding.name, binding.text
                        ),
                    ));
                }
            }
        });
    }
}

/// A `/ 2` not inside a rounding call's arguments.
fn has_unrounded_half(binding: &BindingNode) -> bool {
    // One entry per open parenthesis: does it open a rounding call?
    let mut parens: Vec<bool> = Vec::new();
    let tokens = &binding.tokens;
    for (i, token) in tokens.iter().enumerate() {
        if token.is_punct("(") {
            let call = i > 0
                && tokens[i - 1].kind == TokenKind::Ident
                && matches!(tokens[i - 1].text.as_str(), "round" | "floor" | "ceil");
            parens.push(call);
        } else if token.is_punct(")") {
            parens.pop();
        } else if token.is_punct("/")
            && tokens.get(i + 1).and_then(|t| t.number()) == Some((2.0, ""))
            && !parens.contains(&true)
        {
            return true;
        }
    }
    false
}

/// A direct child of a padded `HorizontalLayout` / `VerticalLayout` sized
/// with `parent.width` / `parent.height`: that is the layout's outer size,
/// so the child overflows the padding.
pub struct ParentSizeInPaddedLayout;

impl Rule for ParentSizeInPaddedLayout {
    fn name(&self) -> &str {
        "parent-size-in-padded-layout"
    }

    fn check(&self, file: &SourceFile, _: &[SourceFile], findings: &mut Vec<Finding>) {
        file.walk(|element, _| {
            let is_layout = LAYOUTS.iter().any(|l| element.is(l));
            let padded = element
                .bindings
                .iter()
                .any(|b| PADDINGS.contains(&b.name.as_str()) && !matches!(b.text.as_str(), "0" | "0px"));
            if !(is_layout && padded) {
                return;
            }
            for child in &element.children {
                for (prop, member) in [("width", "width"), ("height", "height")] {
                    if let Some(binding) = child.binding(prop).filter(|b| b.reads_parent(member)) {
                        findings.push(Finding::new(
                            self,
                            file,
                            binding.line,
                            format!(
                                "`{}` in padded `{}` uses `{}: {}` (use `100%` or leave it to the layout)",
                                child.label(),
                                element.label(),
                                prop,
                                binding.text
                            ),
                        ));
                    }
                }
            }
        });
    }
}

/// Children of a `HorizontalLayout` must fill its height (so their own
/// content can center), be placed with `y:` (which the layout honors), or
/// be wrapped in a centering layout: a fixed-height child sticks to the top.
///
/// [`fixed_widgets_in`](Self::fixed_widgets_in) adds slot-like components
/// (which lay their children out horizontally) and fixed-height widgets
/// that must not be placed in them directly.
#[derive(Default)]
pub struct HorizontalLayoutCentering {
    hosts: Vec<String>,
    fixed: Vec<String>,
}

impl HorizontalLayoutCentering {
    pub fn fixed_widgets_in(
        mut self,
        hosts: impl IntoIterator<Item = impl Into<String>>,
        widgets: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        self.hosts.extend(hosts.into_iter().map(Into::into));
        self.fixed.extend(widgets.into_iter().map(Into::into));
        self
    }
}

impl Rule for HorizontalLayoutCentering {
    fn name(&self) -> &str {
        "hl-centering"
    }

    fn check(&self, file: &SourceFile, files: &[SourceFile], findings: &mut Vec<Finding>) {
        file.walk(|element, _| {
            if element.is("HorizontalLayout") {
                for child in &element.children {
                    if !stretches_vertically(child, files) && child.binding("y").is_none() {
                        findings.push(Finding::new(
                            self,
                            file,
                            child.line,
                            format!(
                                "`{}` inside `HorizontalLayout` does not fill its height (wrap in `VerticalLayout {{ alignment: center; }}` or use `height: 100%`)",
                                child.label()
                            ),
                        ));
                    }
                }
            }
            if self.hosts.iter().any(|h| element.is(h)) {
                for child in &element.children {
                    if self.fixed.iter().any(|w| child.is(w)) && child.binding("y").is_none() {
                        findings.push(Finding::new(
                            self,
                            file,
                            child.line,
                            format!(
                                "`{}` placed directly in `{}` (wrap in `VerticalLayout {{ alignment: center; }}`)",
                                child.label(),
                                element.label()
                            ),
                        ));
                    }
                }
            }
        });
    }
}

fn fills_height(element: &ElementNode) -> bool {
    element
        .binding("height")
        .is_some_and(|h| h.text.contains("100%") || h.reads_parent("height"))
}

fn has_fixed_height(element: &ElementNode) -> bool {
    element.binding("height").is_some_and(|h| {
        !h.text.contains("100%")
            && !h.text.contains("preferred-height")
            && !h.reads_parent("height")
            && h.text != "0px"
    })
}

fn stretches_vertically(element: &ElementNode, files: &[SourceFile]) -> bool {
    ["VerticalLayout", "HorizontalLayout", "Text", "TextInput"]
        .iter()
        .any(|t| element.is(t))
        || (is_rectangle(element, files, 0) && !has_fixed_height(element))
        || fills_height(element)
        || matches!(element.binding_text("vertical-stretch"), Some("1" | "1.0"))
}

/// A `Rectangle`, or an instance of a component that inherits one (through
/// any number of components) without fixing its height on the way.
fn is_rectangle(element: &ElementNode, files: &[SourceFile], depth: usize) -> bool {
    let Some(name) = element.type_name.as_deref() else {
        return false;
    };
    if name == "Rectangle" {
        return true;
    }
    if depth > 16 {
        return false;
    }
    files
        .iter()
        .flat_map(|f| &f.components)
        .find(|c| !c.global && c.name == name)
        .is_some_and(|c| !has_fixed_height(&c.root) && is_rectangle(&c.root, files, depth + 1))
}

/// `Text` that can be clipped horizontally must elide or wrap: inside a
/// `HorizontalLayout` that (or whose parent) clips, or directly inside an
/// exported component that clips and lays `@children` out in a
/// `HorizontalLayout`.
pub struct ClippedTextElides;

impl Rule for ClippedTextElides {
    fn name(&self) -> &str {
        "clipped-text-elides"
    }

    fn check(&self, file: &SourceFile, files: &[SourceFile], findings: &mut Vec<Finding>) {
        let hosts: HashSet<&str> = files
            .iter()
            .flat_map(|f| &f.components)
            .filter(|c| {
                c.exported
                    && clips(&c.root)
                    && c.root
                        .children
                        .iter()
                        .any(|ch| ch.is("HorizontalLayout") && ch.children_placeholder)
            })
            .map(|c| c.name.as_str())
            .collect();

        file.walk(|element, ancestors| {
            if !element.is("Text") {
                return;
            }
            let Some(parent) = ancestors.last() else {
                return;
            };
            let grandparent = ancestors.len().checked_sub(2).map(|i| ancestors[i]);
            let clipped_layout =
                parent.is("HorizontalLayout") && (clips(parent) || grandparent.is_some_and(clips));
            let clipped_host = parent
                .type_name
                .as_deref()
                .is_some_and(|t| hosts.contains(t));
            if !(clipped_layout || clipped_host) {
                return;
            }
            let elides = element.binding_text("overflow") == Some("elide");
            let wraps = element.binding_text("wrap") == Some("word-wrap");
            if !elides && !wraps {
                findings.push(Finding::new(
                    self,
                    file,
                    element.line,
                    format!(
                        "`{}` inside clipped `{}` needs `overflow: elide` or `wrap: word-wrap`",
                        element.label(),
                        parent.label()
                    ),
                ));
            }
        });
    }
}

fn clips(element: &ElementNode) -> bool {
    element.binding_text("clip") == Some("true")
}

/// `Text` / `TextInput` placed freely in a `Rectangle` / `TouchArea` that
/// positions or aligns itself (`vertical-alignment: center`, `x:`,
/// `width:`) without a height: its height defaults to the text's, so
/// vertical centering does nothing and it sits at the top.
pub struct CenteredTextHeight;

impl Rule for CenteredTextHeight {
    fn name(&self) -> &str {
        "centered-text-height"
    }

    fn check(&self, file: &SourceFile, _: &[SourceFile], findings: &mut Vec<Finding>) {
        file.walk(|element, _| {
            if !(element.is("Rectangle") || element.is("TouchArea")) {
                return;
            }
            for child in &element.children {
                if !(child.is("Text") || child.is("TextInput")) {
                    continue;
                }
                let positioned = child.binding_text("vertical-alignment") == Some("center")
                    || child.binding("x").is_some()
                    || child.binding("width").is_some();
                if positioned && !fills_height(child) && child.binding("y").is_none() {
                    findings.push(Finding::new(
                        self,
                        file,
                        child.line,
                        format!(
                            "`{}` inside `{}` is positioned without `height: 100%` / `parent.height` or `y:`",
                            child.label(),
                            element.label()
                        ),
                    ));
                }
            }
        });
    }
}

/// `Text { text: "..." }` literals containing glyphs that stand in for UI
/// controls (close crosses, chevrons, ...), which should be icons.
pub struct ForbiddenGlyphs {
    glyphs: Vec<char>,
}

impl ForbiddenGlyphs {
    pub fn new(glyphs: impl IntoIterator<Item = char>) -> Self {
        Self {
            glyphs: glyphs.into_iter().collect(),
        }
    }
}

impl Rule for ForbiddenGlyphs {
    fn name(&self) -> &str {
        "ui-glyph-text"
    }

    fn check(&self, file: &SourceFile, _: &[SourceFile], findings: &mut Vec<Finding>) {
        file.walk(|element, _| {
            if !element.is("Text") {
                return;
            }
            let Some(text) = element.binding("text") else {
                return;
            };
            for token in text.tokens.iter().filter(|t| t.kind == TokenKind::String) {
                if let Some(glyph) = token.text.chars().find(|c| self.glyphs.contains(c)) {
                    findings.push(Finding::new(
                        self,
                        file,
                        token.line,
                        format!("text uses UI control glyph `{glyph}` (use an `Icon`)"),
                    ));
                }
            }
        });
    }
}

/// The layers of one library, lowest first. A layer is one or more parts
/// (directories or files) side by side: a file imports only from its own
/// part or from a lower layer, never from a part beside its own or from a
/// higher layer. Every `.slint` file under the library's directory must be
/// in a part, or be one of its entries (e.g. a barrel, which may import
/// anything). A part may lie outside the library's directory (code built on
/// the library that sits beside its top layer, e.g. an app's views).
/// Imports of other libraries are not checked. All paths are relative to
/// the lint root.
pub struct LayerImports {
    alias: String,
    root: PathBuf,
    layers: Vec<Vec<PathBuf>>,
    entries: Vec<PathBuf>,
}

impl LayerImports {
    /// `alias` is the library's import prefix (`@name`) and `root` its
    /// directory.
    pub fn new(alias: impl Into<String>, root: impl Into<PathBuf>) -> Self {
        Self {
            alias: alias.into(),
            root: root.into(),
            layers: Vec::new(),
            entries: Vec::new(),
        }
    }

    /// The next layer up, made of `parts` that do not import each other.
    pub fn layer(mut self, parts: impl IntoIterator<Item = impl Into<PathBuf>>) -> Self {
        self.layers
            .push(parts.into_iter().map(Into::into).collect());
        self
    }

    /// Files under `root` outside every layer, whose imports are free.
    pub fn entries(mut self, entries: impl IntoIterator<Item = impl Into<PathBuf>>) -> Self {
        self.entries.extend(entries.into_iter().map(Into::into));
        self
    }

    /// The layer and part `path` is in.
    fn part(&self, path: &Path) -> Option<(usize, &Path)> {
        self.layers.iter().enumerate().find_map(|(layer, parts)| {
            parts
                .iter()
                .find(|part| path.starts_with(part))
                .map(|part| (layer, part.as_path()))
        })
    }

    /// The file that `import` in `from` names, if it is one of `files`.
    fn resolve(&self, from: &Path, import: &str, files: &[SourceFile]) -> Option<PathBuf> {
        let path = match import.strip_prefix(&format!("{}/", self.alias)) {
            Some(rest) => self.root.join(rest),
            None if import.starts_with('@') => return None,
            None => from.parent()?.join(import),
        };
        let path = normalize(&path);
        files.iter().any(|f| f.path == path).then_some(path)
    }
}

impl Rule for LayerImports {
    fn name(&self) -> &str {
        "layer-imports"
    }

    fn check(&self, file: &SourceFile, files: &[SourceFile], findings: &mut Vec<Finding>) {
        if self.entries.contains(&file.path) {
            return;
        }
        let Some((layer, part)) = self.part(&file.path) else {
            if file.path.starts_with(&self.root) {
                findings.push(Finding::new(
                    self,
                    file,
                    1,
                    format!(
                        "`{}` is in no layer of `{}` (move it into one, or remove it)",
                        file.path.display(),
                        self.alias
                    ),
                ));
            }
            return;
        };
        for import in &file.imports {
            let Some(target) = self.resolve(&file.path, &import.path, files) else {
                continue;
            };
            let message = match self.part(&target) {
                Some((to, to_part)) if to < layer || to_part == part => continue,
                Some((to, to_part)) if to == layer => format!(
                    "`{}` imports `{}` from `{}`, which sits beside it (parts of one layer do not import each other)",
                    part.display(),
                    target.display(),
                    to_part.display()
                ),
                Some((_, to_part)) => format!(
                    "`{}` imports `{}` from the higher layer `{}` (a layer imports only from itself and the layers below)",
                    part.display(),
                    target.display(),
                    to_part.display()
                ),
                None if target.starts_with(&self.root) => format!(
                    "`{}` imports `{}`, which is in no layer",
                    part.display(),
                    target.display()
                ),
                None => continue,
            };
            findings.push(Finding::new(self, file, import.line, message));
        }
    }
}

/// `path` with `.` and `..` resolved lexically.
fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// Properties of a global that must not be read or written directly
/// (e.g. state that has one sanctioned accessor function).
pub struct ForbiddenProperties {
    name: String,
    global: String,
    properties: Vec<String>,
    hint: String,
}

impl ForbiddenProperties {
    pub fn new(
        name: impl Into<String>,
        global: impl Into<String>,
        properties: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        Self {
            name: name.into(),
            global: global.into(),
            properties: properties.into_iter().map(Into::into).collect(),
            hint: String::new(),
        }
    }

    /// What to use instead, appended to the message.
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = hint.into();
        self
    }
}

impl Rule for ForbiddenProperties {
    fn name(&self) -> &str {
        &self.name
    }

    fn check(&self, file: &SourceFile, _: &[SourceFile], findings: &mut Vec<Finding>) {
        for w in file.tokens.windows(3) {
            if w[0].is_ident(&self.global)
                && w[1].is_punct(".")
                && w[2].kind == TokenKind::Ident
                && self.properties.contains(&w[2].text)
            {
                findings.push(Finding::new(
                    self,
                    file,
                    w[2].line,
                    format!(
                        "`{}.{}` is used directly{}",
                        self.global,
                        w[2].text,
                        hint(&self.hint)
                    ),
                ));
            }
        }
    }
}

/// Element types that files under `paths` must not use, directly or through
/// a component that inherits one (e.g. a layer that only computes state may
/// not draw, one that only draws may not take input). A component's base
/// counts as a use.
pub struct ForbiddenElements {
    name: String,
    paths: Vec<PathBuf>,
    types: Vec<String>,
    inherited: bool,
    hint: String,
}

impl ForbiddenElements {
    /// `paths` are relative to the lint root.
    pub fn new(
        name: impl Into<String>,
        paths: impl IntoIterator<Item = impl Into<PathBuf>>,
        types: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        Self {
            name: name.into(),
            paths: paths.into_iter().map(Into::into).collect(),
            types: types.into_iter().map(Into::into).collect(),
            inherited: true,
            hint: String::new(),
        }
    }

    /// Allows the components that inherit a forbidden type: for a type that
    /// is only to be used through them.
    pub fn itself_only(mut self) -> Self {
        self.inherited = false;
        self
    }

    /// Why, appended to the message.
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = hint.into();
        self
    }

    /// The forbidden type `name` is or inherits (through any number of
    /// components).
    fn forbidden<'a>(&'a self, name: &str, files: &[SourceFile], depth: usize) -> Option<&'a str> {
        if let Some(found) = self.types.iter().find(|t| *t == name) {
            return Some(found);
        }
        if !self.inherited || depth > 16 {
            return None;
        }
        let base = files
            .iter()
            .flat_map(|f| &f.components)
            .find(|c| !c.global && c.name == name)?
            .root
            .type_name
            .as_deref()?;
        self.forbidden(base, files, depth + 1)
    }
}

impl Rule for ForbiddenElements {
    fn name(&self) -> &str {
        &self.name
    }

    fn check(&self, file: &SourceFile, files: &[SourceFile], findings: &mut Vec<Finding>) {
        if !self.paths.iter().any(|p| file.path.starts_with(p)) {
            return;
        }
        file.walk(|element, _| {
            let Some(name) = element.type_name.as_deref() else {
                return;
            };
            let Some(found) = self.forbidden(name, files, 0) else {
                return;
            };
            let what = if found == name {
                format!("`{name}`")
            } else {
                format!("`{name}` (a `{found}`)")
            };
            findings.push(Finding::new(
                self,
                file,
                element.line,
                format!("uses {what}{}", hint(&self.hint)),
            ));
        });
    }
}

/// Properties and callbacks that files under `paths` must not declare,
/// bind or handle, by name prefix (e.g. `accessible-`).
pub struct ForbiddenBindings {
    name: String,
    paths: Vec<PathBuf>,
    prefixes: Vec<String>,
    hint: String,
}

impl ForbiddenBindings {
    /// `paths` are relative to the lint root.
    pub fn new(
        name: impl Into<String>,
        paths: impl IntoIterator<Item = impl Into<PathBuf>>,
        prefixes: impl IntoIterator<Item = impl Into<String>>,
    ) -> Self {
        Self {
            name: name.into(),
            paths: paths.into_iter().map(Into::into).collect(),
            prefixes: prefixes.into_iter().map(Into::into).collect(),
            hint: String::new(),
        }
    }

    /// Why, appended to the message.
    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = hint.into();
        self
    }
}

impl Rule for ForbiddenBindings {
    fn name(&self) -> &str {
        &self.name
    }

    fn check(&self, file: &SourceFile, _: &[SourceFile], findings: &mut Vec<Finding>) {
        if !self.paths.iter().any(|p| file.path.starts_with(p)) {
            return;
        }
        for w in file.tokens.windows(2) {
            if w[0].kind == TokenKind::Ident
                && self
                    .prefixes
                    .iter()
                    .any(|p| w[0].text.starts_with(p.as_str()))
                && [":", "=>", "<=>"].iter().any(|p| w[1].is_punct(p))
            {
                findings.push(Finding::new(
                    self,
                    file,
                    w[0].line,
                    format!("sets `{}`{}", w[0].text, hint(&self.hint)),
                ));
            }
        }
    }
}

/// ` (hint)`, or nothing.
fn hint(hint: &str) -> String {
    if hint.is_empty() {
        String::new()
    } else {
        format!(" ({hint})")
    }
}
