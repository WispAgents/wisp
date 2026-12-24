//! The notes made on a page or a device's screen in Design mode (ADR-0182): what each is about, and the words they go
//! to the agent in, as the web app writes them (`plugins/design/ui/src/model.ts`).

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::state::App;

/// A note on something of the page.
#[derive(Debug, Clone, PartialEq)]
pub struct Pin {
    pub n: u64,
    pub words: String,
    /// what the page said it's about
    pub on: Value,
    /// its picture, once it's up
    pub shot: Option<Value>,
    /// the task's turns when it went; None: it goes with the next message
    pub sent: Option<i64>,
}

fn size(on: &Value, p: &str) -> f64 {
    on.pointer(p).and_then(Value::as_f64).unwrap_or(0.0)
}

pub fn cut(t: &str, most: usize) -> String {
    if t.chars().count() <= most { t.to_owned() } else { t.chars().take(most - 1).chain(['…']).collect() }
}

impl Pin {
    #[must_use]
    pub fn kind(&self) -> &str {
        match s(&self.on, "kind") {
            "" => "element",
            k => k,
        }
    }

    /// The device it was made on; empty: the task's app.
    #[must_use]
    pub fn device(&self) -> &str {
        s(&self.on, "device")
    }

    /// What it's on, in a few words: the thing's own words, else its tag.
    #[must_use]
    pub fn name(&self) -> String {
        let r = |k: &str| size(&self.on, &format!("/rect/{k}"));
        match self.kind() {
            "area" => format!("Area {:.0}×{:.0}", r("w"), r("h")),
            "draw" => "Drawing".to_owned(),
            "shot" => if self.device().is_empty() { "The page" } else { "The screen" }.to_owned(),
            _ => {
                let t = s(&self.on, "text").trim();
                let t: String = if t.is_empty() { s(&self.on, "tag").to_owned() } else { cut(t, 40) };
                if t.is_empty() { "The page".to_owned() } else { t }
            }
        }
    }

    /// How it stands: with the next message, sent, or answered since.
    #[must_use]
    pub fn state(&self, turns: i64, running: bool) -> &'static str {
        match self.sent {
            None => "draft",
            Some(at) if turns - i64::from(running) > at => "done",
            Some(_) => "sent",
        }
    }

    fn place(&self) -> String {
        let g = |k: &str| s(&self.on, k);
        let r = |k: &str| size(&self.on, &format!("/rect/{k}"));
        let at = if matches!(g("page"), "" | "/") { String::new() } else { format!(" at {}", g("page")) };
        match self.kind() {
            "area" => {
                let inside: Vec<&str> = self.on["inside"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
                let inside = if inside.is_empty() { String::new() } else { format!(", holding {}", inside.join(", ")) };
                format!("On an area {:.0}×{:.0} at x {:.0}, y {:.0} of the page{at}{inside}", r("w"), r("h"), r("x"), r("y"))
            }
            "draw" => {
                let near = if g("near").is_empty() { String::new() } else { format!(" over {}", g("near")) };
                format!("On a drawing{at}{near} ({:.0}×{:.0} at x {:.0}, y {:.0})", r("w"), r("h"), r("x"), r("y"))
            }
            "shot" => format!("On the whole page{at}"),
            _ => {
                let tag = if g("tag").is_empty() { "an element" } else { g("tag") };
                let text = if g("text").is_empty() { String::new() } else { format!(" \"{}\"", cut(g("text"), 80)) };
                let sel = if g("selector").is_empty() { String::new() } else { format!(" (selector: {})", g("selector")) };
                format!("On {tag}{text}{at}{sel}")
            }
        }
    }

    /// The note in the agent's words.
    fn said(&self) -> String {
        let (w, h) = (size(&self.on, "/viewport/width"), size(&self.on, "/viewport/height"));
        let vp = if w > 0.0 && h > 0.0 { format!(", page {w:.0}×{h:.0}") } else { String::new() };
        let pic = if self.shot.is_some() { format!(", screenshot design-{}.png", self.n) } else { String::new() };
        let words = if self.words.is_empty() { "(no words: look at what is marked)" } else { &self.words };
        let mut out = format!("{}. {}{vp}{pic}:\n{words}", self.n, self.place());
        for (k, name, most) in [("html", "HTML", 1200), ("styles", "Styles", 600)] {
            let t = s(&self.on, k);
            if !t.is_empty() {
                out.push('\n');
                out.push_str(name);
                out.push_str(": ");
                out.extend(t.chars().take(most));
            }
        }
        out
    }
}

/// The notes at the top of a message, then what was typed.
#[must_use]
pub fn with_notes(pins: &[Pin], app: &str, lead: &str, text: &str) -> String {
    if pins.is_empty() {
        return text.to_owned();
    }
    let lead = Some(lead.to_owned()).filter(|x| !x.is_empty());
    let body: Vec<String> = lead.into_iter().chain(pins.iter().map(Pin::said)).collect();
    let app = if app.is_empty() { String::new() } else { format!(" app=\"{}\"", app.replace('"', "'")) };
    let rest = if text.is_empty() { String::new() } else { format!("\n\n{text}") };
    format!("<design-notes{app}>\n{}\n</design-notes>{rest}", body.join("\n\n"))
}

/// A sent message's notes, each as what it's on and what was asked, and the words that went with them.
#[must_use]
pub fn notes_in(prompt: &str) -> Option<(Vec<(String, String)>, &str)> {
    let (_, x) = prompt.strip_prefix("<design-notes")?.split_once(">\n")?;
    let (body, rest) = x.split_once("\n</design-notes>")?;
    let mut out = Vec::new();
    for note in body.split("\n\n") {
        let mut lines = note.lines();
        let head = lines.next().unwrap_or_default();
        let Some((n, on)) = head.split_once(". On ").filter(|(n, _)| n.chars().all(|c| c.is_ascii_digit())) else { continue };
        let name = if on.starts_with("an area ") {
            "Area"
        } else if on.starts_with("a drawing") {
            "Drawing"
        } else if on.starts_with("the whole page") {
            "The page"
        } else {
            on.split('"').nth(1).filter(|t| !t.is_empty()).unwrap_or_else(|| on.split([' ', ':']).next().unwrap_or(on))
        };
        let words = lines.next().filter(|w| !w.starts_with("(no words")).unwrap_or_default();
        out.push((format!("{n} {name}"), words.to_owned()));
    }
    Some((out, rest.trim_start()))
}

#[must_use]
pub fn from_base64(t: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(t.len() / 4 * 3);
    let (mut acc, mut bits) = (0_u32, 0_u32);
    for b in t.bytes().filter(|b| *b != b'=') {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((acc >> bits) & 0xff).ok()?);
        }
    }
    Some(out)
}

impl App {
    /// The ones that go with the next message.
    #[must_use]
    pub fn notes(&self) -> &[Pin] {
        self.pins.get(self.draft_key()).map_or(&[], Vec::as_slice)
    }

    /// The task's turns, and whether it works now: what tells a sent note from an answered one.
    fn beat(&self, task: &str) -> (i64, bool) {
        self.task(task).map_or((0, false), |t| (t.get("turnCount").and_then(Value::as_i64).unwrap_or(0), s(t, "state") == "running"))
    }

    /// Every note of the task as it's drawn over what it's on: `device` empty for the app's page.
    #[must_use]
    pub fn marks(&self, task: &str, device: &str) -> Vec<Value> {
        let (turns, runs) = self.beat(task);
        let all = self.marked.get(task).into_iter().flatten().chain(self.pins.get(task).into_iter().flatten());
        all.filter(|p| p.device() == device)
            .map(|p| {
                let state = match p.state(turns, runs) {
                    "draft" => "sent",
                    x => x,
                };
                json!({ "n": p.n, "state": state, "kind": p.kind(), "rect": p.on["rect"], "page": p.on["page"], "selector": p.on["selector"], "at": p.on["at"], "turn": p.on["turn"] })
            })
            .collect()
    }

    /// How many were answered, so they can be cleared.
    #[must_use]
    pub fn notes_done(&self, task: &str) -> usize {
        let (turns, runs) = self.beat(task);
        self.marked.get(task).into_iter().flatten().filter(|p| p.state(turns, runs) == "done").count()
    }

    pub fn clear_done(&mut self) {
        let task = self.preview.task.clone();
        let (turns, runs) = self.beat(&task);
        if let Some(l) = self.marked.get_mut(&task) {
            l.retain(|p| p.state(turns, runs) != "done");
        }
        self.aim();
    }

    pub fn next_note(&self, task: &str) -> u64 {
        let all = self.pins.get(task).into_iter().flatten().chain(self.marked.get(task).into_iter().flatten());
        all.map(|p| p.n).max().unwrap_or(0) + 1
    }

    /// The message with them went: they stay on the page until the task answered and they're cleared.
    pub fn notes_went(&mut self, task: &str) {
        let Some(l) = self.pins.remove(task) else { return };
        let at = self.beat(task).0;
        let old = self.marked.entry(task.to_owned()).or_default();
        old.extend(l.into_iter().map(|p| Pin { sent: Some(at), ..p }));
        let much = old.len().saturating_sub(50);
        old.drain(..much);
        self.end_design();
        self.aim();
    }

    /// The message came back: its notes go with the next one again.
    pub fn notes_back(&mut self, task: &str, l: Vec<Pin>) {
        if let Some(m) = self.marked.get_mut(task) {
            m.retain(|p| !l.iter().any(|x| x.n == p.n));
        }
        self.pins.insert(task.to_owned(), l);
        self.aim();
    }

    pub fn unpin(&mut self, n: u64) {
        let key = self.draft_key().to_owned();
        if let Some(p) = self.pins.get_mut(&key) {
            p.retain(|x| x.n != n);
        }
        self.aim();
    }

    /// A note's picture goes up at once, so the message that carries it doesn't wait.
    pub(crate) fn picture(&self, task: &str, n: u64, data: &str) {
        let Some(bytes) = data.strip_prefix("data:image/png;base64,").and_then(from_base64) else { return };
        let why = crate::link::For::Shot(task.to_owned(), n);
        self.on(task).upload(format!("design-{n}.png"), "image/png".to_owned(), crate::link::Bytes::Here(bytes), why);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pin(n: u64, words: &str, on: Value) -> Pin {
        Pin { n, words: words.into(), on, shot: None, sent: None }
    }

    #[test]
    fn a_note_is_written_as_the_web_app_writes_it_and_read_back() {
        let on = json!({ "tag": "h1", "text": "One price", "page": "/pricing", "selector": "main h1", "html": "<h1>One price</h1>", "viewport": { "width": 800, "height": 600 } });
        let p = Pin { shot: Some(json!({})), ..pin(1, "Make it one line", on) };
        let t = with_notes(&[p], "localhost:5173", "", "and the rest");
        assert_eq!(
            t,
            "<design-notes app=\"localhost:5173\">\n1. On h1 \"One price\" at /pricing (selector: main h1), page 800×600, screenshot design-1.png:\nMake it one line\nHTML: <h1>One price</h1>\n</design-notes>\n\nand the rest"
        );
        assert_eq!(notes_in(&t), Some((vec![("1 One price".into(), "Make it one line".into())], "and the rest")));
        assert_eq!(notes_in("plain words"), None);
    }

    #[test]
    fn an_area_a_drawing_and_a_shot_say_where_they_are() {
        let r = json!({ "x": 10, "y": 20, "w": 300, "h": 110 });
        let t = with_notes(
            &[
                pin(1, "Closer", json!({ "kind": "area", "page": "/", "rect": r, "inside": ["a \"Home\"", "nav"] })),
                pin(2, "Like this", json!({ "kind": "draw", "page": "/", "rect": r, "near": ".cta" })),
                pin(3, "", json!({ "kind": "shot", "page": "/x", "rect": r })),
            ],
            "",
            "",
            "",
        );
        assert!(t.contains("1. On an area 300×110 at x 10, y 20 of the page, holding a \"Home\", nav:\nCloser"), "{t}");
        assert!(t.contains("2. On a drawing over .cta (300×110 at x 10, y 20):\nLike this"), "{t}");
        assert!(t.contains("3. On the whole page at /x:\n(no words: look at what is marked)"), "{t}");
        let (l, _) = notes_in(&t).unwrap_or_default();
        assert_eq!(l, [("1 Area".into(), "Closer".into()), ("2 Drawing".into(), "Like this".into()), ("3 The page".into(), String::new())]);
    }

    #[test]
    fn a_sent_note_is_answered_once_a_turn_after_it_ended() {
        let p = Pin { sent: Some(3), ..pin(1, "x", Value::Null) };
        assert_eq!([p.state(3, false), p.state(4, true), p.state(4, false)], ["sent", "sent", "done"]);
        assert_eq!(pin(1, "x", Value::Null).state(9, false), "draft");
    }

    #[test]
    fn a_picture_is_read_from_its_text() {
        assert_eq!(from_base64("d2lzcA==").as_deref(), Some(&b"wisp"[..]));
        assert_eq!(from_base64("not*this"), None);
    }
}
