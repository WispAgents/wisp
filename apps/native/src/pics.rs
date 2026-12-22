//! The pictures of the open task: read when they first come on screen, kept while the task is open.

use std::collections::BTreeMap;

use rune::image::{Image, ImageCache};

use crate::state::App;

/// The most a picture's side is kept at: twice the widest it's shown in a window.
const SIDE: f32 = 1200.0;

#[derive(Default)]
pub struct Pics {
    cache: Option<ImageCache>,
    by: BTreeMap<String, Pic>,
}

pub enum Pic {
    Coming,
    Here(Image),
    Gone(String),
}

impl Pics {
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Pic> {
        self.by.get(key)
    }

    pub fn clear(&mut self) {
        self.by.clear();
        self.cache = None;
    }
}

/// An address with what can't stand in one written out; its slashes stay.
pub fn encoded(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~/".contains(&b) {
            out.push(char::from(b));
        } else {
            out.push('%');
            for d in [b >> 4, b & 15] {
                out.push(char::from_digit(u32::from(d), 16).unwrap_or('0').to_ascii_uppercase());
            }
        }
    }
    out
}

/// Where a file an answer names is read from: the task's own computer, or the web when it's a link.
#[must_use]
pub fn file_of(task: &str, path: &str) -> String {
    if path.starts_with("http://") || path.starts_with("https://") {
        path.to_owned()
    } else {
        format!("/api/sessions/{task}/file?path={}", encoded(path))
    }
}

impl App {
    /// A picture came on screen: it's asked for once.
    pub fn want_pic(&mut self, key: &str) {
        if self.pics.by.contains_key(key) {
            return;
        }
        self.pics.by.insert(key.to_owned(), Pic::Coming);
        let task = self.draft_key().to_owned();
        self.on(&task).fetch(key.to_owned(), key.to_owned());
    }

    pub fn pic_came(&mut self, key: &str, r: Result<Vec<u8>, String>) {
        // the task was left while it was on its way
        let Some(at) = self.pics.by.get_mut(key) else { return };
        let Some(waker) = self.waker.clone() else { return };
        let cache = self.pics.cache.get_or_insert_with(|| ImageCache::new(waker));
        *at = match r {
            Ok(b) => Pic::Here(cache.load_scaled(b, SIDE, 2.0)),
            Err(e) => Pic::Gone(e),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::file_of;

    #[test]
    fn a_path_is_read_from_its_task_and_a_link_from_the_web() {
        assert_eq!(file_of("t1", "/tmp/a b&c.png"), "/api/sessions/t1/file?path=/tmp/a%20b%26c.png");
        assert_eq!(file_of("t1", "https://x.dev/a.png"), "https://x.dev/a.png");
    }
}
