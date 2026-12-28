//! Where a link in an answer goes: a task opens here, a file of the task's folder opens in Review, the rest is for the
//! browser.

use rune::Tx;
use wisp_view::model::s;

use crate::state::{App, Page};

#[derive(Debug, PartialEq, Eq)]
enum Goes {
    Task(String),
    File(String, usize),
    Web(String),
    Nowhere,
}

fn goes(url: &str, cwd: &str, known: impl Fn(&str) -> bool) -> Goes {
    if let Some((_, id)) = url.split_once("/#/s/") {
        let id = id.split(['?', '/']).next().unwrap_or_default();
        if known(id) {
            return Goes::Task(id.to_owned());
        }
    }
    let path = url.strip_prefix("file://").unwrap_or(url);
    if path.contains("://") || path.starts_with("mailto:") {
        return Goes::Web(url.to_owned());
    }
    // `src/a.rs:12`, `src/a.rs:12:3`, `src/a.rs#L12`
    let (path, line) = path.split_once("#L").or_else(|| path.split_once(':')).unwrap_or((path, ""));
    let line = line.chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0);
    let path = match path.strip_prefix(cwd).filter(|p| !cwd.is_empty() && p.starts_with('/')) {
        Some(p) => p.trim_start_matches('/'),
        None => path.trim_start_matches("./"),
    };
    // a heading of its own words, or a file that isn't the task's
    if path.is_empty() || path.starts_with(['#', '/', '~']) || path.starts_with("../") {
        return Goes::Nowhere;
    }
    Goes::File(path.to_owned(), line)
}

impl App {
    /// A path an answer names, within the task's folder. None: it's outside it.
    #[must_use]
    pub fn in_folder(&self, path: &str) -> Option<String> {
        let cwd = self.task(self.draft_key()).map_or("", |t| s(t, "cwd"));
        match goes(path, cwd, |_| false) {
            Goes::File(path, _) => Some(path),
            _ => None,
        }
    }

    /// Links to a page of the task's own computer, pressed in a browser: it would have looked for them on its own.
    #[cfg(target_arch = "wasm32")]
    pub fn poll_own_pages(&mut self) {
        let id = self.draft_key().to_owned();
        for url in crate::frame::own_pages_pressed(self.waker.as_ref()) {
            self.go_out(&id, &url);
        }
    }

    /// A link in what a plugin drew: a task you have opens, a page on the web is asked about first, and nothing else goes.
    pub fn follow_piece(&mut self, url: &str) {
        match goes(url, "", |id| self.task(id).is_some()) {
            Goes::Task(id) => self.go(Page::Task(id)),
            Goes::Web(url) if ["https://", "http://", "mailto:"].iter().any(|w| url.starts_with(w)) => self.leave_for(&url),
            _ => {}
        }
    }

    pub fn follow_url(&mut self, url: &str, tx: &mut Tx) {
        let cwd = self.task(self.draft_key()).map_or("", |t| s(t, "cwd")).to_owned();
        match goes(url, &cwd, |id| self.task(id).is_some()) {
            Goes::Task(id) => self.go(Page::Task(id)),
            Goes::File(path, line) => self.open_named(&path, line, None),
            // the task's own computer serves it, and that isn't this one
            Goes::Web(url) if crate::door::own_page(&url).is_some() => {
                let id = self.draft_key().to_owned();
                self.go_out(&id, &url);
            }
            Goes::Web(url) => {
                if tx.open_url(&url).is_err() {
                    self.say("That link can't be opened".to_owned());
                }
            }
            Goes::Nowhere if url.starts_with('#') => {}
            Goes::Nowhere => self.say("That file is outside this task's folder".to_owned()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Goes, goes};

    #[test]
    fn each_link_goes_where_it_belongs() {
        let at = |u: &str| goes(u, "/w/app", |id| id == "abc");
        let file = |p: &str, n| Goes::File(p.to_owned(), n);
        assert_eq!(at("http://127.0.0.1:4477/#/s/abc"), Goes::Task("abc".to_owned()));
        assert_eq!(at("http://127.0.0.1:4477/#/s/nope"), Goes::Web("http://127.0.0.1:4477/#/s/nope".to_owned()));
        assert_eq!(at("https://a.dev/x#L3"), Goes::Web("https://a.dev/x#L3".to_owned()));
        assert_eq!(at("src/a.rs:12"), file("src/a.rs", 12));
        assert_eq!(at("./src/a.rs#L7"), file("src/a.rs", 7));
        assert_eq!(at("/w/app/src/a.rs:12:3"), file("src/a.rs", 12));
        assert_eq!(at("file:///w/app/b.md"), file("b.md", 0));
        assert_eq!(at("/w/apple/b.md"), Goes::Nowhere);
        assert_eq!(at("../x.md"), Goes::Nowhere);
        assert_eq!(at("#why"), Goes::Nowhere);
    }
}
