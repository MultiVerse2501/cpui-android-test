//! Command queue and process facts. The broadcast receiver calls [`enqueue`]; frames drain it.

use std::sync::{Mutex, OnceLock};

use cpui::{AndroidApp, Waker};
use jni::objects::{JClass, JObject, JString, JValue};
use jni::refs::Reference;
use jni::{Env, JavaVM, NativeMethod, jni_sig, jni_str, native_method};

static APP: OnceLock<AndroidApp> = OnceLock::new();
static COMMANDS: Mutex<Vec<(String, String)>> = Mutex::new(Vec::new());
static WAKER: Mutex<Option<Waker>> = Mutex::new(None);

#[link(name = "log")]
unsafe extern "C" {
    fn __android_log_write(priority: i32, tag: *const i8, text: *const i8) -> i32;
}

/// Writes one line to logcat under the `CPUI_TEST` tag.
pub fn log_line(message: &str) {
    let clean: String = message.chars().filter(|c| *c != '\0').collect();
    let line = clean.replace('\n', " ");
    let Ok(text) = std::ffi::CString::new(line) else {
        return;
    };
    let tag = std::ffi::CString::new("CPUI_TEST").unwrap();
    // SAFETY: tag and text are NUL-terminated and live for the call. liblog copies them.
    unsafe {
        __android_log_write(4, tag.as_ptr().cast(), text.as_ptr().cast());
    }
}

const ENQUEUE: NativeMethod = native_method! {
    static fn enqueue(cmd: JString, arg: JString) -> (),
};

/// Stores the activity and registers `TestBridge.enqueue`.
pub fn install(app: &AndroidApp) {
    let _ = APP.set(app.clone());
    match register() {
        Some(()) => log_line("bridge registered"),
        None => log_line("bridge registration failed"),
    }
}

pub fn set_waker(waker: Waker) {
    *WAKER.lock().unwrap_or_else(|e| e.into_inner()) = Some(waker);
}

pub fn wake() {
    if let Some(waker) = WAKER.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
        waker.wake();
    }
}

pub fn drain() -> Vec<(String, String)> {
    std::mem::take(&mut *COMMANDS.lock().unwrap_or_else(|e| e.into_inner()))
}

fn push(cmd: String, arg: String) {
    COMMANDS.lock().unwrap_or_else(|e| e.into_inner()).push((cmd, arg));
    // Wake off this thread. The receiver runs on the Android main thread, and a synchronous
    // wake there can stall the broadcast until the frame loop, which is waiting on that thread.
    std::thread::spawn(|| wake());
}

fn enqueue<'local>(
    env: &mut Env<'local>,
    _class: JClass<'local>,
    cmd: JString<'local>,
    arg: JString<'local>,
) -> jni::errors::Result<()> {
    let cmd = java_text(env, &cmd)?;
    let arg = java_text(env, &arg)?;
    log_line(&format!("queued {cmd} {arg}"));
    push(cmd, arg);
    Ok(())
}

fn java_text(env: &mut Env<'_>, text: &JString<'_>) -> jni::errors::Result<String> {
    if text.is_null() {
        Ok(String::new())
    } else {
        text.try_to_string(env)
    }
}

fn register() -> Option<()> {
    with_activity(|env, activity| {
        let loader = env.call_method(
            activity,
            jni_str!("getClassLoader"),
            jni_sig!("()Ljava/lang/ClassLoader;"),
            &[],
        )?;
        let name = JObject::from(env.new_string("dev.cpui.androidtest.TestBridge")?);
        let class = env.call_method(
            &loader.l()?,
            jni_str!("loadClass"),
            jni_sig!("(Ljava/lang/String;)Ljava/lang/Class;"),
            &[JValue::Object(&name)],
        )?;
        let class = env.cast_local::<JClass>(class.l()?)?;
        // SAFETY: `native_method!` matches `TestBridge.enqueue(String, String)`, which is static.
        unsafe { env.register_native_methods(&class, &[ENQUEUE]) }
    })
}

fn with_activity<T>(
    f: impl FnOnce(&mut Env<'_>, &JObject<'_>) -> jni::errors::Result<T>,
) -> Option<T> {
    let app = APP.get()?;
    // SAFETY: the VM pointer is valid for the life of the process.
    let vm = unsafe { JavaVM::from_raw(app.vm_as_ptr().cast()) };
    let result = vm.attach_current_thread(|env| {
        env.with_local_frame(16, |env| {
            // SAFETY: a global reference held by android-activity for the process lifetime.
            let activity = unsafe { JObject::from_raw(env, app.activity_as_ptr().cast()) };
            f(env, &activity)
        })
    });
    result.ok()
}

macro_rules! bridge_string {
    ($env:expr, $name:literal, $sig:literal) => {
        bridge_string!($env, $name, $sig, &[])
    };
    ($env:expr, $name:literal, $sig:literal, $args:expr) => {{
        let value = $env.call_static_method(
            jni_str!("dev/cpui/androidtest/TestBridge"),
            jni_str!($name),
            jni_sig!($sig),
            $args,
        )?;
        let object = value.l()?;
        if object.is_null() {
            Ok(String::new())
        } else {
            let text = $env.cast_local::<JString>(object)?;
            text.try_to_string($env)
        }
    }};
}

pub fn sdk_int() -> i32 {
    with_activity(|env, _activity| {
        let text = bridge_string!(env, "sdk", "()Ljava/lang/String;")?;
        Ok(text.parse().unwrap_or(0))
    })
    .unwrap_or(0)
}

pub struct Counts {
    pub creates: i32,
    pub pauses: i32,
    pub resumes: i32,
}

pub fn counts() -> Counts {
    let text = with_activity(|env, _activity| bridge_string!(env, "counts", "()Ljava/lang/String;"));
    parse_counts(text.as_deref().unwrap_or(""))
}

fn parse_counts(text: &str) -> Counts {
    let mut parts = text.split(',');
    let next = |parts: &mut std::str::Split<char>| parts.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    Counts {
        creates: next(&mut parts),
        pauses: next(&mut parts),
        resumes: next(&mut parts),
    }
}

pub fn files_dir() -> Option<String> {
    with_activity(|env, activity| {
        bridge_string!(
            env,
            "filesPath",
            "(Landroid/content/Context;)Ljava/lang/String;",
            &[JValue::Object(activity)]
        )
    })
    .filter(|path| !path.is_empty())
}

pub struct JavaMemory {
    pub pss_kb: u64,
    pub native_heap: u64,
    pub native_capacity: u64,
}

pub fn java_memory() -> JavaMemory {
    let text = with_activity(|env, _activity| bridge_string!(env, "memory", "()Ljava/lang/String;"));
    let owned = text.unwrap_or_default();
    let mut parts = owned.split(',');
    let next = |parts: &mut std::str::Split<char>| {
        parts.next().and_then(|s| s.parse().ok()).unwrap_or(0)
    };
    JavaMemory {
        pss_kb: next(&mut parts),
        native_heap: next(&mut parts),
        native_capacity: next(&mut parts),
    }
}

pub fn night() -> Option<bool> {
    with_activity(|env, activity| {
        let text = bridge_string!(
            env,
            "night",
            "(Landroid/content/Context;)Ljava/lang/String;",
            &[JValue::Object(activity)]
        )?;
        Ok(text == "1")
    })
}

pub fn bar_appearance() -> Option<i32> {
    let text = with_activity(|env, activity| {
        bridge_string!(
            env,
            "barAppearance",
            "(Landroid/app/Activity;)Ljava/lang/String;",
            &[JValue::Object(activity)]
        )
    })?;
    text.parse().ok()
}

/// Left, top, right, bottom in physical pixels.
pub fn insets() -> Option<[i32; 4]> {
    let text = with_activity(|env, activity| {
        bridge_string!(
            env,
            "insets",
            "(Landroid/app/Activity;)Ljava/lang/String;",
            &[JValue::Object(activity)]
        )
    })?;
    if text.is_empty() {
        return None;
    }
    let mut parts = text.split(',');
    let mut sides = [0; 4];
    for side in &mut sides {
        *side = parts.next()?.parse().ok()?;
    }
    Some(sides)
}

pub fn refresh_rate() -> f32 {
    let text = with_activity(|env, activity| {
        bridge_string!(
            env,
            "refreshRate",
            "(Landroid/app/Activity;)Ljava/lang/String;",
            &[JValue::Object(activity)]
        )
    });
    text.and_then(|text| text.parse().ok()).filter(|rate| *rate > 1.0).unwrap_or(60.0)
}

pub fn font_scale() -> Option<f32> {
    let text = with_activity(|env, activity| {
        bridge_string!(
            env,
            "fontScale",
            "(Landroid/content/Context;)Ljava/lang/String;",
            &[JValue::Object(activity)]
        )
    })?;
    text.parse().ok()
}

/// Drives `CpuiInputConnection`. `op` is `open`, `reset`, `preedit:TEXT`, `commit:TEXT`,
/// `backspace`, or `enter`.
pub fn ime(op: &str) -> String {
    with_activity(|env, activity| {
        let arg = JObject::from(env.new_string(op)?);
        bridge_string!(
            env,
            "ime",
            "(Landroid/app/Activity;Ljava/lang/String;)Ljava/lang/String;",
            &[JValue::Object(activity), JValue::Object(&arg)]
        )
    })
    .unwrap_or_else(|| "jni failed".into())
}

#[cfg(target_os = "android")]
#[link(name = "dl")]
unsafe extern "C" {
    fn dlopen(filename: *const std::ffi::c_char, flags: i32) -> *mut std::ffi::c_void;
    fn dlsym(handle: *mut std::ffi::c_void, symbol: *const std::ffi::c_char) -> *mut std::ffi::c_void;
    fn dlclose(handle: *mut std::ffi::c_void) -> i32;
}

/// Calls `ANativeWindow_setFrameRateWithChangeStrategy` (or `ANativeWindow_setFrameRate` when
/// `strategy` is `None` or unavailable) on the live `ANativeWindow`.
#[cfg(target_os = "android")]
pub fn set_frame_rate(hz: f32, compatibility: i8, strategy: Option<i8>) -> Result<i32, String> {
    use std::ffi::c_void;

    const RTLD_NOW: i32 = 2;
    let app = APP.get().ok_or("no AndroidApp")?;
    let win = app.native_window().ok_or("no ANativeWindow")?;
    // SAFETY: `libandroid.so` is a system library; handle is closed before returning.
    let handle = unsafe { dlopen(c"libandroid.so".as_ptr(), RTLD_NOW) };
    if handle.is_null() {
        return Err("dlopen libandroid.so failed".into());
    }
    let result = if let Some(strat) = strategy {
        // SAFETY: `handle` is valid; symbol name is NUL-terminated.
        let sym = unsafe { dlsym(handle, c"ANativeWindow_setFrameRateWithChangeStrategy".as_ptr()) };
        if !sym.is_null() {
            // SAFETY: NDK signature `(ANativeWindow*, float, int8_t, int8_t) -> int32_t`.
            let func: unsafe extern "C" fn(*mut c_void, f32, i8, i8) -> i32 =
                unsafe { std::mem::transmute(sym) };
            Ok(unsafe { func(win.ptr().as_ptr().cast(), hz, compatibility, strat) })
        } else {
            call_set_frame_rate(handle, win.ptr().as_ptr().cast(), hz, compatibility)
        }
    } else {
        call_set_frame_rate(handle, win.ptr().as_ptr().cast(), hz, compatibility)
    };
    // SAFETY: `handle` came from a non-null `dlopen`.
    unsafe { dlclose(handle) };
    result
}

#[cfg(target_os = "android")]
fn call_set_frame_rate(
    handle: *mut std::ffi::c_void,
    win: *mut std::ffi::c_void,
    hz: f32,
    compatibility: i8,
) -> Result<i32, String> {
    // SAFETY: `handle` is valid; symbol name is NUL-terminated.
    let sym = unsafe { dlsym(handle, c"ANativeWindow_setFrameRate".as_ptr()) };
    if sym.is_null() {
        return Err("ANativeWindow_setFrameRate unavailable".into());
    }
    // SAFETY: NDK signature `(ANativeWindow*, float, int8_t) -> int32_t`.
    let func: unsafe extern "C" fn(*mut std::ffi::c_void, f32, i8) -> i32 =
        unsafe { std::mem::transmute(sym) };
    Ok(unsafe { func(win, hz, compatibility) })
}
