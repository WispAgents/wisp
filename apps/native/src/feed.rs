//! A phone's live screen on its way to the page that shows it: read here, handed over when the page asks for more. A
//! picture nobody asked for yet is replaced by the newer one, so a slow page is late by one picture and never more.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use wisp_devices_core::mjpeg::Reader;

use crate::net::{self, Ask, Piece};

/// Video that waits longer than this has nobody looking: it starts over instead.
const MUCH: usize = 8 * 1024 * 1024;

type Answer = Box<dyn FnOnce(Vec<u8>) + Send>;

#[derive(Default)]
struct Pour {
    waits: Vec<u8>,
    asked: Option<Answer>,
    over: Option<String>,
}

/// One stream; dropping it ends the reading.
pub struct Feed {
    pour: Arc<Mutex<Pour>>,
    stop: Arc<AtomicBool>,
}

impl Drop for Feed {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // a page still waiting is let go
        let asked = self.pour.lock().unwrap_or_else(PoisonError::into_inner).asked.take();
        if let Some(a) = asked {
            a(Vec::new());
        }
    }
}

fn give(pour: &Mutex<Pour>, bytes: Vec<u8>, whole: bool) -> bool {
    let mut p = pour.lock().unwrap_or_else(PoisonError::into_inner);
    if whole || p.waits.is_empty() {
        p.waits = bytes;
    } else {
        p.waits.extend_from_slice(&bytes);
    }
    let much = p.waits.len() > MUCH && !whole;
    if let Some(a) = p.asked.take() {
        let b = std::mem::take(&mut p.waits);
        drop(p);
        a(b);
    }
    !much
}

/// What came of it, handed over: of pictures the newest whole one. False once nobody takes it.
fn pour(parts: &mut Reader, b: &[u8], pictures: bool, to: &Mutex<Pour>) -> bool {
    if pictures { parts.feed(b).pop().is_none_or(|f| give(to, f, true)) } else { give(to, b.to_vec(), false) }
}

impl Feed {
    /// Reads the stream at `url` until this is dropped; `done` is told when it ends by itself.
    pub fn open(url: String, pictures: bool, done: impl Fn() + Send + 'static) -> Self {
        let me = Self { pour: Arc::default(), stop: Arc::default() };
        let (to, stop) = (me.pour.clone(), me.stop.clone());
        let (mut parts, mut why) = (Reader::default(), "The screen can't be reached.".to_owned());
        net::stream(Ask::get(url), move |p| match p {
            Piece::Began(200) => {
                why.clear();
                true
            }
            Piece::Began(s) => {
                why = format!("The screen answered {s}.");
                false
            }
            Piece::Bytes(b) => {
                if stop.load(Ordering::Relaxed) {
                    return false;
                }
                let fine = pour(&mut parts, b, pictures, &to);
                if !fine {
                    to.lock().unwrap_or_else(PoisonError::into_inner).over = Some("The screen fell behind.".to_owned());
                    done();
                }
                fine
            }
            Piece::Ended => {
                if !stop.load(Ordering::Relaxed) {
                    to.lock().unwrap_or_else(PoisonError::into_inner).over = Some(std::mem::take(&mut why));
                    done();
                }
                false
            }
        });
        me
    }

    /// Why it ended, once.
    #[must_use]
    pub fn over(&self) -> Option<String> {
        self.pour.lock().unwrap_or_else(PoisonError::into_inner).over.take()
    }

    /// What the page asks with: it's answered as soon as there's something.
    #[must_use]
    pub fn tap(&self) -> Tap {
        Tap(self.pour.clone())
    }
}

#[derive(Clone)]
pub struct Tap(Arc<Mutex<Pour>>);

impl Tap {
    pub fn next(&self, a: Answer) {
        let mut p = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if p.waits.is_empty() {
            let was = p.asked.replace(a);
            drop(p);
            if let Some(w) = was {
                w(Vec::new());
            }
        } else {
            let b = std::mem::take(&mut p.waits);
            drop(p);
            a(b);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;

    use wisp_devices_core::mjpeg::part;

    use super::*;

    fn read(bytes: &[u8], pictures: bool, taps: usize) -> Vec<Vec<u8>> {
        let to = Arc::new(Mutex::new(Pour::default()));
        let (tx, rx) = channel();
        pour(&mut Reader::default(), bytes, pictures, &to);
        for _ in 0..taps {
            let tx = tx.clone();
            Tap(to.clone()).next(Box::new(move |b| tx.send(b).unwrap_or_default()));
        }
        drop(tx);
        rx.try_iter().collect()
    }

    #[test]
    fn a_page_gets_the_newest_picture_whole_and_waits_for_the_next() {
        let two = [part(b"one"), part(b"two")].concat();
        // the second ask waits: nothing came after
        assert_eq!(read(&two, true, 2), [b"two".to_vec()]);
    }

    #[test]
    fn video_comes_whole_and_in_order() {
        assert_eq!(read(b"abcdef", false, 1), [b"abcdef".to_vec()]);
    }
}
