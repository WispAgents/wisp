//! What an answer holds that's worth keeping: a picture, a video, a doc or code goes in My Stuff with a press, and
//! comes out with another. Pictures and videos can also be copied and shown in their folder.

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::pics::file_of;
use crate::state::App;

/// One thing of an answer that can be kept: what the save asks for, but where it's from.
#[derive(Debug, Clone, PartialEq)]
pub struct Keep {
    /// the same thing pressed again is the same one kept: `<task>|<turn>|<what>`, as every wisp app names it
    pub key: String,
    pub args: Value,
}

/// A block of an answer, as its menu needs it.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub name: String,
    pub at: [f32; 2],
    pub keep: Option<Keep>,
    /// a file on the task's computer
    pub path: Option<String>,
    /// the picture as it's held here
    pub pic: Option<String>,
}

/// One line without markdown's marks, 80 characters at most.
fn plain(t: &str) -> String {
    let t: String = t.chars().filter(|c| !"*_`#>[]()".contains(*c)).collect();
    t.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(80).collect()
}

/// A short steady name for a piece of code (djb2 over UTF-16, in base 36).
fn hash(t: &str) -> String {
    let mut h = t.encode_utf16().fold(5381_u32, |h, c| h.wrapping_mul(33).wrapping_add(u32::from(c)));
    let mut out = Vec::new();
    while h > 0 || out.is_empty() {
        out.push(char::from_digit(h % 36, 36).unwrap_or('0'));
        h /= 36;
    }
    out.iter().rev().collect()
}

fn last(p: &str) -> &str {
    p.rsplit(['/', '\\']).find(|x| !x.is_empty()).unwrap_or_default()
}

/// What of a block can be kept, if anything.
#[must_use]
pub fn of(task: &str, turn: &str, b: &Value) -> Option<Keep> {
    let caption = plain(s(b, "caption"));
    let (what, mut args) = match s(b, "type") {
        "image" | "video" => {
            let path = if s(b, "path").is_empty() { s(b, "src") } else { s(b, "path") };
            if path.is_empty() || path.starts_with("http") {
                return None;
            }
            let named = if s(b, "source").is_empty() { path } else { s(b, "source") };
            (format!("media:{named}"), json!({ "file": path, "title": caption }))
        }
        "code" if !s(b, "code").is_empty() => {
            let (code, file) = (s(b, "code"), s(b, "file"));
            let lang = if s(b, "language").is_empty() { "text" } else { s(b, "language") };
            let title = [caption.as_str(), last(file)].into_iter().find(|x| !x.is_empty()).map_or_else(|| "Code".to_owned(), str::to_owned);
            (format!("code:{file}:{}", hash(code)), json!({ "text": code, "lang": lang, "name": last(file), "title": title }))
        }
        "doc" if !s(b, "text").is_empty() => {
            let (path, title) = (s(b, "path"), s(b, "title"));
            let named = if path.is_empty() { title } else { path };
            let title = if title.is_empty() { last(path) } else { title };
            (format!("doc:{named}"), json!({ "text": s(b, "text"), "name": last(path), "title": title }))
        }
        _ => return None,
    };
    if let Some(o) = args.as_object_mut() {
        o.retain(|_, v| v.as_str() != Some(""));
    }
    let key = format!("{task}|{turn}|{what}");
    args["from"] = json!({ "session": task, "turn": turn, "key": key });
    args["by"] = json!("you");
    Some(Keep { key, args })
}

impl App {
    /// It's in My Stuff already: which one.
    #[must_use]
    pub fn kept_as(&self, k: &Keep) -> Option<String> {
        let mut all = self.got("stuff").as_array().into_iter().flatten();
        all.find(|x| x.pointer("/from/key").and_then(Value::as_str) == Some(&k.key)).map(|x| s(x, "id").to_owned())
    }

    /// Keeps it, or takes it out again.
    pub fn keep_or_not(&mut self, k: &Keep) {
        match self.kept_as(k) {
            Some(id) => self.act("stuff.remove", json!({ "id": id }), "Taken out of My Stuff", &["stuff"]),
            None => self.act("stuff.save", k.args.clone(), "Kept in My Stuff", &["stuff"]),
        }
    }

    /// It's being kept, or taken out.
    #[must_use]
    pub fn is_keeping(&self, k: &Keep) -> bool {
        self.kept_as(k).map_or_else(|| self.is_going("stuff.save", &k.args), |id| self.is_going("stuff.remove", &json!({ "id": id })))
    }

    #[must_use]
    pub fn part_of(&self, task: &str, turn: &str, b: &Value, at: [f32; 2]) -> Option<Part> {
        let name = crate::remarks::block_name(b)?;
        let media = matches!(s(b, "type"), "image" | "video");
        let path = Some(s(b, "path")).filter(|p| media && !p.is_empty() && !p.starts_with("http"));
        let pic = (s(b, "type") == "image").then(|| file_of(task, s(b, "path")));
        Some(Part { name, at, keep: of(task, turn, b), path: path.map(str::to_owned), pic })
    }

    /// Every picture and video there is where you are, in the order they came: what you sent and what answers show, or
    /// what's in My Stuff.
    fn gallery(&self) -> Vec<Seen> {
        let mut out: Vec<Seen> = Vec::new();
        let mut add = |x: Seen| {
            if !out.iter().any(|y| y.key() == x.key()) {
                out.push(x);
            }
        };
        if self.page == crate::state::Page::Stuff {
            for it in self.got("stuff").as_array().into_iter().flatten() {
                match s(it, "kind") {
                    "image" => add(Seen::Pic(crate::stuff::file_of(it))),
                    "video" => add(Seen::Film(self.link.address(&crate::stuff::file_of(it)), s(it, "title").to_owned())),
                    _ => {}
                }
            }
            return out;
        }
        let id = self.draft_key();
        for t in &self.turns {
            for a in t.sent.iter().filter(|a| s(a, "mime").starts_with("image/")) {
                add(Seen::Pic(format!("/api/uploads/{}", s(a, "id"))));
            }
            for b in &t.blocks {
                match s(b, "type") {
                    "image" => add(Seen::Pic(file_of(id, s(b, "path")))),
                    "question" => {
                        for o in b["options"].as_array().into_iter().flatten().filter(|o| !s(o, "path").is_empty()) {
                            add(Seen::Pic(file_of(id, s(o, "path"))));
                        }
                    }
                    "video" if !s(b, "path").is_empty() => {
                        let name = [s(b, "caption"), s(b, "source"), s(b, "path")].into_iter().find(|x| !x.is_empty()).unwrap_or_default();
                        let name = if s(b, "caption").is_empty() { name.rsplit('/').next().unwrap_or(name) } else { name };
                        add(Seen::Film(self.on(id).address(&file_of(id, s(b, "path"))), name.to_owned()));
                    }
                    _ => {}
                }
            }
        }
        out
    }

    /// Where the open one is among them: its place and how many there are.
    #[must_use]
    pub fn zoomed(&self) -> Option<(usize, usize)> {
        let open = self.zoom.as_deref().or_else(|| self.watching.as_ref().map(|w| w.0.as_str()))?;
        let all = self.gallery();
        Some((all.iter().position(|k| k.key() == open)?, all.len())).filter(|x| x.1 > 1)
    }

    /// The choice the open picture is of, while its question waits: what it's called, and what picks it.
    #[must_use]
    pub fn open_choice(&self) -> Option<(String, Pick)> {
        let open = self.zoom.as_deref()?;
        let of = |task: &str, b: &Value| {
            let all = b["options"].as_array().filter(|_| s(b, "type") == "question")?;
            all.iter().find(|o| !s(o, "path").is_empty() && file_of(task, s(o, "path")) == open).cloned()
        };
        if let Some(c) = self.call.as_ref().filter(|c| c.picked.is_none())
            && let Some(o) = c.screen.iter().find_map(|b| of(&c.task, b))
        {
            return Some((s(&o, "label").to_owned(), Pick::OnCall));
        }
        let id = self.draft_key();
        let asked = self.turns.iter().rev().flat_map(|t| t.blocks.iter().rev().map(move |b| (t, b)));
        let o = asked.filter(|(t, b)| t.waits(b, &self.turns)).find_map(|(_, b)| of(id, b))?;
        Some((s(&o, "label").to_owned(), Pick::Reply(id.to_owned(), crate::ui::blocks::reply_of(&o).to_owned())))
    }

    /// Picks the choice whose picture is open, and puts the picture away.
    pub fn pick_open(&mut self, tx: &mut rune::Tx) {
        let Some((name, pick)) = self.open_choice() else { return };
        self.zoom = None;
        match pick {
            Pick::OnCall => self.pick_on_call(&name),
            Pick::Reply(id, say) => self.answer(&id, None, &say, tx),
        }
    }

    /// The one after it or before it, picture or video; from the last it goes round to the first.
    pub fn next_pic(&mut self, by: isize) {
        let Some((at, _)) = self.zoomed() else { return };
        let mut all = self.gallery();
        let to = all.swap_remove((at.cast_signed() + by).rem_euclid(all.len().cast_signed()).cast_unsigned());
        self.end_watching();
        self.zoom = None;
        match to {
            Seen::Pic(key) => {
                self.want_pic(&key);
                self.zoom = Some(key);
            }
            Seen::Film(url, name) => self.watch_film(&url, &name),
        }
    }
}

/// How a choice is picked: on the call that shows it, or as a reply to its task.
pub enum Pick {
    OnCall,
    Reply(String, String),
}

/// Something that opens over the page.
enum Seen {
    Pic(String),
    /// where it plays from, and its name
    Film(String, String),
}

impl Seen {
    fn key(&self) -> &str {
        match self {
            Self::Pic(k) | Self::Film(k, _) => k,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{hash, of};
    use serde_json::json;
    use wisp_protocol::Row;

    use crate::link::{Link, News};
    use crate::state::{App, Page};

    #[test]
    fn an_open_picture_goes_on_to_the_next_picture_or_video() {
        let mut a = App::with(Link::offline());
        let row = |e: &str, id: &str, v: serde_json::Value| Row { e: e.to_owned(), id: id.to_owned(), v };
        let t = json!({ "id": "t", "state": "review", "created_at": 1, "updated_at": 2 });
        let sent = json!([{ "id": "up", "name": "me.png", "mime": "image/png" }, { "id": "doc", "name": "a.txt", "mime": "text/plain" }]);
        let blocks = json!([{ "type": "video", "path": "/tmp/a.mp4", "caption": "The film" }, { "type": "image", "path": "/tmp/b.png" }]);
        let turn = json!({ "id": "u", "idx": 0, "session_id": "t", "status": "done", "prompt": "Look", "answer": "",
            "body": { "attachments": sent }, "attachments": sent, "presentation": { "blocks": blocks } });
        a.hear(vec![News::Snapshot("list".to_owned(), vec![row("session", "t", t.clone())])]);
        a.go(Page::Task("t".to_owned()));
        a.hear(vec![News::Snapshot("session:t".to_owned(), vec![row("session", "t", t), row("turn", "u", turn)])]);
        a.zoom = Some("/api/uploads/up".to_owned());
        assert_eq!(a.zoomed(), Some((0, 3)));
        a.next_pic(1);
        assert_eq!((a.zoom.as_deref(), a.watching.as_ref().map(|w| w.1.as_str())), (None, Some("The film")));
        a.next_pic(1);
        assert!(a.watching.is_none() && a.zoom.as_deref().is_some_and(|z| z.contains("b.png")));
        a.next_pic(1);
        assert_eq!(a.zoomed(), Some((0, 3)), "round to the first");
    }

    #[test]
    fn a_thing_is_kept_under_the_name_every_app_gives_it() {
        // the web app's own hash of the same words
        assert_eq!(hash("a"), "3t3a");
        let b = json!({ "type": "image", "path": "/tmp/a.png", "source": "shots/a.png", "caption": "The **new** page" });
        let k = of("t1", "u1", &b).unwrap();
        assert_eq!(k.key, "t1|u1|media:shots/a.png");
        assert_eq!((k.args["file"].as_str(), k.args["title"].as_str()), (Some("/tmp/a.png"), Some("The new page")));
        let c = of("t1", "u1", &json!({ "type": "code", "code": "a", "file": "src/x.rs", "language": "rust" })).unwrap();
        assert_eq!((c.key.as_str(), c.args["title"].as_str()), ("t1|u1|code:src/x.rs:3t3a", Some("x.rs")));
        assert!(of("t1", "u1", &json!({ "type": "image", "path": "https://x.dev/a.png" })).is_none());
        assert!(of("t1", "u1", &json!({ "type": "tests" })).is_none());
    }
}
