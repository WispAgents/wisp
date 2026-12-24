//! The videos of the open page: opened when they first come on screen, played where they stand, gone with the page. In My
//! Stuff one stands as a picture from a little way in, and plays large over the page.

use std::collections::BTreeMap;

use rune::{Player, PlayerState};

use crate::state::App;

/// How often its time moves while one plays.
const BEAT: u64 = 250;

#[derive(Default)]
pub struct Films {
    by: BTreeMap<String, Player>,
    /// the ones that are only a picture yet, and whether they've gone to it: a film's first frame is mostly black
    stills: BTreeMap<String, bool>,
    /// the clock is already set for the next beat
    beats: Option<crate::sys::Instant>,
}

impl Films {
    #[must_use]
    pub fn get(&self, url: &str) -> Option<&Player> {
        self.by.get(url)
    }

    pub fn clear(&mut self) {
        self.by.clear();
        self.stills.clear();
        self.beats = None;
    }
}

impl App {
    /// Opens one that came on screen: its first picture shows, nothing plays by itself.
    pub fn want_film(&mut self, url: &str) {
        if self.films.by.contains_key(url) {
            return;
        }
        let p = Player::url(url);
        if let Some(w) = self.waker.clone() {
            p.set_waker(w);
        }
        p.preload();
        self.films.by.insert(url.to_owned(), p);
    }

    /// The same for a video that is a picture among others: gone again once it's scrolled away, so a long list never
    /// holds more of them than the window shows.
    pub fn still_film(&mut self, url: &str, seen: bool) {
        if seen {
            self.want_film(url);
            self.films.stills.entry(url.to_owned()).or_insert(false);
        } else if self.watching.as_ref().is_none_or(|w| w.0 != url) {
            self.films.by.remove(url);
            self.films.stills.remove(url);
        }
    }

    /// Goes to the picture that stands for it, as soon as its length is known.
    fn stills_due(&mut self) {
        for (url, gone_to) in self.films.stills.iter_mut().filter(|x| !*x.1) {
            if let Some((p, all)) = self.films.by.get(url).and_then(|p| Some((p, p.duration()?))) {
                p.seek_fast(still_at(all));
                *gone_to = true;
            }
        }
    }

    /// Plays one over the page: from its start, or from where it was when it already played in its place.
    pub fn watch_film(&mut self, url: &str, name: &str) {
        self.want_film(url);
        self.watching = Some((url.to_owned(), name.to_owned()));
        let Some(p) = self.films.by.get(url).cloned() else { return };
        if self.films.stills.contains_key(url) {
            p.seek(0.0);
            // it stays where it plays now: a length that comes late mustn't move it
            self.films.stills.insert(url.to_owned(), true);
        }
        if !p.is_playing() {
            self.play_film(url);
        }
    }

    /// The one over the page, by the space bar.
    pub fn play_watched(&mut self) -> bool {
        if let Some((url, _)) = self.watching.clone() {
            self.play_film(&url);
        }
        true
    }

    pub fn end_watching(&mut self) {
        let Some((url, _)) = self.watching.take() else { return };
        if let Some(p) = self.films.by.get(&url) {
            p.pause();
        }
        if let Some(gone_to) = self.films.stills.get_mut(&url) {
            *gone_to = false;
            self.stills_due();
        }
    }

    /// Plays or pauses it. One plays at a time, and you hear it: you asked for it.
    pub fn play_film(&mut self, url: &str) {
        let Some(p) = self.films.by.get(url).cloned() else { return self.want_film(url) };
        if p.is_playing() {
            return p.pause();
        }
        for (_, other) in self.films.by.iter().filter(|(k, _)| *k != url) {
            other.pause();
        }
        p.set_muted(false);
        p.play();
        self.films.beats = None;
        self.film_beat();
    }

    pub fn seek_film(&mut self, url: &str, part: f32) {
        if let Some((p, all)) = self.films.by.get(url).and_then(|p| Some((p, p.duration()?))) {
            p.seek(all * f64::from(part.clamp(0.0, 1.0)));
        }
    }

    /// While one plays, its time is drawn again every quarter of a second.
    pub fn film_beat(&mut self) -> bool {
        self.stills_due();
        if !self.films.by.values().any(Player::is_playing) {
            return self.films.beats.take().is_some();
        }
        let rest = std::time::Duration::from_millis(BEAT);
        if self.films.beats.is_some_and(|t| t.elapsed() < rest) {
            return false;
        }
        self.films.beats = Some(crate::sys::Instant::now());
        self.link.wake_ms(BEAT + 5);
        true
    }
}

/// Where in a video the picture that stands for it is.
fn still_at(all: f64) -> f64 {
    (all * 0.1).min(6.0)
}

/// Why it can't be shown, when it can't.
#[must_use]
pub fn wrong(p: &Player) -> bool {
    matches!(p.state(), PlayerState::Failed(_))
}

/// 75.4 seconds as "1:15".
#[must_use]
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // whole seconds of a video
pub fn time(secs: f64) -> String {
    let n = secs.max(0.0) as u64;
    if n >= 3600 { format!("{}:{:02}:{:02}", n / 3600, n / 60 % 60, n % 60) } else { format!("{}:{:02}", n / 60, n % 60) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_video_is_pictured_a_little_way_in() {
        assert_eq!([0.0, 20.0, 3600.0].map(super::still_at), [0.0, 2.0, 6.0]);
    }

    #[test]
    fn a_time_reads_as_on_a_player() {
        assert_eq!([0.0, 9.9, 75.4, 3725.0, -1.0].map(super::time), ["0:00", "0:09", "1:15", "1:02:05", "0:00"]);
    }
}
