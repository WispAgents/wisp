//! Live text (ADR-0221 §2): the prose or thought a harness is writing now, sent to the task's watchers as it comes and
//! never stored. Pure: deltas in, frames out. A frame is a splice (`offset`, in UTF-16 units as JavaScript counts,
//! then `text`): what the watcher has from `offset` on is replaced. Masked as the stored prose is (ADR-0050), and only
//! up to the last whitespace: a value still being written (a key's first characters) never leaves before it is whole
//! enough to be recognised. The whole `Text` / `Thinking` step at the block's end is what's kept.

use serde::Serialize;

/// What one frame says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Frame {
    /// the block being written: `<turn>:<n>`, new for every block of the turn
    pub key: String,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub thinking: bool,
    /// the `seq` of the turn's last stored step when the block began: the stored step that ends it comes after
    pub after: u64,
    /// keep this many UTF-16 units of what you have, then append `text`
    pub offset: usize,
    pub text: String,
    /// the block ended: its stored step is on its way, drop the live text once it is there
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub end: bool,
    /// with `end`: the last words, held back until the block was whole. The watchers get them with the stored step;
    /// `runtime.live@1` gets them here, ahead of it. Masked like the rest.
    #[serde(skip)]
    pub rest: String,
}

#[derive(Debug, Clone)]
struct Block {
    key: String,
    thinking: bool,
    after: u64,
    raw: String,
    /// what the watchers have
    sent: String,
    /// the watchers know this block began (a thought is told before its first word)
    told: bool,
}

/// One turn's live text.
#[derive(Debug, Clone, Default)]
pub struct Live {
    turn: String,
    n: u32,
    open: Option<Block>,
}

impl Live {
    pub fn new(turn: impl Into<String>) -> Self {
        Self { turn: turn.into(), n: 0, open: None }
    }

    /// A piece of the block being written. A piece of the other kind (prose after a thought) ends the open block
    /// first: its end frame is returned. `after`: the turn's last stored step now.
    pub fn delta(&mut self, text: &str, thinking: bool, after: u64, values: &[String]) -> Option<Frame> {
        let ended = match &self.open {
            Some(b) if b.thinking != thinking => self.end(values),
            _ => None,
        };
        let b = self.open.get_or_insert_with(|| {
            self.n += 1;
            Block { key: format!("{}:{}", self.turn, self.n), thinking, after, raw: String::new(), sent: String::new(), told: false }
        });
        b.raw.push_str(text);
        ended
    }

    /// The frame that brings the watchers up to date, if they're behind: once per batch of deltas, not per delta.
    /// `values`: the values of .env files the task read (masked wherever quoted).
    pub fn take(&mut self, values: &[String]) -> Option<Frame> {
        let b = self.open.as_mut()?;
        let upto = b.raw.rfind(char::is_whitespace).map_or(0, |i| i + b.raw[i..].chars().next().map_or(1, char::len_utf8));
        let shown = &b.raw[..upto];
        let masked = wisp_envmask::mask_spans(shown, &wisp_envmask::raw_prose_spans(shown, values));
        // a new thought is told once even with no words yet (hidden thinking): the feed says "Thinking…" from its start
        if masked == b.sent && (b.told || !b.thinking) {
            return None;
        }
        b.told = true;
        let same = common_prefix(&b.sent, &masked);
        let frame = Frame {
            key: b.key.clone(),
            thinking: b.thinking,
            after: b.after,
            offset: b.sent[..same].encode_utf16().count(),
            text: masked[same..].to_owned(),
            end: false,
            rest: String::new(),
        };
        b.sent = masked;
        Some(frame)
    }

    /// The block ended (its whole step was just stored, or the turn ended): the frame that says so.
    pub fn end(&mut self, values: &[String]) -> Option<Frame> {
        let b = self.open.take()?;
        let whole = wisp_envmask::mask_spans(&b.raw, &wisp_envmask::raw_prose_spans(&b.raw, values));
        let rest = whole[common_prefix(&b.sent, &whole)..].to_owned();
        let offset = b.sent.encode_utf16().count();
        Some(Frame { key: b.key, thinking: b.thinking, after: b.after, offset, text: String::new(), end: true, rest })
    }

    /// The block being written is prose (`Some(false)`) or a thought (`Some(true)`); `None`: none is.
    pub fn writing(&self) -> Option<bool> {
        self.open.as_ref().map(|b| b.thinking)
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }
}

/// The byte length of the longest common prefix of `a` and `b`, on a character boundary.
fn common_prefix(a: &str, b: &str) -> usize {
    let mut n = 0;
    for ((i, x), y) in a.char_indices().zip(b.chars()) {
        if x != y {
            return i;
        }
        n = i + x.len_utf8();
    }
    n
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    /// What a watcher holds after applying `frames` (JavaScript's slice by UTF-16 units).
    fn replay(frames: &[Frame]) -> String {
        let mut have: Vec<u16> = Vec::new();
        for f in frames {
            have.truncate(f.offset);
            have.extend(f.text.encode_utf16());
        }
        String::from_utf16(&have).unwrap()
    }

    #[test]
    fn frames_carry_only_whole_words_and_add_up_to_the_text() {
        let mut l = Live::new("t1");
        let mut frames = Vec::new();
        for piece in ["Hel", "lo wor", "ld, ça ", "va 🙂 ", "bien"] {
            assert!(l.delta(piece, false, 7, &[]).is_none());
            frames.extend(l.take(&[]));
        }
        assert_eq!(replay(&frames), "Hello world, ça va 🙂 ", "the last word waits for its space");
        assert!(frames.iter().all(|f| f.key == "t1:1" && f.after == 7));
        let end = l.end(&[]).unwrap();
        assert!(end.end);
        assert_eq!(end.rest, "bien", "the end has the word held back");
        assert!(!l.is_open());
    }

    #[test]
    fn a_value_the_task_read_never_leaves_even_while_it_is_being_written() {
        let secret = "sk-live-4f9a8b7c6d5e".to_owned();
        let mut l = Live::new("t");
        let mut frames = Vec::new();
        for piece in ["The key is sk-li", "ve-4f9a8b", "7c6d5e and", " it works "] {
            l.delta(piece, false, 1, &[]);
            frames.extend(l.take(std::slice::from_ref(&secret)));
        }
        for f in &frames {
            assert!(!f.text.contains("sk-li") && !f.text.contains("4f9a"), "leaked: {f:?}");
        }
        assert!(replay(&frames).contains('•'));
        assert!(!replay(&frames).contains("4f9a"));
    }

    #[test]
    fn a_thought_then_prose_are_two_blocks() {
        let mut l = Live::new("t");
        l.delta("thinking about it ", true, 3, &[]);
        let a = l.take(&[]).unwrap();
        assert!(a.thinking);
        let ended = l.delta("Here it is ", false, 4, &[]).unwrap();
        assert!(ended.end && ended.thinking && ended.key == "t:1");
        let b = l.take(&[]).unwrap();
        assert_eq!((b.key.as_str(), b.thinking, b.after), ("t:2", false, 4));
    }

    #[test]
    fn a_thought_is_told_at_its_start_even_with_no_words() {
        let mut l = Live::new("t");
        assert!(l.delta("", true, 3, &[]).is_none());
        let f = l.take(&[]).unwrap();
        assert!(f.thinking && f.text.is_empty() && !f.end, "the first frame says a thought began");
        assert!(l.take(&[]).is_none(), "and only once");
        // prose with no whole word yet sends nothing
        let mut p = Live::new("t");
        p.delta("half", false, 3, &[]);
        assert!(p.take(&[]).is_none());
    }

    #[test]
    fn nothing_new_sends_nothing() {
        let mut l = Live::new("t");
        l.delta("one two", false, 0, &[]);
        assert!(l.take(&[]).is_some());
        assert!(l.take(&[]).is_none());
        l.delta("three", false, 0, &[]);
        assert!(l.take(&[]).is_none(), "\"twothree\" is still one unfinished word");
    }
}
