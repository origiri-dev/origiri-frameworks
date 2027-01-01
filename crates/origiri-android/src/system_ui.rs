//! Android system bar appearance control.

/// Theme polarity for Android status and navigation bar icons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SystemBarTheme {
    /// Light background (dark system bar icons).
    Light,
    /// Dark background (light system bar icons).
    Dark,
}

/// Updates Android system bar icon appearance when the Activity exposes
/// `setSystemBarTheme(boolean isDark)` or via `WindowInsetsController`.
///
/// On non-Android targets this is a no-op.
pub fn set_system_bar_theme(theme: SystemBarTheme) {
    #[cfg(target_os = "android")]
    {
        use jni::objects::JValue;
        use jni::{jni_sig, jni_str};

        let is_light = matches!(theme, SystemBarTheme::Light);
        super::activity::call_logged("set system bar theme", |env, activity| {
            let window = env
                .call_method(
                    activity,
                    jni_str!("getWindow"),
                    jni_sig!("()Landroid/view/Window;"),
                    &[],
                )?
                .l()?;
            if window.is_null() {
                return Ok(());
            }
            let controller = env
                .call_method(
                    &window,
                    jni_str!("getInsetsController"),
                    jni_sig!("()Landroid/view/WindowInsetsController;"),
                    &[],
                )?
                .l()?;
            if controller.is_null() {
                return Ok(());
            }
            // APPEARANCE_LIGHT_STATUS_BARS (8) | APPEARANCE_LIGHT_NAVIGATION_BARS (16)
            const LIGHT_BARS: i32 = 8 | 16;
            let appearance = if is_light { LIGHT_BARS } else { 0 };
            env.call_method(
                &controller,
                jni_str!("setSystemBarsAppearance"),
                jni_sig!("(II)V"),
                &[JValue::Int(appearance), JValue::Int(LIGHT_BARS)],
            )?;
            Ok(())
        });
    }
    #[cfg(not(target_os = "android"))]
    let _ = theme;
}

/// Shows or hides the Android status bar by invoking `setStatusBarVisible(boolean)`
/// on the host Activity.
///
/// On non-Android targets this is a no-op.
pub fn set_status_bar_visible(visible: bool) {
    #[cfg(target_os = "android")]
    {
        use jni::objects::JValue;
        use jni::{jni_sig, jni_str};

        super::activity::call_logged("set status bar visibility", |env, activity| {
            env.call_method(
                activity,
                jni_str!("setStatusBarVisible"),
                jni_sig!("(Z)V"),
                &[JValue::Bool(visible)],
            )?;
            Ok(())
        });
    }
    #[cfg(not(target_os = "android"))]
    let _ = visible;
}

/// Returns `true` when Android's system night mode is active.
///
/// On non-Android targets this always returns `false`.
pub fn is_system_dark_theme() -> bool {
    #[cfg(target_os = "android")]
    {
        use jni::{jni_sig, jni_str};

        return super::activity::call(|env, activity| {
            let resources = env
                .call_method(
                    activity,
                    jni_str!("getResources"),
                    jni_sig!("()Landroid/content/res/Resources;"),
                    &[],
                )?
                .l()?;
            if resources.is_null() {
                return Ok(false);
            }
            let config = env
                .call_method(
                    &resources,
                    jni_str!("getConfiguration"),
                    jni_sig!("()Landroid/content/res/Configuration;"),
                    &[],
                )?
                .l()?;
            if config.is_null() {
                return Ok(false);
            }
            let ui_mode = env.get_field(&config, jni_str!("uiMode"), jni_sig!("I"))?.i()?;
            // Configuration.UI_MODE_NIGHT_MASK = 0x30, UI_MODE_NIGHT_YES = 0x20
            Ok((ui_mode & 0x30) == 0x20)
        })
        .unwrap_or(false);
    }
    #[cfg(not(target_os = "android"))]
    false
}

/// Returns the Android system wallpaper's primary ARGB color (Android 8.1+ / API 27+),
/// or `None` when unavailable or off Android.
pub fn wallpaper_seed_color() -> Option<u32> {
    #[cfg(target_os = "android")]
    {
        use jni::objects::JValue;
        use jni::{jni_sig, jni_str};

        let result = super::activity::call(|env, activity| {
            let wm = env
                .call_static_method(
                    jni_str!("android/app/WallpaperManager"),
                    jni_str!("getInstance"),
                    jni_sig!("(Landroid/content/Context;)Landroid/app/WallpaperManager;"),
                    &[JValue::Object(activity)],
                )?
                .l()?;
            if env.exception_check() {
                env.exception_clear();
                return Ok(None);
            }
            if wm.is_null() {
                return Ok(None);
            }
            // WallpaperManager.FLAG_SYSTEM = 1
            let colors = env
                .call_method(
                    &wm,
                    jni_str!("getWallpaperColors"),
                    jni_sig!("(I)Landroid/app/WallpaperColors;"),
                    &[JValue::Int(1)],
                )?
                .l()?;
            if env.exception_check() {
                env.exception_clear();
                return Ok(None);
            }
            if colors.is_null() {
                return Ok(None);
            }
            let primary = env
                .call_method(
                    &colors,
                    jni_str!("getPrimaryColor"),
                    jni_sig!("()Landroid/graphics/Color;"),
                    &[],
                )?
                .l()?;
            if env.exception_check() || primary.is_null() {
                env.exception_clear();
                return Ok(None);
            }
            let argb = env
                .call_method(&primary, jni_str!("toArgb"), jni_sig!("()I"), &[])?
                .i()?;
            if env.exception_check() {
                env.exception_clear();
                return Ok(None);
            }
            Ok((argb != 0).then_some(argb as u32))
        });
        return result.ok().flatten();
    }
    #[cfg(not(target_os = "android"))]
    None
}
