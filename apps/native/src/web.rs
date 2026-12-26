//! The Preview tab's page: the system's own web view, in a place Rune keeps for it. The app draws everything around it;
//! `assets/stage.html` holds the task's page and the words of a note.

use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

use rune::{NativeView, Waker};
use serde_json::Value;
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios"))]
use serde_json::json;

use crate::feed::{Feed, Tap};

/// Said by every page inside: how far it's scrolled, so a note's words sit beside what they're about.
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios"))]
const SCROLLED: &str = "if (window.parent !== window) { const say = () => window.parent.postMessage({ wisp: 'scroll', x: scrollX, y: scrollY }, '*'); addEventListener('scroll', say, { passive: true, capture: true }); }";

/// The one way out a page's own rules don't close: gone from every frame, one inside another too, before any script runs.
#[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios"))]
const NO_CALLS: &str = "for (const k of ['RTCPeerConnection','webkitRTCPeerConnection']) { try { delete window[k]; Object.defineProperty(window, k, { value: undefined }) } catch {} }";

/// Lays a page out `across` points wide, whatever it asks for: a phone then draws it to fit its place.
#[cfg(any(target_os = "ios", test))]
fn wide(across: u16) -> String {
    format!(
        "(()=>{{const want='width={across},minimum-scale=0.05';const put=()=>{{let m=document.querySelector('meta[name=viewport]');\
         if(!m){{if(!document.head)return;m=document.createElement('meta');m.name='viewport';document.head.append(m)}}\
         if(m.content!==want)m.content=want}};\
         new MutationObserver(put).observe(document,{{childList:true,subtree:true}});put()}})()"
    )
}

const STAGE: &str = include_str!("../assets/stage.html");
const APP: &str = include_str!("../assets/app.html");

// kept, not read, where a page opens in the browser instead (Linux)
#[cfg_attr(not(any(target_os = "macos", target_os = "windows", target_os = "ios")), allow(dead_code))]
pub struct Web {
    pub slot: NativeView,
    /// the page around what's shown, and what it may load (none said for a task's page)
    stage: Cow<'static, str>,
    only: Option<String>,
    /// what's behind it shows where its page draws nothing
    clear: bool,
    /// a page of the web, shown as itself: no stage around it
    site: Option<String>,
    /// how wide that page is laid out, where its place can't be zoomed
    #[cfg_attr(not(target_os = "ios"), allow(dead_code))]
    across: u16,
    said: Rc<RefCell<Vec<Value>>>,
    /// what its page gets at `/next`
    tap: Arc<Mutex<Option<Tap>>>,
    /// how often its place was looked for
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios", target_arch = "wasm32"))]
    looks: u8,
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios"))]
    view: Option<wry::WebView>,
    #[cfg(target_arch = "wasm32")]
    view: Option<crate::frame::Frame>,
}

/// Whether this computer can show a page inside the window.
pub const CAN: bool = cfg!(any(target_os = "macos", target_os = "windows", target_os = "ios"));
/// Whether an app of My Stuff can run in it: in a browser too, each at its own address.
pub const APPS: bool = CAN || cfg!(target_arch = "wasm32");

#[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios"))]
/// A page as wide as its place. A phone lays out one that doesn't say so at 980 and draws it small.
fn sized(page: &str) -> Cow<'_, str> {
    const WIDE: &str = "<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">";
    if page.contains("name=\"viewport\"") {
        return Cow::Borrowed(page);
    }
    let at = page.find("<!doctype html>").map_or(0, |i| i + "<!doctype html>".len());
    Cow::Owned(format!("{}{WIDE}{}", &page[..at], &page[at..]))
}

impl Default for Web {
    fn default() -> Self {
        Self::new()
    }
}

impl Web {
    /// A place for the page. The page itself comes once the place is in the window ([`Self::fill`]).
    #[must_use]
    pub fn new() -> Self {
        Self {
            slot: NativeView::new(),
            stage: Cow::Borrowed(STAGE),
            // a browser's frame loads only what it's told it may: a task's page is at an address of its own
            only: cfg!(target_arch = "wasm32")
                .then(|| "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; frame-src http: https:".to_owned()),
            clear: false,
            site: None,
            across: 0,
            said: Rc::default(),
            tap: Arc::default(),
            #[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios", target_arch = "wasm32"))]
            looks: 0,
            #[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios", target_arch = "wasm32"))]
            view: None,
        }
    }

    /// A place for an app of My Stuff, served at `url`: nothing else can be loaded in it.
    #[must_use]
    pub fn app(url: &str) -> Self {
        let origin = url.split('/').take(3).collect::<Vec<_>>().join("/");
        let only = format!("default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; frame-src {origin}");
        Self { stage: Cow::Borrowed(APP), only: Some(only), ..Self::new() }
    }

    /// A page of its own, kept to what `only` says it may load. It can't go anywhere else.
    #[must_use]
    pub fn page(html: String, only: String) -> Self {
        Self { stage: Cow::Owned(html), only: Some(only), ..Self::new() }
    }

    /// The same over what's behind it, for a page a plugin wrote (`assets/sheet.html`).
    #[must_use]
    pub fn sheet(html: String, only: String) -> Self {
        Self { clear: true, ..Self::page(html, only) }
    }

    /// A page of the web, at its own address. It says `loaded` once it's there, and `out` for what it opens elsewhere.
    #[must_use]
    pub fn site(url: &str, across: u16) -> Self {
        Self { site: Some(url.to_owned()), across, ..Self::new() }
    }

    /// Whether it's a page shown as itself.
    #[must_use]
    pub fn is_site(&self) -> bool {
        self.site.is_some()
    }

    /// Whether its page is made.
    #[must_use]
    pub fn there(&self) -> bool {
        #[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios", target_arch = "wasm32"))]
        let made = self.view.is_some();
        #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "ios", target_arch = "wasm32")))]
        let made = false;
        made
    }

    /// How big its page is drawn: 0.5 fits one twice as wide as its place.
    pub fn zoom(&self, k: f32) {
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        if let Some(v) = &self.view {
            let _ = v.zoom(f64::from(k));
        }
        #[cfg(target_arch = "wasm32")]
        if let Some(v) = &self.view {
            v.zoom(k);
        }
        // an iPhone fits a page to its place by itself, from how wide the page says it is (`across`)
        #[cfg(not(any(target_os = "macos", target_os = "windows", target_arch = "wasm32")))]
        let _ = k;
    }

    /// A page that asks for a live stream at `/next`.
    #[must_use]
    pub fn fed(self, f: &Feed) -> Self {
        self.feed(f);
        self
    }

    pub fn feed(&self, f: &Feed) {
        *self.tap.lock().unwrap_or_else(PoisonError::into_inner) = Some(f.tap());
    }

    /// Its place is laid out before it's in the window, and nothing else may happen in between (no mouse, no news): looked
    /// at again for two seconds, then once a second for some minutes (a window under others isn't drawn until it's seen).
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios", target_arch = "wasm32"))]
    fn placed(&mut self, waker: Option<&Waker>) -> bool {
        if self.slot.in_window() {
            return true;
        }
        if let Some(w) = waker.filter(|_| self.looks < u8::MAX).cloned() {
            self.looks += 1;
            crate::net::later(if self.looks <= 40 { 50 } else { 1_000 }, move || w());
        }
        false
    }

    /// Puts the page in its place, once; true when it did.
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios"))]
    pub fn fill(&mut self, waker: Option<Waker>) -> Result<bool, String> {
        if self.view.is_some() || !self.placed(waker.as_ref()) {
            return Ok(false);
        }
        let heard = self.said.clone();
        // the page's own script talks to a page of this computer or the desktop app's (`tauri://localhost`, ADR-0182):
        // the stage is served as that, so every wisp there is already answers it
        let own = matches!(self.stage, Cow::Owned(_));
        let stage = sized(&self.stage).into_owned();
        let lock = self.only.clone();
        let tap = self.tap.clone();
        let build = match &self.site {
            Some(url) => {
                let (here, out, wake, up) = (heard.clone(), heard.clone(), waker.clone(), waker.clone());
                #[cfg(target_os = "ios")]
                let made = match self.across {
                    0 => wry::WebViewBuilder::new(),
                    n => wry::WebViewBuilder::new().with_initialization_script_for_main_only(wide(n), true),
                };
                #[cfg(not(target_os = "ios"))]
                let made = wry::WebViewBuilder::new();
                made.with_url(url)
                    .with_navigation_handler(|to| ["http://", "https://", "about:", "blob:", "data:"].iter().any(|s| to.starts_with(s)))
                    .with_on_page_load_handler(move |e, _| {
                        if matches!(e, wry::PageLoadEvent::Finished) {
                            here.borrow_mut().push(json!({ "t": "loaded" }));
                            if let Some(w) = &wake {
                                w();
                            }
                        }
                    })
                    // a window of its own is the browser's to open
                    .with_new_window_req_handler(move |to, _| {
                        if to.starts_with("http") {
                            out.borrow_mut().push(json!({ "t": "out", "url": to }));
                            if let Some(w) = &up {
                                w();
                            }
                        }
                        wry::NewWindowResponse::Deny
                    })
            }
            None => wry::WebViewBuilder::new()
                .with_url("tauri://localhost/")
                // asked for the frame inside too, where a plugin's code runs: that one is written here, not loaded
                .with_navigation_handler(move |to| !own || to.starts_with("tauri://") || to == "about:srcdoc" || to == "about:blank")
                .with_initialization_script_for_main_only(if self.clear { NO_CALLS } else { SCROLLED }, false)
                .with_transparent(self.clear),
        };
        let view = build
            .with_asynchronous_custom_protocol("tauri".to_owned(), move |_, asked, answer| {
                if asked.uri().path() == "/next" {
                    let tap = tap.lock().unwrap_or_else(PoisonError::into_inner).clone();
                    if let Some(tap) = tap {
                        tap.next(Box::new(move |b| answer.respond(wry::http::Response::new(b))));
                        return;
                    }
                }
                let r = wry::http::Response::builder().header("content-type", "text/html; charset=utf-8");
                let r = match &lock {
                    Some(l) => r.header("content-security-policy", l.as_str()),
                    None => r,
                };
                answer.respond(r.body(stage.as_bytes().to_vec()).unwrap_or_default());
            })
            // it comes when the app is up, maybe while you type: it never takes the keyboard by itself
            .with_focused(false)
            .with_ipc_handler(move |m| {
                // the app being shown is someone's page: only the stage around it speaks to wisp
                if m.uri().scheme_str() != Some("tauri") {
                    return;
                }
                if let Ok(v) = serde_json::from_str(m.body()) {
                    heard.borrow_mut().push(v);
                    if let Some(w) = &waker {
                        w();
                    }
                }
            })
            .with_accept_first_mouse(true)
            .build_as_child(&self.slot)
            .map_err(|e| format!("The preview couldn't open here: {e}"))?;
        self.view = Some(view);
        Ok(true)
    }

    /// Puts the page in its place, once; true when it did.
    #[cfg(target_arch = "wasm32")]
    pub fn fill(&mut self, waker: Option<Waker>) -> Result<bool, String> {
        if self.view.is_some() || !self.placed(waker.as_ref()) {
            return Ok(false);
        }
        if let Some(url) = &self.site {
            self.view = crate::frame::Frame::site(&self.slot, url, self.said.clone(), waker);
            return if self.view.is_some() { Ok(true) } else { Err("This browser couldn't make room for it.".to_owned()) };
        }
        let only = self.only.as_deref().unwrap_or("default-src 'none'");
        self.view = crate::frame::Frame::new(
            &self.slot,
            &self.stage,
            only,
            matches!(self.stage, Cow::Owned(_)),
            self.clear,
            self.said.clone(),
            waker,
        );
        if self.view.is_some() { Ok(true) } else { Err("This browser couldn't make room for it.".to_owned()) }
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "ios", target_arch = "wasm32")))]
    pub fn fill(&mut self, _: Option<Waker>) -> Result<bool, String> {
        Ok(false)
    }

    /// What an iPhone shows under a page that ends before the screen does.
    #[cfg(target_os = "ios")]
    pub fn tint(&self, c: rune::Color) {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // held to a byte
        let n = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
        if let Some(v) = &self.view {
            let _ = v.set_background_color((n(c.r), n(c.g), n(c.b), 255));
        }
    }

    /// Everything the stage said since the last frame.
    #[must_use]
    pub fn take(&self) -> Vec<Value> {
        std::mem::take(&mut *self.said.borrow_mut())
    }

    pub fn call(&self, js: &str) {
        #[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios"))]
        if let Some(v) = &self.view {
            let _ = v.evaluate_script(js);
        }
        #[cfg(target_arch = "wasm32")]
        if let Some(v) = &self.view {
            v.call(js);
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "ios", target_arch = "wasm32")))]
        let _ = js;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_page_on_an_iphone_is_laid_out_as_wide_as_its_device() {
        let js = super::wide(1280);
        assert!(js.contains("want='width=1280,minimum-scale=0.05'"), "{js}");
        // whatever the page asks for later is put back, and it's a script that closes what it opens
        assert!(js.contains("MutationObserver(put)") && js.starts_with("(()=>{") && js.ends_with("})()"));
        assert_eq!(js.matches('{').count(), js.matches('}').count());
    }
}
