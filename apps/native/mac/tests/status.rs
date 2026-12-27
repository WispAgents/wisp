//! wisp's place in the menu bar takes its words: `AppKit` retains the title it's given, so it has to be a string.
#![allow(clippy::expect_used)]

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    use rune_objc::{AnyObject, class, msg_send};

    // the app object first, as in the app: without it a Mac nobody has signed in to by its screen has no menu bar to reach
    // SAFETY: on the main thread.
    let app: *mut AnyObject = unsafe { msg_send![class!(NSApplication), sharedApplication] };
    assert!(!app.is_null());
    let item = wisp_mac::status::Item::new(include_bytes!("../../assets/mark.svg"), |_, _| {}).expect("a menu bar");
    assert!(item.marked(), "wisp's mark, not its name");
    item.say("");
    item.say("3");
}
