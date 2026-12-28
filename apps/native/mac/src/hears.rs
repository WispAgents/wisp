//! Which apps use the microphone now, as Core Audio tells it to anyone who asks: no permission, and no sound.

use std::ffi::{CStr, c_char, c_void};

#[repr(C)]
struct Address {
    selector: u32,
    scope: u32,
    element: u32,
}

impl Address {
    const fn of(name: [u8; 4]) -> Self {
        Self { selector: u32::from_be_bytes(name), scope: u32::from_be_bytes(*b"glob"), element: 0 }
    }
}

/// The sound system itself, which has every other object.
const SYSTEM: u32 = 1;
const UTF8: u32 = 0x0800_0100;

#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioObjectGetPropertyDataSize(object: u32, address: *const Address, more: u32, with: *const c_void, size: *mut u32) -> i32;
    fn AudioObjectGetPropertyData(
        object: u32,
        address: *const Address,
        more: u32,
        with: *const c_void,
        size: *mut u32,
        out: *mut c_void,
    ) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringGetCString(s: *const c_void, out: *mut c_char, size: isize, encoding: u32) -> u8;
    fn CFRelease(s: *const c_void);
}

/// Every process the sound system knows. macOS 14 is the first that says.
fn processes() -> Vec<u32> {
    let (at, mut size) = (Address::of(*b"prs#"), 0_u32);
    // SAFETY: `at` and `size` live through the call, and nothing is given along.
    if unsafe { AudioObjectGetPropertyDataSize(SYSTEM, &raw const at, 0, std::ptr::null(), &raw mut size) } != 0 {
        return Vec::new();
    }
    let mut all = vec![0_u32; size as usize / 4];
    // SAFETY: `all` has room for `size` bytes, which the call only makes smaller.
    let got = unsafe { AudioObjectGetPropertyData(SYSTEM, &raw const at, 0, std::ptr::null(), &raw mut size, all.as_mut_ptr().cast()) };
    all.truncate(if got == 0 { size as usize / 4 } else { 0 });
    all
}

fn hears(process: u32) -> bool {
    let (at, mut size, mut on) = (Address::of(*b"piri"), 4_u32, 0_u32);
    // SAFETY: the property is one `u32`, and `on` is one.
    let got = unsafe { AudioObjectGetPropertyData(process, &raw const at, 0, std::ptr::null(), &raw mut size, (&raw mut on).cast()) };
    got == 0 && on != 0
}

fn bundle(process: u32) -> Option<String> {
    #[allow(clippy::cast_possible_truncation)] // a pointer's size
    let (at, mut size, mut name) = (Address::of(*b"pbid"), size_of::<*const c_void>() as u32, std::ptr::null::<c_void>());
    // SAFETY: the property is one string, which is ours to release.
    let got = unsafe { AudioObjectGetPropertyData(process, &raw const at, 0, std::ptr::null(), &raw mut size, (&raw mut name).cast()) };
    if got != 0 || name.is_null() {
        return None;
    }
    let mut out = [0 as c_char; 256];
    // SAFETY: `name` is a live string, `out` has 256 bytes, and what's written ends in a zero when it says so.
    let id = unsafe {
        let fine = CFStringGetCString(name, out.as_mut_ptr(), 256, UTF8) != 0;
        CFRelease(name);
        fine.then(|| CStr::from_ptr(out.as_ptr()).to_string_lossy().into_owned())
    };
    id.filter(|id| !id.is_empty())
}

/// The bundle ids of the apps, and of their helpers, that hear the microphone now.
#[must_use]
pub fn who() -> Vec<String> {
    processes().into_iter().filter(|p| hears(*p)).filter_map(bundle).collect()
}
