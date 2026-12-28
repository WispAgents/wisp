//! What there is to say around an answer besides its words: why a turn stopped short and what can be done about it, what
//! holds one that hasn't started, what it cost, and how you rated it.

use crate::sys::Instant;
use std::time::Duration;

use rune::Tx;
use serde_json::{Value, json};
use wisp_view::model::s;

use crate::desk::{Kind, Sheet, field};
use crate::goes::{Runs, run_from, run_text};
use crate::link::{For, Then};
use crate::state::{Agent, App, now_ms};

/// Nothing out of a running turn for this long is worth saying: a command may take ten minutes by itself.
const QUIET: i64 = 12 * 60_000;
pub const AFTER_LIMIT: &str = "Carry on from where the last run stopped at the usage limit.";
/// How long a card waits for the wisp to say what came of a press before it offers the press again.
pub(crate) const TRIES: Duration = Duration::from_secs(20);
const GO_ON: &str = "Carry on with this task from where it is.";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Halt {
    SignedOut,
    Limit {
        says: String,
        until: i64,
        /// where its maker sells more
        extra: String,
        /// it goes on by itself after the reset
        waiting: bool,
    },
    Refused {
        says: String,
        agent: String,
        vendor: String,
    },
}

/// The words it turned the job down with. An answer that opens with a wisp block has them inside it, not on its first line.
fn declined(line: &str, t: &Value) -> String {
    let line = line.trim();
    if !line.is_empty() && !line.starts_with("```") {
        return line.to_owned();
    }
    let blocks = t.pointer("/presentation/blocks").and_then(Value::as_array).into_iter().flatten();
    let said =
        blocks.filter(|b| s(b, "type") == "markdown").map(|b| crate::ui::home::first_line(&crate::state::without_blocks(s(b, "text"))));
    said.into_iter().find(|w| !w.is_empty() && w != "No answer." && w != "wisp").unwrap_or_else(|| "It didn't say why.".to_owned())
}

/// A program a repo asks to run: what it is, its name, its command and the file that names it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Asks {
    pub kind: &'static str,
    pub name: String,
    pub command: String,
    pub file: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Held {
    pub title: String,
    pub why: String,
    pub start: &'static str,
    /// it can run without what the repo asks for
    pub without: bool,
    /// trusted, its setup runs now: nothing to press
    pub busy: bool,
    pub items: Vec<Asks>,
}

/// The program a turn ran on, as it was then.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cli {
    pub version: String,
    pub catalog: String,
    pub models: Vec<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Ends {
    pub halt: Option<Halt>,
    pub held: Value,
    pub account: String,
    pub cli: Cli,
    /// the agent and model the task ran on before, when this turn is on another, and whether that got only a summary
    pub from: Option<(String, String, bool)>,
    /// what it read that came from the cache, 0 to 1
    pub cached: Option<f64>,
    /// the plan's windows it used, longest first: name and share
    pub plan: Vec<(String, f64)>,
    /// billed past the plan: in two words, and why
    pub over: Option<(&'static str, &'static str)>,
    /// the agents it ran inside itself
    pub inside: Option<String>,
    pub rated: Option<bool>,
    /// what it wasn't let do, while that can still be allowed
    pub blocked: Vec<Value>,
}

fn n(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(Value::as_f64).filter(|x| *x > 0.0).unwrap_or(0.0)
}

/// What a press on its card changes.
/// It started a turn, or put one in line.
fn went(v: &Value) -> bool {
    ["turnId", "queued"].iter().any(|k| !s(v, k).is_empty())
}

fn stands(t: &Value) -> String {
    let goal = |k: &str| t.get("goal").and_then(|g| g.get(k)).map_or_default(Value::to_string);
    format!("{} {} {}{}", s(t, "state"), wisp_view::model::updated(t), goal("status"), goal("last"))
}

fn yes(v: Option<&Value>) -> bool {
    v == Some(&Value::Bool(true))
}

#[must_use]
pub fn ends(t: &Value) -> Ends {
    let run = t.pointer("/ext/wisp.runtime").unwrap_or(&Value::Null);
    let cli = run.get("cli").unwrap_or(&Value::Null);
    let st = t.get("stats").unwrap_or(&Value::Null);
    Ends {
        halt: halt(t, run),
        held: if s(t, "status") == "held" { t.get("held").cloned().unwrap_or(json!({})) } else { Value::Null },
        account: s(t, "account").to_owned(),
        cli: Cli {
            version: s(cli, "version").to_owned(),
            catalog: s(cli, "catalog").to_owned(),
            models: cli.get("models").and_then(Value::as_object).map_or_else(Vec::new, |m| m.keys().cloned().collect()),
        },
        from: run
            .get("switch")
            .filter(|x| !s(&x["from"], "agent").is_empty())
            .map(|x| (s(&x["from"], "agent").to_owned(), s(&x["from"], "model").to_owned(), s(x, "context") == "summary")),
        cached: cached(st),
        plan: plan(t),
        over: over(run.pointer("/overage/kind").and_then(Value::as_str).unwrap_or_default()),
        blocked: run.get("blocked").and_then(Value::as_array).cloned().unwrap_or_default(),
        inside: inside(st),
        rated: match t.pointer("/ext/wisp.telemetry/feedback/rating").and_then(Value::as_str) {
            Some("up") => Some(true),
            Some("down") => Some(false),
            _ => None,
        },
    }
}

/// Only what can be acted on: any other failure says itself in the answer.
fn halt(t: &Value, run: &Value) -> Option<Halt> {
    if yes(run.get("authFailed")) {
        return Some(Halt::SignedOut);
    }
    // an older wisp took a long report about refusals for one
    let report = s(t, "status") == "done" && s(t, "text").len().max(s(t, "answer").len()) > 1500;
    if let Some(r) = t.get("refusal").filter(|r| r.is_object() && !report) {
        let agent = if s(r, "agent").is_empty() { s(t, "agent") } else { s(r, "agent") }.to_owned();
        let known = s(r, "vendor").to_owned();
        let vendor = if known.is_empty() { vendor(s(r, "model"), &agent).to_owned() } else { known };
        return Some(Halt::Refused { says: declined(s(r, "line"), t), agent, vendor });
    }
    let hero = t.pointer("/presentation/blocks").and_then(Value::as_array).into_iter().flatten().find(|b| s(b, "type") == "hero");
    let says = hero.map(|b| s(b, "summary")).filter(|x| !x.is_empty()).unwrap_or(if s(t, "text").is_empty() {
        s(t, "answer")
    } else {
        s(t, "text")
    });
    let says = says.trim().to_owned();
    if let Some(l) = t.get("limit").filter(|l| l.is_object()) {
        return Some(Halt::Limit {
            says,
            until: l.get("until").and_then(Value::as_i64).unwrap_or(0),
            extra: s(l, "extra").to_owned(),
            waiting: yes(l.get("waiting")),
        });
    }
    let failed = s(t, "status") == "error" || yes(t.get("isError"));
    let low = says.to_lowercase();
    let near = ["usage limit", "rate limit", "limit reached", "limit resets", "out of credits", "out of usage", "quota"];
    (failed && near.iter().any(|w| low.contains(w))).then(|| Halt::Limit { says, until: 0, extra: String::new(), waiting: false })
}

fn cached(st: &Value) -> Option<f64> {
    let models = st.get("models").and_then(Value::as_object)?;
    let (read, hit) =
        models.values().fold((0.0, 0.0), |(r, h), m| (r + n(m, "input") + n(m, "cacheRead") + n(m, "cacheWrite"), h + n(m, "cacheRead")));
    (read > 0.0 && hit > 0.0).then(|| hit / read)
}

fn length(id: &str) -> f64 {
    match id {
        "seven_day" => 10_080.0,
        "seven_day_opus" => 10_079.0,
        "seven_day_sonnet" => 10_078.0,
        "five_hour" => 300.0,
        _ => id.strip_prefix('w').and_then(|x| x.strip_suffix('m')).and_then(|x| x.parse().ok()).unwrap_or(0.0),
    }
}

fn window(id: &str) -> String {
    match id {
        "five_hour" => "5-hour limit".to_owned(),
        "seven_day" => "weekly limit".to_owned(),
        "seven_day_opus" => "weekly Opus limit".to_owned(),
        "seven_day_sonnet" => "weekly Sonnet limit".to_owned(),
        _ => match length(id) {
            0.0 => "plan".to_owned(),
            m if m >= 1440.0 => format!("{:.0}-day limit", m / 1440.0),
            m => format!("{:.0}-hour limit", m / 60.0),
        },
    }
}

fn plan(t: &Value) -> Vec<(String, f64)> {
    let all = t.pointer("/ext/wisp.budget/plan").and_then(Value::as_array).into_iter().flatten();
    windows(all.map(|p| (s(p, "window"), n(p, "used"))))
}

/// The windows by name with what each lost, the longest first.
pub fn windows<'a>(all: impl Iterator<Item = (&'a str, f64)>) -> Vec<(String, f64)> {
    let mut by: Vec<(&str, f64)> = Vec::new();
    for (id, used) in all {
        if id.is_empty() || used <= 0.0 {
            continue;
        }
        match by.iter_mut().find(|x| x.0 == id) {
            Some(x) => x.1 += used,
            None => by.push((id, used)),
        }
    }
    by.sort_by(|a, b| length(b.0).total_cmp(&length(a.0)));
    by.into_iter().map(|(id, used)| (window(id), used)).collect()
}

fn over(kind: &str) -> Option<(&'static str, &'static str)> {
    Some(match kind {
        "extra" => ("Past your plan", "Your plan was used up, so its maker charged this one on top"),
        "credits" => ("Past your plan", "Your plan was used up, so this one took credits"),
        "api" => ("API credit", "It found an API key and used that, not your plan"),
        "profile" => ("Console sign-in", "It ran on a Console sign-in, billed to that organisation and not to your plan"),
        _ => return None,
    })
}

/// Agents it started inside itself: how many, and how much of the writing was theirs.
fn inside(st: &Value) -> Option<String> {
    let list = st.get("subagents").and_then(Value::as_array)?;
    let x = list.first()?;
    let count: f64 = list.iter().map(|x| n(x, "calls").max(1.0)).sum();
    let theirs: f64 = list.iter().map(|x| n(x, "output")).sum();
    let all = st
        .get("models")
        .and_then(Value::as_object)
        .map_or(0.0, |m| m.values().map(|v| n(v, "output")).sum::<f64>())
        .max(n(st, "outputTokens"));
    let kind = if list.len() == 1 && !s(x, "type").is_empty() { format!("{} ", s(x, "type")) } else { String::new() };
    let who = if count > 1.5 { format!("{count:.0} {kind}agents inside") } else { format!("1 {kind}agent inside") };
    Some(if theirs > 0.0 && all > 0.0 { format!("{who} wrote {} of it", pct((theirs / all).min(1.0))) } else { who })
}

/// "<1%" for a share too small to round to one, never "100%" for one that isn't all of it.
#[must_use]
pub fn pct(x: f64) -> String {
    match x {
        x if x > 0.0 && x < 0.005 => "<1%".to_owned(),
        x if x < 1.0 && x > 0.99 => "99%".to_owned(),
        x => format!("{:.0}%", x * 100.0),
    }
}

/// Whose model it is, by its name; by the agent when that only runs one maker's. Empty: it can't be told.
#[must_use]
pub fn vendor(model: &str, agent: &str) -> &'static str {
    const KNOWN: [(&str, &[&str]); 11] = [
        ("anthropic", &["claude", "anthropic", "opus", "sonnet", "haiku", "fable"]),
        ("openai", &["openai", "gpt", "codex", "o1", "o3", "o4"]),
        ("google", &["gemini", "gemma", "google", "vertex"]),
        ("xai", &["grok", "xai", "x-ai"]),
        ("deepseek", &["deepseek"]),
        ("alibaba", &["qwen"]),
        ("moonshot", &["kimi", "moonshot"]),
        ("zhipu", &["glm", "zhipu", "z-ai"]),
        ("mistral", &["mistral", "codestral", "devstral"]),
        ("meta", &["llama"]),
        ("cursor", &["composer"]),
    ];
    let m = model.trim().to_lowercase();
    if !matches!(m.as_str(), "" | "auto" | "default") {
        let parts: Vec<&str> = m.split(['/', ':', ' ', '_', '-', '.']).collect();
        // a short name has to stand alone: "o3", not the o in "proto3"
        let has = |w: &str| if w.len() < 3 { parts.contains(&w) } else { m.contains(w) };
        if let Some((v, _)) = KNOWN.iter().find(|(_, words)| words.iter().any(|w| has(w))) {
            return v;
        }
    }
    match agent {
        "claude" => "anthropic",
        "codex" => "openai",
        "grok" => "xai",
        _ => "",
    }
}

/// Who can take a refused prompt: an agent on another maker's model, that model with it. One that may be the same
/// maker's never counts.
#[must_use]
pub fn takers(from: &str, refused: &str, agents: &[Agent]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for a in agents.iter().filter(|a| a.id != from && a.id != "auto" && a.id != "wisp") {
        let ok = |v: &str| !v.is_empty() && v != refused;
        if refused.is_empty() || ok(vendor("", &a.id)) {
            out.push((a.id.clone(), String::new()));
        } else if let Some(m) = a.models.iter().find(|m| !m.0.is_empty() && ok(vendor(&m.0, &a.id))) {
            out.push((a.id.clone(), m.0.clone()));
        }
    }
    out.truncate(3);
    out
}

/// What a plan has left, 0 to 1: the roomiest account's tightest window. None: nothing is known about it.
#[must_use]
pub fn room(accounts: &Value, now: i64) -> Option<f64> {
    let mut best: Option<f64> = None;
    for a in accounts.as_array().into_iter().flatten() {
        let live = a.get("windows").and_then(Value::as_array).into_iter().flatten();
        let left = live
            .filter(|w| w.get("resetsAt").and_then(Value::as_i64).unwrap_or(0) > now)
            .map(|w| (1.0 - n(w, "used")).max(0.0))
            .reduce(f64::min);
        if let Some(l) = left {
            best = Some(best.map_or(l, |b| b.max(l)));
        }
    }
    best
}

#[must_use]
pub fn held(v: &Value, name: &str) -> Option<Held> {
    if !v.is_object() {
        return None;
    }
    let d = v.get("data").unwrap_or(&Value::Null);
    let first = |a: &str, b: &str| if s(d, a).is_empty() { s(d, b) } else { s(d, a) }.to_owned();
    Some(match s(v, "kind") {
        "harness-changed" => Held {
            title: format!("{name} changed since it last ran"),
            // the same version with other bytes: the numbers of those say nothing to anyone
            why: match first("what", "line") {
                w if w.contains("(other bytes") => {
                    format!(
                        "The program at {} isn't the one that ran before, and no update explains it.",
                        w.split(" (").next().unwrap_or(&w)
                    )
                }
                w => w,
            },
            start: "Trust it and start",
            ..Held::default()
        },
        "trust" => {
            let busy = s(d, "setup") == "running";
            Held {
                title: if yes(d.get("changed")) && !busy {
                    "What this project runs changed since you trusted it"
                } else {
                    "This project asks to run its own programs"
                }
                .to_owned(),
                why: if busy {
                    "Trusted. Its setup runs now, and the task starts once that's done."
                } else {
                    "They would run on this computer as you, whatever you let the agent do."
                }
                .to_owned(),
                start: "Trust it and start",
                without: true,
                busy,
                items: d.get("items").and_then(Value::as_array).into_iter().flatten().map(asks).collect(),
            }
        }
        _ => Held {
            title: if s(d, "label").is_empty() { "Held before it started".to_owned() } else { format!("Held: {}", s(d, "label")) },
            why: s(d, "why").to_owned(),
            start: "Start now",
            ..Held::default()
        },
    })
}

fn asks(i: &Value) -> Asks {
    Asks {
        kind: match s(i, "kind") {
            "hook" => "Hook",
            "mcp" => "MCP server",
            "plugin" => "Plugin",
            "setup" => "Setup",
            _ => "Command",
        },
        name: s(i, "name").to_owned(),
        command: s(i, "command").to_owned(),
        file: s(i, "file").to_owned(),
    }
}

/// What moved in the agent's own program since the turn before: a possible cause when an answer reads differently.
#[must_use]
pub fn moved(was: &Cli, now: &Cli, name: &str) -> Option<String> {
    let mut out = Vec::new();
    if !was.version.is_empty() && !now.version.is_empty() && was.version != now.version {
        out.push(format!("{name} went from {} to {}", was.version, now.version));
    }
    if !was.catalog.is_empty() && !now.catalog.is_empty() && was.catalog != now.catalog {
        let new: Vec<&str> = now.models.iter().filter(|m| !was.models.contains(m)).map(String::as_str).collect();
        let gone: Vec<&str> = was.models.iter().filter(|m| !now.models.contains(m)).map(String::as_str).collect();
        out.push(match (new.is_empty(), gone.is_empty()) {
            (true, true) => "its models changed".to_owned(),
            (false, true) => format!("it got {}", new.join(", ")),
            (true, false) => format!("it lost {}", gone.join(", ")),
            _ => format!("it got {} and lost {}", new.join(", "), gone.join(", ")),
        });
    }
    (!out.is_empty()).then(|| format!("Since the last answer, {}.", out.join(", and ")))
}

/// How long a running turn has said nothing, once that's worth a word.
#[must_use]
pub fn quiet(last: i64, now: i64) -> Option<String> {
    let ms = now - last;
    (last > 0 && ms >= QUIET).then(|| match ms / 60_000 {
        m if m < 120 => format!("Nothing from it for {m} minutes"),
        m => format!("Nothing from it for {} hours", m / 60),
    })
}

impl App {
    /// The open task, or the side discussion beside it, a turn belongs to.
    pub fn owner_of(&self, turn: &crate::state::Turn) -> String {
        if let Some(b) = self.beside.as_ref().filter(|b| b.turns.iter().any(|t| t.id == turn.id)) {
            return b.t.task.clone();
        }
        if let Some(b) = self.talks.values().find(|b| b.turns.iter().any(|t| t.id == turn.id)) {
            return b.t.task.clone();
        }
        self.open.as_ref().map_or_else(String::new, |o| o.task.clone())
    }

    /// What a step printed, all of it, or with the values it hides.
    pub fn read_whole(&mut self, task: &str, key: &(String, u64), bare: bool) {
        let a = json!({ "id": task, "turnId": key.0, "step": key.1 });
        let of = key.clone();
        let done = Then::new(move |me: &mut Self, r: Result<Value, String>| match r {
            Ok(v) => {
                me.printed.insert(of, s(&v, "text").to_owned());
            }
            Err(e) => me.say(e),
        });
        self.on(task).cmd(if bare { "runtime.unmasked" } else { "runtime.fullOutput" }, a, For::Then(done));
    }

    /// Shows the values in one block of an answer about a .env file, or hides them again.
    pub fn bare_block(&mut self, task: &str, turn: &str, i: usize) {
        let of = (turn.to_owned(), i);
        if self.bared.remove(&of).is_some() {
            return;
        }
        let done = Then::new(move |me: &mut Self, r: Result<Value, String>| match r {
            Ok(v) => {
                me.bared.insert(of, v);
            }
            Err(e) => me.say(e),
        });
        self.on(task).cmd("runtime.unmasked", json!({ "id": task, "turnId": turn, "block": i }), For::Then(done));
    }

    /// Reads what the cards of a task that stopped short need: what's left on the other plans.
    pub fn read_ends(&mut self) {
        let Some(t) = self.turns.last() else { return };
        if !matches!(t.ends.halt, Some(Halt::Limit { .. })) {
            return;
        }
        let others: Vec<String> = self.agents.iter().filter(|a| a.id != t.by.agent).map(|a| a.id.clone()).collect();
        for id in others {
            let key = format!("room:{id}");
            if !self.reads.contains_key(&key) {
                self.read(&key, "budget.view", json!({ "agent": id }));
            }
        }
    }

    /// The agent with the most left, of the ones a limited task can go to.
    pub fn roomiest(&self, from: &str) -> Option<(String, Option<f64>)> {
        let now = now_ms();
        let mut all: Vec<(String, Option<f64>)> = self
            .agents
            .iter()
            .filter(|a| a.id != from && a.id != "auto" && a.id != "wisp")
            .map(|a| (a.id.clone(), room(self.got(&format!("room:{}", a.id)), now)))
            .filter(|x| x.1.is_none_or(|l| l > 0.005))
            .collect();
        all.sort_by(|a, b| b.1.unwrap_or(-1.0).total_cmp(&a.1.unwrap_or(-1.0)));
        all.into_iter().next()
    }

    /// The task's held run, let go or skipped.
    pub fn release(&mut self, id: &str, action: &str) {
        self.skip_now();
        if action != "skip" {
            return self.set_going(id, "runtime.held", json!({ "id": id, "action": action }));
        }
        // its wisp can't take a skip back, so it hears of it when Undo has gone
        self.tries(id);
        self.skipping = Some((id.to_owned(), Instant::now() + crate::state::TOAST));
        let me = id.to_owned();
        self.undoable("Skipped. Write to the task to run it again", move |a| {
            a.skipping = None;
            a.trying.remove(&me);
        });
    }

    fn skip_now(&mut self) {
        if let Some((id, _)) = self.skipping.take() {
            self.on(&id).cmd("runtime.held", json!({ "id": id, "action": "skip" }), For::Said(String::new()));
        }
    }

    pub fn skip_due(&mut self) {
        if self.skipping.as_ref().is_some_and(|x| x.1 <= Instant::now()) {
            self.skip_now();
        }
    }

    /// Signs its agent in; the wisp runs the turn again once that's done.
    pub fn sign_in_for(&mut self, id: &str, turn: &str) {
        let Some(t) = self.turns.iter().find(|t| t.id == turn) else { return };
        let (agent, account) = (t.by.agent.clone(), t.ends.account.clone());
        self.on(id).cmd("runtime.signIn", json!({ "id": id, "turnId": turn }), For::Quiet);
        let account = if account == "default" { String::new() } else { account };
        self.sign_in(&agent, &account);
    }

    /// Signs in from the list, where its turns aren't at hand: its last one runs again, as from its own card.
    pub fn sign_in_again(&mut self, id: &str, agent: &str) {
        let (me, agent) = (id.to_owned(), agent.to_owned());
        self.tries(id);
        self.then(id, "runtime.turns", json!({ "id": id }), move |a, r| {
            a.trying.remove(&me);
            let last = r.ok().and_then(|v| v.as_array().and_then(|l| l.last()).cloned()).unwrap_or_default();
            let account = s(&last, "account").to_owned();
            if !s(&last, "id").is_empty() {
                a.on(&me).cmd("runtime.signIn", json!({ "id": me, "turnId": s(&last, "id") }), For::Quiet);
            }
            a.sign_in(&agent, if account == "default" { "" } else { &account });
        });
    }

    /// The agent your next message goes to is signed out: said before it fails. Only for the wisp this app reads its
    /// agents from, and never beside the card that already says it.
    #[must_use]
    pub fn out_before(&self, id: Option<&str>) -> Option<String> {
        let (run, place) = id.map_or_else(|| (self.pick.clone(), self.place.clone()), |id| (self.run_of(id), self.goes_on(id)));
        if place != crate::compose::Place::Here || !self.agents.iter().any(|a| a.id == run.agent && a.out) {
            return None;
        }
        let said = id.is_some() && self.turns.last().is_some_and(|t| t.by.agent == run.agent && t.ends.halt == Some(Halt::SignedOut));
        (!said).then_some(run.agent)
    }

    /// Goes on from where its wisp left it.
    pub fn carry_on(&mut self, id: &str) {
        self.set_going(id, "runtime.followUp", json!({ "id": id, "text": GO_ON }));
    }

    /// Its goal is looked at again.
    pub fn recheck(&mut self, id: &str) {
        self.set_going(id, "goal.check", json!({ "id": id }));
    }

    /// Runs a task's command; its card says so at once, and has its buttons back when that's refused or it comes to rest.
    pub(crate) fn set_going(&mut self, id: &str, cmd: &str, args: Value) {
        self.tries(id);
        let me = id.to_owned();
        self.then(id, cmd, args, move |a, r| {
            if let Err(e) = r {
                a.trying.remove(&me);
                a.say(e);
            }
        });
    }

    /// Set going a moment ago, and nothing about it has changed since.
    #[must_use]
    pub fn is_trying(&self, id: &str) -> bool {
        self.trying.get(id).is_some_and(|(was, at)| at.elapsed() < TRIES && self.task(id).is_some_and(|t| stands(t) == *was))
    }

    /// Told to stop, and still at it.
    #[must_use]
    pub fn is_stopping(&self, id: &str) -> bool {
        self.stopping.get(id).is_some_and(|at| at.elapsed() < TRIES) && self.runs_now(id)
    }

    fn runs_now(&self, id: &str) -> bool {
        self.task(id).is_some_and(|t| s(t, "state") == "running")
    }

    /// The ones that stopped: what they do next is a run of its own.
    pub(crate) fn stopped(&mut self) {
        let mut all = std::mem::take(&mut self.stopping);
        all.retain(|id, _| self.runs_now(id));
        self.stopping = all;
    }

    pub(crate) fn tries(&mut self, id: &str) {
        let was = self.task(id).map_or_default(stands);
        self.trying.insert(id.to_owned(), (was, Instant::now()));
        self.link.wake_in(TRIES.as_secs() + 1);
    }

    /// Each one's last message once more, on the same agent.
    pub fn try_again(&mut self, ids: &[String]) {
        for id in ids {
            self.tries(id);
            let me = id.clone();
            self.then(id, "runtime.turns", json!({ "id": id }), move |a, r| {
                let last = r.map(|v| v.as_array().and_then(|l| l.last()).cloned().unwrap_or_default());
                match last {
                    Ok(t) if !s(&t, "id").is_empty() => a.once_more(&me, &t),
                    Ok(_) => a.not_tried(&me, "Its last message couldn't be read. Open the task to send it again".to_owned()),
                    Err(e) => a.not_tried(&me, e),
                }
            });
        }
    }

    fn not_tried(&mut self, id: &str, why: String) {
        self.trying.remove(id);
        self.say(why);
    }

    /// A turn's message once more. The wisp runs one again by itself only when a sign-in stopped it, and says nothing
    /// about any other: those are sent as you'd send them.
    fn once_more(&mut self, id: &str, turn: &Value) {
        self.tries(id);
        let me = id.to_owned();
        let mut send = json!({ "id": id, "text": s(turn, "prompt") });
        if let Some(l) = turn.get("attachments").filter(|l| l.as_array().is_some_and(|l| !l.is_empty())) {
            send["attachments"] = l.clone();
        }
        self.then(id, "runtime.rerun", json!({ "id": id, "turnId": s(turn, "id") }), move |a, r| match r {
            Ok(v) if went(&v) => {}
            Ok(_) if s(&send, "text").trim().is_empty() => a.carry_on(&me),
            Ok(_) => a.set_going(&me, "runtime.followUp", send),
            Err(e) => a.not_tried(&me, e),
        });
    }

    /// The same message once more, from the task's own page.
    pub fn rerun(&mut self, id: &str, turn: &str) {
        let Some(t) = self.turns_of(id).iter().find(|t| t.id == turn) else { return };
        let t = json!({ "id": t.id, "prompt": t.prompt, "attachments": t.sent });
        self.once_more(id, &t);
    }

    pub fn wait_for_reset(&mut self, id: &str, at: i64) {
        let args = json!({ "sessionId": id, "text": AFTER_LIMIT, "at": at });
        let when = crate::clock::said(at, now_ms());
        self.on(id).cmd("later.add", args, For::Said(format!("It carries on {}", crate::compose::lower(&when))));
    }

    pub fn rate(&mut self, id: &str, turn: &str, good: bool, tx: &mut Tx) {
        let Some(t) = self.turns.iter_mut().find(|t| t.id == turn) else { return };
        let now = if t.ends.rated == Some(good) { None } else { Some(good) };
        t.ends.rated = now;
        let word = now.map(|g| if g { "up" } else { "down" });
        let args = json!({ "rating": word, "sessionId": id, "turnId": turn, "source": "turn" });
        self.on(id).cmd("telemetry.feedback", args.clone(), For::Quiet);
        if now == Some(false) {
            let of = id.to_owned();
            let sheet = Sheet::new("What went wrong?", "Send", move |s, v| {
                let mut a = args.clone();
                a["text"] = v["text"].clone();
                s.on(&of).cmd("telemetry.feedback", a, For::Said("Thank you".to_owned()));
                s.sheet = None;
            })
            .note("Your rating is kept either way. Words help the people who make wisp.")
            .with(field("text", "", Kind::Area).hint("It changed files I didn't ask about").must());
            self.open_sheet(sheet, tx);
        }
    }

    /// Another agent takes the task on: what it's told of what came before, and what to do.
    pub fn hand_on(&mut self, id: &str, to: Option<(&str, &str)>, say: Option<&str>, tx: &mut Tx) {
        let Some(t) = self.task(id) else { return };
        let from = s(t, "agent").to_owned();
        let list: Vec<Agent> = self.agents.iter().filter(|a| a.id != from && a.id != "wisp").cloned().collect();
        let Some(first) = list.first() else {
            self.say("There's no other agent here yet. Settings can add one.".to_owned());
            return;
        };
        let now = to.map_or_else(|| run_text(&first.id, "", ""), |x| run_text(x.0, x.1, ""));
        for a in &list {
            self.read(&format!("hand:{}", a.id), "runtime.handoffPreview", json!({ "id": id, "agent": a.id }));
        }
        let name = self.named(&from, "").0;
        let of = id.to_owned();
        let mut sheet = Sheet::new(&format!("Hand it on from {name}"), "Hand it on", move |s, v| s.hand(&of, &v))
            .with(field("run", "To", Kind::Run(Runs { not: from.clone(), ..Runs::default() })).is(&now));
        sheet = sheet
            .with(
                field(
                    "handoff",
                    "It gets",
                    Kind::Pick(vec![
                        ("summary".to_owned(), "A summary".to_owned()),
                        ("full".to_owned(), "The whole conversation".to_owned()),
                    ]),
                )
                .is("summary"),
            )
            .with(field("text", "What it should do next", Kind::Area).hint(GO_ON).is(say.unwrap_or_default()))
            .says(|s, v| carried(s.got(&format!("hand:{}", run_from(self::s(v, "run")).agent)), self::s(v, "handoff") == "full"));
        self.open_sheet(sheet, tx);
    }

    fn hand(&mut self, id: &str, v: &Value) {
        let p = run_from(s(v, "run"));
        let mut run = json!({ "agent": p.agent });
        for (k, x) in [("model", &p.model), ("effort", &p.effort)].into_iter().filter(|x| !x.1.is_empty()) {
            run[k] = json!(x);
        }
        let text = if s(v, "text").is_empty() { GO_ON } else { s(v, "text") };
        let args = json!({ "id": id, "text": text, "run": run, "handoff": s(v, "handoff") });
        self.hand_now(id, args);
    }

    /// Near its plan's limit the wisp asks first: then the sheet does.
    fn hand_now(&mut self, id: &str, args: Value) {
        if let Some(x) = &mut self.sheet {
            x.busy = true;
            x.bad.clear();
        }
        let (of, again) = (id.to_owned(), args.clone());
        let then = Then::new(move |me: &mut Self, r| match r {
            Ok(_) => me.sheet = None,
            Err(e) if e == "budget_hold" => {
                me.sheet = None;
                let (of, mut args) = (of.clone(), again.clone());
                args["confirmLimit"] = json!(true);
                me.sure("Its plan is nearly used up", "It may stop before it's done.", "Hand it on anyway", move |s| {
                    s.hand_now(&of, args.clone());
                });
            }
            Err(e) => me.sheet_says(e),
        });
        self.on(id).cmd("runtime.followUp", args, For::Then(then));
    }
}

/// What the next agent is given, and how much that is.
fn carried(p: &Value, full: bool) -> String {
    if !p.is_object() {
        return "Reading what goes along".to_owned();
    }
    let n = |k: &str| p.get(k).and_then(Value::as_i64).unwrap_or(0);
    let missed = n("missed");
    if missed == 0 {
        return "It has seen everything said here already.".to_owned();
    }
    let c = p.get(if full { "full" } else { "brief" }).unwrap_or(&Value::Null);
    let at = |k: &str| c.get(k).and_then(Value::as_i64).unwrap_or(0);
    let turns = format!("the {missed} messages it missed");
    let mut along = vec![if missed == 1 {
        "the message it missed".to_owned()
    } else if full {
        format!("{turns}, word for word")
    } else {
        format!("the latest of {turns}")
    }];
    if !s(p, "summary").is_empty() {
        along.push("the last summary".to_owned());
    }
    let files = p.get("files").and_then(Value::as_array).map_or(0, Vec::len);
    if files > 0 {
        along.push(if files == 1 { "the file it changed".to_owned() } else { format!("the {files} files it changed") });
    }
    match n("rules") {
        0 => {}
        1 => along.push("the rule you set".to_owned()),
        r => along.push(format!("the {r} rules you set")),
    }
    let last = along.pop().unwrap_or_default();
    let list = if along.is_empty() { last } else { format!("{} and {last}", along.join(", ")) };
    format!("Goes along: {list}. About {}.", crate::ui::task::tokens(at("tokens")))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Asks, Cli, Halt, carried, ends, held, moved, quiet, room, takers, vendor};
    use crate::state::{Agent, App};

    fn agent(id: &str, models: &[&str]) -> Agent {
        Agent {
            hints: Vec::new(),
            out: false,
            id: id.into(),
            name: id.into(),
            models: models.iter().map(|m| ((*m).to_owned(), (*m).to_owned())).collect(),
            efforts: Vec::new(),
            varies: Vec::new(),
        }
    }

    #[test]
    fn a_turn_says_why_it_stopped_only_when_something_can_be_done() {
        let t = json!({ "status": "error", "ext": { "wisp.runtime": { "authFailed": true } } });
        assert_eq!(ends(&t).halt, Some(Halt::SignedOut));
        let t = json!({ "status": "error", "text": "You hit your usage limit" });
        assert!(matches!(ends(&t).halt, Some(Halt::Limit { until: 0, .. })));
        let mut no = json!({ "status": "done", "text": "```wisp\n{}\n```", "refusal": { "kind": "policy", "line": "```wisp", "agent": "claude" },
            "presentation": { "blocks": [{ "type": "hero", "title": "x" }, { "type": "markdown", "text": "I can't help with that." }] } });
        assert!(matches!(ends(&no).halt, Some(Halt::Refused { says, .. }) if says == "I can't help with that."), "never the block's fence");
        no["text"] = json!("a report on refusals ".repeat(100));
        assert_eq!(ends(&no).halt, None);
        let t = json!({ "status": "done", "text": "I raised the usage limit in the config" });
        assert_eq!(ends(&t).halt, None, "it talks about one, it didn't hit one");
        let t = json!({ "status": "error", "text": "The disk is full" });
        assert_eq!(ends(&t).halt, None);
        let t = json!({ "status": "error", "limit": { "until": 5, "waiting": true, "others": [{ "id": "w", "label": "Work" }] } });
        let Some(Halt::Limit { until, waiting, .. }) = ends(&t).halt else { panic!() };
        assert_eq!((until, waiting), (5, true));
    }

    #[test]
    fn a_refused_prompt_goes_to_another_makers_model() {
        assert_eq!(vendor("proto3-mini", "opencode"), "");
        assert_eq!(vendor("openrouter/o3", "opencode"), "openai");
        assert_eq!(vendor("auto", "claude"), "anthropic");
        let list = [agent("claude", &[]), agent("copilot", &["", "claude-sonnet", "gpt-5"]), agent("codex", &[]), agent("odd", &["own"])];
        let got = takers("claude", "anthropic", &list);
        assert_eq!(got, [("copilot".to_owned(), "gpt-5".to_owned()), ("codex".to_owned(), String::new())]);
    }

    #[test]
    fn what_a_turn_cost() {
        let t = json!({
            "stats": { "models": { "a": { "input": 10, "cacheRead": 90, "output": 5 } } },
            "ext": {
                "wisp.budget": { "plan": [{ "window": "five_hour", "used": 0.1 }, { "window": "seven_day", "used": 0.02 }, { "window": "seven_day", "used": 0.01 }] },
                "wisp.runtime": { "overage": { "kind": "extra" } },
                "wisp.telemetry": { "feedback": { "rating": "down" } }
            }
        });
        let e = ends(&t);
        assert_eq!(e.cached, Some(0.9));
        assert_eq!(e.plan.iter().map(|p| p.0.as_str()).collect::<Vec<_>>(), ["weekly limit", "5-hour limit"]);
        assert!((e.plan[0].1 - 0.03).abs() < 1e-9);
        assert_eq!((e.over.unwrap().0, e.rated), ("Past your plan", Some(false)));
    }

    #[test]
    fn a_held_run_says_what_would_run() {
        assert_eq!(held(&json!(null), "Claude Code"), None);
        let h = held(&json!({ "kind": "harness-changed", "data": { "what": "2.0 to 2.1" } }), "Claude Code").unwrap();
        assert_eq!((h.title.as_str(), h.why.as_str()), ("Claude Code changed since it last ran", "2.0 to 2.1"));
        let v = json!({ "kind": "trust", "data": { "items": [{ "kind": "hook", "name": "Stop", "command": "sh x.sh", "file": ".claude/settings.json" }] } });
        let h = held(&v, "").unwrap();
        assert!(h.without && !h.busy);
        assert_eq!(h.items, [Asks { kind: "Hook", name: "Stop".into(), command: "sh x.sh".into(), file: ".claude/settings.json".into() }]);
    }

    #[test]
    fn what_moved_in_the_agent_itself() {
        let c = |v: &str, k: &str, m: &[&str]| Cli {
            version: v.into(),
            catalog: k.into(),
            models: m.iter().map(|x| (*x).to_owned()).collect(),
        };
        assert_eq!(moved(&c("1", "a", &["x"]), &c("1", "a", &["x"]), "Codex"), None);
        assert_eq!(moved(&Cli::default(), &c("1", "a", &[]), "Codex"), None);
        let got = moved(&c("1", "a", &["x"]), &c("2", "b", &["y"]), "Codex").unwrap();
        assert_eq!(got, "Since the last answer, Codex went from 1 to 2, and it got y and lost x.");
    }

    #[test]
    fn quiet_is_said_after_twelve_minutes() {
        assert_eq!(quiet(1, 12 * 60_000), None);
        assert_eq!(quiet(1, 12 * 60_000 + 1).unwrap(), "Nothing from it for 12 minutes");
        assert_eq!(quiet(1, 180 * 60_000 + 1).unwrap(), "Nothing from it for 3 hours");
    }

    #[test]
    fn the_plan_with_the_most_left() {
        let v = json!([{ "windows": [{ "used": 0.9, "resetsAt": 100 }, { "used": 0.2, "resetsAt": 100 }] }, { "windows": [{ "used": 0.5, "resetsAt": 100 }, { "used": 1.0, "resetsAt": 1 }] }]);
        assert_eq!(room(&v, 10), Some(0.5));
        assert_eq!(room(&json!([]), 10), None);
    }

    #[test]
    fn what_goes_along_to_the_next_agent() {
        let p = json!({ "summary": "x", "files": ["a", "b"], "missed": 3, "rules": 1, "brief": { "turns": 1, "tokens": 1200 }, "full": { "turns": 3, "tokens": 9000 } });
        assert_eq!(
            carried(&p, false),
            "Goes along: the latest of the 3 messages it missed, the last summary, the 2 files it changed and the rule you set. About 1k tokens."
        );
        assert!(carried(&p, true).contains("word for word"));
        assert_eq!(carried(&json!({ "missed": 0 }), true), "It has seen everything said here already.");
    }

    #[test]
    fn a_turn_run_again_says_which_it_is() {
        assert!(super::went(&json!({ "turnId": "t2", "interrupts": false })));
        assert!(super::went(&json!({ "queued": "q1" })));
        // it wasn't a sign-in that stopped it: the wisp starts nothing and refuses nothing
        assert!(!super::went(&json!({})));
    }

    fn two(out: bool) -> App {
        let mut app = App::with(crate::link::Link::offline());
        app.agents = vec![Agent { out, ..agent("claude", &[]) }, agent("codex", &[])];
        app.pick.agent = "claude".into();
        app
    }

    #[test]
    fn the_box_says_its_agent_is_signed_out_before_a_message_fails() {
        assert_eq!(two(true).out_before(None).as_deref(), Some("claude"));
        assert_eq!(two(false).out_before(None), None);
        let mut other = two(true);
        other.pick.agent = "codex".into();
        assert_eq!(other.out_before(None), None, "the agent picked is the one that counts");
        let mut far = two(true);
        far.place = crate::compose::Place::Far("m".into());
        assert_eq!(far.out_before(None), None, "another computer has logins of its own");
        // a follow-up, on the agent it was moved to
        let mut a = two(true);
        a.run_on(Some("t"), "claude", "", "");
        assert_eq!(a.out_before(Some("t")).as_deref(), Some("claude"));
        a.run_on(Some("t"), "codex", "", "");
        assert_eq!(a.out_before(Some("t")), None);
    }
}
