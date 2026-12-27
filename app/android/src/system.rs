//! What only Android itself can do: the few calls to and from `DenkinkActivity`.

use crate::talking::Device;
use anyhow::ensure;
use denkink_core::{face, talk};
use jni::sys::{
    JNI_VERSION_1_6, JNIEnv, JavaVM, jboolean, jclass, jint, jmethodID, jobject, jvalue,
};
use std::ffi::CStr;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, OnceLock};

struct Java {
    vm: *mut JavaVM,
    /// References that are never given back, so they are good on every thread.
    class: jclass,
    emoji: jmethodID,
    send: jmethodID,
    ask: jmethodID,
    sounds: jmethodID,
    clean: jmethodID,
    look: jmethodID,
    paste: jmethodID,
    notices: jmethodID,
    photo: jmethodID,
}

// SAFETY: the machine is one for the whole process, and global references and methods belong to no thread.
unsafe impl Send for Java {}
// SAFETY: as above.
unsafe impl Sync for Java {}

static JAVA: OnceLock<Java> = OnceLock::new();

/// `DenkinkActivity` calls this when it is made: the network needs the app's context to ask the system for the servers
/// of names.
///
/// # Safety
/// Only the virtual machine calls it, with an environment, an activity and a context of its own.
#[unsafe(no_mangle)]
unsafe extern "system" fn Java_app_denkink_DenkinkActivity_useContext(
    env: *mut JNIEnv,
    activity: jobject,
    context: jobject,
) {
    if JAVA.get().is_some() {
        return;
    }
    // SAFETY: the environment is valid during this call. The names are the ones in `DenkinkActivity`, and a method that
    // is not found is not used.
    unsafe {
        let f = &(**env).v1_2;
        let mut vm = std::ptr::null_mut();
        if (f.GetJavaVM)(env, &raw mut vm) != 0 {
            return;
        }
        let class = (f.NewGlobalRef)(env, (f.GetObjectClass)(env, activity));
        let find = |name: &CStr, kind: &CStr| {
            let found = (f.GetStaticMethodID)(env, class, name.as_ptr(), kind.as_ptr());
            if found.is_null() {
                (f.ExceptionClear)(env);
            }
            found
        };
        let java = Java {
            vm,
            class,
            emoji: find(c"emoji", c"(Ljava/lang/String;I)[I"),
            send: find(c"send", c"(Ljava/lang/String;)Z"),
            ask: find(c"ask", c"(I)Z"),
            sounds: find(c"sounds", c"(I)Z"),
            clean: find(c"clean", c"(I)Z"),
            look: find(c"look", c"(I)Z"),
            paste: find(c"paste", c"(J)Ljava/lang/String;"),
            notices: find(c"notices", c"(I)Z"),
            photo: find(c"photo", c"(I)Z"),
        };
        if JAVA.set(java).is_ok() {
            let context = (f.NewGlobalRef)(env, context);
            denkink_core::link::use_context(vm.cast(), context.cast());
        }
    }
}

/// See `photo::DrawEmoji`.
pub fn emoji(text: &str, side: u32) -> Option<Vec<u8>> {
    let java = JAVA.get().filter(|j| !j.emoji.is_null())?;
    // SAFETY: the environment is the one of this thread.
    let px = with_env(java, |env| unsafe { ask(java, env, text, side) })??;
    let straight = |p: jint| {
        let [a, r, g, b] = p.to_be_bytes();
        [r, g, b, a]
    };
    Some(px.into_iter().flat_map(straight).collect())
}

/// Opens the system's sheet to send one of our files, with its own type. False: that is not possible.
pub fn send(path: &std::path::Path) -> bool {
    let Some(java) = JAVA.get().filter(|j| !j.send.is_null()) else {
        return false;
    };
    let units: Vec<u16> = path.to_string_lossy().encode_utf16().collect();
    // SAFETY: the environment is the one of this thread, `send` takes one text, and what was made here is given back.
    let done = with_env(java, |env| unsafe {
        let f = &(**env).v1_2;
        let text = (f.NewString)(env, units.as_ptr(), units.len() as jint);
        let done = (f.CallStaticBooleanMethodA)(env, java.class, java.send, &jvalue { l: text });
        let failed = (f.ExceptionCheck)(env);
        if failed {
            (f.ExceptionClear)(env);
        }
        (f.DeleteLocalRef)(env, text);
        done && !failed
    });
    done == Some(true)
}

/// What another app has put on the clipboard after `since`, in ms since 1970. The first access shows the person that we
/// look there, so only if they asked for it.
pub fn paste(since: u64) -> crate::Pasted {
    use crate::Pasted;
    let Some(java) = JAVA.get().filter(|j| !j.paste.is_null()) else {
        return Pasted::Nothing;
    };
    // SAFETY: the environment is the one of this thread, `paste` takes one long number and gives back a text or null, the
    // buffer is as long as the text, and what was made here is given back.
    let text = with_env(java, |env| unsafe {
        let f = &(**env).v1_2;
        let args = jvalue {
            j: i64::try_from(since).unwrap_or(i64::MAX),
        };
        let found = (f.CallStaticObjectMethodA)(env, java.class, java.paste, &args);
        if (f.ExceptionCheck)(env) {
            (f.ExceptionClear)(env);
            return None;
        }
        if found.is_null() {
            return None;
        }
        let long = (f.GetStringLength)(env, found);
        let mut units = vec![0u16; usize::try_from(long).unwrap_or(0)];
        (f.GetStringRegion)(env, found, 0, long, units.as_mut_ptr());
        (f.DeleteLocalRef)(env, found);
        Some(String::from_utf16_lossy(&units))
    });
    match text.flatten() {
        None => Pasted::Nothing,
        Some(t) if t.is_empty() => Pasted::Files,
        Some(t) if t.starts_with('\0') => Pasted::OnlyAddress,
        Some(t) => Pasted::Text(t),
    }
}

/// Calls a method that takes a number and says whether it has worked.
fn call(which: impl Fn(&Java) -> jmethodID, n: jint) -> bool {
    let Some(java) = JAVA.get().filter(|j| !which(j).is_null()) else {
        return false;
    };
    // SAFETY: the environment is the one of this thread, and the method takes one number.
    let done = with_env(java, |env| unsafe {
        let f = &(**env).v1_2;
        let done = (f.CallStaticBooleanMethodA)(env, java.class, which(java), &jvalue { i: n });
        let failed = (f.ExceptionCheck)(env);
        if failed {
            (f.ExceptionClear)(env);
        }
        done && !failed
    });
    done == Some(true)
}

/// Shows who made what is in the app. False: that is not possible now.
pub fn notices() -> bool {
    call(|j| j.notices, 0)
}

/// Lets another app take a photo, which comes like one that was shared. False: that is not possible now.
pub fn photo() -> bool {
    call(|j| j.photo, 0)
}

type Answer = Box<dyn FnOnce(bool) + Send>;

/// Who waits for an answer of the system, and about what.
static WAITS: Mutex<Vec<(Device, Answer)>> = Mutex::new(Vec::new());

const DEVICES: [Device; 2] = [Device::Mic, Device::Camera];

/// Asks whether the app may use the microphone or the camera. The system asks the person, if it does not know yet.
pub fn may_use(device: Device, done: impl FnOnce(bool) + Send + 'static) {
    let n = DEVICES.iter().position(|d| *d == device).unwrap_or(0) as jint;
    WAITS
        .lock()
        .expect("a question")
        .push((device, Box::new(done)));
    if !call(|j| j.ask, n) {
        answered(device, false);
    }
}

fn answered(device: Device, yes: bool) {
    let mut waits = WAITS.lock().expect("a question");
    let (now, rest) = std::mem::take(&mut *waits)
        .into_iter()
        .partition(|w| w.0 == device);
    *waits = rest;
    drop(waits);
    let now: Vec<(Device, Answer)> = now;
    now.into_iter().for_each(|w| (w.1)(yes));
}

/// # Safety
/// Only the virtual machine calls it.
#[unsafe(no_mangle)]
unsafe extern "system" fn Java_app_denkink_DenkinkActivity_answered(
    _: *mut JNIEnv,
    _: jobject,
    n: jint,
    yes: jboolean,
) {
    if let Some(d) = usize::try_from(n).ok().and_then(|n| DEVICES.get(n)) {
        answered(*d, yes);
    }
}

/// As long as there is one, the phone behaves as in a conversation, or as if something is played.
struct Route;

impl Drop for Route {
    fn drop(&mut self) {
        call(|j| j.sounds, 0);
    }
}

/// Opens the loudspeaker, or if that is wanted the microphone as well.
pub fn sound(mic: bool) -> anyhow::Result<talk::Device> {
    // Before anything is opened: it decides where the sound comes out, and what takes away the echo.
    call(|j| j.sounds, 1 + jint::from(mic));
    let route = Route;
    let sound = talk::android::open(mic)?;
    if let Some(n) = sound.number() {
        call(|j| j.clean, n);
    }
    Ok(talk::Device::Phone(sound, Box::new(route)))
}

/// Who gets what the camera sees.
static SEES: Mutex<Option<face::Give>> = Mutex::new(None);

/// It is on until this is dropped.
struct Camera;

impl Drop for Camera {
    fn drop(&mut self) {
        call(|j| j.look, 0);
        SEES.lock().unwrap_or_else(|e| e.into_inner()).take();
    }
}

/// The one on the side of the screen.
pub fn camera() -> face::Open {
    Arc::new(|give| {
        *SEES.lock().unwrap_or_else(|e| e.into_inner()) = Some(give);
        let camera = Camera;
        ensure!(call(|j| j.look, 1), "the camera cannot be opened");
        Ok(Box::new(camera))
    })
}

/// # Safety
/// Only the virtual machine calls it, with buffers that live during the call.
#[unsafe(no_mangle)]
unsafe extern "system" fn Java_app_denkink_Eye_saw(
    env: *mut JNIEnv,
    _: jobject,
    light: jobject,
    blue: jobject,
    red: jobject,
    row: jint,
    color_row: jint,
    step: jint,
    width: jint,
    height: jint,
    quarters: jint,
) {
    let Some(give) = SEES.lock().unwrap_or_else(|e| e.into_inner()).clone() else {
        return;
    };
    // SAFETY: the environment is the one of this thread, and the memory of the buffers is as long as they say.
    let planes = [light, blue, red].map(|b| unsafe {
        let f = &(**env).v1_4;
        let start = (f.GetDirectBufferAddress)(env, b).cast::<u8>();
        let size = usize::try_from((f.GetDirectBufferCapacity)(env, b)).unwrap_or(0);
        match start.is_null() {
            true => &[][..],
            false => std::slice::from_raw_parts(start, size),
        }
    });
    let size = |v: jint| usize::try_from(v).unwrap_or(0);
    let raw = face::Raw {
        size: [size(width), size(height)],
        planes,
        rows: [size(row), size(color_row)],
        step: size(step),
    };
    if let Some(p) = face::Picture::seen(&raw, (quarters & 3) as u8) {
        give(p);
    }
}

/// # Safety
/// Only the virtual machine calls it.
#[unsafe(no_mangle)]
unsafe extern "system" fn Java_app_denkink_DenkinkActivity_away(
    _: *mut JNIEnv,
    _: jobject,
    now: jboolean,
) {
    face::AWAY.store(now, Ordering::Relaxed);
}

/// Does something with the environment of this thread.
fn with_env<T>(java: &Java, what: impl FnOnce(*mut JNIEnv) -> T) -> Option<T> {
    let mut env: *mut JNIEnv = std::ptr::null_mut();
    // SAFETY: the machine lives as long as the process.
    let own = unsafe {
        let f = &(**java.vm).v1_4;
        let known = (f.GetEnv)(java.vm, (&raw mut env).cast(), JNI_VERSION_1_6) == 0;
        if !known
            && (f.AttachCurrentThread)(java.vm, (&raw mut env).cast(), std::ptr::null_mut()) != 0
        {
            return None;
        }
        !known
    };
    let done = what(env);
    if own {
        // A thread that the machine knows must not end before it has said so.
        // SAFETY: it was attached above, and nothing of it is used any more.
        unsafe { ((**java.vm).v1_4.DetachCurrentThread)(java.vm) };
    }
    Some(done)
}

/// # Safety
/// `env` has to be the environment of this thread.
unsafe fn ask(java: &Java, env: *mut JNIEnv, text: &str, side: u32) -> Option<Vec<jint>> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let count = (side * side) as usize;
    // SAFETY: the arguments are the ones that `emoji` takes, the array is as long as is checked, and what was made here
    // is given back.
    unsafe {
        let f = &(**env).v1_2;
        let text = (f.NewString)(env, units.as_ptr(), units.len() as jint);
        let args = [jvalue { l: text }, jvalue { i: side as jint }];
        let found = (f.CallStaticObjectMethodA)(env, java.class, java.emoji, args.as_ptr());
        let failed = (f.ExceptionCheck)(env);
        if failed {
            (f.ExceptionClear)(env);
        }
        let mut px = None;
        if !failed && !found.is_null() && (f.GetArrayLength)(env, found) as usize == count {
            let mut all = vec![0; count];
            (f.GetIntArrayRegion)(env, found, 0, count as jint, all.as_mut_ptr());
            px = Some(all);
        }
        if !found.is_null() {
            (f.DeleteLocalRef)(env, found);
        }
        (f.DeleteLocalRef)(env, text);
        px
    }
}
