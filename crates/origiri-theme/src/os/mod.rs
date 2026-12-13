//! Reads the OS's own light/dark preference and accent color, so an app
//! can offer a "follow the system" theme choice alongside its own named
//! presets.
//!
//! [`detect`] is a one-shot snapshot taken when called (app startup, or
//! whenever the user picks "System" in a theme picker). [`watch`] follows
//! the OS's changes while the app runs, for an app whose theme follows the
//! system: it is opt-in, and an app that doesn't call it keeps the theme it
//! resolved at startup. An app that shows a system backdrop
//! (`ThemeSettings::backdrop`) must watch: the backdrop's own tint follows
//! the OS regardless, so tokens resolved once would drift away from it.

#[cfg(target_os = "linux")]
mod portal;

#[cfg(not(target_os = "linux"))]
#[cfg_attr(target_os = "windows", path = "accent/windows.rs")]
#[cfg_attr(target_os = "macos", path = "accent/macos.rs")]
#[cfg_attr(
    not(any(target_os = "windows", target_os = "macos")),
    path = "accent/none.rs"
)]
mod accent;

#[cfg_attr(target_os = "linux", path = "full_palette/linux.rs")]
#[cfg_attr(target_os = "windows", path = "full_palette/windows.rs")]
#[cfg_attr(
    not(any(target_os = "linux", target_os = "windows")),
    path = "full_palette/none.rs"
)]
mod full_palette;

#[cfg_attr(target_os = "windows", path = "watch/windows.rs")]
#[cfg_attr(target_os = "macos", path = "watch/macos.rs")]
#[cfg_attr(target_os = "linux", path = "watch/linux.rs")]
#[cfg_attr(
    not(any(target_os = "windows", target_os = "macos", target_os = "linux")),
    path = "watch/none.rs"
)]
mod watch_impl;

use std::fmt;

use crate::palette::{PalettePreset, RgbColor};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorScheme {
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OsTheme {
    pub color_scheme: ColorScheme,
    /// `None` when the OS has no single accent color set (e.g. macOS's
    /// "Multicolor" option, or a Linux desktop that doesn't implement the
    /// `org.freedesktop.appearance` portal setting).
    pub accent: Option<RgbColor>,
    /// A full base palette (window/base/button/tooltip colors, not just
    /// the accent), when the desktop exposes one -- today, only Linux
    /// via `~/.config/kdeglobals`. `None` everywhere else, and on Linux
    /// when that file is missing or doesn't parse.
    pub full_palette: Option<PalettePreset>,
}

/// Snapshots the OS's current light/dark preference, accent color, and
/// (where available) full base palette. Never fails -- an OS/desktop that
/// doesn't expose one of these just yields `ColorScheme::Light` (matching
/// `dark-light`'s documented fallback for `Mode::Unspecified`) and/or `None`.
pub fn detect() -> OsTheme {
    #[cfg(target_os = "linux")]
    let (color_scheme, accent) = portal::detect();

    #[cfg(not(target_os = "linux"))]
    let (color_scheme, accent) = {
        let color_scheme = match dark_light::detect() {
            Ok(dark_light::Mode::Dark) => ColorScheme::Dark,
            Ok(dark_light::Mode::Light) | Ok(dark_light::Mode::Unspecified) | Err(_) => {
                ColorScheme::Light
            }
        };
        (color_scheme, accent::detect())
    };

    OsTheme {
        color_scheme,
        accent,
        full_palette: full_palette::detect(color_scheme),
    }
}

/// What a platform watcher reports when something [`detect`] reads has
/// changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)] // Variants are platform-specific: Linux sends granular updates, Windows/macOS send `All`.
pub(super) enum Change {
    /// Re-snapshot every field via [`detect`].
    All,
    /// The desktop reported a new light/dark preference directly.
    ColorScheme(ColorScheme),
    /// The desktop reported a new accent color (or cleared it) directly.
    Accent(Option<RgbColor>),
    /// The full base palette file changed on disk; re-read only `full_palette`.
    FullPalette,
}

/// Callback invoked by a platform watcher on each [`Change`].
type Changed = Box<dyn FnMut(Change) + Send>;

/// Follows the OS theme while it lives; dropping it stops the watching, and
/// `on_change` is not called afterwards.
pub struct Watch {
    _watcher: watch_impl::Watcher,
}

/// Why [`watch`] could not start.
#[derive(Debug)]
pub struct WatchError(String);

impl fmt::Display for WatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for WatchError {}

/// Calls `on_change` with a fresh [`OsTheme`] snapshot each time the OS's
/// light/dark preference, accent color or full palette changes, until the
/// returned [`Watch`] is dropped.
///
/// `on_change` runs on a background thread (an app hands the snapshot to its
/// UI thread itself, e.g. with `slint::invoke_from_event_loop`), and only
/// when the snapshot differs from the previous one. What is watched is what
/// [`detect`] reads: on Windows, registry change notifications; on Linux,
/// the desktop portal's `SettingChanged` signal and `~/.config/kdeglobals`;
/// on macOS, the system's distributed appearance/color notifications.
pub fn watch(on_change: impl Fn(OsTheme) + Send + 'static) -> Result<Watch, WatchError> {
    let mut last = detect();
    let changed: Changed = Box::new(move |change| {
        let now = apply_change(last, change);
        if now != last {
            last = now;
            on_change(now);
        }
    });
    watch_impl::start(changed).map(|watcher| Watch { _watcher: watcher })
}

fn apply_change(mut current: OsTheme, change: Change) -> OsTheme {
    match change {
        Change::All => detect(),
        Change::ColorScheme(color_scheme) => {
            current.color_scheme = color_scheme;
            current
        }
        Change::Accent(accent) => {
            current.accent = accent;
            current
        }
        Change::FullPalette => {
            current.full_palette = full_palette::detect(current.color_scheme);
            current
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_change_updates_only_targeted_field() {
        let initial = OsTheme {
            color_scheme: ColorScheme::Light,
            accent: Some(RgbColor::new(10, 20, 30)),
            full_palette: None,
        };

        let darkened = apply_change(initial, Change::ColorScheme(ColorScheme::Dark));
        assert_eq!(darkened.color_scheme, ColorScheme::Dark);
        assert_eq!(darkened.accent, initial.accent);
        assert_eq!(darkened.full_palette, initial.full_palette);

        let reaccented = apply_change(darkened, Change::Accent(Some(RgbColor::new(200, 100, 50))));
        assert_eq!(reaccented.color_scheme, ColorScheme::Dark);
        assert_eq!(reaccented.accent, Some(RgbColor::new(200, 100, 50)));

        let cleared = apply_change(reaccented, Change::Accent(None));
        assert_eq!(cleared.color_scheme, ColorScheme::Dark);
        assert_eq!(cleared.accent, None);
    }
}
