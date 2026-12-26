//! What the call agent says aloud: the `<say>…</say>` parts of its answer, a sentence at a time and as soon as each is
//! whole, while the answer is still being written.

const OPEN: &str = "<say>";
const CLOSE: &str = "</say>";
/// A sentence longer than this is spoken from its last comma on: a voice that waits for a far-off full stop is silence.
const LONG: usize = 160;

/// An answer without its marks, to read.
#[must_use]
pub fn unmarked(text: &str) -> String {
    text.replace(OPEN, "").replace(CLOSE, "").trim().to_owned()
}

/// The words an answer says aloud, to read: none when it marks none.
#[must_use]
pub fn spoken(text: &str) -> String {
    let parts = text.split(OPEN).skip(1).map(|p| p.split(CLOSE).next().unwrap_or_default().trim());
    parts.filter(|p| !p.is_empty()).collect::<Vec<_>>().join("\n\n")
}

/// Reads an answer as it streams.
#[derive(Debug, Default)]
pub struct Splitter {
    /// text not yet told apart: a tag may be cut between two pieces
    rest: String,
    inside: bool,
    /// said but not yet a whole sentence
    open: String,
    /// what is only shown, until something is said (what [`Splitter::end`] falls back on)
    shown: String,
    said: bool,
}

impl Splitter {
    /// The sentences this piece completes.
    pub fn push(&mut self, piece: &str) -> Vec<String> {
        self.rest.push_str(piece);
        let mut out = Vec::new();
        loop {
            let tag = if self.inside { CLOSE } else { OPEN };
            if let Some(at) = self.rest.find(tag) {
                let before = self.rest[..at].to_owned();
                self.rest.drain(..at + tag.len());
                self.take(&before);
                if self.inside {
                    self.whole(&mut out);
                    let last = std::mem::take(&mut self.open);
                    self.speak(&last, &mut out);
                }
                self.inside = !self.inside;
                continue;
            }
            // keep back what may be the start of the tag
            let keep = (1..tag.len()).rev().find(|n| self.rest.ends_with(&tag[..*n])).unwrap_or(0);
            let now: String = self.rest.drain(..self.rest.len() - keep).collect();
            self.take(&now);
            if self.inside {
                self.whole(&mut out);
            }
            return out;
        }
    }

    /// The answer is over. `answers_user`: an answer to the user is never silent, so one with nothing marked to say
    /// gives its first sentence; one to a helper's message may be silent on purpose.
    pub fn end(&mut self, answers_user: bool) -> Vec<String> {
        let mut out = Vec::new();
        let rest = std::mem::take(&mut self.rest);
        self.take(&rest);
        if self.inside {
            self.whole(&mut out);
            let last = std::mem::take(&mut self.open);
            self.speak(&last, &mut out);
        }
        if !self.said && answers_user {
            let line = self.shown.lines().map(plain).find(|l| l.chars().any(char::is_alphanumeric)).unwrap_or_default();
            let first = line[..sentence_end(&line).unwrap_or(line.len())].to_owned();
            self.speak(&first, &mut out);
        }
        *self = Self::default();
        out
    }

    fn take(&mut self, text: &str) {
        if self.inside {
            self.open.push_str(text);
        } else if !self.said {
            self.shown.push_str(text);
        }
    }

    fn whole(&mut self, out: &mut Vec<String>) {
        while let Some(at) = sentence_end(&self.open) {
            let s: String = self.open.drain(..at).collect();
            self.speak(&s, out);
        }
    }

    fn speak(&mut self, text: &str, out: &mut Vec<String>) {
        let s = plain(text);
        if s.chars().any(char::is_alphanumeric) {
            self.said = true;
            out.push(s);
        }
    }
}

/// Where the first sentence ends: after its stop and the space behind it, so "3.5", "limit.ts" and a stop the next piece
/// may go on from don't end one.
fn sentence_end(text: &str) -> Option<usize> {
    let mut comma = None;
    let mut it = text.char_indices().peekable();
    while let Some((i, c)) = it.next() {
        let Some(&(next, after)) = it.peek() else { break };
        if !after.is_whitespace() {
            continue;
        }
        match c {
            '.' if short(&text[..i]) => {}
            '.' | '!' | '?' => return Some(next),
            ',' | ';' | ':' => comma = Some(next),
            _ => {}
        }
        if i > LONG && comma.is_some() {
            return comma;
        }
    }
    None
}

/// The word before a stop is a short form ("e.g.", "vs."), not a sentence's last.
fn short(before: &str) -> bool {
    let w = before.rsplit(char::is_whitespace).next().unwrap_or_default().to_lowercase();
    matches!(w.trim_start_matches('('), "e.g" | "i.e" | "vs" | "etc" | "mr" | "mrs" | "ms" | "dr" | "approx")
}

/// Marks a voice would read out or trip over (code ticks, emphasis, headings), and line breaks, taken out.
fn plain(text: &str) -> String {
    let t: String = text.chars().filter(|c| !matches!(c, '`' | '*' | '#')).collect();
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}
