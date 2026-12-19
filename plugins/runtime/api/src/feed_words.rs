//! The chat feed in words (ADR-0221 §5): what a terminal frontend (the TUI, `wisp attach`) says for each projected row,
//! the GUI's wording, so every frontend reads the same. Each frontend paints a [`Said`] its own way (colours, glyphs,
//! wrapping); the words, the counts and the times are decided once, here.

use serde_json::Value;

use crate::feed::{Count, ItemKind, ItemStatus, Row, RowKind, Via};
use crate::feed_reduce::{Reducer, TurnEnd};
use crate::model::{Step, ToolKind};

/// How a row is marked at its start.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mark {
    /// the agent's words: drawn as markdown, no mark
    Prose,
    /// your words in the turn (an answer, a follow-up that joined it)
    Reply,
    /// a question the agent asked
    Ask,
    Thinking,
    /// still going
    Running,
    Done,
    Failed,
    /// its turn ended before it did
    Interrupted,
    /// a subagent
    Agent,
    Warn,
    Info,
}

/// One row in words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Said {
    pub mark: Mark,
    /// the line (prose: the whole text, as markdown)
    pub text: String,
    /// after it, quieter: a file, a count, a time
    pub note: Option<String>,
    /// what opening it shows beyond its items (a thought's text)
    pub body: Option<String>,
}

/// A step from a stored event: its `seq` and time over the event's body (`None`: a kind the feed doesn't read).
pub fn step_of(seq: u64, t: i64, body: &Value) -> Option<Step> {
    let mut v = body.clone();
    let o = v.as_object_mut()?;
    o.insert("seq".into(), seq.into());
    o.insert("t".into(), t.into());
    serde_json::from_value(v.clone()).ok().or_else(|| {
        // a call of a kind this build doesn't name (a newer harness's): a tool all the same, never dropped
        let o = v.as_object_mut()?;
        (o.get("kind").and_then(Value::as_str) == Some("tool")).then(|| o.insert("tool".into(), "tool".into()))?;
        serde_json::from_value(v).ok()
    })
}

/// How a turn with `status` closes its open items (`None`: it still runs).
pub fn end_of(status: &str) -> Option<TurnEnd> {
    match status {
        "done" => Some(TurnEnd::Finished),
        "error" | "stopped" => Some(TurnEnd::Cut),
        _ => None,
    }
}

/// `1.2s`-style: the GUI's `duration` (ms under a second, then s, `m s`, `h m`).
pub fn duration(ms: i64) -> String {
    let n = ms.max(0);
    if n < 1000 {
        return format!("{n}ms");
    }
    let s = (n + 500) / 1000;
    if s < 60 {
        return format!("{s}s");
    }
    let m = s / 60;
    if m < 60 {
        return format!("{m}m {}s", s % 60);
    }
    format!("{}h {}m", m / 60, m % 60)
}

/// How many calls the counts hold.
pub fn calls(counts: &[Count]) -> u32 {
    counts.iter().map(|c| c.n).sum()
}

/// `12 actions`.
pub fn actions(n: u32) -> String {
    if n == 1 { "1 action".to_owned() } else { format!("{n} actions") }
}

/// The counts as the GUI's group line: "Read 3 files, ran 2 commands" (edits, reads, searches, commands, the rest).
pub fn counts_line(counts: &[Count]) -> String {
    let (mut edits, mut reads, mut searches, mut runs, mut other) = (0, 0, 0, 0, 0);
    for c in counts {
        match c.tool {
            ToolKind::Read => reads += c.n,
            ToolKind::Edit => edits += c.n,
            ToolKind::Search | ToolKind::Web => searches += c.n,
            ToolKind::Run => runs += c.n,
            _ => other += c.n,
        }
    }
    let say = |n: u32, one: &str, many: &str| match n {
        0 => None,
        1 => Some(one.to_owned()),
        _ => Some(many.replace("{n}", &n.to_string())),
    };
    let parts: Vec<String> = [
        say(edits, "edited 1 file", "edited {n} files"),
        say(reads, "read 1 file", "read {n} files"),
        say(searches, "searched once", "searched {n} times"),
        say(runs, "ran 1 command", "ran {n} commands"),
        say(other, "used 1 tool", "used {n} tools"),
    ]
    .into_iter()
    .flatten()
    .collect();
    let line = if parts.is_empty() { "used 0 tools".to_owned() } else { parts.join(", ") };
    let mut c = line.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// The verbs a harness labels a call with as it starts, and how they read once it ended (the web's `settledLabel`).
/// The file-changing verbs, as a failed call says it didn't happen.
const UNDONE: &[(&str, &str)] = &[
    ("Editing", "edit"),
    ("Edit", "edit"),
    ("Writing", "write"),
    ("Write", "write"),
    ("Creating", "create"),
    ("Create", "create"),
    ("Deleting", "delete"),
    ("Delete", "delete"),
];

const PAST: &[(&str, &str)] = &[
    ("Reading", "Read"),
    ("Editing", "Edited"),
    ("Writing", "Wrote"),
    ("Searching", "Searched"),
    ("Fetching", "Fetched"),
    ("Listing", "Listed"),
    ("Deleting", "Deleted"),
    ("Finding", "Found"),
    ("Counting", "Counted"),
    ("Running", "Ran"),
    ("Using", "Used"),
    ("Creating", "Created"),
    ("Delegating", "Delegated"),
    ("Checking", "Checked"),
    ("Updating", "Updated"),
    ("Waiting", "Waited"),
    ("Planning", "Planned"),
    ("Asking", "Asked"),
    ("Run", "Ran"),
    ("Search", "Searched"),
    ("Wait", "Waited"),
    ("Print", "Printed"),
    ("Count", "Counted"),
    ("Check", "Checked"),
    ("Show", "Showed"),
    ("List", "Listed"),
    ("Find", "Found"),
    ("Create", "Created"),
    ("Write", "Wrote"),
    ("Install", "Installed"),
    ("Build", "Built"),
    ("Make", "Made"),
    ("Get", "Got"),
    ("Fetch", "Fetched"),
    ("Test", "Tested"),
    ("Add", "Added"),
    ("Remove", "Removed"),
    ("Delete", "Deleted"),
    ("Update", "Updated"),
    ("Start", "Started"),
    ("Stop", "Stopped"),
    ("Kill", "Killed"),
    ("Copy", "Copied"),
    ("Move", "Moved"),
    ("Rename", "Renamed"),
    ("Execute", "Executed"),
    ("Compile", "Compiled"),
    ("Verify", "Verified"),
    ("Look", "Looked"),
    ("View", "Viewed"),
    ("Inspect", "Inspected"),
    ("Clean", "Cleaned"),
    ("Format", "Formatted"),
    ("Lint", "Linted"),
    ("Use", "Used"),
    ("Try", "Tried"),
    ("Generate", "Generated"),
    ("Download", "Downloaded"),
    ("Clone", "Cloned"),
    ("Commit", "Committed"),
    ("Push", "Pushed"),
    ("Pull", "Pulled"),
    ("Fix", "Fixed"),
    ("Sleep", "Slept"),
    ("Echo", "Echoed"),
    ("Display", "Displayed"),
    ("Edit", "Edited"),
    ("Apply", "Applied"),
    ("Confirm", "Confirmed"),
    ("Compare", "Compared"),
    ("Rerun", "Reran"),
    ("Launch", "Launched"),
    ("Query", "Queried"),
    ("Grep", "Grepped"),
    ("Read", "Read"),
    ("Validate", "Validated"),
    ("Call", "Called"),
    ("Send", "Sent"),
    ("Save", "Saved"),
    ("Load", "Loaded"),
    ("Parse", "Parsed"),
    ("Extract", "Extracted"),
    ("Prepare", "Prepared"),
    ("Explore", "Explored"),
    ("Analyze", "Analyzed"),
    ("Review", "Reviewed"),
    ("Printing", "Printed"),
    ("Showing", "Showed"),
    ("Installing", "Installed"),
    ("Building", "Built"),
    ("Testing", "Tested"),
    ("Adding", "Added"),
    ("Removing", "Removed"),
    ("Looking", "Looked"),
    ("Inspecting", "Inspected"),
    ("Fixing", "Fixed"),
    ("Committing", "Committed"),
    ("Pushing", "Pushed"),
    ("Cloning", "Cloned"),
    ("Downloading", "Downloaded"),
    ("Generating", "Generated"),
    ("Verifying", "Verified"),
    ("Compiling", "Compiled"),
    ("Executing", "Executed"),
    ("Viewing", "Viewed"),
    ("Starting", "Started"),
    ("Stopping", "Stopped"),
    ("Copying", "Copied"),
    ("Moving", "Moved"),
];

/// A call's label as it reads now: "Reading a.ts" while it runs, "Read a.ts" once it ended.
pub fn settled_label(label: &str, status: ItemStatus) -> String {
    if status.open() {
        return label.to_owned();
    }
    let (verb, rest) = label.split_once(' ').map_or((label, ""), |(v, r)| (v, r));
    // a file change that failed never happened: "Couldn't edit a.ts", not "Edited a.ts" in red (QA r4)
    if status == ItemStatus::Failed
        && let Some(v) = UNDONE.iter().find(|(now, _)| *now == verb).map(|(_, v)| *v)
    {
        return if rest.is_empty() { format!("Couldn't {v}") } else { format!("Couldn't {v} {rest}") };
    }
    match PAST.iter().find(|(now, _)| *now == verb) {
        Some((_, past)) if rest.is_empty() => (*past).to_owned(),
        Some((_, past)) => format!("{past} {}", later_verbs(rest)),
        None => label.to_owned(),
    }
}

/// The verbs that start the label's later clauses ("…, grep TODOs and run tests") in the past too (QA r3: only the
/// first one was): a word after a comma, "and" or "then" that the table knows as a verb.
fn later_verbs(rest: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut clause = false;
    for w in rest.split(' ') {
        let mut cap = w.chars();
        let key = cap.next().map(|c| c.to_uppercase().chain(cap).collect::<String>()).unwrap_or_default();
        let past = PAST.iter().find(|(now, _)| clause && w.chars().next().is_some_and(char::is_lowercase) && *now == key);
        out.push(past.map_or_else(|| w.to_owned(), |(_, p)| p.to_lowercase()));
        clause = w.ends_with(',') || matches!(w, "and" | "then" | "&&" | ";");
    }
    out.join(" ")
}

/// wisp's `subagent_results` output as one paragraph per subagent (the web's `waitReports`); `None` when it isn't one.
pub fn wait_reports(text: &str) -> Option<String> {
    let v: Value = serde_json::from_str(text.trim_start()).ok()?;
    let reports = v.get("reports")?.as_array()?;
    let s = |r: &Value, k: &str| r.get(k).and_then(Value::as_str).map(str::to_owned);
    let lines: Vec<String> = reports
        .iter()
        .map(|r| {
            let name = s(r, "subagent").or_else(|| s(r, "id")).unwrap_or_else(|| "subagent".to_owned());
            let state = if r.get("done").and_then(Value::as_bool) == Some(false) {
                "still running".to_owned()
            } else {
                match s(r, "state").as_deref() {
                    Some(x @ ("failed" | "stopped")) => x.to_owned(),
                    _ => "done".to_owned(),
                }
            };
            // its words before any ```wisp block, on one line (QA r2: each report's whole final message, fence included)
            let said = s(r, "text")
                .or_else(|| s(r, "error"))
                // a report that is only a block says what its block says (QA r3: "task-b (done)", its "beta" lost)
                .map(|t| {
                    let before = without_blocks(&t);
                    let words = if before.trim().is_empty() { block_words(&t) } else { before.to_owned() };
                    words.split_whitespace().collect::<Vec<_>>().join(" ")
                })
                .unwrap_or_default();
            if said.is_empty() { format!("{name} ({state})") } else { format!("{name} ({state}): {said}") }
        })
        .collect();
    Some(lines.join("\n\n"))
}

/// A row's mark from its status.
const fn status_mark(s: ItemStatus) -> Mark {
    match s {
        ItemStatus::Streaming | ItemStatus::Running => Mark::Running,
        ItemStatus::Done => Mark::Done,
        ItemStatus::Failed => Mark::Failed,
        ItemStatus::Interrupted => Mark::Interrupted,
    }
}

/// What a call says: its label (else its tool), its file after it when the label doesn't name it.
pub fn call_words(f: &Reducer, id: u64) -> (String, Option<String>) {
    let Some(i) = f.get(id) else { return (String::new(), None) };
    let label = i.label.clone().filter(|l| !l.is_empty()).unwrap_or_else(|| format!("{:?}", i.tool.unwrap_or_default()).to_lowercase());
    // "Reading a.ts" while it runs, "Read a.ts" once it ended (QA #3)
    let label = settled_label(&label, i.status);
    let file = i.file.clone().filter(|x| !x.is_empty() && !label.contains(x.as_str()));
    (label, file)
}

/// The newest call among `rows` (open first), for a running subagent's "doing now".
fn doing_now(f: &Reducer, rows: &[Row]) -> Option<String> {
    let ids: Vec<u64> = rows.iter().flat_map(|r| r.items.iter().copied()).filter(|n| f.get(*n).is_some_and(|i| i.kind.is_call())).collect();
    let open = ids.iter().rev().find(|n| f.get(**n).is_some_and(|i| i.status.open()));
    open.or_else(|| ids.last()).map(|n| call_words(f, *n).0)
}

/// The calls a subagent's rows hold.
fn calls_in(rows: &[Row]) -> u32 {
    rows.iter()
        .map(|k| match k.kind {
            RowKind::Worked | RowKind::Group | RowKind::Edits => calls(&k.counts),
            RowKind::Tool | RowKind::Subagent => 1,
            _ => 0,
        })
        .sum()
}

/// How a subagent a hand-off went to stands, from its own task (each frontend looks it up: see [`handoff_records`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SubagentInfo {
    pub name: String,
    /// `Running` while it works, then `Done`, `Failed` or `Interrupted` (stopped)
    pub status: ItemStatus,
    /// its turn's time so far, or in all once it ended
    pub took: Option<i64>,
    /// what it does now, while it works
    pub doing: Option<String>,
}

const HANDOFF: &str = "Delegated to ";
/// how far apart a record's `startedAt` and its step's `t` may be: written one right after the other (ms)
const BEFORE: i64 = 60_000;
const AFTER: i64 = 2_000;

/// The subagents a hand-off step ("Delegated to a, b") stands for, as `(name, session id, its turn id)`: for each name,
/// the record of that name (`turn.ext['wisp.runtime'].delegations` of any of the lead's turns) written closest to the
/// step. The web's `handoffRecords` (shell-task delegations.ts), in Rust.
pub fn handoff_records(label: &str, t: i64, records: &[Value]) -> Vec<(String, String, String)> {
    let Some(names) = label.strip_prefix(HANDOFF) else { return Vec::new() };
    let str_of = |r: &Value, k: &str| r.get(k).and_then(Value::as_str).unwrap_or("").to_owned();
    let mut taken: Vec<String> = Vec::new();
    let mut out = Vec::new();
    for name in names.split(", ").map(str::trim).filter(|n| !n.is_empty()) {
        let best = records
            .iter()
            .filter(|r| !str_of(r, "sessionId").is_empty() && !taken.contains(&str_of(r, "sessionId")))
            .filter(|r| {
                let n = str_of(r, "name");
                let place = str_of(r, "place");
                n == name || (!place.is_empty() && format!("{n} on {place}") == name)
            })
            .filter_map(|r| {
                let d = t - r.get("startedAt").and_then(Value::as_i64)?;
                (-AFTER..=BEFORE).contains(&d).then_some((d.abs(), r))
            })
            .min_by_key(|(d, _)| *d);
        if let Some((_, r)) = best {
            taken.push(str_of(r, "sessionId"));
            out.push((str_of(r, "name"), str_of(r, "sessionId"), str_of(r, "turnId")));
        }
    }
    out
}

/// One row in words; `None` for a row with nothing to say (an empty prose). `took`: the turn's own time, which a
/// `worked` line says when the frontend knows it better than the items do.
pub fn said(f: &Reducer, r: &Row, took: Option<i64>) -> Option<Said> {
    said_with(f, r, took, &|_| Vec::new())
}

/// [`said`], with how the subagents of a wisp hand-off stand (`subs`: the hand-off item → its subagents, looked up
/// by the frontend): it says them as the web does ("Handed off to a · 1 done · 10s", QA #7).
pub fn said_with(f: &Reducer, r: &Row, took: Option<i64>, subs: &dyn Fn(&crate::feed::Item) -> Vec<SubagentInfo>) -> Option<Said> {
    if r.kind == RowKind::Subagent
        && let Some(h) = r.items.iter().filter_map(|n| f.get(*n)).find(|x| x.via == Some(Via::Wisp))
    {
        let list = subs(h);
        if !list.is_empty() {
            return Some(handoff_said(&list));
        }
    }
    said_row(f, r, took)
}

fn handoff_said(list: &[SubagentInfo]) -> Said {
    // a few named (QA r2: "2 subagents" said who to nobody reading it as text); many counted
    let text = match list {
        [one] => format!("Handed off to {}", one.name),
        few if few.len() <= 3 => format!("Handed off to {}", few.iter().map(|x| x.name.as_str()).collect::<Vec<_>>().join(", ")),
        _ => format!("Handed off to {} subagents", list.len()),
    };
    let n = |s: ItemStatus| list.iter().filter(|x| x.status == s).count();
    let mut note: Vec<String> = Vec::new();
    for (s, word) in
        [(ItemStatus::Failed, "failed"), (ItemStatus::Running, "working"), (ItemStatus::Interrupted, "stopped"), (ItemStatus::Done, "done")]
    {
        if n(s) > 0 {
            note.push(format!("{} {word}", n(s)));
        }
    }
    if let Some(d) = list.iter().find(|x| x.status.open()).and_then(|x| x.doing.clone()) {
        note.push(d);
    }
    if let Some(ms) = list.iter().filter_map(|x| x.took).max() {
        note.push(duration(ms));
    }
    let mark = if n(ItemStatus::Failed) > 0 {
        Mark::Failed
    } else if n(ItemStatus::Running) > 0 {
        Mark::Running
    } else if n(ItemStatus::Interrupted) > 0 {
        Mark::Interrupted
    } else {
        Mark::Agent
    };
    Said { mark, text, note: Some(note.join(" · ")), body: None }
}

fn said_row(f: &Reducer, r: &Row, took: Option<i64>) -> Option<Said> {
    let first = r.items.first().and_then(|n| f.get(*n));
    let plain = |mark, text: String| Some(Said { mark, text, note: None, body: None });
    match r.kind {
        RowKind::Prose | RowKind::Answer => first.and_then(|i| i.text.clone()).filter(|t| !t.trim().is_empty()).map(|t| Said {
            mark: Mark::Prose,
            text: t,
            note: None,
            body: None,
        }),
        RowKind::Thinking => {
            let i = first?;
            // the projection's end: the next item's start, none while it's the running turn's newest
            let text = match r.end {
                Some(end) => format!("Thinking {}", duration((end - i.t).max(1000))),
                None => "Thinking…".to_owned(),
            };
            Some(Said { mark: Mark::Thinking, text, note: None, body: i.text.clone().filter(|t| !t.trim().is_empty()) })
        }
        // a group of wait lines alone counts nothing: it says its newest
        RowKind::Group if r.counts.is_empty() => {
            Some(Said { mark: status_mark(r.status), text: call_words(f, *r.items.last()?).0, note: None, body: None })
        }
        RowKind::Group | RowKind::Edits => {
            let newest = r.status.open().then(|| r.items.last().map(|n| call_words(f, *n).0)).flatten();
            Some(Said { mark: status_mark(r.status), text: counts_line(&r.counts), note: newest, body: None })
        }
        RowKind::Tool => {
            let (label, file) = call_words(f, r.id);
            Some(Said { mark: status_mark(r.status), text: label, note: file, body: None })
        }
        RowKind::Subagent => {
            let i = first?;
            // wisp's hand-off joined to the call that asked for it says who it went to
            let handoff = r.items.iter().filter_map(|n| f.get(*n)).find(|x| x.via == Some(Via::Wisp));
            let label = handoff.or(Some(i)).and_then(|x| x.label.clone()).unwrap_or_default();
            let running = r.status.open();
            let mut note: Vec<String> = Vec::new();
            if !r.children.is_empty() {
                if running {
                    note.extend(doing_now(f, &r.children));
                }
                note.push(actions(calls_in(&r.children)));
            }
            // wisp's hand-off alone ended when it was written: its time says nothing of the subagents' (QA #7)
            let handoff_only = i.via == Some(Via::Wisp) && r.children.is_empty();
            if let (false, false, Some(end)) = (running, handoff_only, r.end) {
                note.push(duration(end - r.t));
            }
            let mark = if r.status == ItemStatus::Failed { Mark::Failed } else { Mark::Agent };
            Some(Said { mark, text: label, note: (!note.is_empty()).then(|| note.join(" · ")), body: None })
        }
        RowKind::Ask => {
            let i = first?;
            let label = i.label.clone().unwrap_or_default();
            if i.tool == Some(ToolKind::Answer) { plain(Mark::Reply, label) } else { plain(Mark::Ask, label) }
        }
        RowKind::Blocked => {
            let i = first?;
            let what = format!("{} {}", i.label.as_deref().unwrap_or(""), i.detail.as_deref().unwrap_or("")).trim().to_owned();
            plain(Mark::Failed, format!("Blocked: {what}"))
        }
        RowKind::Error => {
            let i = first?;
            let text = i.out.as_ref().map(|o| o.text.clone()).or_else(|| i.text.clone()).unwrap_or_default();
            let label = i.label.clone().filter(|l| !l.is_empty());
            plain(Mark::Failed, label.map_or_else(|| text.clone(), |l| format!("{l}: {text}")))
        }
        RowKind::Notice => {
            let i = first?;
            let mark = if matches!(i.tone, Some(crate::model::Tone::Warn | crate::model::Tone::Danger)) { Mark::Warn } else { Mark::Info };
            plain(mark, i.text.clone().unwrap_or_default())
        }
        RowKind::Worked => {
            let time = duration(took.unwrap_or_else(|| r.end.unwrap_or(r.t) - r.t));
            let n = actions(calls(&r.counts));
            let stopped = r.status == ItemStatus::Interrupted;
            let mut text = if stopped { format!("Stopped after {time} · {n}") } else { format!("Worked {time} · {n}") };
            if r.failed > 0 {
                text = format!("{text} · {} failed", r.failed);
            }
            plain(if stopped { Mark::Interrupted } else { Mark::Done }, text)
        }
        RowKind::Now => {
            // its call under way; a thought or prose being written has its own line above, and a call that ended
            // isn't what it does now (QA r2), so this one just works
            let doing = r.items.first().and_then(|n| f.get(*n)).filter(|i| i.kind.is_call() && i.status.open()).map(|i| {
                match call_words(f, i.id) {
                    // a bare verb ("Read") names its file, by its name alone: one short line
                    (label, Some(file)) => format!("{label} {}", file.rsplit('/').next().unwrap_or(&file)),
                    (label, None) => label,
                }
            });
            let n = calls(&r.counts);
            Some(Said {
                mark: Mark::Running,
                text: doing.unwrap_or_else(|| "Working".to_owned()),
                note: (n > 0).then(|| actions(n)),
                body: None,
            })
        }
    }
}

/// A turn's work as plain lines for an agent reading it (`wisp_session`'s "What it did"): the feed's Quiet rows in
/// words, the prose left out (the answer is printed apart), at most `max` lines (the rest counted). `took`: the turn's
/// own time.
pub fn plain_lines(
    f: &Reducer,
    rows: &[Row],
    took: Option<i64>,
    max: usize,
    subs: &dyn Fn(&crate::feed::Item) -> Vec<SubagentInfo>,
) -> Vec<String> {
    let mut out: Vec<String> = rows
        .iter()
        .filter_map(|r| {
            // a long message written before the tools (a plan) is what it said, whole: an agent reading the task gets
            // it as the reader does (QA r3: it was dropped); short commentary and the answer stay out
            if r.kind == RowKind::Prose {
                let t = r.items.first().and_then(|n| f.get(*n)).and_then(|i| i.text.as_deref()).unwrap_or("");
                let t = without_blocks(t);
                return (t.chars().count() >= crate::feed_project::LONG_PROSE)
                    // one line, each of its lines kept as written (inline code's spaces too: QA r4)
                    .then(|| format!("- Said: {}", t.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join(" ")));
            }
            if matches!(r.kind, RowKind::Answer | RowKind::Thinking) {
                return None;
            }
            let row = if r.kind == RowKind::Group && r.items.len() == 1 { Row { kind: RowKind::Tool, ..r.clone() } } else { r.clone() };
            let said = said_with(f, &row, if r.kind == RowKind::Worked { took } else { None }, subs)?;
            let text = said.text.lines().find(|l| !l.trim().is_empty()).unwrap_or("").trim().to_owned();
            let lead = match (r.kind, said.mark) {
                (RowKind::Now, _) => "Now: ",
                (RowKind::Worked | RowKind::Blocked, _) | (_, Mark::Reply) => "",
                (_, Mark::Failed) => "Failed: ",
                (_, Mark::Running) => "Running: ",
                (_, Mark::Interrupted) => "Cut off: ",
                // its text already says "Asked you: …" (QA r2: "Asked: Asked you")
                (_, Mark::Ask) if !text.starts_with("Asked") => "Asked: ",
                _ => "",
            };
            let note = said.note.map(|n| format!(" · {n}")).unwrap_or_default();
            Some(format!("- {lead}{text}{note}"))
        })
        .collect();
    if out.len() > max {
        let n = out.len() - max;
        out.drain(..n);
        out.insert(0, format!("- … {n} earlier"));
    }
    out
}

/// An item that can be opened to show more: a call with an output or a detail, a thought with text.
pub fn opens(f: &Reducer, id: u64) -> bool {
    f.get(id).is_some_and(|i| match i.kind {
        ItemKind::Tool | ItemKind::Error => {
            i.out.as_ref().is_some_and(|o| !o.text.is_empty()) || i.detail.as_ref().is_some_and(|d| !d.is_empty())
        }
        ItemKind::Thinking => i.text.as_ref().is_some_and(|t| !t.trim().is_empty()),
        _ => false,
    })
}

/// The block a harness is writing now (ADR-0221 §2), from a task's `live` notices: what a terminal draws under the
/// stored rows until the stored step lands. The web's `spliceLive`/`createTurnFeed`, in Rust.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LiveText {
    pub key: String,
    pub thinking: bool,
    /// the turn's last stored step when the block began
    pub after: u64,
    pub text: String,
    pub ended: bool,
}

impl LiveText {
    /// The turn the block belongs to (`<turn>:<n>`).
    pub fn turn(&self) -> &str {
        self.key.rsplit_once(':').map_or("", |(t, _)| t)
    }

    /// A `live` notice's data for task `task` (its bare id) over `had`: each frame keeps `offset` UTF-16 units (as
    /// the server counts them) and appends its text; a frame that skips past what's held keeps it and waits for the
    /// stored step. Another task's notice leaves `had` as it was.
    pub fn frames(had: Option<Self>, data: &Value, task: &str) -> Option<Self> {
        if data.get("session").and_then(Value::as_str) != Some(task) {
            return had;
        }
        let mut b = had;
        for f in data.get("frames").and_then(Value::as_array).into_iter().flatten() {
            let (Some(key), Some(offset)) = (f.get("key").and_then(Value::as_str), f.get("offset").and_then(Value::as_u64)) else {
                continue;
            };
            let prev = b.take().filter(|x| x.key == key).unwrap_or_default();
            let units: Vec<u16> = prev.text.encode_utf16().collect();
            let offset = usize::try_from(offset).unwrap_or(usize::MAX);
            let text = if offset <= units.len() {
                let mut t = String::from_utf16_lossy(&units[..offset]);
                t.push_str(f.get("text").and_then(Value::as_str).unwrap_or(""));
                t
            } else {
                prev.text
            };
            b = Some(Self {
                key: key.to_owned(),
                thinking: f.get("thinking").and_then(Value::as_bool) == Some(true),
                after: f.get("after").and_then(Value::as_u64).unwrap_or(0),
                text,
                ended: prev.ended || f.get("end").and_then(Value::as_bool) == Some(true),
            });
        }
        b
    }

    /// Still to draw, once the turn's last stored step is `last`: an ended block whose stored step is in is gone.
    pub fn showing(&self, last: u64) -> bool {
        // a thought is drawn from its start, words or not (hidden thinking says "Thinking…": QA #5)
        !((self.shown().trim().is_empty() && !self.thinking) || (self.ended && last > self.after))
    }

    /// What to draw of it: the words before a ```` ```wisp ```` block, which the stored answer draws as blocks, never
    /// as its JSON (QA #8).
    pub fn shown(&self) -> &str {
        without_blocks(&self.text)
    }
}

/// `text` with the task's folder taken off its paths, as the web shows them: `cwd` and macOS's `/private` form of it
/// (a harness reports `/private/tmp/…` for a task in `/tmp/…`: QA r4, the TUI and `wisp_session` read absolute paths).
pub fn relative(text: &str, cwd: &str) -> String {
    if cwd.len() < 2 {
        return text.to_owned();
    }
    let dir = format!("{}/", cwd.trim_end_matches('/'));
    let text = text.replace(&format!("/private{dir}"), "");
    match dir.strip_prefix("/private") {
        Some(bare) => text.replace(&dir, "").replace(bare, ""),
        None => text.replace(&dir, ""),
    }
}

/// The words a ```` ```wisp ```` block says, in order: its titles, markdown, summaries and questions. Empty when the
/// text holds no block that parses.
pub fn block_words(text: &str) -> String {
    let Some(start) = text.find("```wisp") else { return String::new() };
    let body = &text[start + 7..];
    let json = body.find("```").map_or(body, |end| &body[..end]);
    let Ok(v) = serde_json::from_str::<Value>(json.trim()) else { return String::new() };
    let mut out: Vec<String> = Vec::new();
    for b in v.get("blocks").and_then(Value::as_array).into_iter().flatten() {
        for k in ["title", "summary", "text", "question"] {
            if let Some(s) = b.get(k).and_then(Value::as_str).filter(|s| !s.trim().is_empty()) {
                out.push(s.trim().to_owned());
            }
        }
    }
    out.join(" ")
}

/// `text` up to its first ```` ```wisp ```` fence (a block being written): what a live answer shows of it.
pub fn without_blocks(text: &str) -> &str {
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        if line.trim_start().starts_with("```wisp") {
            return text[..at].trim_end();
        }
        at += line.len();
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_live_answer_never_shows_its_wisp_block() {
        assert_eq!(without_blocks("Done.\n\n```wisp\n{\"blocks\":"), "Done.");
        assert_eq!(without_blocks("```wisp\n{"), "");
        assert_eq!(without_blocks("Use ```wisp blocks``` inline"), "Use ```wisp blocks``` inline");
        assert_eq!(without_blocks("plain"), "plain");
    }

    #[test]
    fn counts_read_as_the_guis_group_line() {
        let c = |tool, n| Count { tool, n };
        assert_eq!(counts_line(&[c(ToolKind::Read, 3), c(ToolKind::Run, 1)]), "Read 3 files, ran 1 command");
        assert_eq!(counts_line(&[c(ToolKind::Search, 1), c(ToolKind::Edit, 2)]), "Edited 2 files, searched once");
        assert_eq!(counts_line(&[c(ToolKind::Tool, 1)]), "Used 1 tool");
    }

    #[test]
    fn a_call_of_an_unknown_kind_is_a_tool_not_dropped() {
        let s = step_of(4, 9, &serde_json::json!({ "kind": "tool", "tool": "bash", "label": "npm test" })).unwrap();
        assert!(matches!(s.activity, crate::model::Activity::Tool { tool: ToolKind::Tool, .. }));
        assert_eq!((s.seq, s.t), (4, 9));
        assert!(step_of(1, 0, &serde_json::json!({ "kind": "nothing" })).is_none());
    }

    #[test]
    fn an_agent_reads_a_turns_work_in_the_feeds_quiet_words() {
        use crate::feed::{Density, Prefs};
        let step = |seq: u64, v: serde_json::Value| step_of(seq, i64::try_from(seq).unwrap() * 1000, &v).unwrap();
        let steps = [
            step(1, serde_json::json!({ "kind": "tool", "tool": "read", "label": "Read a.rs" })),
            step(2, serde_json::json!({ "kind": "tool", "tool": "read", "label": "Read b.rs" })),
            step(3, serde_json::json!({ "kind": "tool", "tool": "run", "label": "make check", "callId": "c3" })),
            step(4, serde_json::json!({ "kind": "tool_error", "name": "Bash", "callId": "c3", "text": "1 failing" })),
            step(5, serde_json::json!({ "kind": "tool", "tool": "edit", "label": "Edit a.rs", "file": "a.rs" })),
            step(6, serde_json::json!({ "kind": "text", "text": "Fixed it." })),
        ];
        let quiet = Prefs { density: Density::Quiet, thinking: false, opened: Vec::new() };
        let f = Reducer::from_steps(&steps, Some((TurnEnd::Finished, 7000)));
        let rows = crate::feed_project::project(f.items(), false, &quiet);
        assert_eq!(
            plain_lines(&f, &rows, Some(125_000), 20, &|_| Vec::new()),
            ["- Worked 2m 5s · 2 actions", "- Edited 1 file", "- Failed: make check"]
        );
        let f = Reducer::from_steps(&steps[..3], None);
        let rows = crate::feed_project::project(f.items(), true, &quiet);
        // Quiet: the call under way is said once, on the now line, never also in the group (QA #1, #12 of MCP)
        assert_eq!(plain_lines(&f, &rows, None, 20, &|_| Vec::new()), ["- Read 2 files", "- Now: make check · 3 actions"]);
        assert_eq!(plain_lines(&f, &rows, None, 1, &|_| Vec::new()), ["- … 1 earlier", "- Now: make check · 3 actions"]);
        // a long plan written before the tools is read whole (QA r3: it was dropped)
        let plan = "First I will read the module. ".repeat(20);
        let steps = [
            step(1, serde_json::json!({ "kind": "text", "text": plan.clone() })),
            steps[0].clone(),
            step(7, serde_json::json!({ "kind": "text", "text": "Done." })),
        ];
        let f = Reducer::from_steps(&steps, Some((TurnEnd::Finished, 8000)));
        let rows = crate::feed_project::project(f.items(), false, &quiet);
        let got = plain_lines(&f, &rows, None, 20, &|_| Vec::new());
        assert_eq!(got.first().cloned(), Some(format!("- Said: {}", plan.trim())), "{got:?}");
    }

    #[test]
    fn a_settled_call_reads_in_the_past_and_a_hand_off_says_how_its_subagents_did() {
        assert_eq!(settled_label("Reading a.ts", ItemStatus::Running), "Reading a.ts");
        assert_eq!(settled_label("Reading a.ts", ItemStatus::Done), "Read a.ts");
        assert_eq!(settled_label("Editing", ItemStatus::Interrupted), "Edited");
        assert_eq!(settled_label("Show .env", ItemStatus::Done), "Showed .env", "an agent's imperative too (QA r2)");
        // QA r3: every clause's verb, not only the first; a word that isn't a verb, or isn't after a joint, stays
        assert_eq!(settled_label("Print .env and run calculator tests", ItemStatus::Failed), "Printed .env and ran calculator tests");
        let only_block = r#"{"reports":[{"subagent":"task-b","state":"done","text":"```wisp\n{\"blocks\":[{\"type\":\"markdown\",\"text\":\"beta\"}]}\n```"}]}"#;
        assert_eq!(wait_reports(only_block).as_deref(), Some("task-b (done): beta"), "a report that is only a block (QA r3)");
        assert_eq!(
            settled_label("Read calc.py, grep TODOs, run tests, count notes lines", ItemStatus::Done),
            "Read calc.py, grepped TODOs, ran tests, counted notes lines"
        );
        assert_eq!(settled_label("Print env file then run failing test", ItemStatus::Done), "Printed env file then ran failing test");
        assert_eq!(settled_label("Run the test suite and Context7", ItemStatus::Done), "Ran the test suite and Context7");
        assert_eq!(settled_label("Editing src/math.py", ItemStatus::Failed), "Couldn't edit src/math.py", "it never happened (QA r4)");
        assert_eq!(settled_label("Run tests", ItemStatus::Failed), "Ran tests", "a command that failed still ran");
        assert_eq!(settled_label("Context7 docs", ItemStatus::Done), "Context7 docs", "no verb: as it is");
        let recs = [serde_json::json!({ "name": "a", "sessionId": "s1", "turnId": "t1", "startedAt": 1000 })];
        assert_eq!(handoff_records("Delegated to a", 1200, &recs), [("a".to_owned(), "s1".to_owned(), "t1".to_owned())]);
        assert!(handoff_records("Delegated to a", 500_000, &recs).is_empty(), "too far apart");
        let said = handoff_said(&[SubagentInfo { name: "a".into(), status: ItemStatus::Interrupted, took: Some(28_000), doing: None }]);
        assert_eq!((said.mark, said.text.as_str(), said.note.as_deref()), (Mark::Interrupted, "Handed off to a", Some("1 stopped · 28s")));
        let reports = r#"{"reports":[{"subagent":"a","state":"review","done":true,"text":"Three functions."}]}"#;
        assert_eq!(wait_reports(reports).as_deref(), Some("a (done): Three functions."));
        assert!(wait_reports("not json").is_none());
    }

    #[test]
    fn durations_read_as_the_guis() {
        assert_eq!(duration(400), "400ms");
        assert_eq!(duration(12_400), "12s");
        assert_eq!(duration(75_000), "1m 15s");
        assert_eq!(duration(3_900_000), "1h 5m");
    }

    #[test]
    fn live_frames_splice_in_utf16_units_and_end_when_the_stored_step_lands() {
        let f = |offset: u64, text: &str, end: bool| serde_json::json!({ "session": "t1", "frames": [{ "key": "turn:1", "after": 4, "offset": offset, "text": text, "end": end }] });
        let b = LiveText::frames(None, &f(0, "héllo 😀 ", false), "t1").unwrap();
        // "héllo 😀 " is 9 UTF-16 units (the emoji is two): keep them all, then append
        let b = LiveText::frames(Some(b), &f(9, "world", false), "t1").unwrap();
        assert_eq!(b.text, "héllo 😀 world");
        assert_eq!(b.turn(), "turn");
        // a frame past what's held (one was missed) keeps it
        let b = LiveText::frames(Some(b), &f(40, "x", false), "t1").unwrap();
        assert_eq!(b.text, "héllo 😀 world");
        // another task's notice changes nothing
        assert_eq!(LiveText::frames(Some(b.clone()), &serde_json::json!({ "session": "t2", "frames": [] }), "t1"), Some(b.clone()));
        let b = LiveText::frames(Some(b), &f(14, "", true), "t1").unwrap();
        assert!(b.showing(4), "ended, its stored step not in yet");
        assert!(!b.showing(5), "its stored step is in");
    }
}
