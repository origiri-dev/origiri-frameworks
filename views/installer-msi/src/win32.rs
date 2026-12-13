//! Win32 implementation of product/feature state detection, Restart Manager
//! running-process guard, KnownFolder resolution, UI locale detection, and the
//! elevated `--msi-worker` self-process over an overlapped Named Pipe.
//!
//! This is the only module in the installer crates that permits `unsafe_code`.
//! Every Win32 handle or allocation is wrapped in an RAII drop guard.

#![allow(unsafe_code)]

use std::ffi::{OsStr, OsString, c_void};
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use origiri_installer::{
    Detected, EnvFolders, FolderResolver, InstallerSpec, KnownFolder, Lang, ProductState,
    RunningGuard, Selection, Stage,
};
use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_CANCELLED, ERROR_IO_PENDING, ERROR_MORE_DATA, ERROR_PIPE_CONNECTED,
    ERROR_SUCCESS, GetLastError, HANDLE, INVALID_HANDLE_VALUE, LocalFree, WAIT_OBJECT_0,
};
use windows_sys::Win32::Globalization::{GetUserDefaultLocaleName, GetUserDefaultUILanguage};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows_sys::Win32::Security::{
    GetTokenInformation, LookupAccountSidW, SECURITY_ATTRIBUTES, SID_NAME_USE, TOKEN_QUERY,
    TOKEN_USER, TokenUser,
};
use windows_sys::Win32::Storage::FileSystem::{
    FILE_FLAG_OVERLAPPED, PIPE_ACCESS_INBOUND, ReadFile,
};
use windows_sys::Win32::System::ApplicationInstallationAndServicing::{
    INSTALLLEVEL_DEFAULT, INSTALLLOGMODE_ACTIONDATA, INSTALLLOGMODE_ACTIONSTART,
    INSTALLLOGMODE_ERROR, INSTALLLOGMODE_FATALEXIT, INSTALLLOGMODE_PROGRESS,
    INSTALLMESSAGE_ACTIONDATA, INSTALLMESSAGE_ACTIONSTART, INSTALLMESSAGE_ERROR,
    INSTALLMESSAGE_FATALEXIT, INSTALLMESSAGE_PROGRESS, INSTALLMESSAGE_TYPEMASK,
    INSTALLSTATE_ABSENT, INSTALLSTATE_DEFAULT, INSTALLSTATE_LOCAL, INSTALLUILEVEL_NONE,
    MsiConfigureProductExW, MsiInstallProductW, MsiQueryFeatureStateW, MsiQueryProductStateW,
    MsiSetExternalUIW, MsiSetInternalUI,
};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY, REG_EXPAND_SZ, REG_SZ, REG_VALUE_TYPE,
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW,
};
use windows_sys::Win32::System::RestartManager::{
    CCH_RM_SESSION_KEY, RM_PROCESS_INFO, RmEndSession, RmGetList, RmRegisterResources, RmShutdown,
    RmStartSession,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, GetCurrentProcess, GetExitCodeProcess, INFINITE, OpenProcessToken,
    WaitForMultipleObjects, WaitForSingleObject,
};
use windows_sys::Win32::UI::Shell::{
    FOLDERID_Documents, FOLDERID_LocalAppData, FOLDERID_RoamingAppData, SEE_MASK_NOASYNC,
    SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, SHGetKnownFolderPath, ShellExecuteExW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};

use crate::config::MsiConfig;
use crate::progress::{MsiProgressTracker, parse_action_start_stage};
use crate::protocol::{WorkerArgs, WorkerEvent};

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            // SAFETY: `self.0` is a valid owned Win32 kernel handle closed once.
            unsafe {
                CloseHandle(self.0);
            }
            self.0 = null_mut();
        }
    }
}

struct OwnedRegKey(HKEY);

impl Drop for OwnedRegKey {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` is an open HKEY returned by `RegOpenKeyExW`.
            unsafe {
                RegCloseKey(self.0);
            }
            self.0 = null_mut();
        }
    }
}

struct OwnedCoTaskMem(*mut u16);

impl Drop for OwnedCoTaskMem {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: `self.0` was allocated by `SHGetKnownFolderPath` via COM task allocator.
            unsafe {
                CoTaskMemFree(self.0.cast::<c_void>());
            }
            self.0 = null_mut();
        }
    }
}

struct OwnedRmSession(u32);

impl OwnedRmSession {
    fn start() -> Option<Self> {
        let mut handle: u32 = 0;
        let mut key = [0u16; (CCH_RM_SESSION_KEY as usize) + 1];
        // SAFETY: `key` has capacity `CCH_RM_SESSION_KEY + 1` wide chars as required by `RmStartSession`.
        let rc = unsafe { RmStartSession(&raw mut handle, 0, key.as_mut_ptr()) };
        (rc == ERROR_SUCCESS).then_some(Self(handle))
    }
}

impl Drop for OwnedRmSession {
    fn drop(&mut self) {
        // SAFETY: `self.0` was opened by `RmStartSession` and is ended once.
        unsafe {
            RmEndSession(self.0);
        }
    }
}

fn to_wide_nul(s: &OsStr) -> Vec<u16> {
    let mut wide: Vec<u16> = s.encode_wide().collect();
    wide.push(0);
    wide
}

fn from_wide_ptr(ptr: *const u16) -> String {
    if ptr.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    // SAFETY: `ptr` is a NUL-terminated UTF-16 string supplied by Win32 / Windows Installer.
    unsafe {
        while *ptr.add(len) != 0 && len < 65_536 {
            len += 1;
        }
        let slice = std::slice::from_raw_parts(ptr, len);
        OsString::from_wide(slice).to_string_lossy().into_owned()
    }
}

/// Detects the active Windows UI language as a BCP 47 [`Lang`] tag.
pub fn system_ui_language() -> Lang {
    let mut buf = [0u16; 85];
    // SAFETY: `buf` provides 85 (`LOCALE_NAME_MAX_LENGTH`) writable `u16` elements.
    let len = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    if len > 1 {
        let slice = &buf[..(len as usize - 1).min(buf.len())];
        let end = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
        let tag = OsString::from_wide(&slice[..end])
            .to_string_lossy()
            .into_owned();
        if !tag.trim().is_empty() {
            return Lang::new(&tag);
        }
    }
    // SAFETY: `GetUserDefaultUILanguage` takes no pointers and returns a LANGID.
    let lang_id = unsafe { GetUserDefaultUILanguage() };
    if (lang_id & 0x03ff) == 0x11 {
        Lang::ja()
    } else {
        Lang::en()
    }
}

/// Resolves [`KnownFolder`]s via `SHGetKnownFolderPath`, falling back to [`EnvFolders`].
#[derive(Debug, Clone, Copy, Default)]
pub struct WinFolders;

impl FolderResolver for WinFolders {
    fn resolve(&self, folder: KnownFolder) -> Option<PathBuf> {
        let guid = match folder {
            KnownFolder::Roaming => &FOLDERID_RoamingAppData,
            KnownFolder::Local => &FOLDERID_LocalAppData,
            KnownFolder::Documents => &FOLDERID_Documents,
        };
        let mut raw: *mut u16 = null_mut();
        // SAFETY: `guid` points to a static `KNOWNFOLDERID`; `raw` receives a COM-allocated PWSTR.
        let hr = unsafe { SHGetKnownFolderPath(guid, 0, null_mut(), &raw mut raw) };
        let guard = OwnedCoTaskMem(raw);
        if hr == 0 && !guard.0.is_null() {
            let text = from_wide_ptr(guard.0);
            if !text.is_empty() {
                return Some(PathBuf::from(text));
            }
        }
        EnvFolders.resolve(folder)
    }
}

fn read_reg_string(key: HKEY, name: &str) -> Option<String> {
    let name_w = to_wide_nul(OsStr::new(name));
    let mut ty: REG_VALUE_TYPE = 0;
    let mut byte_len: u32 = 0;
    // SAFETY: Queries required byte size for `name_w` under open `key`.
    let rc = unsafe {
        RegQueryValueExW(
            key,
            name_w.as_ptr(),
            null_mut(),
            &raw mut ty,
            null_mut(),
            &raw mut byte_len,
        )
    };
    if rc != ERROR_SUCCESS || (ty != REG_SZ && ty != REG_EXPAND_SZ) || byte_len == 0 {
        return None;
    }
    let mut buf = vec![0u16; (byte_len as usize).div_ceil(2)];
    // SAFETY: `buf` provides at least `byte_len` writable bytes.
    let rc2 = unsafe {
        RegQueryValueExW(
            key,
            name_w.as_ptr(),
            null_mut(),
            &raw mut ty,
            buf.as_mut_ptr().cast::<u8>(),
            &raw mut byte_len,
        )
    };
    if rc2 != ERROR_SUCCESS {
        return None;
    }
    let len_u16 = (byte_len as usize) / 2;
    let slice = &buf[..len_u16.min(buf.len())];
    let trimmed = slice
        .iter()
        .position(|&c| c == 0)
        .map_or(slice, |nul| &slice[..nul]);
    let value = OsString::from_wide(trimmed).to_string_lossy().into_owned();
    (!value.trim().is_empty()).then_some(value)
}

/// Detects an existing installation from `HKLM\<config.registry_subkey>` and queries
/// Windows Installer (`MsiQueryFeatureStateW`) as the source of truth for each component.
pub fn detect_product(config: &MsiConfig, spec: &InstallerSpec) -> Detected {
    let subkey_w = to_wide_nul(OsStr::new(&config.registry_subkey));
    let mut hkey: HKEY = null_mut();
    // SAFETY: `subkey_w` is NUL-terminated UTF-16 and `hkey` receives the opened key.
    let rc = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            subkey_w.as_ptr(),
            0,
            KEY_READ | KEY_WOW64_64KEY,
            &raw mut hkey,
        )
    };
    if rc != ERROR_SUCCESS || hkey.is_null() {
        return Detected::fresh();
    }
    let key = OwnedRegKey(hkey);
    let version = read_reg_string(key.0, "Version");
    let product_code = read_reg_string(key.0, "ProductCode");
    let install_dir = read_reg_string(key.0, "InstallDir")
        .map(PathBuf::from)
        .unwrap_or_else(|| spec.destination.default_path().clone());

    let selection = match product_code.as_deref() {
        Some(code) => {
            let code_w = to_wide_nul(OsStr::new(code));
            // SAFETY: `code_w` is a NUL-terminated UTF-16 MSI product GUID.
            let product_state = unsafe { MsiQueryProductStateW(code_w.as_ptr()) };
            if product_state != INSTALLSTATE_DEFAULT {
                return Detected::fresh();
            }
            let active_ids: Vec<&str> = config
                .features
                .iter()
                .filter(|(_, msi_feat)| {
                    let feat_w = to_wide_nul(OsStr::new(msi_feat));
                    // SAFETY: `code_w` and `feat_w` are NUL-terminated UTF-16 strings.
                    let state = unsafe { MsiQueryFeatureStateW(code_w.as_ptr(), feat_w.as_ptr()) };
                    state == INSTALLSTATE_LOCAL
                })
                .map(|(id, _)| id.as_str())
                .collect();
            Selection::of(&spec.components, active_ids)
        }
        None => {
            if !install_dir.is_dir() {
                return Detected::fresh();
            }
            Selection::defaults(&spec.components)
        }
    };

    let same_package = match (
        product_code.as_deref(),
        config.bundled_product_code.as_deref(),
    ) {
        (Some(installed), Some(bundled)) => installed.eq_ignore_ascii_case(bundled),
        _ => false,
    };

    Detected {
        installed: Some(ProductState {
            version,
            product_code,
            install_dir,
            selection,
        }),
        same_package,
    }
}

fn is_file_running_via_rm(path: &Path) -> bool {
    let Some(session) = OwnedRmSession::start() else {
        return false;
    };
    let wide = to_wide_nul(path.as_os_str());
    let ptrs = [wide.as_ptr()];
    // SAFETY: `ptrs` contains 1 valid NUL-terminated UTF-16 file path.
    let reg_rc = unsafe { RmRegisterResources(session.0, 1, ptrs.as_ptr(), 0, null(), 0, null()) };
    if reg_rc != ERROR_SUCCESS {
        return false;
    }

    let mut needed: u32 = 0;
    let mut count: u32 = 0;
    let mut reasons: u32 = 0;
    // SAFETY: First call queries `needed` with `count == 0` and null buffer.
    let rc = unsafe {
        RmGetList(
            session.0,
            &raw mut needed,
            &raw mut count,
            null_mut(),
            &raw mut reasons,
        )
    };
    if rc == ERROR_SUCCESS && needed == 0 {
        return false;
    }
    if rc != ERROR_MORE_DATA && rc != ERROR_SUCCESS {
        return false;
    }

    let cap = (needed as usize).max(4);
    let mut infos = vec![RM_PROCESS_INFO::default(); cap];
    count = cap as u32;
    // SAFETY: `infos` has capacity `count` elements of `RM_PROCESS_INFO`.
    let rc2 = unsafe {
        RmGetList(
            session.0,
            &raw mut needed,
            &raw mut count,
            infos.as_mut_ptr(),
            &raw mut reasons,
        )
    };
    if rc2 == ERROR_MORE_DATA {
        return true;
    }
    if rc2 != ERROR_SUCCESS {
        return false;
    }
    let self_pid = std::process::id();
    infos[..(count as usize).min(infos.len())]
        .iter()
        .any(|info| info.Process.dwProcessId != self_pid)
}

/// Detects running processes among `guard.exe_names` strictly inside `install_dir`.
pub fn running_processes(guard: &RunningGuard, install_dir: &Path) -> Vec<String> {
    guard
        .exe_names
        .iter()
        .filter(|exe| {
            let full = install_dir.join(exe.as_str());
            full.is_file() && is_file_running_via_rm(&full)
        })
        .cloned()
        .collect()
}

/// Requests graceful application closure via Windows Restart Manager (`RmShutdown`
/// without `RmForceShutdown` — never force-killing) and returns whichever processes
/// from `guard` are still running.
pub fn close_running(guard: &RunningGuard, install_dir: &Path) -> Vec<String> {
    let existing: Vec<Vec<u16>> = guard
        .exe_names
        .iter()
        .map(|exe| install_dir.join(exe.as_str()))
        .filter(|full| full.is_file())
        .map(|full| to_wide_nul(full.as_os_str()))
        .collect();
    if existing.is_empty() {
        return Vec::new();
    }

    if let Some(session) = OwnedRmSession::start() {
        let ptrs: Vec<*const u16> = existing.iter().map(|w| w.as_ptr()).collect();
        // SAFETY: Every pointer in `ptrs` references a live NUL-terminated UTF-16 path in `existing`.
        let reg_rc = unsafe {
            RmRegisterResources(
                session.0,
                ptrs.len() as u32,
                ptrs.as_ptr(),
                0,
                null(),
                0,
                null(),
            )
        };
        if reg_rc == ERROR_SUCCESS {
            // `lactionflags = 0`: graceful shutdown request only (never `RmForceShutdown`).
            // SAFETY: Valid `session.0` handle registered above.
            let _ = unsafe { RmShutdown(session.0, 0, None) };
        }
    }

    running_processes(guard, install_dir)
}

/// Resolves the current interactive user's SAM name (`DOMAIN\User`).
pub fn current_user_sam_name() -> Option<String> {
    let mut token: HANDLE = null_mut();
    // SAFETY: `GetCurrentProcess()` returns a valid pseudo-handle.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &raw mut token) } == 0 {
        return None;
    }
    let token = OwnedHandle(token);

    let mut needed: u32 = 0;
    // SAFETY: Queries required buffer size for `TokenUser`.
    unsafe {
        GetTokenInformation(token.0, TokenUser, null_mut(), 0, &raw mut needed);
    }
    let mut buf = vec![0u8; (needed as usize).max(size_of::<TOKEN_USER>())];
    // SAFETY: `buf` holds `buf.len()` writable bytes.
    let ok = unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            buf.as_mut_ptr().cast::<c_void>(),
            buf.len() as u32,
            &raw mut needed,
        )
    };
    if ok == 0 {
        return None;
    }
    // SAFETY: `GetTokenInformation(..., TokenUser, ...)` initialized `TOKEN_USER`.
    let token_user = unsafe { buf.as_ptr().cast::<TOKEN_USER>().read_unaligned() };
    let sid = token_user.User.Sid;

    let mut name_len: u32 = 0;
    let mut domain_len: u32 = 0;
    let mut use_kind: SID_NAME_USE = 0;
    // SAFETY: Queries buffer lengths for `LookupAccountSidW`.
    unsafe {
        LookupAccountSidW(
            null(),
            sid,
            null_mut(),
            &raw mut name_len,
            null_mut(),
            &raw mut domain_len,
            &raw mut use_kind,
        );
    }
    if name_len == 0 {
        return None;
    }

    let mut name_buf = vec![0u16; name_len as usize];
    let mut domain_buf = vec![0u16; (domain_len as usize).max(1)];
    // SAFETY: Buffers match `name_len` and `domain_len`; `buf` keeps `sid` alive.
    let ok2 = unsafe {
        LookupAccountSidW(
            null(),
            sid,
            name_buf.as_mut_ptr(),
            &raw mut name_len,
            domain_buf.as_mut_ptr(),
            &raw mut domain_len,
            &raw mut use_kind,
        )
    };
    if ok2 == 0 {
        return None;
    }
    let name = OsString::from_wide(&name_buf[..name_len as usize])
        .to_string_lossy()
        .into_owned();
    let domain = OsString::from_wide(&domain_buf[..domain_len as usize])
        .to_string_lossy()
        .into_owned();
    if name.trim().is_empty() {
        None
    } else if domain.trim().is_empty() {
        Some(name)
    } else {
        Some(format!("{domain}\\{name}"))
    }
}

#[derive(Debug)]
pub enum ElevateError {
    Cancelled,
    Io(io::Error),
}

fn create_progress_pipe(pipe_name: &str) -> io::Result<OwnedHandle> {
    let pipe_w = to_wide_nul(OsStr::new(pipe_name));
    // Grant access to Built-in Administrators, SYSTEM, and Creator Owner so
    // the elevated worker can connect across UAC account boundaries.
    let sddl_w = to_wide_nul(OsStr::new("D:(A;;GA;;;BA)(A;;GA;;;SY)(A;;GA;;;OW)"));
    let mut sd: *mut c_void = null_mut();
    // SAFETY: `sddl_w` is NUL-terminated UTF-16; `sd` is freed below with `LocalFree`.
    let sd_ok = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl_w.as_ptr(),
            SDDL_REVISION_1,
            &raw mut sd,
            null_mut(),
        )
    };
    let sa = (sd_ok != 0 && !sd.is_null()).then_some(SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        lpSecurityDescriptor: sd,
        bInheritHandle: 0,
    });

    let sa_ptr = sa.as_ref().map_or(null(), |s| &raw const *s);
    // SAFETY: `pipe_w` and `sa_ptr` remain valid across `CreateNamedPipeW`.
    let handle = unsafe {
        CreateNamedPipeW(
            pipe_w.as_ptr(),
            PIPE_ACCESS_INBOUND | FILE_FLAG_OVERLAPPED,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT,
            1,
            4096,
            4096,
            0,
            sa_ptr,
        )
    };

    if !sd.is_null() {
        // SAFETY: `sd` was allocated by `ConvertStringSecurityDescriptorToSecurityDescriptorW`.
        unsafe {
            LocalFree(sd);
        }
    }

    if handle == INVALID_HANDLE_VALUE || handle.is_null() {
        Err(io::Error::last_os_error())
    } else {
        Ok(OwnedHandle(handle))
    }
}

fn create_manual_reset_event() -> io::Result<OwnedHandle> {
    // SAFETY: Standard manual-reset unnamed Win32 event.
    let h = unsafe { CreateEventW(null(), 1, 0, null()) };
    if h.is_null() {
        Err(io::Error::last_os_error())
    } else {
        Ok(OwnedHandle(h))
    }
}

/// Launches this executable elevated (`--msi-worker`) and streams [`WorkerEvent`]s
/// over an overlapped Named Pipe.
pub fn run_elevated_worker<F>(
    args: &WorkerArgs,
    mut on_event: F,
) -> Result<(u32, Option<String>), ElevateError>
where
    F: FnMut(WorkerEvent),
{
    let pipe = create_progress_pipe(&args.pipe_name).map_err(ElevateError::Io)?;
    let io_event = create_manual_reset_event().map_err(ElevateError::Io)?;

    // SAFETY: `OVERLAPPED` is zero-initialized with our owned manual-reset event.
    let mut connect_ov: OVERLAPPED = unsafe { zeroed() };
    connect_ov.hEvent = io_event.0;
    // SAFETY: `pipe.0` is an overlapped inbound named pipe and `connect_ov` stays alive.
    let connect_ok = unsafe { ConnectNamedPipe(pipe.0, &raw mut connect_ov) };
    let mut connected = connect_ok != 0;
    if !connected {
        // SAFETY: Reads last error from `ConnectNamedPipe`.
        let err = unsafe { GetLastError() };
        if err == ERROR_PIPE_CONNECTED {
            connected = true;
        } else if err != ERROR_IO_PENDING {
            return Err(ElevateError::Io(io::Error::from_raw_os_error(err as i32)));
        }
    }

    let exe = std::env::current_exe().map_err(ElevateError::Io)?;
    let params = args.to_cli_parameters();
    let verb_w = to_wide_nul(OsStr::new("runas"));
    let file_w = to_wide_nul(exe.as_os_str());
    let params_w = to_wide_nul(OsStr::new(&params));

    // SAFETY: Zero-initialized Win32 struct referencing NUL-terminated UTF-16 buffers.
    let mut sei: SHELLEXECUTEINFOW = unsafe { zeroed() };
    sei.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    sei.fMask = SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC;
    sei.lpVerb = verb_w.as_ptr();
    sei.lpFile = file_w.as_ptr();
    sei.lpParameters = params_w.as_ptr();
    sei.nShow = SW_HIDE;

    // SAFETY: All buffers pointed to by `sei` remain valid during `ShellExecuteExW`.
    if unsafe { ShellExecuteExW(&raw mut sei) } == 0 {
        // SAFETY: Reads thread-local Win32 error code from the failed call.
        let code = unsafe { GetLastError() };
        if code == ERROR_CANCELLED {
            return Err(ElevateError::Cancelled);
        }
        return Err(ElevateError::Io(io::Error::from_raw_os_error(code as i32)));
    }
    if sei.hProcess.is_null() || sei.hProcess == INVALID_HANDLE_VALUE {
        return Err(ElevateError::Io(io::Error::other(
            "elevated worker launched without a process handle",
        )));
    }
    let child = OwnedHandle(sei.hProcess);

    if !connected {
        let handles = [io_event.0, child.0];
        // SAFETY: Both handles are valid owned Win32 kernel handles.
        let wait_rc = unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, INFINITE) };
        if wait_rc == WAIT_OBJECT_0 {
            let mut transferred: u32 = 0;
            // SAFETY: Overlapped connect signaled `io_event`.
            if unsafe {
                GetOverlappedResult(pipe.0, &raw const connect_ov, &raw mut transferred, 0)
            } != 0
            {
                connected = true;
            }
        }
    }

    let mut done_code: Option<u32> = None;
    let mut last_error: Option<String> = None;

    if connected {
        let mut buf = [0u8; 4096];
        let mut pending = String::new();
        loop {
            // SAFETY: Fresh zeroed `OVERLAPPED` bound to our event handle.
            let mut read_ov: OVERLAPPED = unsafe { zeroed() };
            read_ov.hEvent = io_event.0;
            let mut bytes_read: u32 = 0;
            // SAFETY: `buf` and `read_ov` remain valid until the overlapped read completes.
            let ok = unsafe {
                ReadFile(
                    pipe.0,
                    buf.as_mut_ptr(),
                    buf.len() as u32,
                    &raw mut bytes_read,
                    &raw mut read_ov,
                )
            };
            if ok == 0 {
                // SAFETY: Reads error from `ReadFile`.
                let err = unsafe { GetLastError() };
                if err == ERROR_IO_PENDING {
                    let handles = [io_event.0, child.0];
                    // SAFETY: Both handles are valid.
                    let w = unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, INFINITE) };
                    if w != WAIT_OBJECT_0 {
                        break;
                    }
                    // SAFETY: `read_ov` completed on `io_event`.
                    if unsafe {
                        GetOverlappedResult(pipe.0, &raw const read_ov, &raw mut bytes_read, 0)
                    } == 0
                    {
                        break;
                    }
                } else {
                    break;
                }
            }
            if bytes_read == 0 {
                break;
            }
            pending.push_str(&String::from_utf8_lossy(&buf[..bytes_read as usize]));
            while let Some(pos) = pending.find('\n') {
                let line = pending[..pos].to_string();
                pending.drain(..=pos);
                if let Some(ev) = WorkerEvent::decode(&line) {
                    match &ev {
                        WorkerEvent::Done(code) => done_code = Some(*code),
                        WorkerEvent::Error(msg) if last_error.is_none() => {
                            last_error = Some(msg.clone());
                        }
                        _ => {}
                    }
                    on_event(ev);
                }
            }
        }
    }

    // SAFETY: `child.0` is a valid process handle.
    let _ = unsafe { WaitForSingleObject(child.0, INFINITE) };
    let mut exit_code: u32 = 1;
    // SAFETY: `child.0` has terminated.
    let _ = unsafe { GetExitCodeProcess(child.0, &raw mut exit_code) };

    Ok((done_code.unwrap_or(exit_code), last_error))
}

struct ExternalUiContext {
    pipe: Option<File>,
    tracker: MsiProgressTracker,
    custom_actions: Vec<(String, Stage)>,
    is_uninstall: bool,
    last_milli: Option<u16>,
    last_stage: Option<Stage>,
}

impl ExternalUiContext {
    fn send(&mut self, ev: WorkerEvent) {
        if let Some(pipe) = self.pipe.as_mut() {
            let _ = pipe.write_all(ev.encode().as_bytes());
            let _ = pipe.flush();
        }
    }

    fn emit_progress(&mut self, frac: f32) {
        let milli = (frac.clamp(0.0, 1.0) * 1000.0).round() as u16;
        let should_send = match self.last_milli {
            None => true,
            Some(prev) => milli.abs_diff(prev) >= 5 || milli >= 920,
        };
        if should_send {
            self.last_milli = Some(milli);
            self.send(WorkerEvent::Progress(milli));
        }
    }
}

unsafe extern "system" fn external_ui_handler(
    pvcontext: *mut c_void,
    imessagetype: u32,
    szmessage: *const u16,
) -> i32 {
    if pvcontext.is_null() {
        return 0;
    }
    let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // SAFETY: `pvcontext` points to the stack-pinned `ExternalUiContext` registered by
        // `run_msi_worker` for the duration of the synchronous MSI call.
        let ctx = unsafe { &mut *pvcontext.cast::<ExternalUiContext>() };
        let msg_type = (imessagetype as i32) & INSTALLMESSAGE_TYPEMASK;
        let msg = from_wide_ptr(szmessage);

        match msg_type {
            INSTALLMESSAGE_PROGRESS => {
                if let Some(frac) = ctx.tracker.handle_progress_message(&msg, ctx.is_uninstall) {
                    ctx.emit_progress(frac);
                }
            }
            INSTALLMESSAGE_ACTIONDATA => {
                if let Some(frac) = ctx.tracker.handle_action_data(ctx.is_uninstall) {
                    ctx.emit_progress(frac);
                }
            }
            INSTALLMESSAGE_ACTIONSTART => {
                if let Some(stage) = parse_action_start_stage(&ctx.custom_actions, &msg)
                    && ctx.last_stage != Some(stage)
                {
                    ctx.last_stage = Some(stage);
                    ctx.send(WorkerEvent::Stage(stage));
                }
            }
            INSTALLMESSAGE_ERROR | INSTALLMESSAGE_FATALEXIT => {
                let trimmed = msg.trim();
                if !trimmed.is_empty() {
                    ctx.send(WorkerEvent::Error(trimmed.to_string()));
                }
            }
            _ => {}
        }
    }));
    0
}

/// Entry point for the elevated `--msi-worker` process.
pub fn run_msi_worker(args: &WorkerArgs) -> u32 {
    let pipe = OpenOptions::new().write(true).open(&args.pipe_name).ok();
    let mut ctx = ExternalUiContext {
        pipe,
        tracker: MsiProgressTracker::new(),
        custom_actions: args.custom_actions.clone(),
        is_uninstall: args.is_uninstall(),
        last_milli: None,
        last_stage: None,
    };

    // SAFETY: Suppresses built-in MSI UI so our external handler receives progress events.
    unsafe {
        MsiSetInternalUI(INSTALLUILEVEL_NONE, null_mut());
    }

    let filter = (INSTALLLOGMODE_FATALEXIT
        | INSTALLLOGMODE_ERROR
        | INSTALLLOGMODE_ACTIONSTART
        | INSTALLLOGMODE_ACTIONDATA
        | INSTALLLOGMODE_PROGRESS) as u32;

    // SAFETY: `ctx` remains valid on this stack frame until `MsiSetExternalUIW(None, ...)` below.
    unsafe {
        MsiSetExternalUIW(
            Some(external_ui_handler),
            filter,
            (&raw mut ctx).cast::<c_void>().cast_const(),
        );
    }

    let props_w = to_wide_nul(OsStr::new(&args.msi_properties()));
    let rc = if args.is_uninstall()
        && let Some(code) = args
            .product_code
            .as_deref()
            .filter(|s| !s.trim().is_empty())
    {
        let code_w = to_wide_nul(OsStr::new(code));
        // SAFETY: Both strings are NUL-terminated UTF-16.
        unsafe {
            MsiConfigureProductExW(
                code_w.as_ptr(),
                INSTALLLEVEL_DEFAULT,
                INSTALLSTATE_ABSENT,
                props_w.as_ptr(),
            )
        }
    } else {
        let msi_w = to_wide_nul(args.msi_path.as_os_str());
        // SAFETY: Both strings are NUL-terminated UTF-16.
        unsafe { MsiInstallProductW(msi_w.as_ptr(), props_w.as_ptr()) }
    };

    // SAFETY: Unregisters the external UI callback before `ctx` drops.
    unsafe {
        MsiSetExternalUIW(None, 0, null());
    }

    ctx.send(WorkerEvent::Done(rc));
    rc
}

/// Launches `exe_name` inside `install_dir` in the interactive user session without elevation.
pub fn launch_exe(install_dir: &Path, exe_name: &str) -> io::Result<()> {
    let exe = install_dir.join(exe_name);
    let file_w = to_wide_nul(exe.as_os_str());
    let dir_w = to_wide_nul(install_dir.as_os_str());

    // SAFETY: Zero-initialized Win32 struct referencing NUL-terminated UTF-16 buffers.
    let mut sei: SHELLEXECUTEINFOW = unsafe { zeroed() };
    sei.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    sei.lpFile = file_w.as_ptr();
    sei.lpDirectory = dir_w.as_ptr();
    sei.nShow = SW_SHOWNORMAL;

    // SAFETY: All buffers pointed to by `sei` remain valid during `ShellExecuteExW`.
    if unsafe { ShellExecuteExW(&raw mut sei) } == 0 {
        Err(io::Error::last_os_error())
    } else {
        Ok(())
    }
}
