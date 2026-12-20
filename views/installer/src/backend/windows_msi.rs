//! Windows Installer (MSI) backend using `MsiSetExternalUIW` inside an elevated
//! `--msi-worker` self-process streaming events over an overlapped Named Pipe.
//!
//! Only this module allows `unsafe_code`; every Win32 handle is wrapped in an
//! RAII guard.

#![allow(unsafe_code)]

use std::ffi::{OsStr, OsString, c_void};
use std::fs::{File, OpenOptions};
use std::io::{self, Write};
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::time::{SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Foundation::{
    CloseHandle, ERROR_CANCELLED, ERROR_IO_PENDING, ERROR_PIPE_CONNECTED, ERROR_SUCCESS,
    GetLastError, HANDLE, INVALID_HANDLE_VALUE, LocalFree, WAIT_OBJECT_0,
};
use windows_sys::Win32::Globalization::GetUserDefaultUILanguage;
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
    INSTALLSTATE_ABSENT, INSTALLUILEVEL_NONE, MsiConfigureProductExW, MsiInstallProductW,
    MsiSetExternalUIW, MsiSetInternalUI,
};
use windows_sys::Win32::System::IO::{GetOverlappedResult, OVERLAPPED};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, PIPE_READMODE_BYTE, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY, REG_SZ, REG_VALUE_TYPE, RegCloseKey,
    RegOpenKeyExW, RegQueryValueExW,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, GetCurrentProcess, GetExitCodeProcess, INFINITE, OpenProcessToken,
    WaitForMultipleObjects, WaitForSingleObject,
};
use windows_sys::Win32::UI::Shell::{
    SEE_MASK_NOASYNC, SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{SW_HIDE, SW_SHOWNORMAL};

use crate::backend::{ExecuteResult, InstallerBackend, ProgressEvent};
use crate::msi::{
    InstallOperation, MSI_REBOOT_INITIATED, MSI_REBOOT_REQUIRED, MSI_SUCCESS, MSI_USER_EXIT,
    MsiProgressStage, MsiProgressTracker, WorkerArgs, WorkerEvent, parse_action_start_stage,
};
use crate::spec::{InstallerSpec, LaunchSpec};
use crate::wizard::{FeatureSelection, InstalledState};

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
    // SAFETY: `ptr` is a NUL-terminated UTF-16 string supplied by Windows Installer.
    unsafe {
        while *ptr.add(len) != 0 && len < 65_536 {
            len += 1;
        }
        let slice = std::slice::from_raw_parts(ptr, len);
        OsString::from_wide(slice).to_string_lossy().into_owned()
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
            &mut ty,
            null_mut(),
            &mut byte_len,
        )
    };
    if rc != ERROR_SUCCESS || ty != REG_SZ || byte_len == 0 {
        return None;
    }
    let mut buf = vec![0u16; (byte_len as usize).div_ceil(2)];
    // SAFETY: `buf` provides at least `byte_len` writable bytes.
    let rc2 = unsafe {
        RegQueryValueExW(
            key,
            name_w.as_ptr(),
            null_mut(),
            &mut ty,
            buf.as_mut_ptr().cast::<u8>(),
            &mut byte_len,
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
    if value.trim().is_empty() {
        None
    } else {
        Some(value)
    }
}

/// Reads existing installation metadata from `HKLM\<msi.registry_subkey>`,
/// falling back to checking `<default_install_dir>\<msi.probe_core_binary>`.
pub fn detect_installed_state(spec: &InstallerSpec) -> Option<InstalledState> {
    let msi = spec.msi.as_ref()?;
    let default_dir = spec.destination.default_path().clone();

    let subkey_w = to_wide_nul(OsStr::new(&msi.registry_subkey));
    let mut hkey: HKEY = null_mut();
    // SAFETY: `subkey_w` is NUL-terminated UTF-16 and `hkey` receives the opened handle.
    let rc = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            subkey_w.as_ptr(),
            0,
            KEY_READ | KEY_WOW64_64KEY,
            &mut hkey,
        )
    };
    if rc == ERROR_SUCCESS && !hkey.is_null() {
        let key = OwnedRegKey(hkey);
        let version = read_reg_string(key.0, "Version");
        let product_code = read_reg_string(key.0, "ProductCode");
        let install_dir = read_reg_string(key.0, "InstallDir")
            .map(PathBuf::from)
            .unwrap_or(default_dir);
        let features = FeatureSelection::detect_from_dir(&install_dir, &spec.components);
        return Some(InstalledState {
            version,
            product_code,
            install_dir,
            features,
        });
    }

    if !msi.probe_core_binary.is_empty() && default_dir.join(&msi.probe_core_binary).is_file() {
        let features = FeatureSelection::detect_from_dir(&default_dir, &spec.components);
        return Some(InstalledState {
            version: None,
            product_code: None,
            install_dir: default_dir,
            features,
        });
    }
    None
}

/// Resolves the current interactive user's SAM name (`DOMAIN\User`).
pub fn current_user_sam_name() -> Option<String> {
    let mut token: HANDLE = null_mut();
    // SAFETY: `GetCurrentProcess()` returns a valid pseudo-handle.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) } == 0 {
        return None;
    }
    let token = OwnedHandle(token);

    let mut needed: u32 = 0;
    // SAFETY: Queries required buffer size for `TokenUser`.
    unsafe {
        GetTokenInformation(token.0, TokenUser, null_mut(), 0, &mut needed);
    }
    let mut buf = vec![0u8; (needed as usize).max(size_of::<TOKEN_USER>())];
    // SAFETY: `buf` holds `buf.len()` writable bytes.
    let ok = unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            buf.as_mut_ptr().cast::<c_void>(),
            buf.len() as u32,
            &mut needed,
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
            &mut name_len,
            null_mut(),
            &mut domain_len,
            &mut use_kind,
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
            &mut name_len,
            domain_buf.as_mut_ptr(),
            &mut domain_len,
            &mut use_kind,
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
    // the elevated worker can always connect across UAC account boundaries.
    let sddl_w = to_wide_nul(OsStr::new("D:(A;;GA;;;BA)(A;;GA;;;SY)(A;;GA;;;OW)"));
    let mut sd: *mut c_void = null_mut();
    // SAFETY: `sddl_w` is NUL-terminated UTF-16; `sd` is freed below with `LocalFree`.
    let sd_ok = unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            sddl_w.as_ptr(),
            SDDL_REVISION_1,
            &mut sd,
            null_mut(),
        )
    };
    let sa = if sd_ok != 0 && !sd.is_null() {
        Some(SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: sd,
            bInheritHandle: 0,
        })
    } else {
        None
    };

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

/// Spawns this executable elevated (`--msi-worker`) and streams real-time
/// [`WorkerEvent`] updates pushed from Windows Installer's `MsiSetExternalUIW`
/// callback over an overlapped Named Pipe.
pub fn run_elevated_worker<F>(
    args: &WorkerArgs,
    mut on_event: F,
) -> Result<(u32, Option<String>), ElevateError>
where
    F: FnMut(WorkerEvent),
{
    let pipe = create_progress_pipe(&args.pipe_name).map_err(ElevateError::Io)?;
    let io_event = create_manual_reset_event().map_err(ElevateError::Io)?;

    // Arm overlapped ConnectNamedPipe before launching the elevated worker.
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

    // Wait for either the worker to connect or exit prematurely (no deadlock).
    if !connected {
        let handles = [io_event.0, child.0];
        // SAFETY: Both handles are valid owned Win32 kernel handles.
        let wait_rc = unsafe { WaitForMultipleObjects(2, handles.as_ptr(), 0, INFINITE) };
        if wait_rc == WAIT_OBJECT_0 {
            let mut transferred: u32 = 0;
            // SAFETY: Overlapped connect signaled `io_event`.
            if unsafe { GetOverlappedResult(pipe.0, &raw const connect_ov, &mut transferred, 0) }
                != 0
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
                    &mut bytes_read,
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
                        GetOverlappedResult(pipe.0, &raw const read_ov, &mut bytes_read, 0)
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

    // Wait for worker process exit cleanly.
    // SAFETY: `child.0` is a valid process handle.
    let _ = unsafe { WaitForSingleObject(child.0, INFINITE) };
    let mut exit_code: u32 = 1;
    // SAFETY: `child.0` has terminated.
    let _ = unsafe { GetExitCodeProcess(child.0, &mut exit_code) };

    let msi_code = done_code.unwrap_or(exit_code);
    Ok((msi_code, last_error))
}

struct ExternalUiContext {
    pipe: Option<File>,
    tracker: MsiProgressTracker,
    is_uninstall: bool,
    last_milli: Option<u16>,
    last_stage: Option<MsiProgressStage>,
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
        // SAFETY: `pvcontext` points to the live `ExternalUiContext` registered by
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
                if let Some(stage) = parse_action_start_stage(&msg)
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

/// Entry point for the elevated `--msi-worker` process: drives Windows
/// Installer directly via `MsiSetExternalUIW` + `MsiInstallProductW` /
/// `MsiConfigureProductExW` and pushes events back to the UI over the pipe.
pub fn run_msi_worker(args: &WorkerArgs) -> u32 {
    let pipe = OpenOptions::new().write(true).open(&args.pipe_name).ok();
    let mut ctx = ExternalUiContext {
        pipe,
        tracker: MsiProgressTracker::new(),
        is_uninstall: args.is_uninstall(),
        last_milli: None,
        last_stage: None,
    };

    // Suppress all built-in MSI dialogs; our external handler receives events.
    // SAFETY: Standard Windows Installer UI level setup.
    unsafe {
        MsiSetInternalUI(INSTALLUILEVEL_NONE, null_mut());
    }

    let filter = (INSTALLLOGMODE_FATALEXIT
        | INSTALLLOGMODE_ERROR
        | INSTALLLOGMODE_ACTIONSTART
        | INSTALLLOGMODE_ACTIONDATA
        | INSTALLLOGMODE_PROGRESS) as u32;

    // SAFETY: `ctx` stays pinned on this stack frame until `MsiSetExternalUIW(None, ...)`
    // unregisters the handler immediately after the synchronous MSI call returns.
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

    // Unregister handler before `ctx` drops.
    // SAFETY: Passing `None` unregisters the external UI callback.
    unsafe {
        MsiSetExternalUIW(None, 0, null());
    }

    ctx.send(WorkerEvent::Done(rc));
    rc
}

/// Checks `std::env::args()` for `--msi-worker`; if present, runs the worker
/// synchronously and returns `Some(exit_code)` so `main()` can exit immediately.
pub fn maybe_run_worker_from_env() -> Option<i32> {
    let args = WorkerArgs::parse_from_args(std::env::args())?;
    let rc = run_msi_worker(&args);
    Some(rc as i32)
}

/// Returns `true` when the active Windows UI language is Japanese (`LANG_JAPANESE`).
pub fn is_japanese_ui_language() -> bool {
    // SAFETY: `GetUserDefaultUILanguage` takes no pointers and returns a LANGID.
    let lang_id = unsafe { GetUserDefaultUILanguage() };
    (lang_id & 0x03ff) == 0x11
}

/// Launches `exe_name` inside `install_dir` in the current user session without elevation.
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

/// Windows MSI backend wrapping an embedded (or on-disk) `.msi` payload.
pub struct MsiBackend {
    msi_bytes: &'static [u8],
    msi_filename: String,
}

impl MsiBackend {
    pub fn new(msi_bytes: &'static [u8], msi_filename: impl Into<String>) -> Self {
        Self {
            msi_bytes,
            msi_filename: msi_filename.into(),
        }
    }
}

impl InstallerBackend for MsiBackend {
    fn detect(&self, spec: &InstallerSpec) -> Option<InstalledState> {
        detect_installed_state(spec)
    }

    fn execute(
        &self,
        spec: &InstallerSpec,
        operation: &InstallOperation,
        install_dir: &Path,
        on_event: &mut dyn FnMut(ProgressEvent),
    ) -> ExecuteResult {
        let msi_meta = spec.msi.as_ref();
        let prefix = msi_meta
            .map(|m| m.pipe_prefix.as_str())
            .unwrap_or("origiri-installer");
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis())
            .unwrap_or(0);
        let temp_dir = std::env::temp_dir().join(format!("{prefix}-{}-{stamp}", std::process::id()));
        if let Err(err) = std::fs::create_dir_all(&temp_dir) {
            return ExecuteResult::Failed {
                exit_code: None,
                message: Some(format!("Failed to prepare temporary directory: {err}")),
            };
        }
        let msi_path = temp_dir.join(&self.msi_filename);
        if let Err(err) = std::fs::write(&msi_path, self.msi_bytes) {
            let _ = std::fs::remove_dir_all(&temp_dir);
            return ExecuteResult::Failed {
                exit_code: None,
                message: Some(format!("Failed to extract MSI payload: {err}")),
            };
        }

        let mut extra_properties = Vec::new();
        if let Some(prop) = msi_meta.and_then(|m| m.install_user_property.as_deref())
            && let Some(user) = current_user_sam_name()
        {
            extra_properties.push((prop.to_string(), user));
        }
        if let Some(dir_prop) = spec.destination.msi_property() {
            extra_properties.push((
                dir_prop.to_string(),
                install_dir.to_string_lossy().into_owned(),
            ));
        }

        let pipe_name = format!(r"\\.\pipe\{prefix}-{}-{stamp}", std::process::id());
        let worker_args =
            WorkerArgs::from_operation(pipe_name, msi_path, operation, extra_properties);

        on_event(ProgressEvent::WaitingForElevation);

        let result = run_elevated_worker(&worker_args, |ev| match ev {
            WorkerEvent::Stage(stage) => on_event(ProgressEvent::Stage(stage)),
            WorkerEvent::Progress(milli) => {
                on_event(ProgressEvent::Progress(f32::from(milli) / 1000.0));
            }
            WorkerEvent::Error(msg) => on_event(ProgressEvent::Error(msg)),
            WorkerEvent::Done(_) => {}
        });

        let _ = std::fs::remove_dir_all(&temp_dir);

        match result {
            Err(ElevateError::Cancelled) => ExecuteResult::Cancelled,
            Err(ElevateError::Io(err)) => ExecuteResult::Failed {
                exit_code: None,
                message: Some(err.to_string()),
            },
            Ok((MSI_SUCCESS, _)) => ExecuteResult::Succeeded,
            Ok((MSI_REBOOT_REQUIRED | MSI_REBOOT_INITIATED, _)) => {
                ExecuteResult::SucceededRebootRequired
            }
            Ok((MSI_USER_EXIT, _)) => ExecuteResult::Cancelled,
            Ok((code, msg)) => ExecuteResult::Failed {
                exit_code: Some(code),
                message: msg,
            },
        }
    }

    fn launch_app(&self, install_dir: &Path, launch: &LaunchSpec) -> io::Result<()> {
        launch_exe(install_dir, &launch.exe_name)
    }
}
