//! The lines of wisp's native app that speak to `AppKit` (ADR-0238).

#[cfg(target_os = "macos")]
pub mod front;
#[cfg(target_os = "macos")]
pub mod hears;
#[cfg(target_os = "macos")]
pub mod hotkey;
#[cfg(target_os = "macos")]
pub mod status;

/// The narrowest a menu opens, in points.
///
/// A menu's window is 75 points wider than the menu on each side, for its shadow. By a screen's edge `AppKit` keeps the menu
/// 6 points inside, so 69 of them lie on the display beside it. From about a fifth of the window on, macOS takes the menu
/// for the other display's and moves it off the screen: it's open, and nobody sees it. At 220 it's 69 of 370, 18.6 %.
pub const NARROWEST: f64 = 220.0;

/// Every menu this app opens from now on is at least [`NARROWEST`] wide. Call it on the main thread; once is enough.
#[cfg(target_os = "macos")]
pub fn widen_menus() {
    use std::ptr::NonNull;
    use std::sync::Once;

    use rune_objc::app_kit::NSMenuDidBeginTrackingNotification;
    use rune_objc::foundation::{NSNotification, NSNotificationCenter};
    use rune_objc::{NSString, RcBlock, class, msg_send};

    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        // AppKit says so before the menu has a window, so its first place is already the wide one's
        let opens = RcBlock::new(|note: NonNull<NSNotification>| {
            // SAFETY: the center lends a live notification for this call.
            let Some(menu) = (unsafe { note.as_ref() }).object() else { return };
            // SAFETY: AppKit posts it on the main thread with the NSMenu that opens; `minimumWidth` is its CGFloat.
            unsafe {
                let is_menu: rune_objc::BOOL = msg_send![&*menu, isKindOfClass: class!(NSMenu)];
                if !rune_objc::from_objc_bool(is_menu) {
                    return;
                }
                let has: f64 = msg_send![&*menu, minimumWidth];
                if has < NARROWEST {
                    let (): () = msg_send![&*menu, setMinimumWidth: NARROWEST];
                }
            }
        });
        // SAFETY: the name is AppKit's own constant, and the block holds nothing.
        let kept = unsafe {
            NSString::retain_ptr(NSMenuDidBeginTrackingNotification)
                .map(|name| NSNotificationCenter::default_center().add_observer_for_name(Some(&name), None, None, &opens))
        };
        // for as long as the app runs
        std::mem::forget(kept);
    });
}
