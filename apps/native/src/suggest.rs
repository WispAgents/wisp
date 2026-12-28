//! What the prompt box offers as you type: `@` names a task, a member or a file, `/` does something at once.

use std::fmt::Write as _;

use rune::Tx;
use serde_json::{Value, json};
use wisp_view::model::s;

use crate::link::For;
use crate::state::{App, Page};

/// The commands an open task's box knows, and what each is for.
const ON_TASK: [(&str, &str); 10] = [
    ("btw", "Ask on the side, without stopping the work"),
    ("side", "Talk it over beside this task"),
    ("goal", "Keep going until this holds"),
    ("compact", "Shorten what the agent keeps in mind"),
    ("draft", "Keep it as a draft of a new task"),
    ("after", "Start a new task once another is settled: @ picks it"),
    ("login", "Sign in to this task's agent"),
    ("wisp", "Change wisp itself: how it looks, or what it does"),
    ("feedback", "Tell the people who make wisp"),
    ("bug", "Tell them something broke"),
];
const ON_NEW: [(&str, &str); 8] = [
    ("goal", "Keep going until this holds"),
    ("sandbox", "Work in a new sandbox"),
    ("draft", "Keep it as a draft, to start when you like"),
    ("after", "Start once another task is settled: @ picks it"),
    ("terminal", "Work in the agent's own terminal"),
    ("wisp", "Change wisp itself: how it looks, or what it does"),
    ("feedback", "Tell the people who make wisp"),
    ("bug", "Tell them something broke"),
];
/// The ones that need nothing after them.
const AT_ONCE: [&str; 2] = ["/compact", "/login"];
/// The prompts you saved, as the automations page reads them.
const RECIPES: &str = "recipes";
const GOALS: &str = "goals-named";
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

/// The words for each of `n` blanks: `"two words"` is one, and the last takes all that's left.
fn split(text: &str, n: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut rest = text.trim();
    while !rest.is_empty() && out.len() < n {
        if out.len() + 1 == n {
            let whole = rest.strip_prefix('"').and_then(|x| x.strip_suffix('"')).filter(|x| !x.contains('"'));
            out.push(whole.unwrap_or(rest).to_owned());
            break;
        }
        let quoted = rest.strip_prefix('"').and_then(|x| x.split_once('"'));
        let (w, after) = quoted.unwrap_or_else(|| rest.split_once(char::is_whitespace).unwrap_or((rest, "")));
        out.push(w.to_owned());
        rest = after.trim_start();
    }
    out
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

/// The members a message begins with, and the words for them. None: it's for the task's own agent.
#[must_use]
pub fn asked_of(text: &str) -> Option<(Vec<String>, String)> {
    let mut ids: Vec<String> = Vec::new();
    let mut rest = text.trim_start();
    while let Some((name, after)) = rest.strip_prefix("@[").and_then(|x| x.split_once("](")) {
        let Some((id, more)) = after.strip_prefix("crew:").and_then(|x| x.split_once(')')) else { break };
        if name.contains(['\n', ']']) || id.is_empty() || id.contains(char::is_whitespace) {
            break;
        }
        if !ids.iter().any(|x| x == id) {
            ids.push(id.to_owned());
        }
        rest = more.trim_start_matches(|c: char| c.is_whitespace() || c == ',' || c == ':');
    }
    let words = rest.trim();
    (!ids.is_empty() && !words.is_empty()).then(|| (ids, words.to_owned()))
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
        self.look_for_link();
        self.warm();
        self.suggest = None;
        let key = self.draft_key().to_owned();
        let Some(d) = self.drafts.get(&key) else { return };
        let Some(before) = d.text.get(..d.focus.min(d.text.len())) else { return };
        if let Some(q) = before.strip_prefix("/goal ").map(str::to_owned) {
            let items = self.goals_by(&q);
            if !items.is_empty() {
                self.suggest = Some(Suggest { start: 0, at: 0, items });
            }
            return;
        }
        let Some((mark, start, q)) = typed(before) else { return };
        let (q, start) = (q.to_owned(), start);
        let items = if mark == '/' { self.commands(&q) } else { self.named_by(&q) };
        if !items.is_empty() {
            self.suggest = Some(Suggest { start, at: 0, items });
        }
    }

    /// The goals you gave a name (`goals:` in a file), by it or by their words: the wisp knows one by its name alone.
    fn goals_by(&self, q: &str) -> Vec<Item> {
        let low = q.trim().to_lowercase();
        let all: Vec<&Value> = self.got(GOALS).as_array().into_iter().flatten().filter(|g| !s(g, "name").is_empty()).collect();
        if all.iter().any(|g| s(g, "name").to_lowercase() == low) {
            return Vec::new();
        }
        let mut got: Vec<(bool, &Value)> = all
            .into_iter()
            .map(|g| (!s(g, "name").to_lowercase().starts_with(&low), g))
            .filter(|(far, g)| !far || (!low.is_empty() && format!("{}\n{}", s(g, "name"), s(g, "text")).to_lowercase().contains(&low)))
            .collect();
        got.sort_by_key(|(far, g)| (*far, s(g, "name").to_lowercase()));
        got.into_iter()
            .take(MOST)
            .map(|(_, g)| Item {
                label: s(g, "name").to_owned(),
                detail: crate::ui::home::first_line(s(g, "text")),
                insert: format!("/goal {}", s(g, "name")),
                link: String::new(),
            })
            .collect()
    }

    /// The commands, then the prompts you saved, by their names.
    fn commands(&mut self, q: &str) -> Vec<Item> {
        if q.is_empty() || !self.reads.contains_key(RECIPES) {
            self.read(RECIPES, "automations.tasks", json!({}));
            self.read(GOALS, "goal.declared", json!({}));
        }
        let list: &[(&str, &str)] = if self.starts() { &ON_NEW } else { &ON_TASK };
        let low = q.to_lowercase();
        let own = self.got(RECIPES).as_array().into_iter().flatten().filter(|r| s(r, "name").to_lowercase().starts_with(&low));
        let own = own.map(|r| Item {
            label: format!("/{}", s(r, "name")),
            detail: crate::ui::home::first_line(s(r, "prompt")).clone(),
            insert: format!("/{} ", s(r, "name")),
            link: String::new(),
        });
        let open = !self.starts();
        let taken = |k: &str| ON_NEW.iter().chain(&ON_TASK).any(|(n, _)| *n == k);
        let theirs =
            self.acts().into_iter().filter(|a| a.slash.starts_with(&low) && !a.slash.is_empty() && (open || !a.task) && !taken(&a.slash));
        let theirs = theirs.map(|a| Item {
            label: format!("/{}", a.slash),
            detail: format!("{}, {}", a.title, a.from),
            insert: format!("/{} ", a.slash),
            link: String::new(),
        });
        list.iter()
            .filter(|(name, _)| name.starts_with(&q.to_lowercase()))
            .map(|(name, says)| Item {
                label: format!("/{name}"),
                detail: (*says).to_owned(),
                insert: format!("/{name} "),
                link: String::new(),
            })
            .chain(theirs)
            .chain(own)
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
        if !self.reads.contains_key("stuff") {
            self.read("stuff", "stuff.list", json!({}));
        }
        let kept = self.kept_things().filter(|x| !low.is_empty() && crate::stuff::matches(x, &low)).take(3);
        let kept: Vec<Item> = kept
            .map(|x| Item {
                label: s(x, "title").to_owned(),
                detail: format!("My Stuff, {}", crate::ui::stuff::kind_name(s(x, "kind")).to_lowercase()),
                insert: format!("@{} ", crate::stuff::linkable(s(x, "title"))),
                link: format!("stuff:{}", s(x, "id")),
            })
            .collect();
        out.extend(kept);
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
                out.extend(files(all, q).into_iter().take((MOST - 2).saturating_sub(out.len())).map(|f| {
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
            label: crate::plain::step(s(t, "title")).unwrap_or_else(|| s(t, "title").to_owned()),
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
        // a goal: one you gave a name, or the words asked for where who checks it is asked too
        if x.start == 0 && self.drafts.get(self.draft_key()).is_some_and(|d| d.text == "/goal ") {
            self.suggest();
            if self.suggest.is_none() {
                self.slash("/goal", tx);
            }
            return;
        }
        // one that takes no words is done at once
        if x.start == 0 && AT_ONCE.contains(&item.insert.trim()) && self.drafts.get(self.draft_key()).is_some_and(|d| d.text == item.insert)
        {
            self.slash(item.insert.trim(), tx);
        }
    }

    /// A message that is a command, done. False: words to send.
    pub fn slash(&mut self, text: &str, tx: &mut Tx) -> bool {
        let Some(rest) = text.strip_prefix('/') else { return false };
        let (name, words) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
        let words = words.trim().to_owned();
        let id = self.draft_key().to_owned();
        match (name, self.starts()) {
            ("goal", _) => {
                self.clear_box();
                if words.is_empty() {
                    if self.extra.goal.is_some() { self.to_goal(tx) } else { self.write_goal(tx) }
                } else if self.starts() {
                    self.extra.goal = Some(rune::TextEdit::new(&words));
                    self.ask_judges();
                } else {
                    self.set_goal(&id, &words);
                    self.drop_goal();
                }
            }
            ("sandbox", true) => {
                self.pick_place(crate::compose::Place::Sandbox(String::new()));
                self.write(&words);
            }
            ("compact", false) => {
                self.compact(&id);
                self.clear_box();
            }
            ("btw", false) if !words.is_empty() => {
                if let Some(o) = self.open.as_mut().filter(|o| o.task == id) {
                    o.asked.push(json!({ "question": words }));
                }
                self.on(&id).cmd("runtime.btw", json!({ "id": id, "question": words }), For::Aside(id.clone(), words.clone()));
                self.clear_box();
            }
            ("side", false) => {
                self.clear_box();
                if words.is_empty() { self.new_side(tx) } else { self.ask_side(&words) }
            }
            ("login", false) if words.is_empty() => {
                let p = self.run_of(&id);
                self.sign_in(&p.agent, "");
                self.clear_box();
            }
            ("feedback" | "bug", _) => {
                self.clear_box();
                if words.is_empty() {
                    self.feedback(name == "bug", tx);
                } else {
                    let mut a = json!({ "text": words, "source": "command" });
                    if name == "bug" {
                        a["kind"] = json!("bug");
                    }
                    if !id.is_empty() {
                        a["sessionId"] = json!(id);
                    }
                    self.act("telemetry.feedback", a, "Sent. Thank you", &[]);
                }
            }
            // with words it's sent as any prompt is, marked
            ("wisp" | "plugin", _) if words.is_empty() => {
                self.clear_box();
                self.ask_change();
            }
            ("wisp" | "plugin", _) => return false,
            ("btw", false) => self.say("Say what you want to ask after it".to_owned()),
            _ => return self.act_said(name, &words) || self.recipe_said(name, &words, tx),
        }
        true
    }

    /// A plugin's command: what it does, with the words typed after it.
    fn act_said(&mut self, name: &str, words: &str) -> bool {
        let open = !self.starts();
        let Some(a) = self.acts().into_iter().find(|a| !a.slash.is_empty() && a.slash == name && (open || !a.task)) else { return false };
        self.clear_box();
        self.start_with(&a.id, None, words);
        true
    }

    /// A recipe by its name: run at once when the words fill its blanks, asked for when they don't.
    fn recipe_said(&mut self, name: &str, words: &str, tx: &mut Tx) -> bool {
        let Some(r) = self.got(RECIPES).as_array().and_then(|l| l.iter().find(|r| s(r, "name").eq_ignore_ascii_case(name))) else {
            return false;
        };
        let (own, blanks) = (s(r, "name").to_owned(), crate::ui::autos::blanks(r).len());
        let given = split(words, blanks);
        self.clear_box();
        if given.len() < blanks {
            self.run_recipe(&own, tx);
            // what was typed fills the first ones
            if let Some(x) = &mut self.sheet {
                for (f, w) in x.fields.iter_mut().zip(given) {
                    f.text = rune::TextEdit::new(w);
                }
            }
            return true;
        }
        let mut a = json!({ "name": own, "words": given });
        if self.starts() {
            let p = self.this_folder();
            if !p.is_empty() {
                a["over"] = json!({ "project": p });
            }
        } else {
            a["over"] = json!({ "parentId": self.draft_key(), "project": null });
        }
        self.act("automations.task.run", a, "", &[]);
        true
    }

    fn clear_box(&mut self) {
        self.write("");
    }
}

#[cfg(test)]
mod tests {
    use super::{asked_of, decoded, encoded, files, split, typed};

    #[test]
    fn a_mark_opens_the_list_only_where_a_word_starts() {
        assert_eq!(typed("/go"), Some(('/', 0, "go")));
        assert_eq!(typed("/goal it holds"), None);
        assert_eq!(typed("fix @ma"), Some(('@', 4, "ma")));
        assert_eq!(typed("@"), Some(('@', 0, "")));
        let two = asked_of("@[Ada](crew:a1), @[Bo](crew:b2) check this with @[Cy](crew:c3)");
        assert_eq!(two, Some((vec!["a1".into(), "b2".into()], "check this with @[Cy](crew:c3)".into())));
        assert_eq!(asked_of("@[Ada](crew:a1)"), None);
        assert_eq!(asked_of("@[A task](wisp:x) go"), None);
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
    fn words_fill_blanks_in_order() {
        assert_eq!(split("2.4.0 main branch", 2), ["2.4.0", "main branch"]);
        assert_eq!(split("\"two words\" b", 2), ["two words", "b"]);
        assert_eq!(split("\"the page is blank\"", 1), ["the page is blank"]);
        assert_eq!(split("one", 2), ["one"]);
        assert_eq!(split("extra", 0), [] as [std::string::String; 0]);
    }

    #[test]
    fn a_file_by_its_name_comes_before_one_by_its_folder() {
        let all: Vec<String> = ["math/index.js", "src/lib/math.js", "aftermath.txt", "readme.md"].map(str::to_owned).into();
        assert_eq!(files(&all, "math"), ["src/lib/math.js", "aftermath.txt", "math/index.js"]);
    }
}
