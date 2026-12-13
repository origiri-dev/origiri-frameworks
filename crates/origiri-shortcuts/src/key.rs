//! Normalized key codes, modifier sets, and keystroke formatting/parsing.

use std::fmt;

use serde::{Deserialize, Serialize};

/// Modifier keys held during a keystroke.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize)]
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

/// A single key press paired with its modifiers (e.g. `Ctrl+Shift+E` or `B`).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct KeyStroke {
    #[serde(default)]
    pub modifiers: Modifiers,
    pub key: String,
}

impl KeyStroke {
    pub fn new(modifiers: Modifiers, key: impl AsRef<str>) -> Self {
        Self {
            modifiers,
            key: normalize_key_name(key.as_ref()),
        }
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

    /// Returns individual keycap labels for rendering `KeyCombo` badges
    /// (e.g. `["Ctrl", "Shift", "E"]`).
    pub fn to_tokens(&self) -> Vec<String> {
        let mut out = Vec::with_capacity(5);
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
        out.push(display_key_label(&self.key));
        out
    }

    /// Parses a string like `"Ctrl+Shift+E"` or `"Space"`.
    pub fn parse(input: &str) -> Option<Self> {
        let trimmed = input.trim();
        if trimmed.is_empty() {
            return None;
        }
        let mut mods = Modifiers::NONE;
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
                _ => return None,
            }
        }
        let key = normalize_key_name(parts[parts.len() - 1]);
        if key.is_empty() {
            return None;
        }
        Some(Self {
            modifiers: mods,
            key,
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
        "ctrl" | "control" | "shift" | "alt" | "meta" | "super" | "lctrl" | "rctrl" | "lshift"
            | "rshift" | "lalt" | "ralt" | "lgui" | "rgui"
    )
}
