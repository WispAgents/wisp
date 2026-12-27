//! The voice of an agent on a call: hearing one before it's picked, and picking it, in a call too (ADR-0271).

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::mpsc::{Receiver, channel};

use serde_json::{Value, json};
use wisp_call_api::{VOICE, Voice, voice_of};
use wisp_view::model::s;

use crate::link::{For, Link, News, Then};
use crate::speaker::{At, Speaker};
use crate::state::App;

/// How often it looks whether the sample is over, in ms.
const BEAT: u64 = 50;
/// The number of the sample's only sentence.
const ONE: u32 = 1;

/// A voice being heard, with no call on.
pub struct Trying {
    pub voice: String,
    /// its sound is here
    pub plays: bool,
    speaker: Speaker,
    stop: Arc<AtomicBool>,
}

impl Drop for Trying {
    fn drop(&mut self) {
        self.speaker.hush();
        self.stop.store(true, Relaxed);
    }
}

/// How it's said in a list.
#[must_use]
pub fn name(v: &Voice) -> String {
    format!("{}, {}", v.name, v.sounds)
}

/// Every voice, by its id.
#[must_use]
pub fn all() -> Vec<(String, String)> {
    wisp_call_api::VOICES.iter().map(|v| (v.id.to_owned(), name(v))).collect()
}

/// Plays until told not to, or the sample is over.
struct Plays {
    link: Link,
    at: Receiver<At>,
    stop: Arc<AtomicBool>,
}

impl Plays {
    fn over(&self) -> bool {
        self.stop.load(Relaxed) || self.at.try_iter().any(|a| a == At::Played(ONE))
    }

    /// Word of its end, or of why there's no sound. One that was stopped was told by who stopped it.
    fn end(&self, why: Result<(), String>) {
        let stop = self.stop.clone();
        let then = Then::new(move |a: &mut App, r| {
            if stop.load(Relaxed) {
                return;
            }
            a.sampling = None;
            if let Err(e) = r {
                a.say(e);
            }
        });
        self.link.tell(News::Answer(For::Then(then), why.map(|()| Value::Null)));
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn run(self, from: Speaker) {
        crate::net::apart(move || {
            let held = match crate::duplex::play(from) {
                Ok(h) => h,
                Err(e) => return self.end(Err(e)),
            };
            while !self.over() {
                std::thread::sleep(std::time::Duration::from_millis(BEAT));
            }
            // what the device already has is heard out
            std::thread::sleep(std::time::Duration::from_millis(4 * BEAT));
            drop(held);
            self.end(Ok(()));
        });
    }

    #[cfg(target_arch = "wasm32")]
    fn run(self, from: Speaker) {
        match crate::mic::play(from) {
            Ok(held) => self.turn(held),
            Err(e) => self.end(Err(e)),
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn turn(self, held: crate::mic::Plays) {
        if self.over() {
            crate::net::later(4 * BEAT, move || {
                drop(held);
                self.end(Ok(()));
            });
        } else {
            crate::net::later(BEAT, move || self.turn(held));
        }
    }
}

impl App {
    /// The voice of a call with no crew member.
    #[must_use]
    pub fn usual_voice(&self) -> &'static Voice {
        voice_of(self.conf(VOICE).as_str().unwrap_or_default())
    }

    /// How a member's voice is said: their own, or the one everybody has.
    #[must_use]
    pub fn voice_said(&self, id: &str) -> String {
        if id.is_empty() { format!("{}, as in Settings", self.usual_voice().name) } else { name(voice_of(id)) }
    }

    /// The voices a member may have, the one from Settings first.
    #[must_use]
    pub fn voices_of_member(&self) -> Vec<(String, String)> {
        std::iter::once((String::new(), self.voice_said(""))).chain(all()).collect()
    }

    /// Hears a voice ('' the usual one). On a call it's heard there, where the microphone knows it for the app's own sound.
    pub fn try_voice(&mut self, id: &str) {
        let id = if id.is_empty() { self.usual_voice().id } else { voice_of(id).id };
        self.hush_voice();
        if let Some((link, speaker)) = self.call_speaks() {
            return ask(&link, id, move |a, r| match r {
                // no sentence of the agent's: the wisp isn't told it was heard
                Ok((pcm, _)) => speaker.say(0, pcm, false),
                Err(e) => a.say(e),
            });
        }
        let (tell, at) = channel();
        let (speaker, stop) = (Speaker::new(tell), Arc::new(AtomicBool::new(false)));
        self.sampling = Some(Trying { voice: id.to_owned(), plays: false, speaker: speaker.clone(), stop: stop.clone() });
        // at once, in the press itself: a browser gives sound to nothing else
        Plays { link: self.link.clone(), at, stop: stop.clone() }.run(speaker);
        ask(&self.link, id, move |a, r| {
            let Some(t) = a.sampling.as_mut().filter(|_| !stop.load(Relaxed)) else { return };
            match r {
                Ok((pcm, rate)) => {
                    t.speaker.rate(rate);
                    t.speaker.say(ONE, pcm, true);
                    t.plays = true;
                }
                Err(e) => {
                    a.sampling = None;
                    a.say(e);
                }
            }
        });
    }

    pub fn hush_voice(&mut self) {
        self.sampling = None;
    }

    /// The usual voice from now on, heard as it's picked.
    pub fn pick_voice(&mut self, id: &str) {
        self.set(VOICE, &json!(id));
        self.try_voice(id);
    }

    /// The voice of the call that goes on, from its next sentence, and of the next one: the member's own when one was
    /// called, else the usual one of the wisp the call is on.
    pub fn pick_call_voice(&mut self, id: &str) {
        let here = self.link.clone();
        let Some(c) = self.call.as_mut() else { return };
        id.clone_into(&mut c.voice);
        let (link, line, member) = c.keeps_voice();
        let then = Then::new(|a: &mut Self, r| {
            if let Err(e) = r {
                a.say(e);
            }
        });
        link.cmd("call.voice", json!({ "line": line, "voice": id }), For::Then(then));
        if !member.is_empty() {
            self.change_member(&member, json!({ "voice": id }));
        } else if link.same(&here) {
            self.set(VOICE, &json!(id));
        } else {
            link.cmd("settings.set", json!({ "key": VOICE, "value": id }), For::Then(Then::new(|_: &mut Self, _| ())));
        }
        self.try_voice(id);
    }
}

type Sound = Result<(Vec<f32>, u32), String>;

fn ask(link: &Link, id: &str, then: impl FnOnce(&mut App, Sound) + Send + 'static) {
    let got = |v: Value| {
        let rate = v.get("rate").and_then(Value::as_u64).and_then(|r| u32::try_from(r).ok()).unwrap_or(24_000);
        (crate::call::samples(s(&v, "pcm")), rate)
    };
    link.cmd("call.sample", json!({ "voice": id }), For::Then(Then::new(move |a: &mut App, r| then(a, r.map(got)))));
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "a test")]
mod tests {
    use serde_json::json;

    use crate::link::Link;
    use crate::state::App;

    #[test]
    fn a_member_with_no_voice_of_their_own_has_the_one_from_settings() {
        let mut a = App::with(Link::offline());
        assert_eq!(a.voice_said(""), "Marius, as in Settings", "before Settings is known");
        a.conf.insert("call.voice".to_owned(), json!({ "value": "eve" }));
        assert_eq!(a.usual_voice().id, "eve");
        assert_eq!(a.voice_said(""), "Eve, as in Settings");
        assert_eq!(a.voice_said("paul"), "Paul, medium");
        let list = a.voices_of_member();
        assert_eq!((list.len(), list[0].0.as_str()), (13, ""));
    }

    #[test]
    fn a_voice_picked_on_a_call_is_the_calls_and_the_next_ones() {
        let mut a = App::with(Link::offline());
        a.pretend_call(1, "c");
        a.pick_call_voice("eve");
        assert_eq!(a.call.as_ref().unwrap().voice, "eve");
        assert_eq!(a.usual_voice().id, "eve");
        assert!(a.sampling.is_none(), "a call has its own speaker: a second one would be heard by the microphone");
    }

    #[test]
    fn on_a_call_with_a_member_it_is_theirs_that_changes() {
        let mut a = App::with(Link::offline());
        a.crew = vec![json!({ "id": "ada", "name": "Ada", "voice": "" })];
        a.go(crate::state::Page::Member("ada".to_owned()));
        a.pretend_call(1, "c");
        a.pick_call_voice("anna");
        assert_eq!(a.crew[0]["voice"], "anna");
        assert_eq!(a.usual_voice().id, "marius");
    }
}
