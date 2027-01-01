//! Android file-sharing hook over JNI.
//!
//! Delegates to `shareFile(String path, String mime)` on the host `Activity`.
//! On non-Android targets this returns an error indicating sharing is unsupported.

/// Opens the Android system share sheet for the file at `path` with the given MIME type.
///
/// On non-Android targets this returns `Err`.
pub fn share_file(path: &str, mime: &str) -> Result<(), String> {
    #[cfg(target_os = "android")]
    {
        use jni::objects::JValue;
        use jni::{jni_sig, jni_str};

        super::activity::call(|env, activity| {
            let p = env.new_string(path)?;
            let m = env.new_string(mime)?;
            env.call_method(
                activity,
                jni_str!("shareFile"),
                jni_sig!("(Ljava/lang/String;Ljava/lang/String;)V"),
                &[JValue::Object(&p), JValue::Object(&m)],
            )?;
            Ok(())
        })
        .map_err(|e| e.to_string())
    }
    #[cfg(not(target_os = "android"))]
    {
        let _ = (path, mime);
        Err("file sharing is only supported on Android".to_string())
    }
}
