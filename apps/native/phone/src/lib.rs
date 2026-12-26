//! wisp's native app inside the phone's own app. The phone's side (Swift, Java) makes the view, hears each call the app
//! makes (`apps/native/src/native.rs`: a number, a name, JSON) and answers it by its number.

#[cfg(target_os = "ios")]
mod ios {
    use std::ffi::{CStr, CString, c_char, c_void};
    use std::sync::OnceLock;

    use wisp_native::native;

    type Said = extern "C" fn(u64, *const c_char, *const c_char);
    static SAID: OnceLock<Said> = OnceLock::new();

    /// The words behind a pointer Swift lent for this call.
    ///
    /// # Safety
    /// `p` is null, or a C string that lives until this returns.
    unsafe fn words(p: *const c_char) -> String {
        if p.is_null() {
            return String::new();
        }
        // SAFETY: not null, and the caller promises the rest
        unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
    }

    /// Who hears the app's calls. Said once, before the view is made. The two strings live for the call only.
    #[unsafe(no_mangle)]
    pub extern "C" fn wisp_phone_host(said: Said) {
        let _ = SAID.set(said);
        native::install(|n, name, args| {
            let (Some(f), Ok(name), Ok(args)) = (SAID.get(), CString::new(name), CString::new(args)) else { return };
            f(n, name.as_ptr(), args.as_ptr());
        });
    }

    /// The app, as a `UIView` the caller owns. On the main thread.
    #[unsafe(no_mangle)]
    pub extern "C" fn wisp_phone_view() -> *mut c_void {
        rune::ios::view_app(wisp_native::app())
    }

    /// # Safety
    /// `body` is null, or a C string that lives until this returns.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn wisp_phone_answer(n: u64, fine: bool, body: *const c_char) {
        // SAFETY: the caller's promise
        native::answer(n, fine, &unsafe { words(body) });
    }

    /// What the microphone hears, one channel; none of it once it's taken away.
    ///
    /// # Safety
    /// `part` is null, or `len` samples that live until this returns.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn wisp_phone_sound(rate: u32, part: *const f32, len: usize) {
        // SAFETY: not null, and the caller promises the rest
        native::sound(rate, if part.is_null() { &[] } else { unsafe { std::slice::from_raw_parts(part, len) } });
    }

    /// What a call's agent says next, one channel. False: there's no call, and nothing was written.
    ///
    /// # Safety
    /// `out` is null, or room for `len` samples nobody else touches until this returns.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn wisp_phone_speak(rate: u32, out: *mut f32, len: usize) -> bool {
        // SAFETY: not null, and the caller promises the rest
        !out.is_null() && native::speak(rate, unsafe { std::slice::from_raw_parts_mut(out, len) })
    }

    /// # Safety
    /// `name` and `body` are null, or C strings that live until this returns.
    #[unsafe(no_mangle)]
    pub unsafe extern "C" fn wisp_phone_event(name: *const c_char, body: *const c_char) {
        // SAFETY: the caller's promise
        let (name, body) = unsafe { (words(name), words(body)) };
        native::event(&name, &body);
    }
}

#[cfg(target_os = "android")]
mod android {
    use std::sync::OnceLock;

    use jni::objects::{GlobalRef, JClass, JObject, JShortArray, JString, JValue};
    use jni::sys::{jboolean, jint, jlong};
    use jni::{JNIEnv, JavaVM};
    use wisp_native::native;

    fn main() {
        wisp_native::app().run();
    }
    rune::android_main!(main);

    static JAVA: OnceLock<(JavaVM, GlobalRef)> = OnceLock::new();

    fn words(env: &mut JNIEnv<'_>, s: &JString<'_>) -> String {
        env.get_string(s).map(Into::into).unwrap_or_default()
    }

    /// `Native.host(Line)`: who hears the app's calls, on whichever thread they're made. Said before the activity loads.
    #[unsafe(no_mangle)]
    pub extern "system" fn Java_dev_trywisp_mobile_Native_host(env: JNIEnv<'_>, _: JClass<'_>, line: JObject<'_>) {
        let (Ok(vm), Ok(line)) = (env.get_java_vm(), env.new_global_ref(line)) else { return };
        let _ = JAVA.set((vm, line));
        native::install(|n, name, args| {
            let Some((vm, line)) = JAVA.get() else { return };
            let Ok(mut env) = vm.attach_current_thread() else { return };
            let _ = env.with_local_frame(8, |env| -> jni::errors::Result<()> {
                let (name, args) = (env.new_string(name)?, env.new_string(args)?);
                let n = JValue::Long(i64::try_from(n).unwrap_or_default());
                env.call_method(line, "call", "(JLjava/lang/String;Ljava/lang/String;)V", &[n, (&name).into(), (&args).into()])?;
                Ok(())
            });
            // one it threw is its own to log: a call left unanswered times out
            let _ = env.exception_clear();
        });
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_dev_trywisp_mobile_Native_answer(
        mut env: JNIEnv<'_>,
        _: JClass<'_>,
        n: jlong,
        fine: jboolean,
        body: JString<'_>,
    ) {
        native::answer(u64::try_from(n).unwrap_or_default(), fine != 0, &words(&mut env, &body));
    }

    /// What the microphone hears, 16-bit and one channel; none of it once it's taken away.
    #[unsafe(no_mangle)]
    pub extern "system" fn Java_dev_trywisp_mobile_Native_sound(
        env: JNIEnv<'_>,
        _: JClass<'_>,
        rate: jint,
        part: JShortArray<'_>,
        len: jint,
    ) {
        let mut b = vec![0_i16; usize::try_from(len).unwrap_or_default()];
        if env.get_short_array_region(&part, 0, &mut b).is_ok() {
            let b: Vec<f32> = b.into_iter().map(|x| f32::from(x) / 32_768.0).collect();
            native::sound(u32::try_from(rate).unwrap_or(16_000), &b);
        }
    }

    /// What a call's agent says next, 16-bit and one channel. False: there's no call.
    #[unsafe(no_mangle)]
    pub extern "system" fn Java_dev_trywisp_mobile_Native_speak(
        env: JNIEnv<'_>,
        _: JClass<'_>,
        rate: jint,
        part: JShortArray<'_>,
    ) -> jboolean {
        let mut b = vec![0.0_f32; usize::try_from(env.get_array_length(&part).unwrap_or_default()).unwrap_or_default()];
        if !native::speak(u32::try_from(rate).unwrap_or(48_000), &mut b) {
            return 0;
        }
        #[allow(clippy::cast_possible_truncation)]
        let b: Vec<i16> = b.into_iter().map(|x| (x.clamp(-1.0, 1.0) * 32_767.0) as i16).collect();
        u8::from(env.set_short_array_region(&part, 0, &b).is_ok())
    }

    #[unsafe(no_mangle)]
    pub extern "system" fn Java_dev_trywisp_mobile_Native_event(mut env: JNIEnv<'_>, _: JClass<'_>, name: JString<'_>, body: JString<'_>) {
        let (name, body) = (words(&mut env, &name), words(&mut env, &body));
        native::event(&name, &body);
    }
}
