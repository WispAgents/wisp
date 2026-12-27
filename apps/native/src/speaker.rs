//! What an agent says on a call, on its way to the speaker (ADR-0242): sentences in line, held and let go without a
//! click, and word of which one is heard. Whatever plays it asks here for the next samples, at its own rate.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// How long the voice takes to fall silent or come back, in seconds: long enough not to click.
const FADE: f32 = 0.03;

/// Where the voice is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum At {
    /// sentence `n` begins to be heard
    Began(u32),
    /// it was heard to its end
    Played(u32),
}

struct Part {
    n: u32,
    pcm: Vec<f32>,
    at: usize,
    /// there's no more of its sentence
    last: bool,
}

struct Mix {
    /// samples a second of what's put in line
    rate: f32,
    parts: VecDeque<Part>,
    heard: u32,
    now: f32,
    next: f32,
    between: f32,
    gain: f32,
    held: bool,
    tell: Sender<At>,
}

#[derive(Clone)]
pub struct Speaker(Arc<(Mutex<Mix>, AtomicU32)>);

impl Speaker {
    #[must_use]
    pub fn new(tell: Sender<At>) -> Self {
        let mix = Mix { rate: 24_000.0, parts: VecDeque::new(), heard: 0, now: 0.0, next: 0.0, between: 0.0, gain: 1.0, held: false, tell };
        Self(Arc::new((Mutex::new(mix), AtomicU32::new(0))))
    }

    fn mix(&self) -> MutexGuard<'_, Mix> {
        self.0.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Someone still speaks into it: whoever plays it isn't the only one that holds it.
    #[cfg(not(target_arch = "wasm32"))]
    #[must_use]
    pub fn shared(&self) -> bool {
        Arc::strong_count(&self.0) > 1
    }

    /// One and the same.
    #[must_use]
    pub fn same(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }

    /// The voice's own rate, said once it's ready.
    pub fn rate(&self, rate: u32) {
        #[allow(clippy::cast_precision_loss)]
        let r = rate.max(1) as f32;
        self.mix().rate = r;
    }

    /// The next piece of sentence `n`.
    pub fn say(&self, n: u32, pcm: Vec<f32>, last: bool) {
        self.mix().parts.push_back(Part { n, pcm, at: 0, last });
    }

    /// Stays where it is, or goes on from there.
    pub fn hold(&self, on: bool) {
        self.mix().held = on;
    }

    /// Drops all that wasn't heard. The word being said fades out rather than breaking off.
    pub fn hush(&self) {
        let mut m = self.mix();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let most = (m.rate * FADE) as usize;
        let mut end = Vec::new();
        if m.gain > 0.0 {
            while end.len() < most
                && let Some(x) = m.take(false)
            {
                end.push(x);
            }
        }
        m.parts.clear();
        #[allow(clippy::cast_precision_loss)]
        let step = 1.0 / end.len().max(1) as f32;
        let mut left = m.gain;
        for x in &mut end {
            left = (left - step).max(0.0);
            *x *= left;
        }
        (m.held, m.gain, m.heard) = (false, 1.0, 0);
        if !end.is_empty() {
            m.parts.push_back(Part { n: 0, pcm: end, at: 0, last: false });
        }
    }

    /// What to play now, one channel at `rate`: silence when there's nothing to say.
    pub fn fill(&self, rate: f32, out: &mut [f32]) {
        let mut m = self.mix();
        let step = m.rate / rate.max(1.0);
        let fade = 1.0 / (rate * FADE).max(1.0);
        let mut most = 0.0_f32;
        for o in out.iter_mut() {
            m.gain = if m.held { (m.gain - fade).max(0.0) } else { (m.gain + fade).min(1.0) };
            if m.held && m.gain <= 0.0 {
                *o = 0.0;
                continue;
            }
            m.between += step;
            while m.between >= 1.0 {
                m.between -= 1.0;
                m.now = m.next;
                m.next = m.take(true).unwrap_or(0.0);
            }
            *o = (m.now + (m.next - m.now) * m.between) * m.gain;
            most = most.max(o.abs());
        }
        drop(m);
        // falls slower than it rises, as an eye likes it
        let was = f32::from_bits(self.0.1.load(Relaxed));
        self.0.1.store(most.max(was * 0.7).to_bits(), Relaxed);
    }

    /// How loud it is now, 0 to 1.
    #[must_use]
    pub fn loud(&self) -> f32 {
        f32::from_bits(self.0.1.load(Relaxed)).sqrt().min(1.0)
    }
}

impl Mix {
    /// The next sample in line; `tells` whose it is as it begins and ends.
    fn take(&mut self, tells: bool) -> Option<f32> {
        loop {
            let p = self.parts.front_mut()?;
            if tells && p.n != 0 && self.heard != p.n && !p.pcm.is_empty() {
                self.heard = p.n;
                let _ = self.tell.send(At::Began(p.n));
            }
            if let Some(x) = p.pcm.get(p.at) {
                p.at += 1;
                return Some(*x);
            }
            if tells && p.last {
                let _ = self.tell.send(At::Played(p.n));
            }
            self.parts.pop_front();
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, channel};

    use super::{At, Speaker};

    fn made() -> (Speaker, Receiver<At>) {
        let (tx, rx) = channel();
        (Speaker::new(tx), rx)
    }

    fn play(s: &Speaker, n: usize) -> Vec<f32> {
        let mut out = vec![0.0; n];
        for part in out.chunks_mut(480) {
            s.fill(48_000.0, part);
        }
        out
    }

    fn steepest(x: &[f32]) -> f32 {
        x.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f32::max)
    }

    #[test]
    fn a_sentence_in_pieces_is_one_sound_and_says_when_it_begins_and_ends() {
        let (s, rx) = made();
        let wave: Vec<f32> = (0..2_400_i16).map(|i| (f32::from(i) * 0.05).sin() * 0.5).collect();
        for part in wave.chunks(700) {
            s.say(1, part.to_vec(), false);
        }
        assert!(rx.try_recv().is_err(), "nothing is heard yet");
        s.say(1, Vec::new(), true);
        s.say(2, vec![0.1; 24], true);
        let out = play(&s, 4_800 + 480);
        assert!(steepest(&out[..4_700]) < 0.03, "no seams");
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [At::Began(1), At::Played(1), At::Began(2), At::Played(2)]);
        assert!(play(&s, 960).iter().all(|x| *x == 0.0), "then it's quiet");
    }

    #[test]
    fn it_holds_and_goes_on_from_there_without_a_click() {
        let (s, _rx) = made();
        s.say(1, vec![0.5; 24_000], true);
        play(&s, 960);
        s.hold(true);
        let a = play(&s, 4_800);
        assert!(steepest(&a) < 0.01);
        assert!(a[2_400..].iter().all(|x| *x == 0.0));
        s.hold(false);
        // a second of it, less what was heard: nothing was lost while it was held
        let b = play(&s, 48_000);
        let heard = b.iter().filter(|x| **x > 0.0).count();
        assert!((43_000..46_000).contains(&heard), "{heard}");
        assert!(steepest(&b[..40_000]) < 0.01);
    }

    #[test]
    fn hushed_it_fades_and_none_of_the_rest_is_heard_or_told() {
        let (s, rx) = made();
        s.say(1, vec![0.5; 24_000], true);
        s.say(2, vec![0.5; 24_000], true);
        play(&s, 960);
        s.hush();
        s.say(3, vec![0.2; 2_400], true);
        let out = play(&s, 9_600);
        assert!(steepest(&out[..1_300]) < 0.02);
        assert!(out[1_600..].iter().all(|x| *x <= 0.201), "the next sentence, not the old one");
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [At::Began(1), At::Began(3), At::Played(3)]);
        // held, then dropped: what was silent stays silent
        s.say(4, vec![0.5; 24_000], true);
        play(&s, 960);
        s.hold(true);
        play(&s, 4_800);
        s.hush();
        assert!(play(&s, 4_800).iter().all(|x| x.abs() < 0.51));
        assert!(play(&s, 960).iter().all(|x| *x == 0.0));
    }
}
