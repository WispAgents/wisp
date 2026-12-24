//! What stands between a task's work and its merge (ADR-0225): one line each, the worst first and what's fine last; the
//! one next step; and the words that ask the agent to fix it. Nothing here draws or asks a wisp anything.

use std::collections::BTreeSet;
use std::fmt::Write as _;

use serde_json::{Value, json};
use wisp_view::model::s;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Bad,
    Warn,
    Wait,
    Good,
}

/// What a line's button does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Conflict,
    /// a failing check: its log's end goes in the reply box
    Check,
    Findings,
    Changes,
    /// another agent reviews it
    Review,
}

/// What a line opens to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum More {
    Running,
    Failing,
    Passed,
    Findings,
    Risk,
    Talk,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Line {
    /// the same while it stands for the same thing, so it stays open
    pub id: String,
    pub tone: Tone,
    pub words: String,
    /// more, quieter
    pub also: String,
    pub act: Option<Act>,
    pub more: Option<More>,
    /// the failing check it's about
    pub check: Value,
}

/// Everything the lines are worked out from.
#[derive(Debug, Clone, Copy)]
pub struct Facts<'a> {
    /// the task's row
    pub task: &'a Value,
    pub pr: Option<&'a Value>,
    /// who reviewed it, by name
    pub by: &'a str,
    /// findings you said no to
    pub gone: &'a BTreeSet<String>,
    /// the last test run its answers show: passed, failed
    pub tests: Option<(i64, i64)>,
}

/// Failing checks named one by one; the rest behind one line.
const NAMED: usize = 3;

pub fn n(v: &Value, k: &str) -> i64 {
    v.get(k).and_then(Value::as_i64).unwrap_or(0)
}

pub fn yes(v: &Value, k: &str) -> bool {
    v.get(k).and_then(Value::as_bool) == Some(true)
}

pub fn list<'a>(v: &'a Value, k: &str) -> impl Iterator<Item = &'a Value> + use<'a> {
    v.get(k).and_then(Value::as_array).into_iter().flatten()
}

/// "1 check", "3 checks".
#[must_use]
pub fn count(n: i64, one: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") }
}

/// "1m 12s" for a check's run.
#[must_use]
pub fn took(ms: i64) -> String {
    if ms <= 0 {
        return String::new();
    }
    let sec = (ms + 500) / 1000;
    match (sec, sec / 60) {
        (0..60, _) => format!("{sec}s"),
        (_, m @ 0..60) => format!("{m}m {}s", sec % 60),
        (_, m) => format!("{}h {}m", m / 60, m % 60),
    }
}

/// A comment without its hidden parts, pictures and tags.
#[must_use]
pub fn gist(body: &str) -> String {
    let mut out = String::new();
    let mut rest = body;
    while let Some(i) = rest.find("<!--") {
        out.push_str(&rest[..i]);
        rest = rest[i..].find("-->").map_or("", |e| &rest[i + e + 3..]);
    }
    out.push_str(rest);
    let mut plain = String::new();
    let mut rest = out.as_str();
    while let Some(i) = rest.find(['<', '!']) {
        let (before, at) = rest.split_at(i);
        plain.push_str(before);
        // a tag starts with a letter or a slash; anything else is the writer's own "<"
        let tag = at.strip_prefix('<').is_some_and(|x| x.starts_with(|c: char| c.is_ascii_alphabetic() || c == '/'));
        let end = if tag {
            at.find('>')
        } else if at.starts_with("![") {
            at.find("](").and_then(|m| at[m..].find(')').map(|e| m + e))
        } else {
            None
        };
        rest = if let Some(e) = end {
            &at[e + 1..]
        } else {
            plain.push_str(&at[..1]);
            &at[1..]
        };
    }
    plain.push_str(rest);
    while plain.contains("\n\n\n") {
        plain = plain.replace("\n\n\n", "\n\n");
    }
    let t = plain.trim();
    if t.chars().count() > 420 { format!("{}\u{2026}", t.chars().take(420).collect::<String>().trim_end()) } else { t.to_owned() }
}

fn state_of<'a>(pr: &'a Value, st: &'a str) -> impl Iterator<Item = &'a Value> + use<'a> {
    list(pr, "checkList").filter(move |c| s(c, "state") == st)
}

/// How many checks stand like that: the row's own count until the list is in.
fn many(pr: &Value, st: &str) -> i64 {
    if pr.get("checkList").is_some_and(Value::is_array) {
        i64::try_from(state_of(pr, st).count()).unwrap_or(0)
    } else {
        pr.get("checks").map_or(0, |c| n(c, st))
    }
}

/// Who asked for changes.
fn asked(pr: &Value) -> Option<&str> {
    list(pr, "reviewers").find(|r| s(r, "state") == "CHANGES_REQUESTED").map(|r| s(r, "author"))
}

pub fn base(pr: &Value) -> &str {
    if s(pr, "base").is_empty() { "main" } else { s(pr, "base") }
}

/// The threads people are still on, the older ones, and the notes of people and of bots.
#[derive(Debug, Default)]
pub struct Talk<'a> {
    pub live: Vec<&'a Value>,
    pub old: Vec<&'a Value>,
    pub people: Vec<&'a Value>,
    pub bots: Vec<&'a Value>,
}

#[must_use]
pub fn talk(pr: &Value) -> Talk<'_> {
    let mut t = Talk::default();
    for x in list(pr, "threads").filter(|x| list(x, "notes").next().is_some()) {
        if yes(x, "outdated") { t.old.push(x) } else { t.live.push(x) }
    }
    for x in list(pr, "notes").filter(|x| !gist(s(x, "body")).is_empty()) {
        if yes(x, "bot") { t.bots.push(x) } else { t.people.push(x) }
    }
    t
}

/// The names a finding is known by, so one you said no to stays quiet in a later review.
#[must_use]
pub fn finding_key(f: &Value) -> String {
    format!("{}\n{}", s(f, "file"), s(f, "text"))
}

/// Where another agent's review of this pull request stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reviewed {
    Done,
    Running,
    None,
    /// pushed to since
    Stale,
    Failed,
    /// the row's review is of another of its pull requests
    Other,
}

#[must_use]
pub fn reviewed(task: &Value, url: &str) -> Reviewed {
    let own = task.pointer("/pr/url").and_then(Value::as_str);
    if own.is_some_and(|u| u != url) {
        return Reviewed::Other;
    }
    let Some(r) = task.get("review").filter(|r| r.is_object()) else { return Reviewed::None };
    match s(r, "status") {
        "running" => Reviewed::Running,
        "failed" => Reviewed::Failed,
        "held" => Reviewed::None,
        _ if yes(r, "current") => Reviewed::Done,
        _ => Reviewed::Stale,
    }
}

impl<'a> Facts<'a> {
    /// What the review found and you haven't said no to: the bugs first, then what nobody asked for.
    #[must_use]
    pub fn findings(&self) -> Vec<&'a Value> {
        let Some(url) = self.pr.map(|p| s(p, "url")) else { return Vec::new() };
        if reviewed(self.task, url) != Reviewed::Done {
            return Vec::new();
        }
        let r = self.task.get("review").unwrap_or(&Value::Null);
        let mut out: Vec<&Value> = list(r, "findings").filter(|f| !self.gone.contains(&finding_key(f))).collect();
        out.sort_by_key(|f| yes(f, "unasked"));
        out
    }

    /// The agent is resolving the conflicts.
    #[must_use]
    pub fn fixing(&self) -> bool {
        self.task.get("conflictFix").is_some_and(|f| matches!(s(f, "step"), "fixing" | "pushing"))
    }

    /// The merge risk of this pull request: how it stands (`off`: not asked for), and what the judge said.
    #[must_use]
    pub fn risk(&self) -> (&'a str, &'a Value) {
        let Some(p) = self.pr.filter(|p| s(p, "state") == "OPEN") else { return ("off", &Value::Null) };
        if !yes(self.task, "riskOn") {
            return ("off", &Value::Null);
        }
        let Some(v) = list(self.task, "risk").find(|x| s(x, "url") == s(p, "url")) else { return ("none", &Value::Null) };
        let at = match (s(v, "status"), yes(v, "current"), s(v, "level")) {
            ("running", true, _) => "running",
            (_, false, _) => "stale",
            ("failed", ..) | (_, _, "") => "failed",
            (_, _, l) => l,
        };
        (at, v)
    }

    /// How many things have to be put right before it merges.
    #[must_use]
    pub fn left(&self) -> i64 {
        let Some(p) = self.pr.filter(|p| s(p, "state") == "OPEN") else { return 0 };
        many(p, "fail")
            + i64::try_from(self.findings().len()).unwrap_or(0)
            + i64::from(yes(p, "conflict") && !self.fixing())
            + i64::from(asked(p).is_some())
    }

    #[must_use]
    pub fn lines(&self) -> Vec<Line> {
        let Some(p) = self.pr else { return self.tested() };
        let t = talk(p);
        let approved: Vec<&str> = list(p, "reviewers").filter(|r| s(r, "state") == "APPROVED").map(|r| s(r, "author")).collect();
        let approved = approved.join(", ");
        let talked = talk_line(&t, &approved);
        let passed = many(p, "pass");
        let ran = if passed > 0 { format!("{} passed", count(passed, "check")) } else { String::new() };
        if s(p, "state") != "OPEN" {
            let merged = s(p, "state") == "MERGED";
            let words = if merged { format!("Merged into {}", base(p)) } else { "Closed without merging".to_owned() };
            let mut l = line("ok", if merged { Tone::Good } else { Tone::Wait }, words);
            l.more = (passed > 0).then_some(More::Passed);
            l.also = ran;
            return std::iter::once(l).chain(talked).collect();
        }
        let mut out = self.wrong(p);
        let (risk, verdict) = self.risk();
        let stand = reviewed(self.task, s(p, "url"));
        let running = many(p, "pending");
        if running > 0 {
            let mut l = line("running", Tone::Wait, format!("{} running", count(running, "check")));
            l.more = p.get("checkList").map(|_| More::Running);
            out.push(l);
        }
        if risk == "running" {
            out.push(line("risk", Tone::Wait, "Judging the merge risk".to_owned()));
        }
        out.extend(self.review_line(stand));
        if yes(p, "draft") {
            out.push(Line { also: "merging marks it ready first".to_owned(), ..line("draft", Tone::Wait, "Draft".to_owned()) });
        }
        let needed = s(p, "review") == "REVIEW_REQUIRED";
        if needed {
            out.push(line("needed", Tone::Wait, "Needs a review before it can merge".to_owned()));
        }
        let (before, after) = if approved.is_empty() { (talked, None) } else { (None, talked) };
        out.extend(before);
        // what's fine is one line at the end: "Ready to merge" when nothing above has to happen first
        let none = stand == Reviewed::Done && self.findings().is_empty();
        let mut fine = vec![ran];
        fine.push(if risk == "low" { "low merge risk".to_owned() } else { String::new() });
        fine.push(if none { format!("{} found nothing to fix", self.by) } else { String::new() });
        fine.retain(|x| !x.is_empty());
        let more = (p.get("checkList").is_some() || !verdict.is_null() || stand == Reviewed::Done).then_some(More::Passed);
        if self.left() == 0 && !self.fixing() && running == 0 && !yes(p, "draft") && !needed {
            out.push(Line { also: fine.join(", "), more, ..line("ok", Tone::Good, "Ready to merge".to_owned()) });
        } else if !fine.is_empty() {
            let words = fine.join(", ");
            out.push(Line { more, ..line("ok", Tone::Good, crate::settings::capital(&words)) });
        }
        out.extend(after);
        out
    }

    /// Before there's a pull request, whose checks say it after: the last tests it ran.
    fn tested(&self) -> Vec<Line> {
        match self.tests {
            Some((_, bad @ 1..)) => vec![line("tests", Tone::Bad, format!("{} failed", count(bad, "test")))],
            Some((ok @ 1.., _)) => vec![line("tests", Tone::Good, format!("{} passed", count(ok, "test")))],
            _ => Vec::new(),
        }
    }

    /// What has to be put right, the worst first.
    fn wrong(&self, p: &Value) -> Vec<Line> {
        let mut out = Vec::new();
        if yes(p, "conflict") {
            out.push(if self.fixing() {
                line("conflict", Tone::Wait, "The agent is resolving the conflicts".to_owned())
            } else {
                Line { act: Some(Act::Conflict), ..line("conflict", Tone::Bad, format!("Conflicts with {}", base(p))) }
            });
        }
        let named: Vec<&Value> = state_of(p, "fail").take(NAMED).collect();
        for c in &named {
            let after = took(n(c, "ms"));
            out.push(Line {
                also: if after.is_empty() { after } else { format!("after {after}") },
                act: Some(Act::Check),
                check: (*c).clone(),
                ..line(&format!("check {} {}", s(c, "workflow"), s(c, "name")), Tone::Bad, format!("{} failed", s(c, "name")))
            });
        }
        let rest = many(p, "fail") - i64::try_from(named.len()).unwrap_or(0);
        if rest > 0 {
            let words = if named.is_empty() { format!("{} failing", count(rest, "check")) } else { format!("{rest} more failing") };
            out.push(Line { more: (!named.is_empty()).then_some(More::Failing), ..line("failing", Tone::Bad, words) });
        }
        if let Some(who) = asked(p) {
            out.push(Line { act: Some(Act::Changes), ..line("changes", Tone::Bad, format!("{who} asked for changes")) });
        }
        let found = self.findings();
        if !found.is_empty() {
            out.push(Line {
                also: place(&found),
                act: Some(Act::Findings),
                more: Some(More::Findings),
                ..line("findings", Tone::Warn, count(i64::try_from(found.len()).unwrap_or(0), "review finding"))
            });
        }
        let (risk, v) = self.risk();
        let words = match risk {
            "high" => "High risk to merge".to_owned(),
            "medium" => "Medium risk to merge".to_owned(),
            "failed" => format!("Couldn't judge the merge risk: {}", s(v, "why")),
            _ => return out,
        };
        let tone = if risk == "high" { Tone::Bad } else { Tone::Warn };
        let also = if risk == "failed" { String::new() } else { s(v, "summary").to_owned() };
        out.push(Line { also, more: Some(More::Risk), ..line("risk", tone, words) });
        out
    }

    fn review_line(&self, stand: Reviewed) -> Option<Line> {
        let words = match stand {
            Reviewed::Running => return Some(line("review", Tone::Wait, format!("{} is reviewing it", self.by))),
            Reviewed::None => "Not reviewed by another agent",
            Reviewed::Stale => "Pushed to since it was reviewed",
            Reviewed::Failed => "The other agent's review didn't finish",
            Reviewed::Done | Reviewed::Other => return None,
        };
        let tone = if stand == Reviewed::Failed { Tone::Warn } else { Tone::Wait };
        Some(Line { act: Some(Act::Review), ..line("review", tone, words.to_owned()) })
    }
}

fn line(id: &str, tone: Tone, words: String) -> Line {
    Line { id: id.to_owned(), tone, words, also: String::new(), act: None, more: None, check: Value::Null }
}

fn talk_line(t: &Talk, approved: &str) -> Option<Line> {
    let (said, quiet) = (t.live.len() + t.people.len(), t.old.len() + t.bots.len());
    let of = |x: usize| i64::try_from(x).unwrap_or(0);
    let words = match (said, approved.is_empty(), quiet) {
        (0, true, 0) => return None,
        (0, true, q) => format!("{} from bots or on older code", count(of(q), "comment")),
        (0, false, _) => format!("Approved by {approved}"),
        (s, true, _) => count(of(s), "comment"),
        (s, false, _) => format!("{}, approved by {approved}", count(of(s), "comment")),
    };
    Some(Line { more: Some(More::Talk), ..line("talk", if approved.is_empty() { Tone::Wait } else { Tone::Good }, words) })
}

/// "in a.ts and b.ts", "in a.ts and 2 more files".
fn place(found: &[&Value]) -> String {
    let mut names: Vec<&str> = Vec::new();
    for f in found {
        let name = s(f, "file").rsplit('/').next().unwrap_or_default();
        if !name.is_empty() && !names.contains(&name) {
            names.push(name);
        }
    }
    match names[..] {
        [] => String::new(),
        [a] => format!("in {a}"),
        [a, b] => format!("in {a} and {b}"),
        [a, ..] => format!("in {a} and {} more files", names.len() - 1),
    }
}

/// What the foot offers, in order: the last is the next step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Commit,
    Open,
    Push,
    Merge,
    FixAll,
}

/// The task's work as git has it.
#[derive(Debug, Clone, Copy, Default)]
#[allow(clippy::struct_excessive_bools)] // four separate facts about a task, never a state together
pub struct Work {
    /// a worktree of its own: the only place a commit or a pull request is the task's alone
    pub own: bool,
    pub dirty: i64,
    pub ahead: i64,
    pub unpushed: i64,
    /// the agent is working: nothing ships until it stops
    pub busy: bool,
    /// it can be asked
    pub asks: bool,
    /// one pull request only: a task with several merges each on GitHub
    pub single: bool,
}

/// The foot's words and what it offers.
#[must_use]
pub fn foot(f: &Facts, w: Work) -> Option<(String, Vec<Step>)> {
    let commit = if w.own && w.dirty > 0 { vec![Step::Commit] } else { Vec::new() };
    let then = |x: Step| if w.busy { commit.clone() } else { commit.iter().copied().chain([x]).collect() };
    let work = |n: i64, x: &str| {
        if w.dirty > 0 { format!("{} not committed", count(w.dirty, "file")) } else { format!("{} {x}", count(n, "commit")) }
    };
    let Some(p) = f.pr.filter(|p| s(p, "state") == "OPEN") else {
        // merged or closed, and worked on since: that work needs a pull request of its own
        let out = if f.pr.is_some() { w.unpushed } else { w.ahead };
        if w.own && w.dirty + out > 0 {
            return Some((work(out, "with no pull request"), then(Step::Open)));
        }
        return None;
    };
    if w.own && w.dirty + w.unpushed > 0 {
        return Some((work(w.unpushed, "not pushed"), then(Step::Push)));
    }
    if f.fixing() && yes(p, "conflict") {
        return Some(("The agent is resolving the conflicts".to_owned(), Vec::new()));
    }
    // what GitHub refuses, or what someone asked to change first, isn't offered over
    let blocked = yes(p, "conflict") || many(p, "fail") > 0 || asked(p).is_some();
    let merge = if w.single && !blocked { vec![Step::Merge] } else { Vec::new() };
    let left = f.left();
    if left > 0 {
        let all = if w.asks { merge.into_iter().chain([Step::FixAll]).collect() } else { merge };
        return Some((if left == 1 { "1 thing left".to_owned() } else { format!("{left} things left") }, all));
    }
    let running = many(p, "pending");
    let words = if running > 0 {
        format!("{} running", count(running, "check"))
    } else if yes(p, "draft") {
        "Draft".to_owned()
    } else if s(p, "review") == "REVIEW_REQUIRED" {
        "Needs a review first".to_owned()
    } else {
        "Nothing left to do".to_owned()
    };
    Some((words, merge))
}

// What goes in the reply box: looked at first, never sent by itself. The words are the web app's own.

#[must_use]
pub fn conflict_text(p: &Value) -> String {
    let b = base(p);
    format!("PR #{} conflicts with `{b}`. Merge `{b}` in, resolve the conflicts and push.", n(p, "number"))
}

#[must_use]
pub fn check_text(c: &Value, pr: i64, log: &str) -> String {
    let url = if s(c, "url").is_empty() { String::new() } else { format!(" ({})", s(c, "url")) };
    let tail = if log.trim().is_empty() { String::new() } else { format!("\n\n```\n{}\n```", log.trim_end()) };
    format!("The `{}` check failed on PR #{pr}{url}. Find out why, fix it and push.{tail}", s(c, "name"))
}

/// What a reviewer asked for, with the threads still open, so the agent needn't look them up.
#[must_use]
pub fn changes_text(p: &Value) -> String {
    let mut out =
        format!("{} asked for changes on PR #{}. Make each one, or say why not, then push.", asked(p).unwrap_or_default(), n(p, "number"));
    for (i, t) in talk(p).live.iter().enumerate() {
        let said: Vec<String> = list(t, "notes").map(|x| s(x, "body").split_whitespace().collect::<Vec<_>>().join(" ")).collect();
        out.push_str(if i == 0 { "\n\n" } else { "\n" });
        let _ = write!(out, "- `{}`: {}", spot(t, "path"), said.join(" / "));
    }
    out
}

/// "src/a.rs:12".
pub fn spot(x: &Value, file: &str) -> String {
    let (f, l) = (s(x, file), n(x, "line"));
    if l > 0 { format!("{f}:{l}") } else { f.to_owned() }
}

#[must_use]
pub fn findings_text(by: &str, pr: i64, found: &[&Value]) -> String {
    let one = |f: &&Value| {
        let at = spot(f, "file");
        let at = if at.is_empty() { at } else { format!(" `{at}`") };
        let rule = if s(f, "rule").is_empty() { String::new() } else { format!(" (breaks: {})", s(f, "rule")) };
        format!("- {}{at}: {}{rule}", s(f, "severity"), s(f, "text"))
    };
    let (extra, bugs): (Vec<&Value>, Vec<&Value>) = found.iter().partition(|f| yes(f, "unasked"));
    let mut out = vec![format!("{by}'s review of PR #{pr} found these. Fix each one, or say why it's wrong.")];
    if !bugs.is_empty() {
        out.push(String::new());
        out.extend(bugs.iter().map(one));
    }
    if !extra.is_empty() {
        out.push(String::new());
        out.push("Not asked for (undo each one unless the task needs it, then say why):".to_owned());
        out.extend(extra.iter().map(one));
    }
    out.join("\n")
}

/// Everything left, one part each. `logs`: each failing check's log's end, in the order the checks come.
#[must_use]
pub fn all_text(f: &Facts, logs: &[String]) -> String {
    let Some(p) = f.pr else { return String::new() };
    let mut out = Vec::new();
    if yes(p, "conflict") && !f.fixing() {
        out.push(conflict_text(p));
    }
    for (i, c) in failing(p).iter().enumerate() {
        out.push(check_text(c, n(p, "number"), logs.get(i).map_or("", String::as_str)));
    }
    if asked(p).is_some() {
        out.push(changes_text(p));
    }
    let found = f.findings();
    if !found.is_empty() {
        out.push(findings_text(f.by, n(p, "number"), &found));
    }
    out.join("\n\n")
}

#[must_use]
pub fn failing(p: &Value) -> Vec<&Value> {
    state_of(p, "fail").collect()
}

/// A comment on a line of the changes, or on part of an answer: it waits over the reply box and goes with the next message.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comment {
    /// the file, or the answer's question
    pub on: String,
    /// `None`: it's on an answer
    pub line: Option<(bool, i64)>,
    /// what part of the answer: "Answer", or a block's title
    pub label: String,
    pub quote: String,
    pub note: String,
}

impl Comment {
    #[must_use]
    pub fn kept(&self) -> Value {
        json!({ "on": self.on, "old": self.line.map(|l| l.0), "line": self.line.map(|l| l.1), "label": self.label, "quote": self.quote, "note": self.note })
    }

    #[must_use]
    pub fn from_kept(v: &Value) -> Self {
        let line = v.get("line").and_then(Value::as_i64).map(|n| (yes(v, "old"), n));
        let of = |k: &str| s(v, k).to_owned();
        Self { on: of("on"), line, label: of("label"), quote: of("quote"), note: of("note") }
    }

    #[must_use]
    pub fn name(&self) -> String {
        match self.line {
            Some((_, n)) if crate::panel::unnumbered(n) => {
                format!("{}: {}", self.on.rsplit('/').next().unwrap_or(&self.on), self.quote.trim())
            }
            Some((old, n)) => {
                format!("{}:{n}{}", self.on.rsplit('/').next().unwrap_or(&self.on), if old { ", removed" } else { "" })
            }
            None if self.quote.is_empty() => self.label.clone(),
            None => self.quote.split_whitespace().collect::<Vec<_>>().join(" "),
        }
    }

    fn said(&self, i: usize) -> String {
        let clean = |x: &str| x.replace('"', "'").split_whitespace().collect::<Vec<_>>().join(" ");
        let quote: Vec<String> = self.quote.lines().map(|l| format!("> {l}").trim_end().to_owned()).collect();
        let quote = quote.join("\n");
        let head = match self.line {
            Some((old, n)) if crate::panel::unnumbered(n) => {
                format!("{}. On \"{}\", {}:", i + 1, clean(&self.on), if old { "a line you removed" } else { "this line" })
            }
            Some((true, n)) => format!("{}. On \"{}\", removed line {n} (numbered as before the change):", i + 1, clean(&self.on)),
            Some((false, n)) => format!("{}. On \"{}\", line {n}:", i + 1, clean(&self.on)),
            None => {
                let of: String = clean(&self.on).chars().take(47).collect();
                let of = if of.is_empty() { of } else { format!(" in your answer to \"{of}\"") };
                let says = if self.quote.is_empty() { "" } else { ", where it says" };
                format!("{}. On \"{}\"{of}{says}:", i + 1, clean(&self.label))
            }
        };
        [head, quote, self.note.trim().to_owned()].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join("\n")
    }
}

/// The comments at the top of a message, then what was typed.
#[must_use]
pub fn with_comments(all: &[Comment], text: &str) -> String {
    if all.is_empty() {
        return text.to_owned();
    }
    let body: Vec<String> = all.iter().enumerate().map(|(i, c)| c.said(i)).collect();
    let rest = if text.trim().is_empty() { String::new() } else { format!("\n\n{}", text.trim()) };
    format!("<comments>\n{}\n</comments>{rest}", body.join("\n\n"))
}

/// A sent message's comments, each as what it's on and what was said, and the words that went with them.
#[must_use]
pub fn comments_in(prompt: &str) -> Option<(Vec<(String, String)>, &str)> {
    let (body, rest) = prompt.strip_prefix("<comments>\n")?.split_once("\n</comments>")?;
    let mut out: Vec<(String, String)> = Vec::new();
    let mut quote = String::new();
    for l in body.lines() {
        let head = l.split_once(". On \"").filter(|(i, _)| !i.is_empty() && i.chars().all(|c| c.is_ascii_digit()));
        if let Some((i, on)) = head {
            let (file, at) = on.split_once('"').unwrap_or((on, ""));
            let at = at.trim_start_matches(", ").trim_end_matches(':');
            quote.clear();
            let name = match at.strip_prefix("removed line ").or_else(|| at.strip_prefix("line ")) {
                Some(line) => format!("{}:{}", file.rsplit('/').next().unwrap_or(file), line.split(' ').next().unwrap_or(line)),
                None => String::new(),
            };
            out.push((format!("{i} {name}"), String::new()));
        } else if let (Some(q), Some(last)) = (l.strip_prefix('>'), out.last_mut()) {
            // an answer's words name it; a line's file and number already do
            if last.0.ends_with(' ') && quote.is_empty() {
                q.trim().clone_into(&mut quote);
                last.0.push_str(&quote);
            }
        } else if let Some(last) = out.last_mut().filter(|_| !l.is_empty()) {
            if !last.1.is_empty() {
                last.1.push('\n');
            }
            last.1.push_str(l);
        }
    }
    Some((out, rest.trim_start()))
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::{Value, json};

    use super::{Comment, Facts, Step, Work, all_text, comments_in, findings_text, foot, gist, took, with_comments};

    fn pr() -> Value {
        json!({ "number": 812, "url": "u", "state": "OPEN", "base": "main", "checkList": [
            { "name": "check", "state": "fail", "ms": 84000, "url": "log" }, { "name": "lint", "state": "pass" },
            { "name": "a", "state": "pending" }, { "name": "b", "state": "pending" }, { "name": "c", "state": "pass" }] })
    }

    fn task() -> Value {
        json!({ "riskOn": true, "risk": [{ "url": "u", "status": "done", "current": true, "level": "low" }], "review": { "status": "done", "current": true,
            "findings": [{ "severity": "low", "file": "x/util.ts", "text": "extra", "unasked": true }, { "severity": "high", "file": "x/peers.ts", "line": 9, "text": "leaks" }] } })
    }

    fn words(f: &Facts) -> Vec<String> {
        f.lines().iter().map(|l| if l.also.is_empty() { l.words.clone() } else { format!("{} | {}", l.words, l.also) }).collect()
    }

    #[test]
    fn what_blocks_it_comes_first_and_what_is_fine_last() {
        let (gone, t, mut p) = (BTreeSet::new(), task(), pr());
        p["review"] = json!("REVIEW_REQUIRED");
        let f = Facts { task: &t, pr: Some(&p), by: "Codex", gone: &gone, tests: None };
        assert_eq!(
            words(&f),
            [
                "check failed | after 1m 24s",
                "2 review findings | in peers.ts and util.ts",
                "2 checks running",
                "Needs a review before it can merge",
                "2 checks passed, low merge risk"
            ]
        );
        assert_eq!(f.left(), 3);
        p["conflict"] = json!(true);
        p["checkList"] = Value::Array((0..5).map(|i| json!({ "name": format!("j{i}"), "state": "fail" })).collect());
        let f = Facts { task: &t, pr: Some(&p), by: "Codex", gone: &gone, tests: None };
        assert_eq!(words(&f)[..5], ["Conflicts with main", "j0 failed", "j1 failed", "j2 failed", "2 more failing"]);
    }

    #[test]
    fn ready_says_so_only_with_nothing_in_the_way() {
        let gone = BTreeSet::from(["x/peers.ts\nleaks".to_owned(), "x/util.ts\nextra".to_owned()]);
        let (t, mut p) = (task(), pr());
        p["checkList"] = json!([{ "name": "a", "state": "pass" }]);
        let f = |p: &Value| words(&Facts { task: &t, pr: Some(p), by: "Codex", gone: &gone, tests: None });
        assert_eq!(f(&p), ["Ready to merge | 1 check passed, low merge risk, Codex found nothing to fix"]);
        p["reviewers"] = json!([{ "author": "ana", "state": "APPROVED" }]);
        assert_eq!(f(&p)[1], "Approved by ana");
        p["draft"] = json!(true);
        assert_eq!(f(&p)[0], "Draft | merging marks it ready first");
        p["state"] = json!("MERGED");
        assert_eq!(f(&p)[0], "Merged into main | 1 check passed");
    }

    #[test]
    fn before_a_pull_request_the_last_tests_are_said() {
        let (gone, t) = (BTreeSet::new(), json!({}));
        let f = |x| words(&Facts { task: &t, pr: None, by: "", gone: &gone, tests: x });
        assert_eq!(f(Some((12, 0))), ["12 tests passed"]);
        assert_eq!(f(Some((12, 1))), ["1 test failed"]);
        assert_eq!(f(None), [] as [std::string::String; 0]);
    }

    #[test]
    fn the_foot_offers_the_next_step_and_never_a_merge_over_a_failure() {
        let (gone, t, p) = (BTreeSet::new(), json!({}), pr());
        let at = |pr: Option<&Value>, w: Work| foot(&Facts { task: &t, pr, by: "", gone: &gone, tests: None }, w);
        let w = Work { own: true, single: true, asks: true, ..Work::default() };
        assert_eq!(at(None, w), None);
        assert_eq!(at(None, Work { dirty: 2, ..w }), Some(("2 files not committed".to_owned(), vec![Step::Commit, Step::Open])));
        assert_eq!(at(None, Work { ahead: 1, ..w }), Some(("1 commit with no pull request".to_owned(), vec![Step::Open])));
        assert_eq!(at(None, Work { dirty: 1, busy: true, ..w }), Some(("1 file not committed".to_owned(), vec![Step::Commit])));
        assert_eq!(at(None, Work { dirty: 1, own: false, ..w }), None, "a shared folder's changes aren't the task's to commit");
        assert_eq!(at(Some(&p), Work { unpushed: 2, ..w }), Some(("2 commits not pushed".to_owned(), vec![Step::Push])));
        assert_eq!(at(Some(&p), w), Some(("1 thing left".to_owned(), vec![Step::FixAll])));
        let mut ok = pr();
        ok["checkList"] = json!([{ "name": "a", "state": "pending" }]);
        assert_eq!(at(Some(&ok), w), Some(("1 check running".to_owned(), vec![Step::Merge])));
        assert_eq!(at(Some(&ok), Work { single: false, ..w }).map(|x| x.1), Some(vec![]));
    }

    #[test]
    fn fix_all_says_each_thing_as_its_own_part() {
        let (gone, t, mut p) = (BTreeSet::new(), task(), pr());
        p["conflict"] = json!(true);
        p["reviewers"] = json!([{ "author": "ana", "state": "CHANGES_REQUESTED" }]);
        p["threads"] = json!([{ "path": "a.ts", "line": 3, "notes": [{ "author": "ana", "body": "rename\n this" }] }]);
        let f = Facts { task: &t, pr: Some(&p), by: "Codex", gone: &gone, tests: None };
        assert_eq!(
            all_text(&f, &["boom\n".to_owned()]),
            "PR #812 conflicts with `main`. Merge `main` in, resolve the conflicts and push.\n\nThe `check` check failed on PR #812 (log). Find out why, fix it and push.\n\n```\nboom\n```\n\nana asked for changes on PR #812. Make each one, or say why not, then push.\n\n- `a.ts:3`: rename this\n\nCodex's review of PR #812 found these. Fix each one, or say why it's wrong.\n\n- high `x/peers.ts:9`: leaks\n\nNot asked for (undo each one unless the task needs it, then say why):\n- low `x/util.ts`: extra"
        );
        assert!(findings_text("Codex", 1, &[]).ends_with("wrong."));
    }

    #[test]
    fn comments_go_in_the_agents_words_and_read_back() {
        let c = [
            Comment {
                on: "server/auth.js".into(),
                line: Some((false, 40)),
                label: String::new(),
                quote: "const ttl = 60".into(),
                note: "Make this a setting.".into(),
            },
            Comment { on: "a.js".into(), line: Some((true, 2)), label: String::new(), quote: String::new(), note: "Keep it".into() },
            Comment { on: "Why?".into(), line: None, label: "Answer".into(), quote: "it is slow".into(), note: "How slow?".into() },
        ];
        let sent = with_comments(&c, "Also run the tests. ");
        assert_eq!(
            sent,
            "<comments>\n1. On \"server/auth.js\", line 40:\n> const ttl = 60\nMake this a setting.\n\n2. On \"a.js\", removed line 2 (numbered as before the change):\nKeep it\n\n3. On \"Answer\" in your answer to \"Why?\", where it says:\n> it is slow\nHow slow?\n</comments>\n\nAlso run the tests."
        );
        let (got, rest) = comments_in(&sent).unwrap();
        assert_eq!(rest, "Also run the tests.");
        assert_eq!(
            got,
            [
                ("1 auth.js:40".to_owned(), "Make this a setting.".to_owned()),
                ("2 a.js:2".to_owned(), "Keep it".to_owned()),
                ("3 it is slow".to_owned(), "How slow?".to_owned())
            ]
        );
    }

    #[test]
    fn a_comment_reads_without_its_hidden_parts() {
        assert_eq!(gist("<!-- bot --><b>Hi</b> ![x](y.png) if a < b\n\n\n\nok!"), "Hi  if a < b\n\nok!");
        assert_eq!((took(0), took(59_400), took(84_000), took(7_260_000)), (String::new(), "59s".into(), "1m 24s".into(), "2h 1m".into()));
    }

    #[test]
    fn a_line_whose_number_is_not_known_is_named_by_its_words() {
        let c = Comment {
            on: "src/math.js".to_owned(),
            line: Some((false, i64::from(crate::panel::UNNUMBERED) + 3)),
            label: String::new(),
            quote: "return a + b;".to_owned(),
            note: "round it".to_owned(),
        };
        assert_eq!(c.name(), "math.js: return a + b;");
        assert_eq!(with_comments(&[c], ""), "<comments>\n1. On \"src/math.js\", this line:\n> return a + b;\nround it\n</comments>");
    }
}
