//! The pictures of the open task: read when they first come on screen, kept while the task is open.

use std::collections::BTreeMap;

use rune::image::{Image, ImageCache};
use serde_json::{Value, json};

use crate::state::App;

/// The most pixels a side is kept at. Rune holds 48 MB of pictures for one screen, and a screen that needs more draws
/// them in turns, for good: they flicker and the processor never rests. A side of 1,200 is 6 MB at most.
const SEEN: f32 = 1200.0;
/// My Stuff shows dozens at once, each no wider than a card.
const CARD: f32 = 480.0;
/// The one that's opened, alone.
const WHOLE: f32 = 2400.0;

fn whole(key: &str) -> String {
    format!("whole:{key}")
}

#[derive(Default)]
pub struct Pics {
    cache: Option<ImageCache>,
    by: BTreeMap<String, Pic>,
    /// the one to copy as soon as all of it is here
    copy: Option<String>,
    /// how wide and tall each picture seen is: the next time, its place is right before it's here
    pub shapes: BTreeMap<String, [u32; 2]>,
}

/// How many shapes are remembered.
const SHAPES: usize = 600;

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

    /// The opened one with all its pixels, once they're here.
    #[must_use]
    pub fn whole(&self, key: &str) -> Option<&Image> {
        match self.by.get(&whole(key)) {
            Some(Pic::Here(i)) if i.intrinsic_size().is_some() => Some(i),
            _ => None,
        }
    }

    /// What's known of a picture's shape.
    #[must_use]
    pub fn shape(&self, key: &str) -> Option<[u32; 2]> {
        self.shapes.get(key).copied()
    }

    fn shaped(&mut self, key: &str, two: [u32; 2]) {
        // the ones with the newest task's name sort last: the first to go is the oldest
        if self.shapes.len() >= SHAPES && !self.shapes.contains_key(key) {
            self.shapes.pop_first();
        }
        self.shapes.insert(key.to_owned(), two);
    }

    pub fn clear(&mut self) {
        self.by.clear();
        (self.cache, self.copy) = (None, None);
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

/// What a changed picture is kept under, as it was and as it is.
#[must_use]
pub fn changed(path: &str) -> [String; 2] {
    [format!("was:{path}"), format!("now:{path}")]
}

impl App {
    /// A changed picture came on screen in Review.
    pub fn want_changed(&mut self, path: &str) {
        let [was, now] = changed(path);
        if self.pics.by.contains_key(&now) {
            return;
        }
        self.pics.by.insert(was, Pic::Coming);
        self.pics.by.insert(now, Pic::Coming);
        self.read_changed(path);
    }

    fn read_changed(&mut self, path: &str) {
        let Some((dir, base)) = self.work() else { return };
        let (id, path) = (self.draft_key().to_owned(), path.to_owned());
        self.then(&id, "git.picture", json!({ "dir": dir, "base": base, "path": path }), move |s, r| {
            for (key, side) in changed(&path).iter().zip(["was", "now"]) {
                let pic = match &r {
                    Ok(v) => v.get(side).and_then(Value::as_str).and_then(crate::pins::from_base64).ok_or_else(String::new),
                    Err(e) => Err(e.clone()),
                };
                s.pic_came(key, pic);
            }
        });
    }

    /// The files were read again: the ones shown may be others by now. What's there stays until they come.
    pub fn pics_again(&mut self) {
        let shown: Vec<String> = self.pics.by.keys().filter_map(|k| k.strip_prefix("now:")).map(str::to_owned).collect();
        for path in shown {
            self.read_changed(&path);
        }
    }

    /// A picture came on screen: it's asked for once.
    pub fn want_pic(&mut self, key: &str) {
        if self.pics.by.contains_key(key) {
            return;
        }
        self.pics.by.insert(key.to_owned(), Pic::Coming);
        let task = self.draft_key().to_owned();
        self.on(&task).fetch(key.to_owned(), key.to_owned());
    }

    /// All the pixels of the one that's opened or copied; the one before it lets go of its own.
    pub fn want_whole(&mut self, key: &str) {
        let big = whole(key);
        if self.pics.by.contains_key(&big) {
            return;
        }
        self.pics.by.retain(|k, _| !k.starts_with("whole:"));
        self.pics.by.insert(big.clone(), Pic::Coming);
        let task = self.draft_key().to_owned();
        self.on(&task).fetch(key.to_owned(), big);
    }

    pub fn copy_pic(&mut self, key: &str) {
        self.want_whole(key);
        self.pics.copy = Some(key.to_owned());
    }

    /// Copies the picture that was asked for, once it's here.
    pub fn copy_due(&mut self, tx: &mut rune::Tx) {
        let Some(key) = self.pics.copy.as_deref() else { return };
        if let Some(i) = self.pics.whole(key) {
            tx.copy_image_then(i, |s: &mut Self, r, _| {
                s.say(if r.is_ok() { "Copied the picture" } else { "The picture couldn't be copied" }.to_owned());
            });
        } else if self
            .pics
            .by
            .get(&whole(key))
            .is_some_and(|p| matches!(p, Pic::Coming) || matches!(p, Pic::Here(i) if i.error().is_none()))
        {
            return;
        } else {
            self.say("The picture couldn't be copied".to_owned());
        }
        self.pics.copy = None;
    }

    pub fn pic_came(&mut self, key: &str, r: Result<Vec<u8>, String>) {
        // the task was left while it was on its way
        if !self.pics.by.contains_key(key) {
            return;
        }
        if let Some(two) = r.as_ref().ok().and_then(|b| wisp_runtime_api::shape::shape(b)).filter(|_| !key.starts_with("whole:")) {
            self.pics.shaped(key, two);
        }
        let Some(at) = self.pics.by.get_mut(key) else { return };
        let Some(waker) = self.waker.clone() else { return };
        let side = match self.page {
            _ if key.starts_with("whole:") => WHOLE,
            crate::state::Page::Stuff => CARD,
            _ => SEEN,
        };
        let cache = self.pics.cache.get_or_insert_with(|| ImageCache::new(waker));
        *at = match r {
            Ok(b) => Pic::Here(cache.load_scaled(b, side, 1.0)),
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
