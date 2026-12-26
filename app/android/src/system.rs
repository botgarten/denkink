//! What only Android itself can do: the few calls to and from `DenkinkActivity`.

use jni::sys::{JNI_VERSION_1_6, JNIEnv, JavaVM, jclass, jint, jmethodID, jobject, jvalue};
use std::sync::OnceLock;

struct Java {
    vm: *mut JavaVM,
    /// References that are never given back, so they are good on every thread.
    class: jclass,
    emoji: jmethodID,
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
unsafe extern "system" fn Java_local_denkink_DenkinkActivity_useContext(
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
        let (name, kind) = (c"emoji".as_ptr(), c"(Ljava/lang/String;I)[I".as_ptr());
        let emoji = (f.GetStaticMethodID)(env, class, name, kind);
        if emoji.is_null() {
            (f.ExceptionClear)(env);
        }
        if JAVA.set(Java { vm, class, emoji }).is_ok() {
            let context = (f.NewGlobalRef)(env, context);
            denkink_core::link::use_context(vm.cast(), context.cast());
        }
    }
}

/// See `photo::DrawEmoji`.
pub fn emoji(text: &str, side: u32) -> Option<Vec<u8>> {
    let java = JAVA.get().filter(|j| !j.emoji.is_null())?;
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
    // SAFETY: the environment is the one of this thread.
    let px = unsafe { ask(java, env, text, side) };
    if own {
        // A thread that the machine knows must not end before it has said so.
        // SAFETY: it was attached above, and nothing of it is used any more.
        unsafe { ((**java.vm).v1_4.DetachCurrentThread)(java.vm) };
    }
    let straight = |p: jint| {
        let [a, r, g, b] = p.to_be_bytes();
        [r, g, b, a]
    };
    Some(px?.into_iter().flat_map(straight).collect())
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
