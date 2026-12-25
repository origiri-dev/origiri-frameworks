//! Reads the user's appearance preferences from the OS (feature `system`):
//! [`detect`] takes a one-shot [`SystemAppearance`] snapshot, [`watch`]
//! follows the OS's changes while the app runs.
//!
//! Only readings: the color scheme, the accent and, where the desktop
//! publishes one, its full palette. What a platform looks like is a look
//! ([`Look::System`](crate::Look::System)), not something read here.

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

#[cfg_attr(target_os = "linux", path = "desktop_palette/linux.rs")]
#[cfg_attr(not(target_os = "linux"), path = "desktop_palette/none.rs")]
mod desktop_palette;

#[cfg_attr(target_os = "windows", path = "watch/windows.rs")]
#[cfg_attr(target_os = "macos", path = "watch/macos.rs")]
#[cfg_attr(target_os = "linux", path = "watch/linux.rs")]
#[cfg_attr(
    not(any(target_os = "windows", target_os = "macos", target_os = "linux")),
    path = "watch/none.rs"
)]
mod watch_impl;

use std::fmt;

use crate::environment::{ColorScheme, SystemAppearance};
use crate::palette::RgbColor;

/// Snapshots what the OS reports now. Never fails: what cannot be read is
/// reported as [`SystemAppearance::default`] reports it (`Light`, `None`).
pub fn detect() -> SystemAppearance {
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

    SystemAppearance {
        color_scheme,
        accent,
        desktop_palette: desktop_palette::detect(),
    }
}

/// What a platform watcher reports when something [`detect`] reads has
/// changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)] // Variants are platform-specific: Linux sends granular updates, Windows/macOS send `All`.
pub(super) enum Change {
    /// Re-snapshot every field via [`detect`].
    All,
    /// The desktop reported a new color scheme directly.
    ColorScheme(ColorScheme),
    /// The desktop reported a new accent color (or cleared it) directly.
    Accent(Option<RgbColor>),
    /// The desktop palette changed on disk; re-read only `desktop_palette`.
    DesktopPalette,
}

/// Callback invoked by a platform watcher on each [`Change`].
type Changed = Box<dyn FnMut(Change) + Send>;

/// Follows the OS while it lives; dropping it stops the watching, and the
/// callback is not called afterwards.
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

/// Calls `on_change` with a fresh [`SystemAppearance`] snapshot each time
/// what [`detect`] reads changes, until the returned [`Watch`] is dropped.
///
/// `on_change` runs on a background thread (handing the snapshot to the UI
/// thread is the caller's job), and only when the snapshot differs from the
/// previous one. What is watched is what [`detect`] reads: on Windows,
/// registry change notifications; on Linux, the desktop portal's
/// `SettingChanged` signal and `~/.config/kdeglobals`; on macOS, the
/// system's distributed appearance and color notifications.
pub fn watch(on_change: impl Fn(SystemAppearance) + Send + 'static) -> Result<Watch, WatchError> {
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

fn apply_change(mut current: SystemAppearance, change: Change) -> SystemAppearance {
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
        Change::DesktopPalette => {
            current.desktop_palette = desktop_palette::detect();
            current
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn apply_change_updates_only_targeted_field() {
        let initial = SystemAppearance {
            color_scheme: ColorScheme::Light,
            accent: Some(RgbColor::new(10, 20, 30)),
            desktop_palette: None,
        };

        let darkened = apply_change(initial, Change::ColorScheme(ColorScheme::Dark));
        assert_eq!(darkened.color_scheme, ColorScheme::Dark);
        assert_eq!(darkened.accent, initial.accent);
        assert_eq!(darkened.desktop_palette, initial.desktop_palette);

        let reaccented = apply_change(darkened, Change::Accent(Some(RgbColor::new(200, 100, 50))));
        assert_eq!(reaccented.color_scheme, ColorScheme::Dark);
        assert_eq!(reaccented.accent, Some(RgbColor::new(200, 100, 50)));

        let cleared = apply_change(reaccented, Change::Accent(None));
        assert_eq!(cleared.color_scheme, ColorScheme::Dark);
        assert_eq!(cleared.accent, None);
    }
}
