//! Who has the floor. The microphone, the judge of a turn's end, the voice and the agent each say what happened and
//! when; this says what to do. No clock of its own: every event brings the time, and [`Floor::tick`] lets it pass.

use std::collections::VecDeque;

/// This long after the voice went (the engine says so after 200 ms of quiet), the end of the turn is judged from its sound.
pub const JUDGE_MS: u64 = 50;
/// A judge at least this sure ends the turn (`spikes/call-bench`: 1 of 87 unfinished clips cut off, 8 of 73 finished
/// waited on; at 0.7, 4 were cut off).
pub const SURE: f32 = 0.9;
/// One that only leans to it ends the turn after this much quiet.
pub const LEANS: f32 = 0.5;
pub const LEANS_MS: u64 = 900;
/// Quiet this long ends the turn whatever the judge thinks.
pub const LONGEST_MS: u64 = 2_500;
/// A sound over the voice that turned out to be no words: the voice goes on after this much quiet.
pub const GO_ON_MS: u64 = 500;
/// While the judge still reads it, that isn't known yet: it's waited for this long (a busy computer, or all that was
/// said before the call was picked up, coming at once).
pub const READ_MS: u64 = 10_000;

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// the user's voice starts, stops
    Voice(bool),
    /// all the words of what they're saying so far
    Words(String),
    /// how sure the judge is that they're done
    Judged(f32),
    /// a sentence of the agent's to speak, of its answer number `turn`
    Say {
        turn: u64,
        text: String,
    },
    /// the voice finished the oldest sentence it was given
    Played,
    /// the agent's answer number `turn` is whole
    Answered {
        turn: u64,
    },
    /// a helper's message, as the agent should get it
    News(String),
    Mute(bool),
    /// the user pressed an answer on the screen: it takes the floor as words do, muted or not
    Pressed(String),
    /// the user talks on another call: nothing is heard, spoken or told until they're back
    Hold(bool),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    /// judge the end of the turn, from its sound
    Judge,
    /// what the ear holds came to nothing (a cough, an "mm-hm", half a sentence they muted): the next words start afresh
    Forget,
    Speak(String),
    /// hold the voice where it is; go on from there
    Pause,
    Resume,
    /// stop the voice and forget what it had left
    Hush,
    /// stop the agent's answer
    Interrupt,
    /// send the user's words as answer number `turn`'s question. `cut`: what they heard of the answer they talked over
    Send {
        turn: u64,
        words: String,
        cut: Option<String>,
        /// they pressed it, and said nothing
        pressed: bool,
    },
    /// send the helpers' messages
    Tell {
        turn: u64,
        news: String,
    },
}

/// What the call shows in words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Muted,
    Listening,
    Thinking,
    Speaking,
}

#[derive(Debug, Default)]
#[allow(clippy::struct_excessive_bools)] // each is a fact of its own, from its own source
pub struct Floor {
    turn: u64,
    /// the agent is writing answer number `turn`
    busy: bool,
    talking: bool,
    /// quiet since, once they've spoken
    quiet: Option<u64>,
    judged: bool,
    /// how many times the judge was asked and hasn't answered
    reading: u32,
    /// the judge leans to the turn being over
    leans: bool,
    words: String,
    /// given to the voice, the oldest first
    playing: VecDeque<String>,
    /// said while the user was talking: spoken only if it comes to nothing
    held: VecDeque<String>,
    paused: bool,
    /// what they heard of an answer they talked over
    heard: String,
    cut: Option<String>,
    news: VecDeque<String>,
    muted: bool,
    on_hold: bool,
}

impl Floor {
    #[must_use]
    pub fn state(&self) -> State {
        if !self.playing.is_empty() && !self.paused {
            State::Speaking
        } else if self.muted {
            State::Muted
        } else if self.busy && !self.talking {
            State::Thinking
        } else {
            State::Listening
        }
    }

    /// The call starts with the agent's hello.
    pub fn ring(&mut self) {
        self.turn += 1;
        self.busy = true;
    }

    /// The voice is held where it is.
    #[must_use]
    pub fn paused(&self) -> bool {
        self.paused
    }

    /// The answer the call is at: one the user talked over is no longer it.
    #[must_use]
    pub fn turn(&self) -> u64 {
        self.turn
    }

    /// The user may be taking the floor: they're making a sound, or just stopped and it isn't clear yet.
    #[must_use]
    pub fn undecided(&self) -> bool {
        self.talking || self.quiet.is_some()
    }

    /// Nobody is speaking or about to be answered: what isn't the user's words may be told now.
    #[must_use]
    pub fn free(&self) -> bool {
        !self.on_hold && !self.busy && !self.talking && self.quiet.is_none() && self.playing.is_empty() && self.held.is_empty()
    }

    pub fn on(&mut self, now: u64, e: Event) -> Vec<Act> {
        let mut out = Vec::new();
        match e {
            Event::Voice(_) | Event::Words(_) | Event::Judged(_) if self.muted || self.on_hold => {}
            Event::Voice(true) => {
                (self.talking, self.quiet, self.judged, self.leans) = (true, None, false, false);
                if !self.playing.is_empty() && !self.paused {
                    self.paused = true;
                    out.push(Act::Pause);
                }
            }
            Event::Voice(false) => {
                if self.talking {
                    (self.talking, self.quiet) = (false, Some(now));
                }
            }
            Event::Words(w) => {
                self.words = w;
                // words that come after their sound was let go still get an end of their turn
                if !self.talking && self.quiet.is_none() && self.real() {
                    (self.quiet, self.judged, self.leans) = (Some(now), false, false);
                }
                self.over(&mut out);
            }
            Event::Judged(sure) => {
                self.reading = self.reading.saturating_sub(1);
                self.leans = sure >= LEANS;
                if sure >= SURE && self.quiet.is_some() {
                    self.done(&mut out);
                }
            }
            Event::Say { turn, text } => {
                if turn == self.turn {
                    if self.talking || self.paused || self.on_hold {
                        self.held.push_back(text);
                    } else {
                        self.playing.push_back(text.clone());
                        out.push(Act::Speak(text));
                    }
                }
            }
            Event::Played => {
                if let Some(s) = self.playing.pop_front() {
                    if !self.heard.is_empty() {
                        self.heard.push(' ');
                    }
                    self.heard.push_str(&s);
                }
            }
            Event::Answered { turn } => {
                if turn == self.turn {
                    self.busy = false;
                }
            }
            Event::News(n) => self.news.push_back(n),
            Event::Pressed(_) if self.on_hold => {}
            Event::Pressed(words) => {
                // what was half said as they pressed is part of nothing
                (self.talking, self.quiet, self.judged, self.leans) = (false, None, false, false);
                self.reading = 0;
                self.words.clear();
                self.take(&mut out);
                self.turn += 1;
                self.busy = true;
                self.heard.clear();
                out.push(Act::Send { turn: self.turn, words, cut: self.cut.take(), pressed: true });
            }
            Event::Mute(on) => {
                self.muted = on;
                if on {
                    self.unsay(&mut out);
                    self.go_on(&mut out);
                }
            }
            Event::Hold(on) if on == self.on_hold => {}
            Event::Hold(true) => {
                self.on_hold = true;
                self.unsay(&mut out);
                if !self.playing.is_empty() && !self.paused {
                    self.paused = true;
                    out.push(Act::Pause);
                }
            }
            Event::Hold(false) => {
                self.on_hold = false;
                self.go_on(&mut out);
            }
        }
        self.tell(&mut out);
        out
    }

    /// Time passes: call it every 50 ms or so.
    pub fn tick(&mut self, now: u64) -> Vec<Act> {
        let mut out = Vec::new();
        if let Some(since) = self.quiet {
            let quiet = now.saturating_sub(since);
            let nothing = self.words.trim().is_empty() || (self.paused && !self.real());
            if quiet >= JUDGE_MS && !self.judged {
                // asked even with no words yet: the judge brings the last of them
                self.judged = true;
                self.reading += 1;
                out.push(Act::Judge);
            } else if nothing {
                if quiet >= if self.reading > 0 { READ_MS } else { GO_ON_MS } {
                    (self.quiet, self.reading) = (None, 0);
                    self.words.clear();
                    out.push(Act::Forget);
                    self.go_on(&mut out);
                }
            } else if quiet >= LONGEST_MS || (self.leans && quiet >= LEANS_MS) {
                self.done(&mut out);
            }
        }
        self.tell(&mut out);
        out
    }

    /// Words over the voice, or over an answer not yet heard, take the floor; "mm-hm" doesn't.
    fn over(&mut self, out: &mut Vec<Act>) {
        if self.real() {
            self.take(out);
        }
    }

    /// The floor is the user's: the voice stops, and so does the answer it was speaking.
    fn take(&mut self, out: &mut Vec<Act>) {
        // held with nothing left to play: its last sentence ended as they began. Still held, the next answer would never
        // be heard
        if !self.playing.is_empty() || !self.held.is_empty() {
            // a sentence kept back while they spoke wasn't heard either: the agent is told how far they were
            self.cut = Some(std::mem::take(&mut self.heard));
        }
        if !self.playing.is_empty() || self.paused {
            self.playing.clear();
            self.paused = false;
            out.push(Act::Hush);
        }
        self.held.clear();
        if self.busy {
            self.busy = false;
            // whatever it still says is of an answer nobody waits for
            self.turn += 1;
            out.push(Act::Interrupt);
        }
    }

    fn done(&mut self, out: &mut Vec<Act>) {
        if self.words.trim().is_empty() || (self.paused && !self.real()) {
            return;
        }
        // what the last answer said since their last word (held, or already playing) is of an answer they're past
        self.take(out);
        let words = std::mem::take(&mut self.words).trim().to_owned();
        (self.quiet, self.judged, self.leans) = (None, false, false);
        self.reading = 0;
        self.turn += 1;
        self.busy = true;
        self.heard.clear();
        out.push(Act::Send { turn: self.turn, words, cut: self.cut.take(), pressed: false });
    }

    /// What was half said when they muted or left isn't sent.
    fn unsay(&mut self, out: &mut Vec<Act>) {
        (self.talking, self.quiet, self.judged) = (false, None, false);
        self.reading = 0;
        self.words.clear();
        out.push(Act::Forget);
    }

    fn go_on(&mut self, out: &mut Vec<Act>) {
        if self.on_hold {
            return;
        }
        if std::mem::take(&mut self.paused) {
            out.push(Act::Resume);
        }
        for s in std::mem::take(&mut self.held) {
            self.playing.push_back(s.clone());
            out.push(Act::Speak(s));
        }
    }

    /// Helpers' messages wait until nobody is speaking or about to be answered.
    fn tell(&mut self, out: &mut Vec<Act>) {
        if self.free() && !self.news.is_empty() {
            self.turn += 1;
            self.busy = true;
            self.heard.clear();
            let news = std::mem::take(&mut self.news).into_iter().collect::<Vec<_>>().join("\n\n");
            out.push(Act::Tell { turn: self.turn, news });
        }
    }

    /// Whether the words are meant for the agent. Over its voice, "yeah" and "mm-hm" only say they're listening, unless
    /// it is asking something.
    fn real(&self) -> bool {
        let w: Vec<String> = self
            .words
            .split_whitespace()
            .map(|w| w.chars().filter(|c| c.is_alphanumeric()).collect::<String>().to_lowercase())
            .filter(|w| !w.is_empty())
            .collect();
        if w.is_empty() {
            return false;
        }
        let asked = self.playing.iter().any(|s| s.ends_with('?'));
        if self.playing.is_empty() || asked {
            return true;
        }
        !w.iter().all(|w| {
            matches!(
                w.as_str(),
                "uh" | "um"
                    | "huh"
                    | "uhhuh"
                    | "mm"
                    | "mmm"
                    | "hm"
                    | "hmm"
                    | "mhm"
                    | "mmhm"
                    | "mmhmm"
                    | "ah"
                    | "oh"
                    | "yeah"
                    | "yep"
                    | "yes"
                    | "ok"
                    | "okay"
                    | "right"
                    | "sure"
                    | "cool"
                    | "nice"
                    | "great"
                    | "i"
                    | "see"
                    | "got"
                    | "it"
            )
        })
    }
}
