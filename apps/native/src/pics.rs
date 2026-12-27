//! The pictures of the open task: read when they first come on screen, kept while the task is open.

use std::collections::BTreeMap;

use rune::image::{Image, ImageCache, ImageLimits};
use serde_json::{Value, json};

use crate::state::App;

/// The most pixels a side is kept at. Rune holds 48 MB of pictures for one screen, and a screen that needs more draws
/// them in turns, for good: they flicker and the processor never rests. A side of 1,200 is 6 MB at most.
const SEEN: f32 = 1200.0;
/// My Stuff shows dozens at once, each no wider than a card.
const CARD: f32 = 480.0;
/// The one that's opened, alone: this many pixels each way, however they're shared between its sides.
const WHOLE: f32 = 2400.0;
/// The longest side a picture can be drawn with.
const LONGEST: f32 = 8192.0;
/// A moving picture whose frames take more than this together has them read as they're shown, not kept.
const MOVING: u64 = 4 * 1024 * 1024;

/// The longest side the opened one is kept at: a long page has few pixels across, and keeps them all.
#[allow(clippy::cast_precision_loss)] // a picture's sides
fn opened([w, h]: [u32; 2]) -> f32 {
    let (long, short) = (w.max(h).max(1) as f32, w.min(h).max(1) as f32);
    (WHOLE * (long / short).sqrt()).min(LONGEST)
}

fn whole(key: &str) -> String {
    format!("whole:{key}")
}

#[derive(Default)]
pub struct Pics {
    cache: Option<ImageCache>,
    by: BTreeMap<String, Pic>,
    /// here, and still being read by the decoder
    raw: Vec<Image>,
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

    /// Whether one was read since the last time: its shape is known now, and the opened one can take its small one's place.
    pub fn read(&mut self) -> bool {
        let was = self.raw.len();
        self.raw.retain(|i| !i.is_ready());
        self.raw.len() != was
    }

    pub fn clear(&mut self) {
        self.by.clear();
        self.raw.clear();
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
pub fn changed(task: &str, path: &str) -> [String; 2] {
    [format!("was:{task}:{path}"), format!("now:{task}:{path}")]
}

/// One side of a changed picture, as git gave both.
fn side_of(v: &Value, side: &str) -> Result<Vec<u8>, String> {
    v.get(side).and_then(Value::as_str).and_then(crate::pins::from_base64).ok_or_else(String::new)
}

impl App {
    /// A changed picture came on screen in Review.
    pub fn want_changed(&mut self, task: &str, path: &str) {
        let [was, now] = changed(task, path);
        if self.pics.by.contains_key(&now) {
            return;
        }
        self.pics.by.insert(was, Pic::Coming);
        self.pics.by.insert(now, Pic::Coming);
        self.read_changed(task, path);
    }

    fn read_changed(&mut self, task: &str, path: &str) {
        let Some((dir, base)) = self.seen(task).work() else { return };
        let (id, path) = (task.to_owned(), path.to_owned());
        let of = id.clone();
        self.then(&id, "git.picture", json!({ "dir": dir, "base": base, "path": path }), move |s, r| {
            for (key, side) in changed(&of, &path).iter().zip(["was", "now"]) {
                let pic = match &r {
                    Ok(v) => side_of(v, side),
                    Err(e) => Err(e.clone()),
                };
                s.pic_came(key, pic);
            }
        });
    }

    /// The files were read again: the ones shown may be others by now. What's there stays until they come.
    pub fn pics_again(&mut self) {
        let (task, [_, now]) = (self.draft_key().to_owned(), changed(self.draft_key(), ""));
        let shown: Vec<String> = self.pics.by.keys().filter_map(|k| k.strip_prefix(now.as_str())).map(str::to_owned).collect();
        for path in shown {
            self.read_changed(&task, &path);
        }
    }

    /// The wisp that has a picture: the page's, but one put on a call is the call's.
    fn keeper(&self, key: &str) -> &crate::link::Link {
        let id = key.strip_prefix("/api/uploads/");
        let call = self.calls_on().find(|c| c.files.iter().any(|f| Some(f.id.as_str()) == id));
        call.map_or_else(|| self.on(self.draft_key()), |c| &c.link)
    }

    /// A picture came on screen: it's asked for once.
    pub fn want_pic(&mut self, key: &str) {
        if self.pics.by.contains_key(key) {
            return;
        }
        self.pics.by.insert(key.to_owned(), Pic::Coming);
        self.keeper(key).fetch(key.to_owned(), key.to_owned());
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
        // one that changed is read from git, not from an address
        if let Some((side, path)) = key.split_once(':').filter(|x| matches!(x.0, "was" | "now")) {
            let Some((dir, base)) = self.work() else { return };
            let side = side.to_owned();
            self.then(&task, "git.picture", json!({ "dir": dir, "base": base, "path": path }), move |s, r| {
                s.pic_came(&big, r.and_then(|v| side_of(&v, &side)));
            });
            return;
        }
        self.keeper(key).fetch(key.to_owned(), big);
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
        let shape = r.as_ref().ok().and_then(|b| wisp_runtime_api::shape::shape(b));
        if let Some(two) = shape.filter(|_| !key.starts_with("whole:")) {
            self.pics.shaped(key, two);
        }
        let Some(at) = self.pics.by.get_mut(key) else { return };
        let Some(waker) = self.waker.clone() else { return };
        let side = match self.page {
            _ if key.starts_with("whole:") => shape.map_or(WHOLE, opened),
            crate::state::Page::Stuff => CARD,
            _ => SEEN,
        };
        let cache = self.pics.cache.get_or_insert_with(|| ImageCache::new(waker));
        *at = match r {
            Ok(b) => {
                let i = cache.load_scaled_with_limits(b, side, 1.0, ImageLimits::new().with_stream_animations_over(MOVING));
                self.pics.raw.push(i.clone());
                Pic::Here(i)
            }
            Err(e) => Pic::Gone(e),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::{App, Pic, file_of, opened};

    /// One dot, red then blue, a tenth of a second each.
    const GIF: &[u8] = b"GIF89a\x01\0\x01\0\x80\0\0\xff\0\0\0\0\xff\
        \x21\xff\x0bNETSCAPE2.0\x03\x01\0\0\0\
        \x21\xf9\x04\0\x0a\0\0\0\x2c\0\0\0\0\x01\0\x01\0\0\x02\x02\x44\x01\0\
        \x21\xf9\x04\0\x0a\0\0\0\x2c\0\0\0\0\x01\0\x01\0\0\x02\x02\x4c\x01\0\x3b";

    #[test]
    fn a_gif_moves_small_and_opened() {
        let mut a = App::with(crate::link::Link::offline());
        a.waker = Some(std::sync::Arc::new(|| {}));
        for key in ["p", "whole:p"] {
            a.pics.by.insert(key.to_owned(), Pic::Coming);
            a.pic_came(key, Ok(GIF.to_vec()));
            let Some(Pic::Here(i)) = a.pics.get(key) else { panic!("{key} isn't here") };
            assert_eq!(i.wait(), Ok([1, 1]));
            assert_eq!(i.frame_count(), 2, "{key}");
        }
    }

    #[test]
    fn a_long_page_opens_with_the_pixels_it_has_across() {
        assert!((opened([1000, 1000]) - 2400.0).abs() < 0.1);
        // 1,000 by 10,000: 759 across instead of 240
        assert!((opened([1000, 10_000]) - 7589.5).abs() < 1.0);
        assert!((opened([100, 90_000]) - 8192.0).abs() < 0.1);
    }

    #[test]
    fn a_path_is_read_from_its_task_and_a_link_from_the_web() {
        assert_eq!(file_of("t1", "/tmp/a b&c.png"), "/api/sessions/t1/file?path=/tmp/a%20b%26c.png");
        assert_eq!(file_of("t1", "https://x.dev/a.png"), "https://x.dev/a.png");
    }
}
