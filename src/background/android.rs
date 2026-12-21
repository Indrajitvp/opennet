//! JNI entry point for the background jobs (`NativeBg.run` in
//! `android/MainActivity.kt`). The only unsafe code in the app: exporting a
//! C symbol and handing the JavaVM and application context to `ndk-context`,
//! which the Android glue normally does when the activity starts. The jobs
//! run in their own `:bg` process, where no activity ever starts, so this
//! never races the glue's own initialisation.

#![allow(unsafe_code)]

use std::sync::{Once, OnceLock};

use jni::objects::{JClass, JObject, JString};
use jni::sys::jstring;
use jni::JNIEnv;

use super::jobs::{self, Job};

/// `NativeBg.run(context, kind, arg)`: runs one job to completion (the caller
/// is a JobService worker thread) and returns the notifications to post as a
/// JSON array.
#[no_mangle]
pub extern "system" fn Java_dev_dioxus_main_NativeBg_run<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    context: JObject<'l>,
    kind: JString<'l>,
    arg: JString<'l>,
) -> jstring {
    init(&mut env, &context);
    let read = |env: &mut JNIEnv<'l>, s: &JString<'l>| -> String {
        env.get_string(s).map(Into::into).unwrap_or_default()
    };
    let (kind, arg) = (read(&mut env, &kind), read(&mut env, &arg));
    let notices = match Job::parse(&kind, &arg) {
        // The farewell build only says that the app moved (once).
        Some(_) if cfg!(feature = "farewell") => crate::farewell::background_notices(),
        Some(job) => runtime().map_or_else(Vec::new, |rt| rt.block_on(jobs::run(job))),
        None => {
            log::warn!("background: unknown job {kind:?}");
            Vec::new()
        }
    };
    let json = serde_json::to_string(&notices).unwrap_or_else(|_| "[]".to_owned());
    env.new_string(json)
        .map(JString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

/// Local display values only. Like jobs, this runs on a worker in :bg.
#[cfg(not(feature = "farewell"))]
#[no_mangle]
pub extern "system" fn Java_dev_dioxus_main_NativeBg_widgets<'l>(
    mut env: JNIEnv<'l>,
    _class: JClass<'l>,
    context: JObject<'l>,
    dark: jni::sys::jboolean,
) -> jstring {
    init(&mut env, &context);
    let json = super::widgets::snapshot(dark != 0);
    env.new_string(json)
        .map(JString::into_raw)
        .unwrap_or(std::ptr::null_mut())
}

/// Logging plus `ndk-context` (the vault reaches the Android keystore
/// through it). Once per process.
fn init(env: &mut JNIEnv<'_>, context: &JObject<'_>) {
    static INIT: Once = Once::new();
    INIT.call_once(|| {
        crate::core::init_logging();
        record_panics();
        let (Ok(vm), Ok(context)) = (env.get_java_vm(), env.new_global_ref(context)) else {
            log::error!("background: no JavaVM or context");
            return;
        };
        // SAFETY: both pointers stay valid for the life of the process: the
        // JavaVM is process-wide and the global reference is never released
        // (leaked below). Nothing else initialises ndk-context in this process.
        unsafe {
            ndk_context::initialize_android_context(
                vm.get_java_vm_pointer().cast(),
                context.as_obj().as_raw().cast(),
            );
        }
        std::mem::forget(context);
    });
}

/// Release builds abort on panic, which kills this process without a word.
/// Leave the message in `background-crash.txt`; the next test job shows it
/// (see `BgJobService` in android/MainActivity.kt).
fn record_panics() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        if let Some(dir) = crate::ui::theme::prefs::data_dir() {
            let _ = std::fs::write(dir.join("background-crash.txt"), info.to_string());
        }
        previous(info);
    }));
}

fn runtime() -> Option<&'static tokio::runtime::Runtime> {
    static RT: OnceLock<Option<tokio::runtime::Runtime>> = OnceLock::new();
    RT.get_or_init(|| {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| log::error!("background: no runtime: {e}"))
            .ok()
    })
    .as_ref()
}
