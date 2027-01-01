//! Shared Android platform helpers for Origiri applications.
//!
//! Mirrors `origiri-windows`: each capability is feature-gated and compiles cleanly
//! on non-Android targets as a safe no-op / unsupported stub.

#[cfg(target_os = "android")]
mod activity;

#[cfg(feature = "fonts")]
pub mod fonts;
#[cfg(feature = "haptic")]
pub mod haptic;
#[cfg(feature = "insets")]
pub mod insets;
#[cfg(feature = "share")]
pub mod share;
#[cfg(feature = "splash")]
pub mod splash;
#[cfg(feature = "storage-access")]
pub mod storage_access;
#[cfg(feature = "system-ui")]
pub mod system_ui;

/// Returns `true` when running on Android.
pub fn is_supported() -> bool {
    cfg!(target_os = "android")
}

/// Initializes the shared JNI `JavaVM` and `Activity` global reference.
///
/// Call once from `android_main` using `app.vm_as_ptr()` and `app.activity_as_ptr()`.
/// On non-Android targets this is a no-op.
pub fn init(vm_ptr: *mut std::ffi::c_void, activity_ptr: *mut std::ffi::c_void) {
    #[cfg(target_os = "android")]
    activity::init(vm_ptr, activity_ptr);
    #[cfg(not(target_os = "android"))]
    let _ = (vm_ptr, activity_ptr);
}
