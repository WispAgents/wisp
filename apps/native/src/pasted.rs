//! Files pasted on the page when no box has the keyboard, as on a call: Rune takes a browser's paste only for a box.

use std::cell::RefCell;

use rune::Waker;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{ClipboardEvent, File};

use crate::link::Bytes;
use crate::state::App;

thread_local! {
    static CAME: RefCell<Vec<(String, Vec<u8>)>> = const { RefCell::new(Vec::new()) };
}

/// Listens for as long as the page is.
pub fn listen(waker: Waker) {
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else { return };
    let heard = Closure::<dyn FnMut(ClipboardEvent)>::new(move |e: ClipboardEvent| {
        // theirs to give only while the event is
        let Some(l) = e.clipboard_data().and_then(|d| d.files()) else { return };
        let files: Vec<File> = (0..l.length()).filter_map(|i| l.get(i)).collect();
        if files.is_empty() {
            return;
        }
        let waker = waker.clone();
        crate::net::later(0, move || {
            // a box took it
            if e.default_prevented() {
                return;
            }
            spawn_local(async move {
                for f in files {
                    if let Ok(b) = JsFuture::from(f.array_buffer()).await {
                        CAME.with_borrow_mut(|c| c.push((f.name(), js_sys::Uint8Array::new(&b).to_vec())));
                        waker();
                    }
                }
            });
        });
    });
    let _ = doc.add_event_listener_with_callback("paste", heard.as_ref().unchecked_ref());
    heard.forget();
}

impl App {
    pub(crate) fn poll_pasted(&mut self) -> bool {
        let came = CAME.with_borrow_mut(std::mem::take);
        let some = !came.is_empty();
        for (name, b) in came {
            // what a browser calls any picture that was copied
            let name = if name == "image.png" { "Pasted picture.png".to_owned() } else { name };
            self.attach(name, Bytes::Here(b));
        }
        some
    }
}
