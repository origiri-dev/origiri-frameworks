//! System backdrop materials behind a window: Windows 11's Mica, Mica Alt
//! and Acrylic, drawn by the compositor (DWM) wherever the window's own
//! pixels are not opaque.
//!
//! An app opts in, because it only works when the window's renderer presents
//! per-pixel alpha. Slint's software renderer does; a renderer that presents
//! without alpha (Slint's femtovg-wgpu on Windows) shows black where the
//! backdrop should be. The sequence:
//!
//! 1. [`is_supported`] decides once whether the app shows a backdrop.
//! 2. That same answer goes into the theme (`origiri_theme::Environment::
//!    materials`), so the resolved theme shows a material, and the window's
//!    ground (`Tokens.window-background`) is transparent, exactly when a
//!    backdrop is behind it.
//! 3. Once the native window exists, [`apply`] turns the backdrop on, with the
//!    tint matching the app's color scheme; [`set_dark`] follows later
//!    scheme changes, and [`clear`] turns it off again.
//! 4. The app follows the OS theme (`origiri_theme::system::watch`) and
//!    re-resolves its tokens and calls [`set_dark`] on each change. This is
//!    not optional: the backdrop's own tint follows the OS by itself, so
//!    tokens resolved once drift away from it.
//!
//! How it works: blur behind with an empty region (what winit's
//! `with_transparent(true)` does at creation) makes DWM composite the window's
//! client area with its per-pixel alpha, and `DWMWA_SYSTEMBACKDROP_TYPE`
//! picks the material DWM draws underneath. Both can be applied to a window
//! that already exists. The material's light/dark tint follows
//! `DWMWA_USE_IMMERSIVE_DARK_MODE`, which nothing else sets from the app's
//! own scheme.

use std::fmt;

use raw_window_handle::HasWindowHandle;

/// The backdrop material.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Backdrop {
    /// Mica: a subtle tint of the desktop wallpaper, for a long-lived main
    /// window.
    Mica,
    /// Mica Alt: a stronger wallpaper tint, for a window with tabs in its
    /// title bar.
    MicaAlt,
    /// Acrylic: a blur of whatever is behind the window, for a transient
    /// window (a flyout, a popup).
    Acrylic,
}

/// Why a backdrop call did not take effect.
#[derive(Debug)]
pub enum Error {
    /// Not Windows 11 build 22621 or later (or not Windows at all).
    Unsupported,
    /// The window handle is not a Win32 window, or is not available yet.
    NoWin32Window,
    /// A DWM call failed.
    Os { call: &'static str, hresult: i32 },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unsupported => {
                f.write_str("system backdrops need Windows 11 build 22621 or later")
            }
            Self::NoWin32Window => f.write_str("the window has no Win32 handle"),
            Self::Os { call, hresult } => write!(f, "{call} failed: HRESULT 0x{hresult:08X}"),
        }
    }
}

impl std::error::Error for Error {}

/// Whether this system can show a backdrop: Windows 11 build 22621 (22H2) or
/// later, where `DWMWA_SYSTEMBACKDROP_TYPE` exists.
pub fn is_supported() -> bool {
    imp::is_supported()
}

/// Shows `backdrop` behind `window`, tinted for a dark (`dark`) or light
/// color scheme. The window's content must leave the backdrop visible
/// (transparent `Tokens.window-background`).
pub fn apply(window: &impl HasWindowHandle, backdrop: Backdrop, dark: bool) -> Result<(), Error> {
    if !is_supported() {
        return Err(Error::Unsupported);
    }
    imp::apply(window, Some(backdrop), dark)
}

/// Updates the backdrop's tint after the app's color scheme changed.
pub fn set_dark(window: &impl HasWindowHandle, dark: bool) -> Result<(), Error> {
    if !is_supported() {
        return Err(Error::Unsupported);
    }
    imp::set_dark(window, dark)
}

/// Turns the backdrop off; the window composites opaque again.
pub fn clear(window: &impl HasWindowHandle) -> Result<(), Error> {
    if !is_supported() {
        return Err(Error::Unsupported);
    }
    imp::apply(window, None, false)
}

#[cfg(target_os = "windows")]
mod imp {
    use std::ffi::c_void;
    use std::sync::OnceLock;

    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Graphics::Dwm::{
        DWM_BB_BLURREGION, DWM_BB_ENABLE, DWM_BLURBEHIND, DWMSBT_MAINWINDOW, DWMSBT_NONE,
        DWMSBT_TABBEDWINDOW, DWMSBT_TRANSIENTWINDOW, DWMWA_SYSTEMBACKDROP_TYPE,
        DWMWA_USE_IMMERSIVE_DARK_MODE, DwmEnableBlurBehindWindow, DwmSetWindowAttribute,
    };
    use windows_sys::Win32::Graphics::Gdi::{CreateRectRgn, DeleteObject};
    use windows_sys::Win32::System::SystemInformation::OSVERSIONINFOW;

    use super::{Backdrop, Error};

    /// The first Windows 11 build with `DWMWA_SYSTEMBACKDROP_TYPE` (22H2).
    const FIRST_SUPPORTED_BUILD: u32 = 22621;

    pub fn is_supported() -> bool {
        static SUPPORTED: OnceLock<bool> = OnceLock::new();
        *SUPPORTED.get_or_init(|| {
            // RtlGetVersion reports the real version; GetVersionEx is subject
            // to the app manifest's compatibility shims.
            let mut info = OSVERSIONINFOW {
                dwOSVersionInfoSize: size_of::<OSVERSIONINFOW>() as u32,
                ..unsafe { std::mem::zeroed() }
            };
            let status = unsafe { RtlGetVersion(&mut info) };
            status >= 0 && info.dwMajorVersion >= 10 && info.dwBuildNumber >= FIRST_SUPPORTED_BUILD
        })
    }

    fn hwnd(window: &impl HasWindowHandle) -> Result<HWND, Error> {
        let handle = window.window_handle().map_err(|_| Error::NoWin32Window)?;
        match handle.as_raw() {
            RawWindowHandle::Win32(h) => Ok(h.hwnd.get() as HWND),
            _ => Err(Error::NoWin32Window),
        }
    }

    fn check(call: &'static str, hresult: i32) -> Result<(), Error> {
        if hresult < 0 {
            Err(Error::Os { call, hresult })
        } else {
            Ok(())
        }
    }

    fn set_attribute(hwnd: HWND, attribute: i32, value: i32) -> Result<(), Error> {
        let hr = unsafe {
            DwmSetWindowAttribute(
                hwnd,
                attribute as _,
                &value as *const i32 as *const c_void,
                size_of::<i32>() as u32,
            )
        };
        check("DwmSetWindowAttribute", hr)
    }

    /// Per-pixel alpha composition of the client area, on or off.
    fn set_blur_behind(hwnd: HWND, enable: bool) -> Result<(), Error> {
        unsafe {
            // Enabling passes an empty region: nothing is blurred, DWM only
            // starts using the alpha channel. Disabling must pass the enable
            // flag alone; a region with `fEnable = FALSE` is E_INVALIDARG.
            let region = if enable {
                CreateRectRgn(0, 0, -1, -1)
            } else {
                std::ptr::null_mut()
            };
            let blur_behind = DWM_BLURBEHIND {
                dwFlags: if enable {
                    DWM_BB_ENABLE | DWM_BB_BLURREGION
                } else {
                    DWM_BB_ENABLE
                },
                fEnable: i32::from(enable),
                hRgnBlur: region,
                fTransitionOnMaximized: 0,
            };
            let hr = DwmEnableBlurBehindWindow(hwnd, &blur_behind);
            if !region.is_null() {
                DeleteObject(region);
            }
            check("DwmEnableBlurBehindWindow", hr)
        }
    }

    pub fn set_dark(window: &impl HasWindowHandle, dark: bool) -> Result<(), Error> {
        set_attribute(
            hwnd(window)?,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            i32::from(dark),
        )
    }

    pub fn apply(
        window: &impl HasWindowHandle,
        backdrop: Option<Backdrop>,
        dark: bool,
    ) -> Result<(), Error> {
        let hwnd = hwnd(window)?;
        let material = match backdrop {
            None => DWMSBT_NONE,
            Some(Backdrop::Mica) => DWMSBT_MAINWINDOW,
            Some(Backdrop::MicaAlt) => DWMSBT_TABBEDWINDOW,
            Some(Backdrop::Acrylic) => DWMSBT_TRANSIENTWINDOW,
        };
        if backdrop.is_some() {
            set_attribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, i32::from(dark))?;
        }
        set_attribute(hwnd, DWMWA_SYSTEMBACKDROP_TYPE, material)?;
        set_blur_behind(hwnd, backdrop.is_some())
    }
}

#[cfg(not(target_os = "windows"))]
mod imp {
    use raw_window_handle::HasWindowHandle;

    use super::{Backdrop, Error};

    pub fn is_supported() -> bool {
        false
    }

    pub fn apply(_: &impl HasWindowHandle, _: Option<Backdrop>, _: bool) -> Result<(), Error> {
        Err(Error::Unsupported)
    }

    pub fn set_dark(_: &impl HasWindowHandle, _: bool) -> Result<(), Error> {
        Err(Error::Unsupported)
    }
}
