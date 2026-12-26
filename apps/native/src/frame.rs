//! A page inside this one, in a browser: what a web view is on a computer. The stage around an app is a page of ours in
//! a frame, with the app at its own address in a frame of its own inside it.

use std::cell::RefCell;
use std::rc::Rc;

use rune::{NativeView, Waker};
use serde_json::Value;
use wasm_bindgen::JsCast;
use wasm_bindgen::prelude::Closure;
use web_sys::{Element, FocusEvent, HtmlElement, HtmlIFrameElement, MessageEvent, MouseEvent, Window};

/// What the stage calls a web view's `ipc` is this page, and what's run in it comes as a message.
const LINE: &str = "<script>window.ipc={postMessage:(m)=>parent.postMessage('stage:'+m,'*')};\
addEventListener('message',(e)=>{if(e.source!==parent||typeof e.data!=='string'||!e.data.startsWith('call:'))return;\
const [name,args]=JSON.parse(e.data.slice(5));window.stage[name](...args)})</script>";

/// The tap that shows it still has its click to come, and that would land in the app: `settle` (web/app.html) lets
/// presses through a moment later, each time it's shown again.
const STYLE: &str = "display:block;width:100%;height:100%;border:0;background:transparent;animation:settle .4s";

thread_local! {
    /// What of this page last had the keyboard before something else did.
    static HAD: RefCell<Option<HtmlElement>> = const { RefCell::new(None) };
}

/// Notes, once, what had the keyboard: a page inside that takes it unasked gives it back there.
fn note_keyboard(page: &Window) {
    thread_local!(static ONCE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    let Some(doc) = page.document().filter(|_| !ONCE.replace(true)) else { return };
    let left = Closure::<dyn FnMut(FocusEvent)>::new(|e: FocusEvent| {
        let was = e.target().and_then(|t| t.dyn_into::<HtmlElement>().ok()).filter(|t| t.tag_name() != "IFRAME");
        if let Some(was) = was {
            HAD.with(|h| h.replace(Some(was)));
        }
    });
    let _ = doc.add_event_listener_with_callback_and_bool("blur", left.as_ref().unchecked_ref(), true);
    // for as long as the page is
    left.forget();
}

thread_local! {
    /// The links to a page of the computer itself (`http://localhost:5173/`) that were pressed since the last frame.
    static PRESSED: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// The browser follows a link by itself, and `localhost` would be the computer the browser is on: these are the app's to
/// open. Listens once; gives what was pressed.
pub fn own_pages_pressed(waker: Option<&Waker>) -> Vec<String> {
    thread_local!(static ONCE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) });
    let Some(waker) = waker else { return Vec::new() };
    if let Some(doc) = web_sys::window().and_then(|w| w.document()).filter(|_| !ONCE.replace(true)) {
        let waker = waker.clone();
        let press = Closure::<dyn FnMut(MouseEvent)>::new(move |e: MouseEvent| {
            // one Rune took back: the end of a selection
            if e.default_prevented() || e.button() > 1 {
                return;
            }
            let link = e.target().and_then(|t| t.dyn_into::<Element>().ok()).and_then(|t| t.closest("a[href]").ok()?);
            let Some(url) = link.and_then(|a| a.get_attribute("href")).filter(|u| crate::door::own_page(u).is_some()) else { return };
            e.prevent_default();
            PRESSED.with(|p| p.borrow_mut().push(url));
            waker();
        });
        // the middle button's is `auxclick`
        for name in ["click", "auxclick"] {
            let _ = doc.add_event_listener_with_callback(name, press.as_ref().unchecked_ref());
        }
        press.forget();
    }
    PRESSED.with(RefCell::take)
}

pub struct Frame {
    at: HtmlIFrameElement,
    page: Window,
    heard: Option<Closure<dyn FnMut(MessageEvent)>>,
    /// a page shown as itself came
    _came: Option<Closure<dyn FnMut()>>,
}

impl Frame {
    /// `stage` in the place, kept to what `only` lets it load. One that's `theirs` (an agent's page) gets no origin: it
    /// never reaches this page, its keys or what it stores. What's behind one that's `clear` shows.
    pub fn new(
        place: &NativeView,
        stage: &str,
        only: &str,
        theirs: bool,
        clear: bool,
        said: Rc<RefCell<Vec<Value>>>,
        waker: Option<Waker>,
    ) -> Option<Self> {
        let page = web_sys::window()?;
        note_keyboard(&page);
        let at: HtmlIFrameElement = page.document()?.create_element("iframe").ok()?.dyn_into().ok()?;
        at.set_title("The app");
        at.set_attribute("allow", "clipboard-write; fullscreen; gamepad").ok()?;
        // one in another scheme than the page in it is given a ground of its own, white or black
        let scheme = if clear { ";color-scheme:light" } else { "" };
        at.set_attribute("style", &format!("{STYLE}{scheme}")).ok()?;
        if theirs {
            at.set_attribute("sandbox", "allow-scripts allow-forms allow-pointer-lock").ok()?;
        }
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
            if words == r#"stage:{"t":"took"}"# {
                let _ = mine.blur();
                HAD.with(|h| h.borrow().as_ref().map(HtmlElement::focus));
                return;
            }
            if let Some(v) = words.strip_prefix("stage:").and_then(|m| serde_json::from_str(m).ok()) {
                said.borrow_mut().push(v);
                if let Some(w) = &waker {
                    w();
                }
            }
        });
        page.add_event_listener_with_callback("message", heard.as_ref().unchecked_ref()).ok()?;
        let me = Self { at, page, heard: Some(heard), _came: None };
        place.attach_element(&me.at).then_some(me)
    }

    /// A page at its own address, with no stage around it. It can't take this one anywhere.
    pub fn site(place: &NativeView, url: &str, said: Rc<RefCell<Vec<Value>>>, waker: Option<Waker>) -> Option<Self> {
        let page = web_sys::window()?;
        note_keyboard(&page);
        let at: HtmlIFrameElement = page.document()?.create_element("iframe").ok()?.dyn_into().ok()?;
        at.set_title("The page");
        at.set_attribute("allow", "clipboard-write; fullscreen").ok()?;
        at.set_attribute("style", &format!("{STYLE};transform-origin:0 0")).ok()?;
        at.set_attribute("sandbox", "allow-scripts allow-forms allow-same-origin allow-popups allow-modals allow-downloads").ok()?;
        let came = Closure::<dyn FnMut()>::new(move || {
            said.borrow_mut().push(serde_json::json!({ "t": "loaded" }));
            if let Some(w) = &waker {
                w();
            }
        });
        at.set_onload(Some(came.as_ref().unchecked_ref()));
        at.set_src(url);
        let me = Self { at, page, heard: None, _came: Some(came) };
        place.attach_element(&me.at).then_some(me)
    }

    /// How big its page is drawn: 0.5 fits one twice as wide as its place.
    pub fn zoom(&self, k: f32) {
        let css = self.at.style();
        let side = format!("{}%", 100.0 / k.max(0.01));
        for (name, v) in [("width", side.as_str()), ("height", side.as_str()), ("transform", &format!("scale({k})"))] {
            let _ = css.set_property(name, v);
        }
    }

    /// `stage.open("…")`, as a web view runs it.
    pub fn call(&self, js: &str) {
        let Some((name, args)) = js
            .trim_start_matches("window.stage && ")
            .strip_prefix("stage.")
            .and_then(|x| x.strip_suffix(')'))
            .and_then(|x| x.split_once('('))
        else {
            return;
        };
        if let Some(w) = self.at.content_window() {
            let _ = w.post_message(&format!("call:[\"{name}\",[{args}]]").into(), "*");
        }
    }
}

impl Drop for Frame {
    fn drop(&mut self) {
        if let Some(heard) = &self.heard {
            let _ = self.page.remove_event_listener_with_callback("message", heard.as_ref().unchecked_ref());
        }
        self.at.set_onload(None);
        self.at.remove();
    }
}
