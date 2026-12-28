//! Drag-and-drop from other applications onto Slint windows.
//!
//! Provides a uniform [`DragEvent`] / [`DragData`] model across platforms:
//! - On Windows, macOS, and X11, events come from winit's `WindowEvent::DroppedFile` (without a
//!   drop position).
//! - On Wayland, winit 0.30 does not report drags and some compositors (such as Hyprland) send
//!   drags only to the first `wl_data_device` a client creates, which is the one Slint's
//!   clipboard creates via `smithay-clipboard`. So drops arrive through the patched
//!   `smithay-clipboard` in `patches/` and are dispatched per `wl_surface`.
//!
//! Apps that do not use `origiri-workspace` can call [`watch`] or [`watch_files`] directly on a
//! `slint::Window`. Apps that already register their own
//! [`on_winit_window_event`](slint::winit_030::WinitWindowAccessor::on_winit_window_event) (such as
//! `origiri-workspace`) can hold a [`WindowDropWatcher`] and forward events via
//! [`WindowDropWatcher::handle_winit_event`].

use std::path::{Path, PathBuf};

#[cfg(feature = "winit")]
mod watcher;
#[cfg(feature = "winit")]
pub use watcher::{WindowDropWatcher, watch, watch_files};

/// What a drag from another application carries.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DragData {
    /// Local files and folders.
    pub files: Vec<PathBuf>,
    /// Non-file links (such as `http://` or `https://` URIs).
    pub urls: Vec<String>,
}

impl DragData {
    /// Returns `true` if the drag carries neither files nor URLs.
    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && self.urls.is_empty()
    }

    /// Parses a `text/uri-list` (RFC 2483): one URI per line, `#` lines are comments.
    ///
    /// Local `file:` URIs are percent-decoded into [`DragData::files`]; other URIs with a scheme
    /// are kept in [`DragData::urls`].
    pub fn from_uri_list(text: &str) -> Self {
        let mut data = Self::default();
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(path) = parse_file_uri(line) {
                data.files.push(path);
            } else if has_uri_scheme(line) {
                data.urls.push(line.to_string());
            }
        }
        data
    }

    /// Returns the dragged files whose extension matches any of `exts` (ASCII case-insensitive).
    pub fn files_with_extensions<'a>(&'a self, exts: &[&str]) -> Vec<&'a Path> {
        self.files
            .iter()
            .map(PathBuf::as_path)
            .filter(|path| {
                path.extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| exts.iter().any(|allowed| ext.eq_ignore_ascii_case(allowed)))
            })
            .collect()
    }

    /// Returns `true` if at least one dragged file matches any extension in `exts`.
    pub fn has_files_with_extensions(&self, exts: &[&str]) -> bool {
        !self.files_with_extensions(exts).is_empty()
    }
}

/// One step of a drag from another application over a window.
#[derive(Clone, Debug, PartialEq)]
pub enum DragEvent {
    /// A drag entered the window carrying `data` at `at` (logical pixels, if known).
    Enter {
        data: DragData,
        at: Option<(f32, f32)>,
    },
    /// The drag moved within the window to `at` (logical pixels, if known).
    Motion { at: Option<(f32, f32)> },
    /// The drag left the window or was cancelled.
    Leave,
    /// The drag was dropped on the window carrying `data` at `at` (logical pixels, if known).
    Drop {
        data: DragData,
        at: Option<(f32, f32)>,
    },
}

fn has_uri_scheme(uri: &str) -> bool {
    let Some((scheme, _)) = uri.split_once(':') else {
        return false;
    };
    !scheme.is_empty()
        && scheme
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'-' | b'.'))
}

fn parse_file_uri(uri: &str) -> Option<PathBuf> {
    let rest = uri.strip_prefix("file:")?;
    // `file:/path`, `file:///path` or `file://host/path`
    let path = match rest.strip_prefix("//") {
        Some(rest) => &rest[rest.find('/')?..],
        None => rest,
    };
    let bytes = percent_decode(path.as_bytes());
    path_from_bytes(bytes)
}

fn percent_decode(input: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(input.len());
    let mut left = input;
    while let Some((&byte, rest)) = left.split_first() {
        left = rest;
        let code = (byte == b'%').then(|| rest.get(..2)).flatten();
        let code = code.and_then(|code| std::str::from_utf8(code).ok());
        match code.and_then(|code| u8::from_str_radix(code, 16).ok()) {
            Some(decoded) => {
                bytes.push(decoded);
                left = &rest[2..];
            }
            None => bytes.push(byte),
        }
    }
    bytes
}

#[cfg(unix)]
fn path_from_bytes(bytes: Vec<u8>) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    Some(PathBuf::from(std::ffi::OsString::from_vec(bytes)))
}

#[cfg(not(unix))]
fn path_from_bytes(bytes: Vec<u8>) -> Option<PathBuf> {
    let text = String::from_utf8(bytes).ok()?;
    Some(PathBuf::from(text))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_uri_list_files_and_urls() {
        let list = "# from a file manager\r\n\
                    file:///home/a%20b/%E7%B5%B5.png\r\n\
                    file://host/tmp/100%.jpg\r\n\
                    https://example.org/x.png\r\n\
                    file:/plain\r\n";
        let data = DragData::from_uri_list(list);
        assert_eq!(
            data.files,
            ["/home/a b/絵.png", "/tmp/100%.jpg", "/plain"].map(PathBuf::from)
        );
        assert_eq!(data.urls, vec!["https://example.org/x.png"]);
    }

    #[test]
    fn ignores_comments_and_empty_lines() {
        assert!(DragData::from_uri_list("# only a comment\n\r\n").is_empty());
    }

    #[test]
    fn filters_files_by_extension() {
        let data = DragData {
            files: vec![
                PathBuf::from("/tmp/a.PNG"),
                PathBuf::from("/tmp/b.txt"),
                PathBuf::from("/tmp/c.jpg"),
            ],
            urls: Vec::new(),
        };
        assert_eq!(
            data.files_with_extensions(&["png", "jpg"]),
            vec![Path::new("/tmp/a.PNG"), Path::new("/tmp/c.jpg")]
        );
        assert!(data.has_files_with_extensions(&["png"]));
        assert!(!data.has_files_with_extensions(&["svg"]));
    }
}
