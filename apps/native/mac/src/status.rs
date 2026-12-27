//! wisp's place in the menu bar: its mark, how many tasks need you, and a word when it's pressed.

use rune_objc::{AnyObject, NSSize, NSString, RcBlock, YES, class, msg_send};
use std::ffi::c_void;
use std::ptr::NonNull;

/// The item, there for as long as this is. Main thread only, as `AppKit` wants.
pub struct Item {
    item: *mut AnyObject,
    hears: *mut AnyObject,
}

/// How tall the mark is, in points.
const HIGH: f64 = 12.0;
/// `NSImageOnly` and `NSImageLeading`.
const MARK_ONLY: usize = 1;
const MARK_FIRST: usize = 7;

/// Mouse down, left and right.
const DOWN: u64 = 1 << 1 | 1 << 3;

impl Item {
    /// `mark` is a picture (SVG or PNG), drawn in the menu bar's own ink. `pressed` hears where it is on the screen: the middle of its lower edge, from the display's bottom left.
    pub fn new(mark: &[u8], pressed: impl Fn(f64, f64) + 'static) -> Option<Self> {
        // SAFETY: on the main thread; the item and the monitor are retained here and let go of in `drop`.
        unsafe {
            let bar: *mut AnyObject = msg_send![class!(NSStatusBar), systemStatusBar];
            let item: *mut AnyObject = msg_send![bar, statusItemWithLength: -1.0_f64];
            if item.is_null() {
                return None;
            }
            let _: *mut AnyObject = msg_send![item, retain];
            let button: *mut AnyObject = msg_send![item, button];
            let data: *mut AnyObject = msg_send![class!(NSData), dataWithBytes: mark.as_ptr().cast::<c_void>(), length: mark.len()];
            let image: *mut AnyObject = msg_send![class!(NSImage), alloc];
            let image: *mut AnyObject = msg_send![image, initWithData: data];
            if !image.is_null() {
                let was: NSSize = msg_send![image, size];
                let (): () = msg_send![image, setSize: NSSize { width: HIGH * was.width / was.height.max(1.0), height: HIGH }];
                let (): () = msg_send![image, setTemplate: YES];
                let (): () = msg_send![image, setAccessibilityDescription: NSString::from_str("wisp").as_objc_ptr()];
                let (): () = msg_send![button, setImage: image];
                let (): () = msg_send![button, setImagePosition: MARK_ONLY];
                let (): () = msg_send![image, release];
            }
            let hears = RcBlock::new(move |event: NonNull<AnyObject>| -> *mut AnyObject {
                let of: *mut AnyObject = msg_send![event.as_ptr(), window];
                let own: *mut AnyObject = msg_send![button, window];
                if of.is_null() || of != own {
                    return event.as_ptr();
                }
                let f: rune_objc::foundation::NSRect = msg_send![own, frame];
                pressed(f.origin.x + f.size.width / 2.0, f.origin.y);
                std::ptr::null_mut()
            });
            let hears: *mut AnyObject = msg_send![class!(NSEvent), addLocalMonitorForEventsMatchingMask: DOWN, handler: &*hears];
            let _: *mut AnyObject = msg_send![hears, retain];
            Some(Self { item, hears })
        }
    }

    /// Whether the mark is in it.
    pub fn marked(&self) -> bool {
        // SAFETY: the button lives as long as its item.
        unsafe {
            let button: *mut AnyObject = msg_send![self.item, button];
            let image: *mut AnyObject = msg_send![button, image];
            !image.is_null()
        }
    }

    /// What it reads: the mark alone, or with how many need you.
    pub fn say(&self, words: &str) {
        // SAFETY: the button lives as long as its item.
        unsafe {
            let button: *mut AnyObject = msg_send![self.item, button];
            let place = if words.is_empty() { MARK_ONLY } else { MARK_FIRST };
            let (): () = msg_send![button, setImagePosition: place];
            let words = NSString::from_str(words);
            let (): () = msg_send![button, setTitle: words.as_objc_ptr()];
        }
    }
}

impl Drop for Item {
    fn drop(&mut self) {
        // SAFETY: both were retained in `new`, and are let go of once.
        unsafe {
            let bar: *mut AnyObject = msg_send![class!(NSStatusBar), systemStatusBar];
            let (): () = msg_send![class!(NSEvent), removeMonitor: self.hears];
            let (): () = msg_send![bar, removeStatusItem: self.item];
            let (): () = msg_send![self.hears, release];
            let (): () = msg_send![self.item, release];
        }
    }
}
