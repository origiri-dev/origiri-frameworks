//! Android shared-storage permission and folder-picker hooks over JNI.

/// Returns `true` if the app has all-files access on Android.
///
/// On non-Android targets this always returns `false`.
pub fn has_all_files_access() -> bool {
    #[cfg(target_os = "android")]
    {
        use jni::{jni_sig, jni_str};

        return super::activity::call(|env, activity| {
            env.call_method(
                activity,
                jni_str!("hasAllFilesAccess"),
                jni_sig!("()Z"),
                &[],
            )?
            .z()
        })
        .unwrap_or(false);
    }
    #[cfg(not(target_os = "android"))]
    false
}

/// Requests all-files access via the Android Activity (`requestAllFilesAccess()`).
///
/// On non-Android targets this is a no-op.
pub fn request_all_files_access() {
    #[cfg(target_os = "android")]
    {
        use jni::{jni_sig, jni_str};

        super::activity::call_logged("ask for storage access", |env, activity| {
            env.call_method(
                activity,
                jni_str!("requestAllFilesAccess"),
                jni_sig!("()V"),
                &[],
            )?;
            Ok(())
        });
    }
}

/// Opens the system folder picker via the Android Activity (`pickFolder()`).
///
/// On non-Android targets this is a no-op.
pub fn pick_folder() {
    #[cfg(target_os = "android")]
    {
        use jni::{jni_sig, jni_str};

        super::activity::call_logged("open the folder picker", |env, activity| {
            env.call_method(activity, jni_str!("pickFolder"), jni_sig!("()V"), &[])?;
            Ok(())
        });
    }
}
