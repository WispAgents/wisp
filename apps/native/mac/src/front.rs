//! The window you're in, whichever app's it is, and whether the app may take its picture.

use rune_objc::{class, msg_send};
use std::ffi::{c_char, c_void};

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    fn CGWindowListCopyWindowInfo(option: u32, relative: u32) -> *mut c_void;
    fn CGPreflightScreenCaptureAccess() -> bool;
    fn CGRequestScreenCaptureAccess() -> bool;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFArrayGetCount(a: *const c_void) -> isize;
    fn CFArrayGetValueAtIndex(a: *const c_void, i: isize) -> *const c_void;
    fn CFDictionaryGetValue(d: *const c_void, k: *const c_void) -> *const c_void;
    fn CFNumberGetValue(n: *const c_void, kind: isize, out: *mut c_void) -> u8;
    fn CFStringCreateWithCString(alloc: *const c_void, s: *const c_char, encoding: u32) -> *const c_void;
    fn CFRelease(x: *const c_void);
}

/// On screen, without the desktop's own.
const SEEN: u32 = 1 | 1 << 4;
const UTF8: u32 = 0x0800_0100;
const I64: isize = 4;

fn number(d: *const c_void, key: &std::ffi::CStr) -> Option<i64> {
    let mut out = 0_i64;
    // SAFETY: `d` is a live dictionary of the window list, whose values under these keys are numbers.
    unsafe {
        let k = CFStringCreateWithCString(std::ptr::null(), key.as_ptr(), UTF8);
        let n = CFDictionaryGetValue(d, k);
        CFRelease(k);
        (!n.is_null() && CFNumberGetValue(n, I64, (&raw mut out).cast()) != 0).then_some(out)
    }
}

/// The front app's process.
fn front_app() -> i64 {
    // SAFETY: both answer on any thread, and a missing app answers 0.
    let pid: i32 = unsafe {
        let space: *mut rune_objc::AnyObject = msg_send![class!(NSWorkspace), sharedWorkspace];
        let app: *mut rune_objc::AnyObject = msg_send![space, frontmostApplication];
        if app.is_null() { 0 } else { msg_send![app, processIdentifier] }
    };
    i64::from(pid)
}

/// The number of the front app's first window, as `screencapture -l` takes it.
#[must_use]
pub fn window() -> Option<i64> {
    let app = front_app();
    // SAFETY: a new array of dictionaries, front to back, let go of below.
    let all = unsafe { CGWindowListCopyWindowInfo(SEEN, 0) };
    if all.is_null() {
        return None;
    }
    // SAFETY: indexes stay under its count, and nothing of it is kept.
    let found = unsafe {
        (0..CFArrayGetCount(all))
            .map(|i| CFArrayGetValueAtIndex(all, i))
            .find(|d| number(*d, c"kCGWindowOwnerPID") == Some(app) && number(*d, c"kCGWindowLayer") == Some(0))
            .and_then(|d| number(d, c"kCGWindowNumber"))
    };
    // SAFETY: `Copy` gave it to us.
    unsafe { CFRelease(all) };
    found
}

/// Whether the system lets the app see other apps' windows.
#[must_use]
pub fn may_see() -> bool {
    // SAFETY: takes and keeps nothing.
    unsafe { CGPreflightScreenCaptureAccess() }
}

/// Asks for it: the system shows its own question, once.
pub fn ask_to_see() {
    // SAFETY: takes and keeps nothing.
    unsafe { CGRequestScreenCaptureAccess() };
}
