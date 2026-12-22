//! What the prompt box offers as you type: `@` names a task, a member or a file, `/` does something at once.

use std::fmt::Write as _;

use rune::Tx;
use serde_json::json;
use wisp_view::model::s;

use crate::link::For;
use crate::state::{App, Page};

/// The commands an open task's box knows, and what each is for.
const ON_TASK: [(&str, &str); 4] = [
    ("btw", "Ask on the side, without stopping the work"),
    ("side", "Talk it over beside this task"),
    ("goal", "Keep going until this holds"),
    ("compact", "Shorten what the agent keeps in mind"),
];
const ON_NEW: [(&str, &str); 4] = [
    ("goal", "Keep going until this holds"),
    ("sandbox", "Work in a new sandbox"),
    ("draft", "Keep it as a draft, to start when you like"),
    ("after", "Start once another task is settled: @ picks it"),
];
/// How many it offers at once.
const MOST: usize = 8;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub label: String,
    pub detail: String,
    /// what takes the place of what was typed
    pub insert: String,
    /// `wisp:id` or `crew:id` for a name sent as a link
    pub link: String,
}

#[derive(Debug, Default)]
pub struct Suggest {
    /// where the `@` or `/` is
    pub start: usize,
    pub at: usize,
    pub items: Vec<Item>,
}

/// What the caret is in: its mark, where it begins and what follows it.
fn typed(before: &str) -> Option<(char, usize, &str)> {
    if let Some(q) = before.strip_prefix('/').filter(|q| !q.contains(char::is_whitespace)) {
        return Some(('/', 0, q));
    }
    let start = before.rfind('@')?;
    let q = &before[start + 1..];
    let opens = start == 0 || before[..start].ends_with(char::is_whitespace);
    (opens && !q.contains(char::is_whitespace)).then_some(('@', start, q))
}

/// The files whose name or path holds `q`: names that start with it first, the shortest first.
pub fn files<'a>(all: &'a [String], q: &str) -> Vec<&'a str> {
    let q = q.to_lowercase();
    let mut got: Vec<(u8, &str)> = all
        .iter()
        .filter_map(|f| {
            let name = f.rsplit('/').next().unwrap_or(f).to_lowercase();
            let rank = if name.starts_with(&q) {
                0
            } else if name.contains(&q) {
                1
            } else if f.to_lowercase().contains(&q) {
                2
            } else {
                return None;
            };
            Some((rank, f.as_str()))
        })
        .collect();
    got.sort_by_key(|(r, f)| (*r, f.len()));
    got.into_iter().map(|x| x.1).collect()
}

/// `@Title` as it's sent, `@[Title](scheme:id)`, wherever it's a whole word.
pub fn encoded(text: &str, names: &[(String, String)]) -> String {
    let mut names: Vec<&(String, String)> = names.iter().filter(|n| !n.0.is_empty()).collect();
    names.sort_by_key(|n| std::cmp::Reverse(n.0.len()));
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('@') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let word = out.is_empty() || out.ends_with(char::is_whitespace);
        let hit = names.iter().find(|n| {
            word && after
                .strip_prefix(n.0.as_str())
                .is_some_and(|x| x.chars().next().is_none_or(|c| c.is_whitespace() || ".,;:!?)]}\"".contains(c)))
        });
        if let Some((title, link)) = hit {
            let _ = write!(out, "@[{title}]({link})");
            rest = &after[title.len()..];
        } else {
            out.push('@');
            rest = after;
        }
    }
    out + rest
}

/// Sent text as it was typed: each `@[Title](scheme:id)` is `@Title` again.
#[must_use]
pub fn decoded(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("@[") {
        out.push_str(&rest[..at]);
        let x = &rest[at + 2..];
        let named = x.split_once("](").and_then(|(t, y)| {
            let (link, after) = y.split_once(')')?;
            let known = ["wisp:", "crew:", "stuff:"].iter().any(|p| link.starts_with(p));
            (known && !t.contains(['\n', ']']) && !link.contains(char::is_whitespace)).then_some((t, after))
        });
        out.push('@');
        if let Some((title, after)) = named {
            out.push_str(title);
            rest = after;
        } else {
            rest = &rest[at + 1..];
        }
    }
    out + rest
}

impl App {
    /// The box changed: what fits where the caret is.
    pub fn suggest(&mut self) {
        // the first letter of an answer: whether the agent still has the conversation at hand
        if !self.starts() && self.drafts.get(self.draft_key()).is_some_and(|d| d.text.chars().count() == 1) {
            let id = self.draft_key().to_owned();
            if self.open_of(&id).is_some_and(|o| o.running().is_none()) {
                self.read(&format!("cold:{id}"), "runtime.cold", json!({ "id": id }));
            }
        }
        self.suggest = None;
        let key = self.draft_key().to_owned();
        let Some(d) = self.drafts.get(&key) else { return };
        let Some(before) = d.text.get(..d.focus.min(d.text.len())) else { return };
        let Some((mark, start, q)) = typed(before) else { return };
        let (q, start) = (q.to_owned(), start);
        let items = if mark == '/' { self.commands(&q) } else { self.named_by(&q) };
        if !items.is_empty() {
            self.suggest = Some(Suggest { start, at: 0, items });
        }
    }

    fn commands(&self, q: &str) -> Vec<Item> {
        let list: &[(&str, &str)] = if self.starts() { &ON_NEW } else { &ON_TASK };
        list.iter()
            .filter(|(name, _)| name.starts_with(&q.to_lowercase()))
            .map(|(name, says)| Item {
                label: format!("/{name}"),
                detail: (*says).to_owned(),
                insert: format!("/{name} "),
                link: String::new(),
            })
            .collect()
    }

    fn named_by(&mut self, q: &str) -> Vec<Item> {
        let low = q.to_lowercase();
        let has = |x: &str| x.to_lowercase().contains(&low);
        let mut out: Vec<Item> = self
            .crew
            .iter()
            .filter(|m| has(s(m, "name")))
            .take(3)
            .map(|m| Item {
                label: s(m, "name").to_owned(),
                detail: s(m, "role").to_owned(),
                insert: format!("@{} ", s(m, "name")),
                link: format!("crew:{}", s(m, "id")),
            })
            .collect();
        let root = match &self.page {
            Page::Task(id) => (id.clone(), json!({ "id": id })),
            Page::Member(_) => return out,
            _ => {
                let p = self.projects().list.iter().find(|p| p.id == self.pick.project).map_or_else(String::new, |p| p.path.clone());
                (format!("project:{p}"), json!({ "path": p }))
            }
        };
        if root.0 != "project:" {
            if let Some(all) = self.names.get(&root.0) {
                out.extend(files(all, q).into_iter().take(MOST - 3 - out.len().min(3)).map(|f| {
                    let (dir, name) = f.rsplit_once('/').unwrap_or(("", f));
                    Item { label: name.to_owned(), detail: dir.to_owned(), insert: format!("@{f} "), link: String::new() }
                }));
            } else {
                // asked once; the list fills in when it comes
                self.names.insert(root.0.clone(), Vec::new());
                let link = if self.starts() { self.there() } else { self.on(&root.0) };
                link.cmd("worktrees.files", root.1, For::Names(root.0));
            }
        }
        let mut tasks: Vec<_> = self.tasks.rows.iter().filter(|(id, t)| has(s(t, "title")) && self.draft_key() != id.as_str()).collect();
        tasks.sort_by_key(|(_, t)| std::cmp::Reverse(wisp_view::model::updated(t)));
        let left = MOST - out.len().min(MOST);
        out.extend(tasks.into_iter().take(left).map(|(id, t)| Item {
            label: s(t, "title").to_owned(),
            detail: "Task".to_owned(),
            insert: format!("@{} ", s(t, "title")),
            link: format!("wisp:{id}"),
        }));
        out
    }

    pub fn move_suggest(&mut self, by: isize) {
        if let Some(x) = &mut self.suggest {
            let n = x.items.len().cast_signed();
            x.at = (x.at.cast_signed() + by).rem_euclid(n.max(1)).cast_unsigned();
        }
    }

    pub fn pick_suggest(&mut self, i: usize, tx: &mut Tx) {
        let Some(x) = self.suggest.take() else { return };
        let Some(item) = x.items.get(i).cloned() else { return };
        let key = self.draft_key().to_owned();
        if let Some(d) = self.drafts.get_mut(&key) {
            let end = d.focus.min(d.text.len());
            let (Some(a), Some(b)) = (d.text.get(..x.start), d.text.get(end..)) else { return };
            let words = format!("{a}{}{b}", item.insert);
            let caret = x.start + item.insert.len();
            *d = rune::TextEdit::new(words);
            d.set_caret(caret);
        }
        if !item.link.is_empty() {
            let name = item.insert.trim().trim_start_matches('@').to_owned();
            let kept = self.linked.entry(key).or_default();
            if !kept.iter().any(|x| x.1 == item.link) {
                kept.push((name, item.link));
            }
        }
        tx.focus("prompt", false);
    }

    /// A message that is a command, done. False: words to send.
    pub fn slash(&mut self, text: &str) -> bool {
        let Some(rest) = text.strip_prefix('/') else { return false };
        let (name, words) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let words = words.trim().to_owned();
        let id = self.draft_key().to_owned();
        match (name, self.starts()) {
            ("goal", _) => {
                self.extra.goal = Some(rune::TextEdit::new(&words));
                self.clear_box();
                if !self.starts() && !words.is_empty() {
                    self.on(&id).cmd("goal.set", json!({ "id": id, "text": words, "kick": true }), For::Other);
                    self.extra.goal = None;
                }
            }
            ("sandbox", true) => {
                self.pick_place(crate::compose::Place::Sandbox);
                self.write(&words);
            }
            ("compact", false) => {
                self.on(&id).cmd("runtime.compact", json!({ "id": id }), For::Said("Shortening what it keeps in mind".to_owned()));
                self.clear_box();
            }
            ("btw", false) if !words.is_empty() => {
                self.on(&id).cmd("runtime.btw", json!({ "id": id, "question": words }), For::Aside(id.clone()));
                self.clear_box();
            }
            ("side", false) if !words.is_empty() => {
                self.on(&id).cmd("runtime.create", json!({ "prompt": words, "parentId": id }), For::Side);
                self.clear_box();
            }
            ("btw" | "side", false) => self.say("Say what you want to ask after it".to_owned()),
            _ => return false,
        }
        true
    }

    fn clear_box(&mut self) {
        self.write("");
    }
}

#[cfg(test)]
mod tests {
    use super::{decoded, encoded, files, typed};

    #[test]
    fn a_mark_opens_the_list_only_where_a_word_starts() {
        assert_eq!(typed("/go"), Some(('/', 0, "go")));
        assert_eq!(typed("/goal it holds"), None);
        assert_eq!(typed("fix @ma"), Some(('@', 4, "ma")));
        assert_eq!(typed("@"), Some(('@', 0, "")));
        assert_eq!(typed("me@home"), None);
        assert_eq!(typed("fix @math.js now"), None);
    }

    #[test]
    fn names_are_sent_as_links_and_read_back_as_names() {
        let names = [("Auth".to_owned(), "wisp:1".to_owned()), ("Auth bug".to_owned(), "wisp:2".to_owned())];
        let sent = encoded("see @Auth bug, then @Auth. not @Authentic or a@Auth", &names);
        assert_eq!(sent, "see @[Auth bug](wisp:2), then @[Auth](wisp:1). not @Authentic or a@Auth");
        assert_eq!(decoded(&sent), "see @Auth bug, then @Auth. not @Authentic or a@Auth");
        assert_eq!(decoded("@[x](http://a) @[y"), "@[x](http://a) @[y");
    }

    #[test]
    fn a_file_by_its_name_comes_before_one_by_its_folder() {
        let all: Vec<String> = ["math/index.js", "src/lib/math.js", "aftermath.txt", "readme.md"].map(str::to_owned).into();
        assert_eq!(files(&all, "math"), ["src/lib/math.js", "aftermath.txt", "math/index.js"]);
    }
}
