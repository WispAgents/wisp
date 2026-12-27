//! The keys that reach the app from any other. Carbon's hot keys say when one goes down and when it comes up, and need no
//! permission: the app hears these keys and no other.

use std::ffi::c_void;
use std::sync::OnceLock;

type Said = Box<dyn Fn(Key, bool) + Send + Sync>;
static SAID: OnceLock<Said> = OnceLock::new();

/// Each with ⌥.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Key {
    /// W: a new task
    Task,
    /// C: a call's window
    Call,
}

impl Key {
    const ALL: [Self; 2] = [Self::Task, Self::Call];

    /// By its place on the keyboard.
    fn code(self) -> u32 {
        match self {
            Self::Task => 13,
            Self::Call => 8,
        }
    }
}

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
const DIRECT: u32 = u32::from_be_bytes(*b"----");
const HOT_KEY: u32 = u32::from_be_bytes(*b"hkid");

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
    fn GetEventParameter(event: *mut c_void, name: u32, kind: u32, was: *mut u32, room: usize, size: *mut usize, out: *mut c_void) -> i32;
}

extern "C" fn heard(_: *mut c_void, event: *mut c_void, _: *mut c_void) -> i32 {
    // SAFETY: the dispatcher lends a live event for this call.
    let kind = unsafe { GetEventKind(event) };
    let mut id = KeyId { signature: 0, id: 0 };
    // SAFETY: as above, and `id` has the room it's told of.
    let said = unsafe {
        let (none, room) = (std::ptr::null_mut(), size_of::<KeyId>());
        GetEventParameter(event, DIRECT, HOT_KEY, none, room, std::ptr::null_mut(), (&raw mut id).cast())
    };
    let key = Key::ALL.into_iter().find(|k| said == 0 && k.code() == id.id);
    if let (Some(f), Some(key)) = (SAID.get(), key) {
        f(key, kind == PRESSED);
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
pub fn on_key(f: impl Fn(Key, bool) + Send + Sync + 'static) {
    if SAID.set(Box::new(f)).is_err() {
        return;
    }
    let types = [EventType { class: KEYBOARD, kind: PRESSED }, EventType { class: KEYBOARD, kind: RELEASED }];
    // SAFETY: the types are read before it returns, and the handler is a plain function that lives as long as the app.
    unsafe {
        InstallEventHandler(GetEventDispatcherTarget(), heard, types.len(), types.as_ptr(), std::ptr::null_mut(), std::ptr::null_mut());
    }
}

/// Takes this key. None: another app has it.
#[must_use]
pub fn hold(which: Key) -> Option<Held> {
    let mut key = std::ptr::null_mut();
    let id = KeyId { signature: u32::from_be_bytes(*b"wisp"), id: which.code() };
    // SAFETY: `key` is written before it returns.
    let said = unsafe { RegisterEventHotKey(which.code(), OPTION, id, GetEventDispatcherTarget(), 0, &raw mut key) };
    (said == 0 && !key.is_null()).then_some(Held(key))
}
