//! Releases an Android Activity's splash screen once Slint renders its first frame.

/// Registers a rendering notifier on `window` that calls
/// `Activity.markFirstFrameRendered()` over JNI once Slint reaches
/// `RenderingState::AfterRendering`.
///
/// On non-Android targets this is a no-op.
pub fn notify_on_first_frame(window: &slint::Window) {
    #[cfg(target_os = "android")]
    {
        use std::sync::atomic::{AtomicBool, Ordering};
        use jni::{jni_sig, jni_str};

        static NOTIFIED: AtomicBool = AtomicBool::new(false);

        let _ = window.set_rendering_notifier(|state, _| {
            if !matches!(state, slint::RenderingState::AfterRendering) {
                return;
            }
            if NOTIFIED.swap(true, Ordering::Relaxed) {
                return;
            }
            super::activity::call_logged("release the Android splash screen", |env, activity| {
                env.call_method(
                    activity,
                    jni_str!("markFirstFrameRendered"),
                    jni_sig!("()V"),
                    &[],
                )
                .map(|_| ())
            });
        });
    }
    #[cfg(not(target_os = "android"))]
    let _ = window;
}
