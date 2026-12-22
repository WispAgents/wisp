//! The Preview tab's page: the system's own web view, in a place Rune keeps for it. The app draws everything around it;
//! `assets/stage.html` holds the task's page and the words of a note.

use std::borrow::Cow;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::{Arc, Mutex, PoisonError};

use rune::{NativeView, Waker};
use serde_json::Value;

use crate::feed::{Feed, Tap};

/// Said by every page inside: how far it's scrolled, so a note's words sit beside what they're about.
const SCROLLED: &str = "if (window.parent !== window) { const say = () => window.parent.postMessage({ wisp: 'scroll', x: scrollX, y: scrollY }, '*'); addEventListener('scroll', say, { passive: true, capture: true }); }";

const STAGE: &str = include_str!("../assets/stage.html");
const APP: &str = include_str!("../assets/app.html");

pub struct Web {
    pub slot: NativeView,
    /// the page around what's shown, and what it may load (none said for a task's page)
    stage: Cow<'static, str>,
    only: Option<String>,
    said: Rc<RefCell<Vec<Value>>>,
    /// what its page gets at `/next`
    tap: Arc<Mutex<Option<Tap>>>,
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios"))]
    view: Option<wry::WebView>,
}

/// Whether this computer can show a page inside the window.
pub const CAN: bool = cfg!(any(target_os = "macos", target_os = "windows", target_os = "ios"));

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
            only: None,
            said: Rc::default(),
            tap: Arc::default(),
            #[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios"))]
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

    /// A page that asks for a live stream at `/next`.
    #[must_use]
    pub fn fed(self, f: &Feed) -> Self {
        self.feed(f);
        self
    }

    pub fn feed(&self, f: &Feed) {
        *self.tap.lock().unwrap_or_else(PoisonError::into_inner) = Some(f.tap());
    }

    /// Puts the page in its place, once; true when it did.
    #[cfg(any(target_os = "macos", target_os = "windows", target_os = "ios"))]
    pub fn fill(&mut self, waker: Option<Waker>) -> Result<bool, String> {
        if self.view.is_some() || !self.slot.in_window() {
            return Ok(false);
        }
        let heard = self.said.clone();
        // the page's own script talks to a page of this computer or the desktop app's (`tauri://localhost`, ADR-0182):
        // the stage is served as that, so every wisp there is already answers it
        let stage = self.stage.clone();
        let own = matches!(stage, Cow::Owned(_));
        let lock = self.only.clone();
        let tap = self.tap.clone();
        let view = wry::WebViewBuilder::new()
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
            .with_navigation_handler(move |to| !own || to.starts_with("tauri://"))
            // it comes when the app is up, maybe while you type: it never takes the keyboard by itself
            .with_focused(false)
            .with_initialization_script_for_main_only(SCROLLED, false)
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
            .with_url("tauri://localhost/")
            .build_as_child(&self.slot)
            .map_err(|e| format!("The preview couldn't open here: {e}"))?;
        self.view = Some(view);
        Ok(true)
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "ios")))]
    pub fn fill(&mut self, _: Option<Waker>) -> Result<bool, String> {
        Ok(false)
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
        #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "ios")))]
        let _ = js;
    }
}
