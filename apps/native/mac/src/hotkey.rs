//! One key that reaches the app from any other. Carbon's hot keys say when it goes down and when it comes up, and need no
//! permission: the app hears this key and no other.

use std::ffi::c_void;
use std::sync::OnceLock;

type Said = Box<dyn Fn(bool) + Send + Sync>;
static SAID: OnceLock<Said> = OnceLock::new();

#[repr(C)]
#[derive(Clone, Copy)]
struct KeyId {
    signature: u32,
    id: u32,
}

#[repr(C)]
struct EventType {
    class: u32,
    kind: u32,
}

const KEYBOARD: u32 = u32::from_be_bytes(*b"keyb");
const PRESSED: u32 = 5;
const RELEASED: u32 = 6;
const OPTION: u32 = 0x0800;
/// W, by its place on the keyboard.
const W: u32 = 13;

type Handler = extern "C" fn(*mut c_void, *mut c_void, *mut c_void) -> i32;

#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn GetEventDispatcherTarget() -> *mut c_void;
    fn InstallEventHandler(
        target: *mut c_void,
        handler: Handler,
        count: usize,
        types: *const EventType,
        data: *mut c_void,
        out: *mut *mut c_void,
    ) -> i32;
    fn RegisterEventHotKey(code: u32, mods: u32, id: KeyId, target: *mut c_void, options: u32, out: *mut *mut c_void) -> i32;
    fn UnregisterEventHotKey(key: *mut c_void) -> i32;
    fn GetEventKind(event: *mut c_void) -> u32;
}

extern "C" fn heard(_: *mut c_void, event: *mut c_void, _: *mut c_void) -> i32 {
    // SAFETY: the dispatcher lends a live event for this call.
    let kind = unsafe { GetEventKind(event) };
    if let Some(f) = SAID.get() {
        f(kind == PRESSED);
    }
    0
}

/// The key, held for as long as this is.
pub struct Held(*mut c_void);

impl Drop for Held {
    fn drop(&mut self) {
        // SAFETY: made by `RegisterEventHotKey`, and let go of once.
        unsafe { UnregisterEventHotKey(self.0) };
    }
}

/// Who is told each time a key goes down (true) or comes up. The first one stays. On the main thread.
pub fn on_key(f: impl Fn(bool) + Send + Sync + 'static) {
    if SAID.set(Box::new(f)).is_err() {
        return;
    }
    let types = [EventType { class: KEYBOARD, kind: PRESSED }, EventType { class: KEYBOARD, kind: RELEASED }];
    // SAFETY: the types are read before it returns, and the handler is a plain function that lives as long as the app.
    unsafe {
        InstallEventHandler(GetEventDispatcherTarget(), heard, types.len(), types.as_ptr(), std::ptr::null_mut(), std::ptr::null_mut());
    }
}

/// Takes ⌥W. None: another app has it.
#[must_use]
pub fn hold() -> Option<Held> {
    let mut key = std::ptr::null_mut();
    let id = KeyId { signature: u32::from_be_bytes(*b"wisp"), id: 1 };
    // SAFETY: `key` is written before it returns.
    let said = unsafe { RegisterEventHotKey(W, OPTION, id, GetEventDispatcherTarget(), 0, &raw mut key) };
    (said == 0 && !key.is_null()).then_some(Held(key))
}
