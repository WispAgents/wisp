//! A web page an answer names, in its place in the conversation. It's covered until you ask for it: a blurred look at
//! it, from the answer's own picture or from its HTML, and nothing of it runs. One press and it's the page itself, live;
//! one is live at a time, and it goes with the task.

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::Value;
use wisp_view::model::s;

use crate::link::{News, Take};
use crate::net::{self, Ask};
use crate::portrait::Portrait;
use crate::state::App;
use crate::web::Web;

/// The longest a page of this computer may take to say it's there.
const ASK: Duration = Duration::from_secs(4);

#[derive(Default)]
pub struct Covers {
    /// what's known of a page, by its address; None while it's asked for or when it didn't answer
    by: BTreeMap<String, Option<Portrait>>,
    /// nothing answered at these when they came on screen
    dead: std::collections::BTreeSet<String>,
    pub live: Option<Live>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    /// looking whether anything answers there
    Asking,
    Opening,
    Up,
    Gone(String),
}

/// The page that's live now.
pub struct Live {
    /// the answer it's in, and which of its blocks
    pub at: String,
    task: String,
    pub url: String,
    /// where it's really read from: another computer's page comes through a port of this one
    from: String,
    /// a phone's link to it, good once
    once: bool,
    pub phase: Phase,
    pub web: Option<Web>,
    /// the page's own size, before it's drawn to fit
    pub size: (u16, u16),
    /// how big its page has to be drawn, and how big it is
    zoom: (f32, f32),
}

impl Covers {
    #[must_use]
    pub fn look(&self, url: &str) -> Option<&Portrait> {
        self.by.get(url)?.as_ref()
    }

    #[must_use]
    pub fn dead(&self, url: &str) -> bool {
        self.dead.contains(url)
    }

    pub fn clear(&mut self) {
        self.by.clear();
        self.dead.clear();
        self.live = None;
    }

    pub fn end(&mut self) {
        self.live = None;
    }
}

/// The size an answer asks for: a device by name, or its own.
#[must_use]
pub fn size(b: &Value) -> (u16, u16) {
    let side = |v: &str| v.trim().parse::<u16>().ok().map(|n| n.clamp(240, 3840));
    let raw = [s(b, "device"), s(b, "size")].into_iter().find(|x| !x.is_empty()).unwrap_or_default().trim().to_lowercase();
    if let Some((w, h)) = raw.split_once(['x', '\u{d7}']).and_then(|(w, h)| Some((side(w)?, side(h)?))) {
        return (w, h);
    }
    match raw.as_str() {
        "mobile" | "phone" | "iphone" | "android" => PHONE,
        "tablet" | "tab" | "ipad" => TABLET,
        _ => DESK,
    }
}

pub const PHONE: (u16, u16) = (390, 844);
pub const TABLET: (u16, u16) = (820, 1180);
pub const DESK: (u16, u16) = (1280, 800);

/// An address as it's read: without what every one starts with.
#[must_use]
pub fn short(url: &str) -> &str {
    let x = url.trim_start_matches("https://").trim_start_matches("http://");
    x.strip_suffix('/').unwrap_or(x)
}

fn read(url: &str, r: Option<net::Full>) -> Result<String, String> {
    let r = r.ok_or_else(|| format!("Nothing answers at {} now.", short(url)))?;
    if r.body.len() > 2_000_000 { Err(String::new()) } else { Ok(String::from_utf8_lossy(&r.body).into_owned()) }
}

impl App {
    /// A cover came on screen: a page this computer serves is read once, for its colours and its shape. One of the web
    /// isn't asked before you do.
    pub fn want_cover(&mut self, task: &str, url: &str) {
        if self.covers.by.contains_key(url) {
            return;
        }
        self.covers.by.insert(url.to_owned(), None);
        if crate::preview::address_in(url).is_some() && self.is_here(task) && self.keeps {
            let (dark, of) = (self.dark_now.get(), url.to_owned());
            self.aside(
                url,
                move |r| r.map(|h| Portrait::of(&h, dark)),
                move |s: &mut Self, r: Result<Portrait, String>| {
                    let Some(c) = s.covers.by.get_mut(&of) else { return };
                    *c = r.ok();
                    // a browser won't read another address's page, up or not: only an app can tell that nothing is there
                    if c.is_none() && cfg!(not(target_arch = "wasm32")) {
                        s.covers.dead.insert(of);
                    }
                },
            );
        }
    }

    /// A small app's cover: its HTML came with the answer.
    pub fn want_app_cover(&mut self, key: &str, html: &str) {
        if !self.covers.by.contains_key(key) {
            self.covers.by.insert(key.to_owned(), Some(Portrait::of(html, self.dark_now.get())));
        }
    }

    /// Reads a page off the window's thread, makes something of it there, and hands that over.
    fn aside<T: Send + 'static>(
        &self,
        url: &str,
        work: impl FnOnce(Result<String, String>) -> T + Send + 'static,
        then: impl FnOnce(&mut Self, T) + Send + 'static,
    ) {
        let (link, of) = (self.link.clone(), url.to_owned());
        net::ask(Ask::get(url).with("accept", "text/html").within(ASK.as_secs()), move |r| {
            let got = work(read(&of, r));
            link.tell(News::Taken(Take(Box::new(move |s, _| then(s, got))), Ok(Vec::new())));
        });
    }

    /// The page itself, in its place. `at` says which one of the conversation was pressed.
    pub fn show_live(&mut self, task: &str, at: &str, url: &str, size: (u16, u16)) {
        let own = crate::door::own_page(url);
        // a browser shows a page of a task's computer here, and one of the web in a tab: most of those can't be framed
        let shows = crate::web::CAN || (crate::web::APPS && own.is_some());
        if !shows {
            return self.go_out(task, url);
        }
        if self.mini.as_ref().is_some_and(|m| m.here) {
            self.mini = None;
        }
        let new = |phase| Live {
            at: at.to_owned(),
            task: task.to_owned(),
            url: url.to_owned(),
            from: url.to_owned(),
            once: false,
            phase,
            web: None,
            size,
            zoom: (1.0, 0.0),
        };
        self.covers.live = Some(new(Phase::Asking));
        // it opens taller than its cover: all of it stays in sight
        self.reveal = Some("live".to_owned());
        let Some((port, path)) = own else { return self.open_live(at, url.to_owned(), false) };
        let at = at.to_owned();
        // on another computer, or in a browser, which can't read another address's page to see whether it's there
        if !self.is_here(task) || !crate::web::CAN {
            return self.way_to(task, port, &path, move |s, r| match r {
                Ok(w) => s.open_live(&at, w.url, w.alone),
                Err(e) => s.live_gone(&at, e),
            });
        }
        let dark = self.dark_now.get();
        self.aside(url, |r| r, {
            let url = url.to_owned();
            move |s: &mut Self, r: Result<String, String>| match r {
                Ok(html) => {
                    s.covers.by.insert(url.clone(), Some(Portrait::of(&html, dark)));
                    s.covers.dead.remove(&url);
                    s.open_live(&at, url, false);
                }
                Err(e) => s.live_gone(&at, e),
            }
        });
    }

    fn open_live(&mut self, at: &str, from: String, once: bool) {
        let Some(x) = self.covers.live.as_mut().filter(|x| x.at == at && x.phase == Phase::Asking) else { return };
        (x.web, x.phase) = (Some(Web::site(&from, x.size.0)), Phase::Opening);
        (x.from, x.once) = (from, once);
        self.link.wake_ms(0);
    }

    fn live_gone(&mut self, at: &str, why: String) {
        if let Some(x) = self.covers.live.as_mut().filter(|x| x.at == at) {
            (x.web, x.phase) = (None, Phase::Gone(why));
        }
    }

    pub fn live_again(&mut self) {
        if let Some(x) = self.covers.live.as_ref().filter(|x| x.once && x.web.is_some()) {
            let (task, at, url, size) = (x.task.clone(), x.at.clone(), x.url.clone(), x.size);
            return self.show_live(&task, &at, &url, size);
        }
        if let Some(x) = self.covers.live.as_mut().filter(|x| x.web.is_some()) {
            (x.web, x.phase, x.zoom.1) = (Some(Web::site(&x.from, x.size.0)), Phase::Opening, 0.0);
        }
    }

    /// The next of a desk, a tablet and a phone.
    pub fn live_size(&mut self) {
        if let Some(x) = &mut self.covers.live {
            x.size = match x.size {
                PHONE => DESK,
                TABLET => PHONE,
                _ => TABLET,
            };
        }
        // there, how wide a page is laid out is said once, as it opens
        if cfg!(target_os = "ios") {
            self.live_again();
        }
    }

    /// A page or a small app is running in `task`'s conversation, where the answer has it.
    #[must_use]
    pub fn runs_in(&self, task: &str) -> bool {
        self.covers.live.as_ref().is_some_and(|x| x.task == task) || self.mini.as_ref().is_some_and(|m| m.here && m.task == task)
    }

    /// Its page is drawn to fit `wide` points.
    pub fn fit_live(&mut self, wide: f32) {
        let waker = self.waker.clone();
        let Some(x) = &mut self.covers.live else { return };
        x.zoom.0 = wide / f32::from(x.size.0);
        if let Some(w) = waker {
            w();
        }
    }

    pub fn poll_live(&mut self) -> bool {
        let waker = self.waker.clone();
        let Some(x) = &mut self.covers.live else { return false };
        let Some(w) = &mut x.web else { return false };
        if let Err(e) = w.fill(waker) {
            (x.phase, x.web) = (Phase::Gone(e), None);
            return true;
        }
        let said = w.take();
        if (x.zoom.0 - x.zoom.1).abs() > 0.004 && w.there() {
            w.zoom(x.zoom.0);
            x.zoom.1 = x.zoom.0;
        }
        for m in &said {
            match s(m, "t") {
                "loaded" => x.phase = Phase::Up,
                "out" => self.visit = Some(s(m, "url").to_owned()),
                _ => {}
            }
        }
        !said.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::{DESK, PHONE, short, size};
    use serde_json::json;

    #[test]
    fn a_pages_size_is_a_device_or_its_own() {
        assert_eq!(size(&json!({ "device": "Mobile" })), PHONE);
        assert_eq!(size(&json!({ "device": "1280x720" })), (1280, 720));
        assert_eq!(size(&json!({ "size": "12 \u{d7} 99999" })), DESK);
        assert_eq!(size(&json!({})), DESK);
        assert_eq!(short("http://localhost:5173/"), "localhost:5173");
    }
}
