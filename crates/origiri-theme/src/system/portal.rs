//! XDG Desktop Portal (`org.freedesktop.portal.Settings`) client and value
//! parsers for Linux.
//!
//! Consolidates both one-shot detection (`color-scheme` and `accent-color`
//! over a single session D-Bus connection) and live `SettingChanged` signal
//! decoding so the watcher can apply updates directly from signal payloads
//! without opening new D-Bus connections or issuing extra `ReadOne` calls.

use zbus::zvariant::{OwnedValue, Value};

use super::Change;
use crate::environment::ColorScheme;
use crate::palette::RgbColor;

pub(super) const APPEARANCE_NAMESPACE: &str = "org.freedesktop.appearance";
pub(super) const COLOR_SCHEME_KEY: &str = "color-scheme";
pub(super) const ACCENT_COLOR_KEY: &str = "accent-color";

#[zbus::proxy(
    interface = "org.freedesktop.portal.Settings",
    default_service = "org.freedesktop.portal.Desktop",
    default_path = "/org/freedesktop/portal/desktop"
)]
pub(super) trait Settings {
    fn read_one(&self, namespace: &str, key: &str) -> zbus::Result<OwnedValue>;

    #[zbus(signal)]
    fn setting_changed(&self, namespace: &str, key: &str, value: Value<'_>) -> zbus::Result<()>;
}

/// Reads `color-scheme` and `accent-color` from the desktop portal over a
/// single session D-Bus connection.
pub(super) fn detect() -> (ColorScheme, Option<RgbColor>) {
    let Ok(connection) = zbus::blocking::Connection::session() else {
        return (ColorScheme::Light, None);
    };
    let Ok(proxy) = SettingsProxyBlocking::new(&connection) else {
        return (ColorScheme::Light, None);
    };

    let color_scheme = proxy
        .read_one(APPEARANCE_NAMESPACE, COLOR_SCHEME_KEY)
        .ok()
        .and_then(|value| parse_color_scheme(&value))
        .unwrap_or(ColorScheme::Light);

    let accent = proxy
        .read_one(APPEARANCE_NAMESPACE, ACCENT_COLOR_KEY)
        .ok()
        .and_then(|value| parse_accent_color(&value).ok().flatten());

    (color_scheme, accent)
}

/// Decodes `org.freedesktop.appearance` / `color-scheme` (`u32`).
///
/// Per the portal spec: `1` = prefer dark, `2` = prefer light, `0` (or any
/// other value) = no preference, which falls back to [`ColorScheme::Light`].
/// Returns `None` if the payload does not have type `u32`.
pub(super) fn parse_color_scheme(value: &Value<'_>) -> Option<ColorScheme> {
    let raw = u32::try_from(value).ok()?;
    Some(match raw {
        1 => ColorScheme::Dark,
        _ => ColorScheme::Light,
    })
}

/// Decodes `org.freedesktop.appearance` / `accent-color` (`(ddd)`).
///
/// Returns:
/// - `Ok(Some(color))` for a valid RGB triple with every component in `0.0..=1.0`.
/// - `Ok(None)` when the portal explicitly reports "unset" via out-of-range
///   components (per the portal spec).
/// - `Err(())` when the payload does not have type `(f64, f64, f64)`.
pub(super) fn parse_accent_color(value: &Value<'_>) -> Result<Option<RgbColor>, ()> {
    let cloned = value.try_clone().map_err(|_| ())?;
    let (r, g, b): (f64, f64, f64) = cloned.try_into().map_err(|_| ())?;

    let in_range = |c: f64| (0.0..=1.0).contains(&c);
    if !in_range(r) || !in_range(g) || !in_range(b) {
        return Ok(None);
    }

    Ok(Some(RgbColor::new(
        (r * 255.0).round() as u8,
        (g * 255.0).round() as u8,
        (b * 255.0).round() as u8,
    )))
}

/// Converts a portal `SettingChanged` signal into a granular [`Change`], or
/// returns `None` for unrelated namespaces/keys or malformed payloads.
pub(super) fn change_from_setting(namespace: &str, key: &str, value: &Value<'_>) -> Option<Change> {
    if namespace != APPEARANCE_NAMESPACE {
        return None;
    }
    match key {
        COLOR_SCHEME_KEY => parse_color_scheme(value).map(Change::ColorScheme),
        ACCENT_COLOR_KEY => parse_accent_color(value).ok().map(Change::Accent),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_color_scheme_follows_portal_spec() {
        assert_eq!(parse_color_scheme(&Value::U32(0)), Some(ColorScheme::Light));
        assert_eq!(parse_color_scheme(&Value::U32(1)), Some(ColorScheme::Dark));
        assert_eq!(parse_color_scheme(&Value::U32(2)), Some(ColorScheme::Light));
        assert_eq!(
            parse_color_scheme(&Value::U32(99)),
            Some(ColorScheme::Light)
        );
        assert_eq!(parse_color_scheme(&Value::from("dark")), None);
    }

    #[test]
    fn parse_accent_color_validates_range_and_type() {
        let orange = Value::from((1.0_f64, 0.5_f64, 0.0_f64));
        assert_eq!(
            parse_accent_color(&orange),
            Ok(Some(RgbColor::new(255, 128, 0)))
        );

        let black = Value::from((0.0_f64, 0.0_f64, 0.0_f64));
        assert_eq!(parse_accent_color(&black), Ok(Some(RgbColor::new(0, 0, 0))));

        let unset = Value::from((-1.0_f64, -1.0_f64, -1.0_f64));
        assert_eq!(parse_accent_color(&unset), Ok(None));

        let out_of_range = Value::from((1.1_f64, 0.0_f64, 0.0_f64));
        assert_eq!(parse_accent_color(&out_of_range), Ok(None));

        let nan = Value::from((f64::NAN, 0.0_f64, 0.0_f64));
        assert_eq!(parse_accent_color(&nan), Ok(None));

        assert_eq!(parse_accent_color(&Value::U32(42)), Err(()));
    }

    #[test]
    fn change_from_setting_filters_namespace_and_key() {
        assert_eq!(
            change_from_setting(APPEARANCE_NAMESPACE, COLOR_SCHEME_KEY, &Value::U32(1)),
            Some(Change::ColorScheme(ColorScheme::Dark))
        );
        assert_eq!(
            change_from_setting(
                APPEARANCE_NAMESPACE,
                ACCENT_COLOR_KEY,
                &Value::from((0.0_f64, 0.5_f64, 1.0_f64)),
            ),
            Some(Change::Accent(Some(RgbColor::new(0, 128, 255))))
        );
        assert_eq!(
            change_from_setting(
                APPEARANCE_NAMESPACE,
                ACCENT_COLOR_KEY,
                &Value::from((-1.0_f64, -1.0_f64, -1.0_f64)),
            ),
            Some(Change::Accent(None))
        );
        assert_eq!(
            change_from_setting(APPEARANCE_NAMESPACE, ACCENT_COLOR_KEY, &Value::from("bad")),
            None
        );
        assert_eq!(
            change_from_setting(APPEARANCE_NAMESPACE, "contrast", &Value::U32(1)),
            None
        );
        assert_eq!(
            change_from_setting(
                "org.gnome.desktop.interface",
                COLOR_SCHEME_KEY,
                &Value::U32(1),
            ),
            None
        );
    }
}
