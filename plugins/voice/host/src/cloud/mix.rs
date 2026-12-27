//! One turn heard twice (pure): by the engine on this computer, which also says when the user speaks and when their
//! turn is over, and by the service in the cloud, whose words are the better ones. What it lets through is the cloud's
//! words while it hears the whole turn, and this computer's the moment it doesn't.

use std::collections::BTreeMap;

use crate::engine::Ev;

/// What a service says.
#[derive(Debug, Clone, PartialEq)]
pub enum Said {
    /// it listens; its segments count from 0
    Up,
    /// a segment's words so far, all of them; `done`: they won't change
    Words { at: u64, text: String, done: bool },
    /// all the sound it was given is turned into words
    Done,
    /// it stopped
    Gone,
}

#[derive(Debug, Default, PartialEq, Eq, Clone, Copy)]
enum Link {
    #[default]
    Down,
    /// connecting: the sound waits for it
    Dialing,
    Up,
}

#[derive(Default)]
pub struct Mix {
    link: Link,
    /// the segments of this turn
    said: BTreeMap<u64, (String, bool)>,
    /// the first segment that's this turn's
    from: u64,
    /// this computer's words of this turn, and how many are settled
    here: (String, Option<usize>),
    /// the cloud didn't hear this turn from its start, or still owes words of the last one
    partly: bool,
    /// it was asked for its last words, and hasn't said them
    asked: bool,
    /// that was the end of a dictation, which it says is [`Said::Done`]
    ending: bool,
    /// what waits for them
    held: Option<Ev>,
}

fn count(t: &str) -> usize {
    t.split_whitespace().count()
}

impl Mix {
    /// A connection begins, with the sound from now on.
    pub fn dial(&mut self) {
        self.link = Link::Dialing;
        self.partly = !self.here.0.is_empty();
    }

    /// Something waits for the cloud's last words: [`Self::late`] ends it.
    pub fn holding(&self) -> bool {
        self.held.is_some()
    }

    /// Whether there's a connection, up or on its way.
    pub fn linked(&self) -> bool {
        self.link != Link::Down
    }

    fn there(&self) -> String {
        self.said.values().map(|(t, _)| t.trim()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ")
    }

    /// The cloud's words are the ones to use.
    fn trusted(&self) -> bool {
        self.link != Link::Down && !self.partly
    }

    /// Nothing it has said may still change, and it's not behind this computer.
    fn caught_up(&self) -> bool {
        self.said.values().all(|x| x.1) && count(&self.there()) + 1 >= count(&self.here.0) && !self.said.is_empty()
    }

    fn words(&self) -> Option<Ev> {
        let ev = if self.trusted() {
            let settled = self.said.values().take_while(|x| x.1).map(|x| count(&x.0)).sum();
            Ev::Partial(self.there(), Some(settled))
        } else {
            Ev::Partial(self.here.0.clone(), self.here.1)
        };
        matches!(&ev, Ev::Partial(t, _) if !t.is_empty()).then_some(ev)
    }

    /// The service was asked for its last words: at the end of a dictation, or when a call asks whether a turn is over.
    /// `ending`: the end of a dictation, and the service says when it has said everything.
    pub fn asked(&mut self, ending: bool) {
        self.asked = self.link != Link::Down;
        self.ending = self.asked && ending;
    }

    /// It has said all there was to say, and may go.
    pub fn over(&self) -> bool {
        self.ending && !self.asked
    }

    /// What the engine said.
    pub fn here(&mut self, ev: Ev) -> Vec<Ev> {
        match ev {
            Ev::Partial(t, n) => {
                self.here = (t, n);
                if self.trusted() { Vec::new() } else { self.words().into_iter().collect() }
            }
            Ev::Final(t, ms) => {
                self.here = (t.clone(), None);
                self.hold(Ev::Final(t, ms))
            }
            Ev::Judged(p) => self.hold(Ev::Judged(p)),
            Ev::Next => {
                self.partly = self.asked || self.said.values().any(|x| !x.1);
                self.from = self.said.keys().next_back().map_or(self.from, |k| k + 1);
                self.said.clear();
                self.here = (String::new(), None);
                self.asked = false;
                self.held = None;
                vec![Ev::Next]
            }
            ev => vec![ev],
        }
    }

    fn hold(&mut self, ev: Ev) -> Vec<Ev> {
        self.held = Some(ev);
        let end = matches!(self.held, Some(Ev::Final(..)));
        // a turn it has all of needs no wait; the end of a dictation gets its last words, which come at once
        if !self.trusted() || !self.asked || (!end && self.caught_up()) { self.release(true) } else { Vec::new() }
    }

    /// Lets go of what waited, with the words that are best now.
    fn release(&mut self, answered: bool) -> Vec<Ev> {
        let Some(ev) = self.held.take() else { return Vec::new() };
        let there = self.there();
        let cloud = self.trusted() && !there.is_empty() && (answered || count(&there) + 1 >= count(&self.here.0));
        let text = if cloud { there } else { self.here.0.clone() };
        match ev {
            Ev::Final(_, ms) => vec![Ev::Final(text, ms)],
            ev if text.is_empty() => vec![ev],
            ev => vec![Ev::Partial(text, None), ev],
        }
    }

    /// What the service said.
    pub fn there_said(&mut self, s: Said) -> Vec<Ev> {
        match s {
            Said::Up => {
                (self.link, self.from) = (Link::Up, 0);
                self.said.clear();
                Vec::new()
            }
            Said::Words { at, text, done } => {
                let answers = done && self.asked && !self.ending;
                if answers {
                    self.asked = false;
                }
                if self.partly {
                    // this computer's words are the turn's: the next one starts after what comes here
                    self.from = self.from.max(at + u64::from(done));
                    return Vec::new();
                }
                if at < self.from {
                    return Vec::new();
                }
                self.said.insert(at, (text, done));
                match self.held {
                    Some(_) if answers => self.release(true),
                    Some(_) => Vec::new(),
                    None => self.words().into_iter().collect(),
                }
            }
            Said::Done => {
                self.asked = false;
                self.release(true)
            }
            Said::Gone if self.over() => Vec::new(),
            Said::Gone => {
                let shown = self.trusted();
                (self.link, self.asked) = (Link::Down, false);
                self.said.clear();
                if self.held.is_some() {
                    self.release(true)
                } else if shown {
                    self.words().into_iter().collect()
                } else {
                    Vec::new()
                }
            }
        }
    }

    /// Its last words didn't come in time. False when it heard nothing where this computer heard a sentence (a word or two
    /// may be noise that only this computer took for words): it isn't there.
    pub fn late(&mut self) -> (Vec<Ev>, bool) {
        let there = !self.said.is_empty() || count(&self.here.0) < 4;
        (self.release(false), there)
    }
}
