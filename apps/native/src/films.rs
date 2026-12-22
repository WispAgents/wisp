//! The videos of the open task: opened when they first come on screen, played where they stand, gone with the page.

use std::collections::BTreeMap;

use rune::{Player, PlayerState};

use crate::state::App;

/// How often its time moves while one plays.
const BEAT: u64 = 250;

#[derive(Default)]
pub struct Films {
    by: BTreeMap<String, Player>,
    /// the clock is already set for the next beat
    beats: Option<std::time::Instant>,
}

impl Films {
    #[must_use]
    pub fn get(&self, url: &str) -> Option<&Player> {
        self.by.get(url)
    }

    pub fn clear(&mut self) {
        self.by.clear();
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
        if !self.films.by.values().any(Player::is_playing) {
            return self.films.beats.take().is_some();
        }
        let rest = std::time::Duration::from_millis(BEAT);
        if self.films.beats.is_some_and(|t| t.elapsed() < rest) {
            return false;
        }
        self.films.beats = Some(std::time::Instant::now());
        self.link.wake_ms(BEAT + 5);
        true
    }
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
    fn a_time_reads_as_on_a_player() {
        assert_eq!([0.0, 9.9, 75.4, 3725.0, -1.0].map(super::time), ["0:00", "0:09", "1:15", "1:02:05", "0:00"]);
    }
}
