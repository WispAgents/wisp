//! Asking a wisp for something: one way to say it, and two ways it goes. An app asks on threads of its own; a browser has
//! none, so there the page's own `fetch` does it. What comes back is handed to a closure, never waited for.

#[cfg(not(target_arch = "wasm32"))]
pub use here::{apart, ask, later, store, stream, wait, whole};
#[cfg(target_arch = "wasm32")]
pub use page::{apart, ask, later, pasted, store, stream, whole};

/// What to ask: a GET unless it has something to send.
#[derive(Debug, Clone, Default)]
pub struct Ask {
    pub url: String,
    /// empty: GET, or POST when there's a body
    pub method: &'static str,
    pub headers: Vec<(&'static str, String)>,
    pub body: Option<Vec<u8>>,
    /// how long the whole of it may take; 0: as long as it does
    pub secs: u64,
}

impl Ask {
    pub fn get(url: impl Into<String>) -> Self {
        Self { url: url.into(), ..Self::default() }
    }

    pub fn post(url: impl Into<String>, kind: &str, body: Vec<u8>) -> Self {
        Self { url: url.into(), body: Some(body), ..Self::default() }.with("content-type", kind)
    }

    pub fn json(url: impl Into<String>, body: &serde_json::Value) -> Self {
        Self::post(url, "application/json", serde_json::to_vec(body).unwrap_or_default())
    }

    #[must_use]
    pub fn with(mut self, name: &'static str, value: impl Into<String>) -> Self {
        self.headers.push((name, value.into()));
        self
    }

    #[must_use]
    pub fn within(mut self, secs: u64) -> Self {
        self.secs = secs;
        self
    }

    fn verb(&self) -> &'static str {
        match (self.method, &self.body) {
            ("", None) => "GET",
            ("", Some(_)) => "POST",
            (m, _) => m,
        }
    }
}

/// A whole answer: its status, and what it held.
#[derive(Debug, Clone, Default)]
pub struct Full {
    pub status: u16,
    pub body: Vec<u8>,
}

impl Full {
    pub fn fine(&self) -> bool {
        (200..300).contains(&self.status)
    }

    pub fn json(&self) -> Option<serde_json::Value> {
        serde_json::from_slice(&self.body).ok()
    }
}

/// One piece of an answer that keeps coming.
#[derive(Debug, Clone, Copy)]
pub enum Piece<'a> {
    /// it began: its status
    Began(u16),
    Bytes(&'a [u8]),
    /// nothing more comes: it ended, broke, or never began
    Ended,
}

/// Lets go of a stream: it's hung up at once, not when its next word comes. A quiet terminal never says one.
#[derive(Clone, Default)]
pub struct Stop(std::sync::Arc<std::sync::Mutex<Going>>);

#[derive(Default)]
struct Going {
    left: bool,
    end: Option<End>,
}

#[cfg(not(target_arch = "wasm32"))]
type End = ureq::Agent;
#[cfg(target_arch = "wasm32")]
type End = web_sys::AbortController;

impl Stop {
    fn at(&self) -> std::sync::MutexGuard<'_, Going> {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    #[must_use]
    pub fn left(&self) -> bool {
        self.at().left
    }

    /// Nothing more is wanted of it, and nothing more is said of it.
    pub fn leave(&self) {
        let end = {
            let mut g = self.at();
            g.left = true;
            g.end.take()
        };
        if let Some(e) = end {
            #[cfg(not(target_arch = "wasm32"))]
            e.shutdown();
            #[cfg(target_arch = "wasm32")]
            e.abort();
        }
    }

    /// How it's hung up. False when it was left before it began.
    fn by(&self, e: End) -> bool {
        let mut g = self.at();
        if !g.left {
            g.end = Some(e);
        }
        !g.left
    }

    /// It ended by itself: there's nothing to hang up.
    fn over(&self) {
        self.at().end = None;
    }
}

/// What lets this app into a wisp that asks for it (a phone's computers on a grid), by the wisp's address.
#[cfg(not(target_arch = "wasm32"))]
static WORDS: std::sync::RwLock<std::collections::BTreeMap<String, String>> = std::sync::RwLock::new(std::collections::BTreeMap::new());

/// Everything asked of `base` from now on carries this word. None: nothing does any more.
#[cfg(not(target_arch = "wasm32"))]
pub fn trust(base: &str, word: Option<String>) {
    let mut all = WORDS.write().unwrap_or_else(std::sync::PoisonError::into_inner);
    match word.filter(|_| !base.is_empty()) {
        Some(w) => drop(all.insert(base.trim_end_matches('/').to_owned(), w)),
        None => drop(all.remove(base.trim_end_matches('/'))),
    }
}

/// A browser says who you are by itself.
#[cfg(target_arch = "wasm32")]
pub fn trust(_: &str, _: Option<String>) {}

/// The word for this address: the wisp's own only, never one whose name merely starts the same.
#[cfg(not(target_arch = "wasm32"))]
fn word_for(url: &str) -> Option<String> {
    let all = WORDS.read().unwrap_or_else(std::sync::PoisonError::into_inner);
    all.iter()
        .find(|(b, _)| url.strip_prefix(b.as_str()).is_some_and(|r| r.is_empty() || r.starts_with(['/', '?'])))
        .map(|(_, w)| w.clone())
}

#[cfg(test)]
mod tests {
    use std::io::{Read, Write};
    use std::time::Duration;

    #[test]
    fn a_stream_that_says_nothing_is_hung_up_when_it_is_left() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let (began, up) = std::sync::mpsc::channel();
        let stop = super::Stop::default();
        super::stream(super::Ask::get(format!("http://{}/", l.local_addr().unwrap())), stop.clone(), move |p| {
            let _ = began.send(matches!(p, super::Piece::Began(200)));
            true
        });
        let (mut c, _) = l.accept().unwrap();
        c.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
        let mut b = [0; 4096];
        assert!(c.read(&mut b).unwrap() > 0);
        c.write_all(b"HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\n\r\n").unwrap();
        assert!(up.recv_timeout(Duration::from_secs(10)).unwrap());
        stop.leave();
        assert_eq!(c.read(&mut b).unwrap(), 0, "its connection is closed");
        assert!(up.recv_timeout(Duration::from_secs(10)).is_err(), "and nothing more is said of it");
    }

    #[test]
    fn a_stream_left_before_it_began_asks_for_nothing() {
        let stop = super::Stop::default();
        stop.leave();
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        super::stream(super::Ask::get("http://127.0.0.1:9/"), stop, move |_| tx.send(()).is_ok());
        assert!(rx.recv_timeout(Duration::from_secs(10)).is_err());
    }

    #[test]
    fn a_word_goes_to_its_own_wisp_only() {
        super::trust("https://ada.g.x/", Some("w".to_owned()));
        assert_eq!(super::word_for("https://ada.g.x/api/cmd").as_deref(), Some("w"));
        for other in ["https://ada.g.x.evil.com/api", "https://ada.g.xy", "http://ada.g.x/api", "https://ada.g.x@evil.com/"] {
            assert_eq!(super::word_for(other), None, "{other}");
        }
        super::trust("https://ada.g.x", None);
        assert_eq!(super::word_for("https://ada.g.x/api/cmd"), None);
    }
}

/// The most one whole answer may hold.
const MOST: u64 = 64 << 20;

#[cfg(not(target_arch = "wasm32"))]
mod here {
    use std::io::Read;
    use std::sync::OnceLock;
    use std::time::Duration;

    use super::{Ask, Full, MOST, Piece, Stop};

    /// One for the whole app: its connections are used again.
    fn agent() -> &'static ureq::Agent {
        static A: OnceLock<ureq::Agent> = OnceLock::new();
        A.get_or_init(own)
    }

    fn own() -> ureq::Agent {
        ureq::Agent::config_builder().http_status_as_error(false).timeout_connect(Some(Duration::from_secs(5))).build().into()
    }

    fn send(a: Ask, by: &ureq::Agent) -> Option<ureq::http::Response<ureq::Body>> {
        let mut r = ureq::http::Request::builder().method(a.verb()).uri(&a.url);
        if let Some(t) = super::word_for(&a.url).filter(|_| a.headers.iter().all(|h| h.0 != "authorization")) {
            r = r.header("authorization", format!("Bearer {t}"));
        }
        for (k, v) in &a.headers {
            r = r.header(*k, v);
        }
        let limit = (a.secs > 0).then(|| Duration::from_secs(a.secs));
        // with a body or without are two types there
        if let Some(b) = a.body {
            by.run(by.configure_request(r.body(b).ok()?).timeout_global(limit).build()).ok()
        } else {
            by.run(by.configure_request(r.body(()).ok()?).timeout_global(limit).build()).ok()
        }
    }

    /// Asks, and hands over the whole answer. `None`: nothing answered, or it was too big.
    pub fn ask(a: Ask, then: impl FnOnce(Option<Full>) + Send + 'static) {
        std::thread::spawn(move || then(wait(a)));
    }

    /// Asks, and hands over each piece as it comes, until `on` says no more or it's left.
    pub fn stream(a: Ask, stop: Stop, mut on: impl FnMut(Piece<'_>) -> bool + Send + 'static) {
        std::thread::spawn(move || {
            // a connection of its own, so hanging up touches nothing else
            let by = own();
            if !stop.by(by.clone()) {
                return;
            }
            if let Some(r) = send(a, &by)
                && on(Piece::Began(r.status().as_u16()))
            {
                let mut from = r.into_body().into_reader();
                let mut buf = vec![0_u8; 64 * 1024];
                while let Ok(n @ 1..) = from.read(&mut buf) {
                    if stop.left() || !on(Piece::Bytes(&buf[..n])) {
                        return stop.over();
                    }
                }
            }
            stop.over();
            if !stop.left() {
                on(Piece::Ended);
            }
        });
    }

    /// Asks, and waits for the whole answer: never on the window's own thread.
    pub fn wait(a: Ask) -> Option<Full> {
        send(a, agent()).and_then(|r| {
            let status = r.status().as_u16();
            Some(Full { status, body: r.into_body().with_config().limit(MOST).read_to_vec().ok()? })
        })
    }

    /// Does it where the window doesn't wait.
    pub fn apart(f: impl FnOnce() + Send + 'static) {
        std::thread::spawn(f);
    }

    /// Picked files, read whole.
    pub fn whole(l: Vec<rune::FileHandle>, then: impl FnOnce(Vec<std::io::Result<Vec<u8>>>) + Send + 'static) {
        apart(move || then(l.iter().map(rune::FileHandle::read_bytes).collect()));
    }

    pub fn store(to: rune::FileHandle, b: Vec<u8>, then: impl FnOnce(std::io::Result<()>) + Send + 'static) {
        apart(move || then(to.write_bytes(&b)));
    }

    pub fn later(ms: u64, f: impl FnOnce() + Send + 'static) {
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(ms));
            f();
        });
    }
}

#[cfg(target_arch = "wasm32")]
mod page {
    use wasm_bindgen::prelude::*;
    use wasm_bindgen_futures::{JsFuture, spawn_local};
    use web_sys::{AbortController, Headers, ReadableStreamDefaultReader, RequestInit, Response};

    use super::{Ask, Full, MOST, Piece, Stop};

    /// The largest file wisp takes.
    const FILE: usize = 500 * 1024 * 1024;

    #[wasm_bindgen]
    extern "C" {
        #[wasm_bindgen(js_namespace = globalThis, js_name = fetch)]
        fn fetch(url: &str, init: &RequestInit) -> js_sys::Promise;
        #[wasm_bindgen(js_namespace = globalThis, js_name = setTimeout)]
        fn set_timeout(f: &JsValue, ms: f64) -> f64;
    }

    async fn send(a: Ask, stop: AbortController) -> Option<Response> {
        let init = RequestInit::new();
        init.set_method(a.verb());
        let h = Headers::new().ok()?;
        for (k, v) in &a.headers {
            h.set(k, v).ok()?;
        }
        init.set_headers(&h);
        init.set_cache(web_sys::RequestCache::NoStore);
        if let Some(b) = &a.body {
            init.set_body(&js_sys::Uint8Array::from(&b[..]));
        }
        init.set_signal(Some(&stop.signal()));
        if a.secs > 0 {
            let s = stop.clone();
            later(a.secs * 1000, move || s.abort());
        }
        let r = JsFuture::from(fetch(&a.url, &init)).await.ok()?;
        r.dyn_into().ok()
    }

    pub fn ask(a: Ask, then: impl FnOnce(Option<Full>) + 'static) {
        spawn_local(async move {
            let got = async {
                let r = send(a, AbortController::new().ok()?).await?;
                let status = r.status();
                let b = JsFuture::from(r.array_buffer().ok()?).await.ok()?;
                let b = js_sys::Uint8Array::new(&b);
                (u64::from(b.length()) <= MOST).then(|| Full { status, body: b.to_vec() })
            };
            then(got.await);
        });
    }

    pub fn stream(a: Ask, stop: Stop, mut on: impl FnMut(Piece<'_>) -> bool + 'static) {
        spawn_local(async move {
            let Ok(end) = AbortController::new() else { return };
            if !stop.by(end.clone()) {
                return;
            }
            if let Some(r) = send(a, end).await
                && on(Piece::Began(r.status()))
                && let Some(body) = r.body()
                && let Ok(from) = body.get_reader().dyn_into::<ReadableStreamDefaultReader>()
            {
                while let Ok(got) = JsFuture::from(from.read()).await {
                    let of = |k: &str| js_sys::Reflect::get(&got, &k.into()).unwrap_or(JsValue::UNDEFINED);
                    if of("done").is_truthy() {
                        break;
                    }
                    let Ok(b) = of("value").dyn_into::<js_sys::Uint8Array>() else { break };
                    if stop.left() || !on(Piece::Bytes(&b.to_vec())) {
                        return stop.leave();
                    }
                }
            }
            stop.over();
            if !stop.left() {
                on(Piece::Ended);
            }
        });
    }

    pub fn apart(f: impl FnOnce() + 'static) {
        spawn_local(async move { f() });
    }

    pub fn whole(l: Vec<rune::FileHandle>, then: impl FnOnce(Vec<std::io::Result<Vec<u8>>>) + 'static) {
        spawn_local(async move {
            let mut got = Vec::new();
            for f in &l {
                got.push(f.read().await);
            }
            then(got);
        });
    }

    /// A file pasted on the page, read whole.
    pub fn pasted(f: rune::WebFile, then: impl FnOnce(Option<Vec<u8>>) + 'static) {
        spawn_local(async move { then(f.read(FILE).await) });
    }

    pub fn store(to: rune::FileHandle, b: Vec<u8>, then: impl FnOnce(std::io::Result<()>) + 'static) {
        spawn_local(async move { then(to.write(&b).await) });
    }

    pub fn later(ms: u64, f: impl FnOnce() + 'static) {
        #[allow(clippy::cast_precision_loss)] // a wait, in ms
        set_timeout(&Closure::once_into_js(f), ms as f64);
    }
}
