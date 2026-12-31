use std::ffi::c_void;
use std::sync::OnceLock;

use jni::objects::{Global, JObject};
use jni::{Env, JavaVM};

struct AndroidHandle {
    vm: JavaVM,
    activity: Global<JObject<'static>>,
}

static HANDLE: OnceLock<AndroidHandle> = OnceLock::new();

pub(crate) fn init(vm_ptr: *mut c_void, activity_ptr: *mut c_void) {
    if vm_ptr.is_null() || activity_ptr.is_null() {
        return;
    }
    // SAFETY: Caller passes valid `JavaVM*` and `jobject` (`Activity`) from `android_app`.
    let vm = unsafe { JavaVM::from_raw(vm_ptr.cast()) };
    let Ok(activity) = vm.attach_current_thread(|env| {
        // SAFETY: `activity_ptr` is a valid local/global reference to the current Activity.
        let local = unsafe { JObject::from_raw(env, activity_ptr.cast()) };
        env.new_global_ref(&local)
    }) else {
        log::error!("origiri-android: failed to create global ref for Activity");
        return;
    };
    let _ = HANDLE.set(AndroidHandle { vm, activity });
}

pub(crate) fn call<T, F>(f: F) -> Result<T, jni::errors::Error>
where
    F: FnOnce(&mut Env<'_>, &JObject<'_>) -> Result<T, jni::errors::Error>,
{
    let Some(handle) = HANDLE.get() else {
        return Err(jni::errors::Error::JniCall(
            jni::errors::JniError::InvalidArguments,
        ));
    };
    handle
        .vm
        .attach_current_thread(|env| f(env, handle.activity.as_obj()))
}

pub(crate) fn call_logged<F>(what: &str, f: F)
where
    F: FnOnce(&mut Env<'_>, &JObject<'_>) -> Result<(), jni::errors::Error>,
{
    if let Err(err) = call(f) {
        log::warn!("origiri-android: failed to {what}: {err}");
    }
}
