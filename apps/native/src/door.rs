//! Where a page that a task's computer serves for itself (`http://localhost:5173/`) opens from here (ADR-0244). On that
//! computer it's as it is. Another computer's comes through a port of the one the app is on, and from a phone or a
//! browser that port, too, is somewhere else: through the tunnel over SSH, at the grid's own address through a grid.

use serde_json::{Value, json};

use crate::link::{For, Then};
use crate::state::App;

/// The page's way in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Way {
    /// opens it now: it may be good once
    pub url: String,
    /// its address without a path, for the pages it goes to after that
    pub base: String,
    /// a phone's web view keeps no sign-in for a page inside another: this one is shown as itself
    pub alone: bool,
}

/// `http://localhost:5173/a` is port 5173 and `/a`; a page of the web isn't one.
#[must_use]
pub fn own_page(url: &str) -> Option<(u16, String)> {
    let host = url.trim().split_once("://").filter(|(s, _)| matches!(*s, "http" | "https"))?.1;
    ["localhost:", "127.0.0.1:", "0.0.0.0:", "[::1]:", "[::]:"]
        .iter()
        .any(|h| host.starts_with(h))
        .then(|| crate::preview::address_in(url))?
}

/// `https://a.b:1/c?d` without what's after its host.
fn base_of(url: &str) -> String {
    url.split('/').take(3).collect::<Vec<_>>().join("/")
}

/// What a door found is, for a page at `path`. In a browser the grid signs the page in by itself, whenever it's asked
/// for (its address is in the browser's own reach), so no link that's good once is kept.
fn way(url: String, path: &str, once: bool, web: bool) -> Way {
    let base = base_of(&url);
    Way { url: if once && web { format!("{base}{path}") } else { url }, base, alone: once && !web }
}

impl App {
    /// Finds the way to a page `task`'s computer serves on `port`.
    pub fn way_to(&mut self, task: &str, port: u16, path: &str, then: impl FnOnce(&mut Self, Result<Way, String>) + Send + 'static) {
        let path = path.to_owned();
        let Some(m) = self.machine_of(task).map(str::to_owned) else { return self.way_home(port, path, then) };
        let came = Then::new(move |s: &mut Self, r: Result<Value, String>| {
            match r.map(|v| v.get("port").and_then(Value::as_u64).and_then(|p| u16::try_from(p).ok())) {
                Ok(Some(p)) => s.way_home(p, path, then),
                Ok(None) => then(s, Err("That computer can't show its pages here.".to_owned())),
                Err(e) => then(s, Err(e)),
            }
        });
        self.link.cmd("machines.forward", json!({ "id": m, "port": port }), For::Then(came));
    }

    /// The same for a port of the computer the app is on.
    fn way_home(&mut self, port: u16, path: String, then: impl FnOnce(&mut Self, Result<Way, String>) + Send + 'static) {
        self.door(&format!("http://localhost:{port}{path}"), move |s, r| {
            then(s, r.map(|d| way(d.url, &path, d.once, cfg!(target_arch = "wasm32"))));
        });
    }

    /// Opens an address in the browser: a page `task`'s computer serves for itself, by its way from here.
    pub fn go_out(&mut self, task: &str, url: &str) {
        let Some((port, path)) = own_page(url).filter(|_| !self.is_here(task)) else {
            self.visit = Some(url.to_owned());
            return;
        };
        self.say("Opening it".to_owned());
        self.way_to(task, port, &path, |s, r| match r {
            Ok(w) => {
                s.visit = Some(w.url);
                s.link.wake_ms(0);
            }
            Err(e) => s.say(e),
        });
    }
}

#[cfg(test)]
mod tests {
    use super::{own_page, way};

    #[test]
    fn only_a_computers_own_page_needs_a_way() {
        assert_eq!(own_page("http://localhost:5173/a?b=1"), Some((5173, "/a?b=1".to_owned())));
        assert_eq!(own_page("http://0.0.0.0:3000"), Some((3000, "/".to_owned())));
        for other in ["https://example.com/?to=http://localhost:3000/", "http://localhost.evil.test:80/", "localhost:3000", "mailto:a@b.c"]
        {
            assert_eq!(own_page(other), None, "{other}");
        }
    }

    #[test]
    fn a_browser_keeps_the_pages_address_and_a_phone_its_link() {
        let once = "https://p5173--studio--ada.grid.example/_grid/auth?t=wgt_1&r=%2Fa";
        let base = "https://p5173--studio--ada.grid.example";
        let w = way(once.to_owned(), "/a", true, true);
        assert_eq!((w.url.as_str(), w.base.as_str(), w.alone), (format!("{base}/a").as_str(), base, false));
        let w = way(once.to_owned(), "/a", true, false);
        assert_eq!((w.url.as_str(), w.base.as_str(), w.alone), (once, base, true));
        let w = way("http://localhost:5173/a".to_owned(), "/a", false, false);
        assert_eq!((w.url.as_str(), w.base.as_str(), w.alone), ("http://localhost:5173/a", "http://localhost:5173", false));
    }
}
