//! A page inside this one, in a browser: what a web view is on a computer. The stage around an app is a page of ours in
//! a frame, with the app at its own address in a frame of its own inside it.

use std::cell::RefCell;
use std::rc::Rc;

use rune::{NativeView, Waker};
use serde_json::Value;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;
use web_sys::{HtmlIFrameElement, MessageEvent, Window};

/// What the stage calls a web view's `ipc` is this page, and what's run in it comes as a message.
const LINE: &str = "<script>window.ipc={postMessage:(m)=>parent.postMessage('stage:'+m,'*')};\
addEventListener('message',(e)=>{if(e.source!==parent||typeof e.data!=='string'||!e.data.startsWith('call:'))return;\
const [name,args]=JSON.parse(e.data.slice(5));window.stage[name](...args)})</script>";

const STYLE: &str = "display:block;width:100%;height:100%;border:0;background:transparent";

/// The tap that opened it still has its click to come, and that would land in the app.
const SETTLED_MS: i32 = 400;

pub struct Frame {
    at: HtmlIFrameElement,
    page: Window,
    heard: Closure<dyn FnMut(MessageEvent)>,
}

impl Frame {
    /// `stage` in the place, kept to what `only` lets it load.
    pub fn new(place: &NativeView, stage: &str, only: &str, said: Rc<RefCell<Vec<Value>>>, waker: Option<Waker>) -> Option<Self> {
        let page = web_sys::window()?;
        let at: HtmlIFrameElement = page.document()?.create_element("iframe").ok()?.dyn_into().ok()?;
        at.set_title("The app");
        at.set_attribute("allow", "clipboard-write; fullscreen; gamepad").ok()?;
        at.set_attribute("style", &format!("{STYLE};pointer-events:none")).ok()?;
        let lock = format!("<meta http-equiv=\"Content-Security-Policy\" content=\"{only}\">");
        let head = stage.find("<!doctype html>").map_or(0, |i| i + "<!doctype html>".len());
        at.set_srcdoc(&format!("{}{lock}{LINE}{}", &stage[..head], &stage[head..]));
        let mine = at.clone();
        let heard = Closure::<dyn FnMut(MessageEvent)>::new(move |e: MessageEvent| {
            // the app is someone's page: only the stage around it speaks to wisp
            let (Some(from), Some(own)) = (e.source(), mine.content_window()) else { return };
            if !js_sys::Object::is(&from, &own) {
                return;
            }
            let words = e.data().as_string().unwrap_or_default();
            if let Some(v) = words.strip_prefix("stage:").and_then(|m| serde_json::from_str(m).ok()) {
                said.borrow_mut().push(v);
                if let Some(w) = &waker {
                    w();
                }
            }
        });
        page.add_event_listener_with_callback("message", heard.as_ref().unchecked_ref()).ok()?;
        let me = Self { at, page, heard };
        let on = me.at.clone();
        let wake = Closure::once_into_js(move || drop(on.set_attribute("style", STYLE)));
        if me.page.set_timeout_with_callback_and_timeout_and_arguments_0(wake.unchecked_ref(), SETTLED_MS).is_err() {
            me.at.set_attribute("style", STYLE).ok()?;
        }
        place.attach_element(&me.at).then_some(me)
    }

    /// `stage.open("…")`, as a web view runs it.
    pub fn call(&self, js: &str) {
        let Some((name, args)) = js.strip_prefix("stage.").and_then(|x| x.strip_suffix(')')).and_then(|x| x.split_once('(')) else {
            return;
        };
        if let Some(w) = self.at.content_window() {
            let _ = w.post_message(&format!("call:[\"{name}\",[{args}]]").into(), "*");
        }
    }
}

impl Drop for Frame {
    fn drop(&mut self) {
        let _ = self.page.remove_event_listener_with_callback("message", self.heard.as_ref().unchecked_ref());
        self.at.remove();
    }
}
