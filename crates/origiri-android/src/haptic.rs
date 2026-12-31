//! Haptic feedback via Android's `View.performHapticFeedback`.

/// Standard Android haptic feedback presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HapticKind {
    /// Subtle tap (`HapticFeedbackConstants.CONTEXT_CLICK` = 6).
    ContextClick,
    /// Long press (`HapticFeedbackConstants.LONG_PRESS` = 0).
    LongPress,
    /// Confirmation (`HapticFeedbackConstants.CONFIRM` = 16).
    Confirm,
    /// Rejection (`HapticFeedbackConstants.REJECT` = 17).
    Reject,
    /// Tick (`HapticFeedbackConstants.CLOCK_TICK` = 4).
    ClockTick,
}

impl HapticKind {
    #[cfg(target_os = "android")]
    const fn android_constant(self) -> i32 {
        match self {
            Self::ContextClick => 6,
            Self::LongPress => 0,
            Self::Confirm => 16,
            Self::Reject => 17,
            Self::ClockTick => 4,
        }
    }
}

/// Triggers haptic feedback on the current Android Activity's decor view.
///
/// On non-Android targets this is a no-op.
pub fn perform(kind: HapticKind) {
    #[cfg(target_os = "android")]
    {
        use jni::objects::JValue;
        use jni::{jni_sig, jni_str};

        let code = kind.android_constant();
        super::activity::call_logged("perform haptic feedback", |env, activity| {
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
            let decor = env
                .call_method(
                    &window,
                    jni_str!("getDecorView"),
                    jni_sig!("()Landroid/view/View;"),
                    &[],
                )?
                .l()?;
            if decor.is_null() {
                return Ok(());
            }
            let _ = env
                .call_method(
                    &decor,
                    jni_str!("performHapticFeedback"),
                    jni_sig!("(I)Z"),
                    &[JValue::Int(code)],
                )?
                .z()?;
            Ok(())
        });
    }
    #[cfg(not(target_os = "android"))]
    let _ = kind;
}

/// Convenience helper for a subtle tap feedback.
pub fn tap() {
    perform(HapticKind::ContextClick);
}
