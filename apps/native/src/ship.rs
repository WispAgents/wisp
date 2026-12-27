//! Ship it: what would go out, asked in a form with the words already in it, and how it's going once it's sent.

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::desk::{Kind, Sheet, field};
use crate::review::{count, n, yes};
use crate::state::App;

/// What's happening to a task that ships, in a word or two.
#[must_use]
pub fn shipping(t: &Value) -> Option<&'static str> {
    let x = t.get("shipping").filter(|x| x.is_object())?;
    Some(match s(x, "step") {
        "commit" => "Committing",
        "push" => "Pushing",
        "pr" => "Opening the pull request",
        _ => "Shipping",
    })
}

/// The Steward's mode for the form: what the task has, else what Settings says.
fn green(t: &Value, set: &str) -> &'static str {
    let st = t.get("steward").filter(|x| x.is_object());
    let mode = match st {
        Some(x) if s(x, "step") == "stopped" => "off",
        Some(x) => s(x, "mode"),
        None => set,
    };
    match mode {
        "fix" => "fix",
        "review" => "review",
        _ => "off",
    }
}

/// Where it goes: "wisp/limit into main, 2 files and 1 commit".
fn route(v: &Value) -> String {
    let (dirty, ahead) = (n(v, "dirty"), n(v, if n(v, "unpushed") > 0 { "unpushed" } else { "ahead" }));
    let mut what = Vec::new();
    if dirty > 0 {
        what.push(format!("{} to commit", count(dirty, "file")));
    }
    if ahead > 0 {
        what.push(count(ahead, "commit"));
    }
    let what = if what.is_empty() { String::new() } else { format!(": {}", what.join(" and ")) };
    let repo = if s(v, "repo").is_empty() { String::new() } else { format!("{}, ", s(v, "repo")) };
    format!("{repo}{} into {}{what}", s(v, "branch"), if s(v, "base").is_empty() { "main" } else { s(v, "base") })
}

/// The pull request that's already open for this work.
fn open_pr(v: &Value) -> i64 {
    v.get("pr").filter(|p| s(p, "state") == "OPEN").map_or(0, |p| n(p, "number"))
}

/// Why it can't go out.
fn stopped(v: &Value) -> Option<&'static str> {
    let repos: Vec<&Value> = v.get("repos").and_then(Value::as_array).map_or_else(|| vec![v], |r| r.iter().collect());
    if repos.iter().all(|r| s(r, "remote").is_empty()) {
        return Some("This repo has no origin remote, so there's nowhere to push.");
    }
    let some = |r: &&Value| n(r, "dirty") + n(r, "ahead") + n(r, "unpushed") > 0;
    (!repos.iter().any(some)).then_some("Nothing to ship yet: the branch has no changes.")
}

impl App {
    /// Opens at once; what would ship fills it in place.
    pub fn ship_sheet(&mut self, tx: &mut rune::Tx) {
        let id = self.draft_key().to_owned();
        let mut wait = Sheet::new("Pull request", "Open it", |_, _| {}).note("Reading what would go out");
        wait.busy = true;
        self.open_sheet(wait, tx);
        self.then(&id.clone(), "ship.view", json!({ "session": id }), move |s, r| {
            // closed, or something else was opened meanwhile
            if !s.sheet.as_ref().is_some_and(|x| x.busy && x.fields.is_empty()) {
                return;
            }
            match r {
                Ok(v) => match stopped(&v) {
                    Some(why) => {
                        s.sheet = None;
                        s.say(why.to_owned());
                    }
                    None => s.ship_form(&id, &v, &Value::Null, ""),
                },
                Err(e) => {
                    s.sheet = None;
                    s.say(if e.contains("worktree sessions") {
                        "It works in your own folder, so it has no branch of its own to ship".to_owned()
                    } else {
                        e
                    });
                }
            }
        });
    }

    /// The form: `had` is what was typed before, when it comes back with what went wrong.
    fn ship_form(&mut self, id: &str, v: &Value, had: &Value, bad: &str) {
        let t = self.task(id).cloned().unwrap_or(Value::Null);
        let (pr, dirty) = (open_pr(v), n(v, "dirty") > 0);
        let set = self.conf.get("ship.steward").and_then(|x| x.get("value")).and_then(Value::as_str).unwrap_or("off");
        let was = |k: &str| if had.is_null() { s(v, k).to_owned() } else { s(had, k).to_owned() };
        let on = |k: &str| yes(had, k);
        let go = match (pr, dirty) {
            (0, _) => "Open pull request".to_owned(),
            (p, true) => format!("Commit and push to #{p}"),
            (p, false) => format!("Push to #{p}"),
        };
        let (me, seen) = (id.to_owned(), v.clone());
        let mut f = Sheet::new("Pull request", &go, move |s, x| s.ship_now(&me, &seen, &x));
        let repos = v.get("repos").and_then(Value::as_array).filter(|r| r.len() > 1);
        let mut note = repos.map_or_else(|| route(v), |r| r.iter().map(route).collect::<Vec<_>>().join("\n"));
        let waiting = self.comments.get(id).map_or(0, Vec::len);
        if waiting > 0 {
            let _ = std::fmt::Write::write_fmt(
                &mut note,
                format_args!(
                    "\nYou have {} you haven't sent. The agent doesn't know of it.",
                    crate::review::count(i64::try_from(waiting).unwrap_or(0), "comment")
                ),
            );
        }
        f = f.note(note);
        let green = if had.is_null() { green(&t, set).to_owned() } else { s(had, "steward").to_owned() };
        if pr == 0 {
            f = f
                .with(field("title", "Title", Kind::Line).must().is(&was("title")))
                .with(field("body", "What it says", Kind::Area).is(&was("body")));
        } else if dirty {
            f = f.with(field("title", "Commit message", Kind::Line).must().is(&was("title")));
        }
        let keep = [("off", "No"), ("fix", "Fix what fails"), ("review", "Fix it and get it reviewed")];
        let keep = keep.map(|(a, b)| (a.to_owned(), b.to_owned())).to_vec();
        f = f.with(field("steward", "Keep it green", Kind::Pick(keep)).is(&green));
        if pr == 0 {
            f = f.with(field("draft", "Open it as a draft", Kind::Switch).on(on("draft")));
        }
        if yes(v, "hasWisp") {
            f = f.with(field("saveTask", "Keep the task's story in the repo", Kind::Switch).hint("In its .wisp folder").on(on("saveTask")));
        }
        bad.clone_into(&mut f.bad);
        if pr == 0 {
            let who = self.named(s(&t, "agent"), "").0;
            let (me, seen) = (id.to_owned(), v.clone());
            f = f.also(&format!("Have {who} write it"), move |s| s.ship_write(&me, &seen));
        }
        f.was = Some(f.typed());
        self.sheet = Some(f);
        self.focus = Some(if pr == 0 || dirty { "f-title" } else { "sheet-go" });
    }

    /// Its own agent writes the title and the words.
    fn ship_write(&mut self, id: &str, v: &Value) {
        let Some(f) = self.sheet.as_mut() else { return };
        f.busy = true;
        let (me, v) = (id.to_owned(), v.clone());
        let had = f.typed();
        let who = self.named(s(self.task(id).unwrap_or(&Value::Null), "agent"), "").0;
        self.then(id, "ship.write", json!({ "session": id }), move |s, r| {
            if !s.sheet.as_ref().is_some_and(|x| x.busy) {
                return;
            }
            let mut had = had;
            let bad = match r {
                Ok(x) => {
                    for k in ["title", "body"] {
                        if !wisp_view::model::s(&x, k).is_empty() {
                            had[k] = x[k].clone();
                        }
                    }
                    String::new()
                }
                Err(e) if e.contains("didn't write") => format!("{who} didn't write it this time. Try again, or write it yourself."),
                Err(e) => e,
            };
            s.ship_form(&me, &v, &had, &bad);
        });
    }

    fn ship_now(&mut self, id: &str, v: &Value, x: &Value) {
        let pr = open_pr(v);
        let mut a = json!({ "session": id, "title": if s(x, "title").is_empty() { s(v, "title") } else { s(x, "title") },
            "body": if pr == 0 { s(x, "body") } else { s(v, "body") }, "draft": yes(x, "draft"), "saveTask": yes(x, "saveTask") });
        let t = self.task(id).unwrap_or(&Value::Null);
        let was = green(t, "off");
        // "No" on a task that never had one is nothing to say
        if s(x, "steward") != "off" || was != "off" {
            a["steward"] = json!(s(x, "steward"));
        }
        self.say(if pr == 0 { "Opening the pull request".to_owned() } else { format!("Pushing to #{pr}") });
        let (me, v, x) = (id.to_owned(), v.clone(), x.clone());
        self.then(id, "ship.ship", a, move |s, r| match r {
            Ok(_) => {
                s.say(if pr == 0 { "Pull request opened".to_owned() } else { format!("Pushed to #{pr}") });
                if let Some(p) = s.panel_of(&me) {
                    p.prs = None;
                }
                s.files_again_of(&me);
            }
            // its words come back, with what went wrong; elsewhere by now, only that is said
            Err(e) if s.draft_key() == me && s.sheet.is_none() => s.ship_form(&me, &v, &x, &e),
            Err(e) => s.say(e),
        });
    }

    /// Keeps a pull request green, or stops. What's on screen says so at once: the wisp's own word follows.
    pub fn keep_green(&mut self, id: &str, url: &str, mode: &str) {
        let now = if mode == "off" { Value::Null } else { json!({ "mode": mode, "step": "watching" }) };
        if let Some(t) = self.tasks.rows.get_mut(id) {
            let own = t.pointer("/pr/url").and_then(Value::as_str) == Some(url);
            let at = t
                .get_mut("prs")
                .and_then(Value::as_array_mut)
                .and_then(|l| l.iter_mut().find(|x| x.pointer("/pr/url").and_then(Value::as_str) == Some(url)));
            match at {
                Some(x) if !own => x["steward"] = now,
                _ if own => t["steward"] = now,
                _ => {}
            }
        }
        let said = if mode == "off" { "It's left alone from here" } else { "It's fixing it until it's green" };
        self.act("ship.steward", json!({ "session": id, "pr": url, "mode": mode }), said, &[]);
    }

    pub fn attach_sheet(&mut self, id: &str, tx: &mut rune::Tx) {
        let id = id.to_owned();
        let f = Sheet::new("Follow a pull request or a run", "Follow", move |s, v| {
            let at = wisp_view::model::s(&v, "at").to_owned();
            if at.contains("/actions/") {
                s.act("ship.run_attach", json!({ "session": id, "run": at }), "Following it", &[]);
            } else {
                s.act("ship.attach", json!({ "session": id, "pr": at }), "Following it", &[]);
            }
        })
        .with(field("at", "Its link, or a pull request's number", Kind::Line).must().hint("https://github.com/you/repo/pull/12"));
        self.open_sheet(f, tx);
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{green, open_pr, route, shipping, stopped};

    #[test]
    fn what_goes_out_is_said_in_a_line() {
        let v = json!({ "repo": "web", "branch": "wisp/limit", "base": "main", "dirty": 2, "ahead": 1, "remote": "origin" });
        assert_eq!(route(&v), "web, wisp/limit into main: 2 files to commit and 1 commit");
        assert_eq!(stopped(&v), None);
        assert!(stopped(&json!({ "remote": "origin" })).unwrap().starts_with("Nothing to ship"));
        assert!(stopped(&json!({ "dirty": 1 })).unwrap().contains("no origin"));
    }

    #[test]
    fn a_merged_pull_request_is_not_pushed_to() {
        assert_eq!(open_pr(&json!({ "pr": { "state": "MERGED", "number": 4 } })), 0);
        assert_eq!(open_pr(&json!({ "pr": { "state": "OPEN", "number": 4 } })), 4);
        assert_eq!(shipping(&json!({ "shipping": { "step": "push" } })), Some("Pushing"));
        assert_eq!(shipping(&json!({ "shipping": null })), None);
    }

    #[test]
    fn keeping_it_green_starts_from_the_task_then_the_setting() {
        assert_eq!(green(&json!({}), "review"), "review");
        assert_eq!(green(&json!({ "steward": { "mode": "fix", "step": "watching" } }), "review"), "fix");
        assert_eq!(green(&json!({ "steward": { "mode": "fix", "step": "stopped" } }), "fix"), "off");
    }
}
