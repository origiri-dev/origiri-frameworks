//! Safe-area and IME insets queried from Android's `Activity.getSafeAreaInsetsDp()`.

/// Safe-area and soft-keyboard insets in logical density-independent pixels (dp).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SafeAreaInsets {
    pub top_dp: f32,
    pub bottom_dp: f32,
    pub ime_dp: f32,
}

/// Queries the current safe-area insets from the Android Activity's
/// `getSafeAreaInsetsDp()` method (`float[3]: [topDp, bottomDp, imeDp]`).
///
/// On non-Android targets (or if the Activity does not expose the method),
/// returns all zeros.
pub fn current() -> SafeAreaInsets {
    #[cfg(target_os = "android")]
    {
        use jni::objects::JFloatArray;
        use jni::{jni_sig, jni_str};

        let result = super::activity::call(|env, activity| {
            let obj = env
                .call_method(
                    activity,
                    jni_str!("getSafeAreaInsetsDp"),
                    jni_sig!("()[F"),
                    &[],
                )?
                .l()?;
            if obj.is_null() {
                return Ok(SafeAreaInsets::default());
            }
            let arr = env.cast_local::<JFloatArray>(obj)?;
            let mut buf = [0.0f32; 3];
            arr.get_region(env, 0, &mut buf)?;
            Ok(SafeAreaInsets {
                top_dp: buf[0],
                bottom_dp: buf[1],
                ime_dp: buf[2],
            })
        });
        return result.unwrap_or_default();
    }
    #[cfg(not(target_os = "android"))]
    SafeAreaInsets::default()
}
