//! Registry change notifications on the two keys [`super::super::detect`]
//! reads: `Themes\Personalize` (light/dark, via `dark-light`) and `DWM`
//! (the accent color).

use std::ptr;
use std::thread::JoinHandle;

use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET, RegCloseKey,
    RegNotifyChangeKeyValue, RegOpenKeyExW,
};
use windows_sys::Win32::System::Threading::{
    CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects,
};

use super::{Change, Changed, WatchError};

const KEYS: [&str; 2] = [
    "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
    "Software\\Microsoft\\Windows\\DWM",
];

fn os_error(what: &str, code: impl std::fmt::Display) -> WatchError {
    WatchError(format!("{what} failed: {code}"))
}

/// An owned event handle. Handles have no thread affinity.
struct Event(HANDLE);
unsafe impl Send for Event {}
unsafe impl Sync for Event {}

impl Event {
    fn new(manual_reset: bool) -> Result<Self, WatchError> {
        let handle = unsafe { CreateEventW(ptr::null(), i32::from(manual_reset), 0, ptr::null()) };
        if handle.is_null() {
            Err(os_error("CreateEventW", std::io::Error::last_os_error()))
        } else {
            Ok(Self(handle))
        }
    }
}

impl Drop for Event {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}

/// An owned registry key opened for change notification, with the event its
/// notification signals.
struct Key {
    key: HKEY,
    changed: Event,
}
unsafe impl Send for Key {}

impl Key {
    fn open(path: &str) -> Result<Self, WatchError> {
        let changed = Event::new(false)?;
        let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
        let mut key: HKEY = ptr::null_mut();
        let status =
            unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, wide.as_ptr(), 0, KEY_NOTIFY, &mut key) };
        if status != 0 {
            return Err(os_error(&format!("RegOpenKeyExW({path})"), status));
        }
        let key = Self { key, changed };
        key.arm()?;
        Ok(key)
    }

    /// Asks for one notification of the next change to a value of the key.
    fn arm(&self) -> Result<(), WatchError> {
        let status = unsafe {
            RegNotifyChangeKeyValue(self.key, 0, REG_NOTIFY_CHANGE_LAST_SET, self.changed.0, 1)
        };
        if status == 0 {
            Ok(())
        } else {
            Err(os_error("RegNotifyChangeKeyValue", status))
        }
    }
}

impl Drop for Key {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.key) };
    }
}

pub(super) struct Watcher {
    stop: std::sync::Arc<Event>,
    thread: Option<JoinHandle<()>>,
}

impl Drop for Watcher {
    fn drop(&mut self) {
        unsafe { SetEvent(self.stop.0) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

pub(super) fn start(mut changed: Changed) -> Result<Watcher, WatchError> {
    let stop = std::sync::Arc::new(Event::new(true)?);
    let keys = KEYS
        .iter()
        .map(|path| Key::open(path))
        .collect::<Result<Vec<_>, _>>()?;
    let thread_stop = stop.clone();
    let thread = std::thread::Builder::new()
        .name("origiri-theme-watch".into())
        .spawn(move || {
            let mut wait_on = vec![thread_stop.0];
            wait_on.extend(keys.iter().map(|k| k.changed.0));
            loop {
                let woke = unsafe {
                    WaitForMultipleObjects(wait_on.len() as u32, wait_on.as_ptr(), 0, INFINITE)
                };
                let index = woke.wrapping_sub(WAIT_OBJECT_0) as usize;
                if index == 0 || index >= wait_on.len() {
                    break;
                }
                // Re-arm before reading, so a change made while `changed`
                // runs is not missed.
                if keys[index - 1].arm().is_err() {
                    break;
                }
                changed(Change::All);
            }
        })
        .map_err(|err| os_error("spawning the watcher thread", err))?;
    Ok(Watcher {
        stop,
        thread: Some(thread),
    })
}
