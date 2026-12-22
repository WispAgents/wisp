//! What an answer holds that's worth keeping: a picture, a video, a doc or code goes in My Stuff with a press, and
//! comes out with another. Pictures and videos can also be copied and shown in their folder.

use rune::Tx;
use serde_json::{Value, json};
use wisp_view::model::s;

use crate::pics::{Pic, file_of};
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

    #[must_use]
    pub fn part_of(&self, task: &str, turn: &str, b: &Value, at: [f32; 2]) -> Option<Part> {
        let name = crate::remarks::block_name(b)?;
        let media = matches!(s(b, "type"), "image" | "video");
        let path = Some(s(b, "path")).filter(|p| media && !p.is_empty() && !p.starts_with("http"));
        let pic = (s(b, "type") == "image").then(|| file_of(task, s(b, "path")));
        Some(Part { name, at, keep: of(task, turn, b), path: path.map(str::to_owned), pic })
    }

    pub fn copy_pic(&mut self, key: &str, tx: &mut Tx) {
        let Some(Pic::Here(i)) = self.pics.get(key) else { return };
        tx.copy_image_then(i, |s: &mut Self, r, _| {
            s.say(if r.is_ok() { "Copied the picture" } else { "The picture couldn't be copied" }.to_owned());
        });
    }

    /// Every picture of the open task's answers, in the order they came.
    fn gallery(&self) -> Vec<String> {
        let id = self.draft_key();
        let all = self.turns.iter().flat_map(|t| &t.blocks).filter(|b| s(b, "type") == "image");
        let mut out: Vec<String> = Vec::new();
        for b in all {
            let k = file_of(id, s(b, "path"));
            if !out.contains(&k) {
                out.push(k);
            }
        }
        out
    }

    /// Where the open one is among them: its place and how many there are.
    #[must_use]
    pub fn zoomed(&self) -> Option<(usize, usize)> {
        let (key, all) = (self.zoom.as_ref()?, self.gallery());
        Some((all.iter().position(|k| k == key)?, all.len())).filter(|x| x.1 > 1)
    }

    pub fn next_pic(&mut self, by: isize) {
        let Some((at, _)) = self.zoomed() else { return };
        let all = self.gallery();
        let to = all[(at.cast_signed() + by).rem_euclid(all.len().cast_signed()).cast_unsigned()].clone();
        self.want_pic(&to);
        self.zoom = Some(to);
    }
}

#[cfg(test)]
mod tests {
    use super::{hash, of};
    use serde_json::json;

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
