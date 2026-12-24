//! A menu that opens is wide enough to stay on its screen. `AppKit`'s own notice is posted by hand, so nothing is shown.

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    use rune_objc::app_kit::{NSMenu, NSMenuDidBeginTrackingNotification};
    use rune_objc::foundation::NSNotificationCenter;
    use rune_objc::msg_send;

    let opened = |at_first: f64| -> f64 {
        // SAFETY: the main thread, a menu of our own, and AppKit's own name for the notice.
        unsafe {
            let menu = NSMenu::new();
            let (): () = msg_send![&*menu, setMinimumWidth: at_first];
            let center = NSNotificationCenter::default_center();
            let (): () = msg_send![&*center, postNotificationName: NSMenuDidBeginTrackingNotification, object: menu.as_ptr()];
            msg_send![&*menu, minimumWidth]
        }
    };
    let near = |a: f64, b: f64| (a - b).abs() < 0.01;
    assert!(near(opened(28.0), 28.0), "the notice alone changes nothing");
    wisp_mac::widen_menus();
    assert!(near(opened(28.0), wisp_mac::NARROWEST), "one over a small button is widened");
    assert!(near(opened(400.0), 400.0), "one that's wider already is left alone");
    // the shadow's part over the next display stays under a fifth of the window
    const { assert!(69.0 / (wisp_mac::NARROWEST + 150.0) < 0.19) };
}
