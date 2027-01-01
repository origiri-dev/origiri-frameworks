//! Android shared-storage permission and folder-picker hooks over JNI.

use std::path::{Component, Path, PathBuf};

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

const EXTERNAL_STORAGE_AUTHORITY: &str = "com.android.externalstorage.documents";
const PRIMARY_VOLUME: &str = "/storage/emulated/0";

fn percent_decode(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            let hex = text.get(i + 1..i + 3)?;
            out.push(u8::from_str_radix(hex, 16).ok()?);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// Converts an Android SAF tree URI (`content://com.android.externalstorage.documents/tree/...`)
/// into a filesystem path under `/storage`.
///
/// Returns `None` for non-local providers, malformed URIs, or paths attempting parent traversal.
pub fn path_from_tree_uri(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("content://")?;
    let (authority, path) = rest.split_once('/')?;
    if authority != EXTERNAL_STORAGE_AUTHORITY {
        return None;
    }
    let mut segments = path.split('/');
    let mut id = None;
    while let Some(kind) = segments.next() {
        match (kind, segments.next()) {
            ("tree" | "document", Some(value)) => id = Some(value),
            _ => return None,
        }
    }
    let decoded = percent_decode(id?)?;
    let (volume, relative) = decoded.split_once(':')?;

    let mut out = match volume {
        "primary" => PathBuf::from(PRIMARY_VOLUME),
        "home" => Path::new(PRIMARY_VOLUME).join("Documents"),
        id if !id.is_empty() && !id.contains(['/', '\\']) && id != "raw" => {
            Path::new("/storage").join(id)
        }
        _ => return None,
    };
    for component in Path::new(relative).components() {
        match component {
            Component::Normal(part) => out.push(part),
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_primary_and_sd_tree_uris() {
        assert_eq!(
            path_from_tree_uri("content://com.android.externalstorage.documents/tree/primary%3ADCIM%2FCamera"),
            Some(PathBuf::from("/storage/emulated/0/DCIM/Camera"))
        );
        assert_eq!(
            path_from_tree_uri("content://com.android.externalstorage.documents/tree/home%3ANotes"),
            Some(PathBuf::from("/storage/emulated/0/Documents/Notes"))
        );
        assert_eq!(
            path_from_tree_uri("content://com.android.externalstorage.documents/tree/1234-ABCD%3APhotos"),
            Some(PathBuf::from("/storage/1234-ABCD/Photos"))
        );
        assert_eq!(
            path_from_tree_uri("content://com.android.providers.downloads.documents/tree/downloads"),
            None
        );
    }
}
