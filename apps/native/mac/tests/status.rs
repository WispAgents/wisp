//! wisp's place in the menu bar takes its words: `AppKit` retains the title it's given, so it has to be a string.
#![allow(clippy::expect_used)]

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    let item = wisp_mac::status::Item::new(|_, _| {}).expect("a menu bar");
    item.say("wisp");
    item.say("wisp 3");
}
