//! Normalized key codes, modifier sets, and keystroke formatting/parsing.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Modifier keys held during a keystroke.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
pub struct Modifiers {
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub alt: bool,
    #[serde(default)]
    pub meta: bool,
}

impl Modifiers {
    pub const NONE: Self = Self {
        ctrl: false,
        shift: false,
        alt: false,
        meta: false,
    };

    pub const CTRL: Self = Self {
        ctrl: true,
        shift: false,
        alt: false,
        meta: false,
    };

    pub const SHIFT: Self = Self {
        ctrl: false,
        shift: true,
        alt: false,
        meta: false,
    };

    pub const ALT: Self = Self {
        ctrl: false,
        shift: false,
        alt: true,
        meta: false,
    };

    pub fn is_empty(&self) -> bool {
        !self.ctrl && !self.shift && !self.alt && !self.meta
    }

    pub fn new(ctrl: bool, shift: bool, alt: bool, meta: bool) -> Self {
        Self {
            ctrl,
            shift,
            alt,
            meta,
        }
    }
}

/// How an input binding is triggered.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum TriggerMode {
    #[default]
    Press,
    Release,
    DoubleClick,
    Hold,
}

impl TriggerMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Press => "press",
            Self::Release => "release",
            Self::DoubleClick => "double_click",
            Self::Hold => "hold",
        }
    }

    pub fn from_str_id(s: &str) -> Self {
        match s {
            "release" => Self::Release,
            "double_click" | "double" => Self::DoubleClick,
            "hold" => Self::Hold,
            _ => Self::Press,
        }
    }

    pub fn badge_token(&self) -> Option<&'static str> {
        match self {
            Self::Press => None,
            Self::Release => Some("Release"),
            Self::DoubleClick => Some("2x"),
            Self::Hold => Some("Hold"),
        }
    }
}

/// Mouse button identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    Left,
    Middle,
    Right,
    Back,
    Forward,
}

impl MouseButton {
    pub fn display_label(&self) -> &'static str {
        match self {
            Self::Left => "Left Click",
            Self::Middle => "Middle Click",
            Self::Right => "Right Click",
            Self::Back => "Mouse Back",
            Self::Forward => "Mouse Forward",
        }
    }

    pub fn id_str(&self) -> &'static str {
        match self {
            Self::Left => "mouse:left",
            Self::Middle => "mouse:middle",
            Self::Right => "mouse:right",
            Self::Back => "mouse:back",
            Self::Forward => "mouse:forward",
        }
    }
}

/// Mouse wheel scroll direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WheelDirection {
    Up,
    Down,
    Left,
    Right,
}

impl WheelDirection {
    pub fn display_label(&self) -> &'static str {
        match self {
            Self::Up => "Wheel Up",
            Self::Down => "Wheel Down",
            Self::Left => "Wheel Left",
            Self::Right => "Wheel Right",
        }
    }

    pub fn id_str(&self) -> &'static str {
        match self {
            Self::Up => "wheel:up",
            Self::Down => "wheel:down",
            Self::Left => "wheel:left",
            Self::Right => "wheel:right",
        }
    }
}

/// Stylus / graphic tablet button identifier.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PenButton {
    Primary,
    Secondary,
    Tertiary,
    Eraser,
}

impl PenButton {
    pub fn display_label(&self) -> &'static str {
        match self {
            Self::Primary => "Pen Btn 1",
            Self::Secondary => "Pen Btn 2",
            Self::Tertiary => "Pen Btn 3",
            Self::Eraser => "Pen Eraser",
        }
    }

    pub fn id_str(&self) -> &'static str {
        match self {
            Self::Primary => "pen:primary",
            Self::Secondary => "pen:secondary",
            Self::Tertiary => "pen:tertiary",
            Self::Eraser => "pen:eraser",
        }
    }
}

/// What a graphic tablet has beside its surface. All are counted from 0, and shown from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PadControl {
    Button(u32),
    /// A ring, turned a step.
    Ring {
        ring: u32,
        clockwise: bool,
    },
    /// A touch strip, moved along a step: down or to the right if `forward`.
    Strip {
        strip: u32,
        forward: bool,
    },
}

impl PadControl {
    pub fn display_label(&self) -> String {
        // The first ring and strip, mostly the only ones, have no number.
        let number = |n: u32| {
            if n == 0 {
                String::new()
            } else {
                format!(" {}", n + 1)
            }
        };
        match *self {
            Self::Button(button) => format!("Pad {}", button + 1),
            Self::Ring { ring, clockwise } => {
                let way = if clockwise { "Right" } else { "Left" };
                format!("Ring{} {way}", number(ring))
            }
            Self::Strip { strip, forward } => {
                let way = if forward { "Down" } else { "Up" };
                format!("Strip{} {way}", number(strip))
            }
        }
    }

    pub fn id_string(&self) -> String {
        match *self {
            Self::Button(button) => format!("pad:button:{button}"),
            Self::Ring { ring, clockwise } => {
                format!("pad:ring:{ring}:{}", if clockwise { "cw" } else { "ccw" })
            }
            Self::Strip { strip, forward } => {
                format!("pad:strip:{strip}:{}", if forward { "down" } else { "up" })
            }
        }
    }

    /// Reads what `id_string` wrote.
    fn from_id(id: &str) -> Option<Self> {
        let mut parts = id.strip_prefix("pad:")?.split(':');
        let kind = parts.next()?;
        let number = parts.next()?.parse().ok()?;
        let control = match (kind, parts.next()) {
            ("button", None) => Self::Button(number),
            ("ring", Some(way @ ("cw" | "ccw"))) => Self::Ring {
                ring: number,
                clockwise: way == "cw",
            },
            ("strip", Some(way @ ("down" | "up"))) => Self::Strip {
                strip: number,
                forward: way == "down",
            },
            _ => return None,
        };
        parts.next().is_none().then_some(control)
    }
}

/// Physical input source for a shortcut binding.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(tag = "kind", content = "value", rename_all = "snake_case")]
pub enum InputSource {
    Key(String),
    Mouse(MouseButton),
    Wheel(WheelDirection),
    Pen(PenButton),
    Pad(PadControl),
}

impl InputSource {
    pub fn key(raw: impl AsRef<str>) -> Self {
        Self::Key(normalize_key_name(raw.as_ref()))
    }

    pub fn from_token_id(raw: &str) -> Self {
        match raw.trim() {
            "mouse:left" => Self::Mouse(MouseButton::Left),
            "mouse:middle" => Self::Mouse(MouseButton::Middle),
            "mouse:right" => Self::Mouse(MouseButton::Right),
            "mouse:back" => Self::Mouse(MouseButton::Back),
            "mouse:forward" => Self::Mouse(MouseButton::Forward),
            "wheel:up" => Self::Wheel(WheelDirection::Up),
            "wheel:down" => Self::Wheel(WheelDirection::Down),
            "wheel:left" => Self::Wheel(WheelDirection::Left),
            "wheel:right" => Self::Wheel(WheelDirection::Right),
            "pen:primary" => Self::Pen(PenButton::Primary),
            "pen:secondary" => Self::Pen(PenButton::Secondary),
            "pen:tertiary" => Self::Pen(PenButton::Tertiary),
            "pen:eraser" => Self::Pen(PenButton::Eraser),
            other => PadControl::from_id(other).map_or_else(|| Self::key(other), Self::Pad),
        }
    }

    pub fn is_empty(&self) -> bool {
        matches!(self, Self::Key(k) if k.is_empty())
    }

    pub fn key_id(&self) -> Option<&str> {
        match self {
            Self::Key(k) => Some(k.as_str()),
            _ => None,
        }
    }

    pub fn id_string(&self) -> String {
        match self {
            Self::Key(k) => k.clone(),
            Self::Mouse(b) => b.id_str().to_string(),
            Self::Wheel(d) => d.id_str().to_string(),
            Self::Pen(p) => p.id_str().to_string(),
            Self::Pad(c) => c.id_string(),
        }
    }

    pub fn display_label(&self) -> String {
        match self {
            Self::Key(k) => display_key_label(k),
            Self::Mouse(b) => b.display_label().to_string(),
            Self::Wheel(d) => d.display_label().to_string(),
            Self::Pen(p) => p.display_label().to_string(),
            Self::Pad(c) => c.display_label(),
        }
    }
}

/// A single shortcut binding (modifiers + input source + trigger mode).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct KeyStroke {
    #[serde(default)]
    pub modifiers: Modifiers,
    pub source: InputSource,
    #[serde(default)]
    pub mode: TriggerMode,
    /// The one pen it is for, by what tells it from other pens; `None` for all.
    /// It goes before a binding for all pens, so look for it first.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pen_id: Option<String>,
}

impl KeyStroke {
    pub fn new(modifiers: Modifiers, key: impl AsRef<str>) -> Self {
        Self {
            modifiers,
            source: InputSource::key(key),
            mode: TriggerMode::Press,
            pen_id: None,
        }
    }

    pub fn with_source(modifiers: Modifiers, source: InputSource, mode: TriggerMode) -> Self {
        Self {
            modifiers,
            source,
            mode,
            pen_id: None,
        }
    }

    /// The same for one pen only, or for all.
    pub fn for_pen(mut self, pen_id: Option<String>) -> Self {
        self.pen_id = pen_id;
        self
    }

    pub fn plain(key: impl AsRef<str>) -> Self {
        Self::new(Modifiers::NONE, key)
    }

    pub fn ctrl(key: impl AsRef<str>) -> Self {
        Self::new(Modifiers::CTRL, key)
    }

    pub fn shift(key: impl AsRef<str>) -> Self {
        Self::new(Modifiers::SHIFT, key)
    }

    pub fn hold_key(modifiers: Modifiers, key: impl AsRef<str>) -> Self {
        Self::with_source(modifiers, InputSource::key(key), TriggerMode::Hold)
    }

    pub fn mouse(modifiers: Modifiers, button: MouseButton, mode: TriggerMode) -> Self {
        Self::with_source(modifiers, InputSource::Mouse(button), mode)
    }

    pub fn wheel(modifiers: Modifiers, direction: WheelDirection) -> Self {
        Self::with_source(modifiers, InputSource::Wheel(direction), TriggerMode::Press)
    }

    pub fn pen(modifiers: Modifiers, button: PenButton, mode: TriggerMode) -> Self {
        Self::with_source(modifiers, InputSource::Pen(button), mode)
    }

    pub fn key_id(&self) -> Option<&str> {
        self.source.key_id()
    }

    /// Returns individual keycap/badge labels for rendering `KeyCombo`
    /// (e.g. `["Ctrl", "Shift", "E"]` or `["Hold", "Space"]` or `["Ctrl", "Wheel Up"]`).
    pub fn to_tokens(&self) -> Vec<String> {
        let mut out = Vec::with_capacity(6);
        if let Some(id) = &self.pen_id {
            // Its end is what differs between pens of a kind.
            let skipped = id.chars().count().saturating_sub(4);
            let end: String = id.chars().skip(skipped).collect();
            out.push(format!("Pen {}", end.to_uppercase()));
        }
        if let Some(badge) = self.mode.badge_token() {
            out.push(badge.to_string());
        }
        if self.modifiers.ctrl {
            out.push("Ctrl".to_string());
        }
        if self.modifiers.alt {
            out.push("Alt".to_string());
        }
        if self.modifiers.shift {
            out.push("Shift".to_string());
        }
        if self.modifiers.meta {
            out.push(if cfg!(target_os = "macos") {
                "Cmd".to_string()
            } else {
                "Super".to_string()
            });
        }
        out.push(self.source.display_label());
        out
    }

    /// Parses a string like `"Ctrl+Shift+E"`, `"Hold+Space"`, or `"Ctrl+Wheel Up"`.
    pub fn parse(input: &str) -> Option<Self> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return None;
        }
        let mut mods = Modifiers::NONE;
        let mut mode = TriggerMode::Press;
        let parts: Vec<&str> = trimmed.split('+').map(str::trim).collect();
        if parts.is_empty() {
            return None;
        }
        for &part in &parts[..parts.len() - 1] {
            match part.to_ascii_lowercase().as_str() {
                "ctrl" | "control" => mods.ctrl = true,
                "shift" => mods.shift = true,
                "alt" | "option" => mods.alt = true,
                "meta" | "cmd" | "super" | "win" => mods.meta = true,
                "hold" => mode = TriggerMode::Hold,
                "release" => mode = TriggerMode::Release,
                "2x" | "double" | "double_click" => mode = TriggerMode::DoubleClick,
                _ => return None,
            }
        }
        let source = InputSource::from_token_id(parts[parts.len() - 1]);
        if source.is_empty() {
            return None;
        }
        Some(Self {
            modifiers: mods,
            source,
            mode,
            pen_id: None,
        })
    }
}

impl fmt::Display for KeyStroke {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.to_tokens().join("+"))
    }
}

/// Normalizes Slint `KeyEvent.text`, QMK `KC_*` names, or user strings into a
/// canonical lowercase key identifier (matching physical key IDs).
pub fn normalize_key_name(raw: &str) -> String {
    if raw == " " {
        return "space".to_string();
    }
    let stripped = raw.strip_prefix("KC_").unwrap_or(raw);
    match stripped {
        "\u{001b}" => "escape".to_string(),
        "\n" | "\r" => "enter".to_string(),
        "\t" => "tab".to_string(),
        "\u{0008}" => "backspace".to_string(),
        "\u{0010}" => "shift".to_string(),
        "\u{0011}" => "ctrl".to_string(),
        "\u{0012}" => "alt".to_string(),
        "\u{0013}" => "meta".to_string(),
        "\u{0014}" => "alt".to_string(),
        "\u{007f}" => "delete".to_string(),
        "\u{f700}" => "up".to_string(),
        "\u{f701}" => "down".to_string(),
        "\u{f702}" => "left".to_string(),
        "\u{f703}" => "right".to_string(),
        "\u{f729}" => "home".to_string(),
        "\u{f72b}" => "end".to_string(),
        "\u{f72c}" => "page_up".to_string(),
        "\u{f72d}" => "page_down".to_string(),
        _ => match stripped.to_ascii_lowercase().as_str() {
            "esc" | "escape" => "escape".to_string(),
            "return" | "enter" | "ent" => "enter".to_string(),
            "spc" | "space" => "space".to_string(),
            "bspc" | "backspace" => "backspace".to_string(),
            "del" | "delete" => "delete".to_string(),
            "pgup" | "pageup" | "page_up" => "page_up".to_string(),
            "pgdn" | "pagedown" | "page_down" => "page_down".to_string(),
            "mins" | "minus" => "-".to_string(),
            "eql" | "equal" => "=".to_string(),
            "lbrc" => "[".to_string(),
            "rbrc" => "]".to_string(),
            "bsls" => "\\".to_string(),
            "scln" => ";".to_string(),
            "quot" => "'".to_string(),
            "grv" => "`".to_string(),
            "comm" => ",".to_string(),
            "dot" => ".".to_string(),
            "slsh" => "/".to_string(),
            other => other.to_string(),
        },
    }
}

/// Human-friendly display label for a normalized key identifier.
pub fn display_key_label(normalized: &str) -> String {
    match normalized {
        "space" => "Space".to_string(),
        "enter" => "Enter".to_string(),
        "escape" => "Esc".to_string(),
        "tab" => "Tab".to_string(),
        "backspace" => "Backspace".to_string(),
        "delete" => "Del".to_string(),
        "left" => "Left".to_string(),
        "right" => "Right".to_string(),
        "up" => "Up".to_string(),
        "down" => "Down".to_string(),
        "home" => "Home".to_string(),
        "end" => "End".to_string(),
        "page_up" => "PgUp".to_string(),
        "page_down" => "PgDn".to_string(),
        s if s.len() == 1 && s.bytes().all(|b| b.is_ascii_alphabetic()) => s.to_ascii_uppercase(),
        s if s.starts_with('f') && s[1..].chars().all(|c| c.is_ascii_digit()) => {
            s.to_ascii_uppercase()
        }
        other => other.to_string(),
    }
}

/// Returns `true` if `normalized` is a standalone modifier key that should not
/// be recorded as the primary key of a shortcut.
pub fn is_modifier_only(normalized: &str) -> bool {
    matches!(
        normalized,
        "ctrl"
            | "control"
            | "shift"
            | "alt"
            | "meta"
            | "super"
            | "lctrl"
            | "rctrl"
            | "lshift"
            | "rshift"
            | "lalt"
            | "ralt"
            | "lgui"
            | "rgui"
    )
}
