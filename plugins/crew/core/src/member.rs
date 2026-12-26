//! A member from a body (v1 crew.js `normalizeMember`, subagents.js `normalizeTeam`): checked, with its
//! memory and bookkeeping carried over on an edit.

use std::collections::BTreeMap;

use serde_json::Value;
use wisp_crew_api::commands::MemberBody;
use wisp_crew_api::{BRIEF_MAX, CREW_COLORS, Fallback, HARNESSES, MAX_PARALLEL, MODES, Member, TeamRow};

use crate::cron::{Words, read_schedule};
use crate::error::{Result, bad};
use crate::kit::{Ids, is_id, normalize_kit};
use crate::memory::clamp_notebook;
use crate::mentions::handle_of;
use crate::text::{clip, squash, str_of};

/// What a member is checked against: the rest of the crew, this computer's folders and machines, and
/// the schedule grammar.
pub struct Checks<'a> {
    /// the other members, for unique names (the one being edited may be among them)
    pub taken: &'a [Member],
    pub exists: &'a dyn Fn(&str) -> bool,
    pub machine_ok: &'a dyn Fn(&str) -> bool,
    pub words: &'a dyn Words,
    /// an agent profile's name (`agents:` in a formula, ADR-0028): a member may name one instead of a
    /// harness; its jobs' tasks resolve it
    pub agent_ok: &'a dyn Fn(&str) -> bool,
    /// the harness a member gets when none is given: `auto` while Auto is on, else the default harness (New task's
    /// last pick, else the first; audit H HS7: an agent's `wisp_crew_add` stored `auto` with Auto off)
    pub default_agent: &'a str,
}

impl std::fmt::Debug for Checks<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Checks").field("taken", &self.taken.len()).finish_non_exhaustive()
    }
}

/// v1 `NAME`: up to 24 letters, digits, spaces, dots, dashes or underscores, starting with a letter or digit.
pub fn is_name(s: &str) -> bool {
    let mut it = s.chars();
    it.next().is_some_and(char::is_alphanumeric)
        && s.chars().count() <= 24
        && it.all(|c| c.is_alphanumeric() || matches!(c, ' ' | '.' | '_' | '-'))
}

fn is_word_ascii(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// v1 `/^[\w-]{0,20}$/` (an effort level).
pub fn is_effort(s: &str) -> bool {
    s.chars().count() <= 20 && s.chars().all(|c| is_word_ascii(c) || c == '-')
}

/// v1 `PLACE`: a machine id.
fn is_place(s: &str) -> bool {
    (1..=40).contains(&s.len()) && s.chars().all(|c| is_word_ascii(c) || c == '-')
}

/// A spirit's code ("flame.teal.visor.smile.antenna"), or an emoji of a few code points.
pub fn avatar_of(a: &str) -> String {
    let parts: Vec<&str> = a.split('.').collect();
    if parts.len() == 5 && parts.iter().all(|p| (1..=12).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_lowercase())) {
        return a.to_owned();
    }
    a.trim().chars().take(4).collect()
}

/// A team row's name: lowercase letters, digits and dashes, at most 24.
fn slug(s: &str) -> String {
    clip(&crate::kit::skill_name(s), 24)
}

fn unique(base: &str, taken: &mut Vec<String>) -> String {
    let mut name = base.to_owned();
    let mut i = 2;
    while taken.contains(&name) {
        name = format!("{base}-{i}");
        i += 1;
    }
    taken.push(name.clone());
    name
}

fn text(v: &Value, k: &str, n: usize) -> String {
    clip(&squash(&str_of(v.get(k))), n)
}

/// A team row that names a crew member (`{ crew, why? }`, the shape `--team` documents): `crew` is their id or name
/// (`bob`, `Bob`), read as their id; `why` is what they're for (`use`); their name labels the row. A row naming no
/// member is refused with who it named, never read as a harness.
pub fn crew_refs(list: &Value, crew: &[Member]) -> Result<Value> {
    let Some(rows) = list.as_array() else { return Ok(list.clone()) };
    rows.iter()
        .map(|r| {
            let Some(asked) = r.get("crew").and_then(Value::as_str).filter(|c| !c.trim().is_empty()) else { return Ok(r.clone()) };
            let asked = asked.trim();
            let who = crew
                .iter()
                .find(|m| m.id == asked)
                .or_else(|| crew.iter().find(|m| m.name.eq_ignore_ascii_case(asked) || handle_of(&m.name) == handle_of(asked)))
                .ok_or_else(|| bad(format!("No one on your crew is called {asked}.")))?;
            let mut row = r.clone();
            row["crew"] = Value::String(who.id.clone());
            for k in ["name", "label"] {
                if str_of(row.get(k)).is_empty() {
                    row[k] = Value::String(who.name.clone());
                }
            }
            // their job runs on their own harness: the row says which (audit E13: Bob on codex read "auto")
            if (str_of(row.get("agent")).is_empty() || str_of(row.get("agent")) == "auto") && !who.agent.is_empty() {
                row["agent"] = Value::String(who.agent.clone());
            }
            if str_of(row.get("use")).is_empty()
                && let Some(why) = r.get("why").and_then(Value::as_str)
            {
                row["use"] = Value::String(why.to_owned());
            }
            Ok(row)
        })
        .collect::<Result<Vec<_>>>()
        .map(Value::Array)
}

/// A member's delegates, with unique names (codex, codex-2, …). A crew member runs as its own job.
pub fn normalize_team(list: &Value) -> Result<Vec<TeamRow>> {
    let Some(list) = list.as_array() else { return Ok(Vec::new()) };
    let mut taken = Vec::new();
    let known = |a: &str| HARNESSES.contains(&a);
    list.iter()
        .map(|m| {
            let agent = str_of(m.get("agent"));
            if let Some(crew) = m.get("crew").and_then(Value::as_str).filter(|c| is_id(c)) {
                let base = slug(&str_of(m.get("name")));
                let name = unique(if base.is_empty() { "crew" } else { &base }, &mut taken);
                let label = Some(text(m, "label", 24)).filter(|l| !l.is_empty()).unwrap_or_else(|| name.clone());
                let agent = if known(&agent) { agent } else { "auto".into() };
                return Ok(TeamRow {
                    name,
                    agent,
                    crew: Some(crew.to_owned()),
                    label: Some(label),
                    role: Some(text(m, "role", 60)),
                    use_: text(m, "use", 300),
                    count: 1,
                    ..TeamRow::default()
                });
            }
            if !known(&agent) && agent != "auto" {
                return Err(bad(format!("unknown subagent harness: {agent}")));
            }
            let base = slug(&str_of(m.get("name")));
            let name = unique(if base.is_empty() { &agent } else { &base }, &mut taken);
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped to 1..=5
            let count = m.get("count").and_then(Value::as_f64).map_or(1, |c| c.floor().clamp(1.0, 5.0) as u32);
            let effort = str_of(m.get("effort"));
            Ok(TeamRow {
                name,
                agent,
                model: m.get("model").and_then(Value::as_str).map(|s| clip(s, 120)).unwrap_or_default(),
                effort: if !effort.is_empty() && is_effort(&effort) { effort } else { String::new() },
                use_: text(m, "use", 300),
                count,
                ..TeamRow::default()
            })
        })
        .collect()
}

fn pick(body: Option<&String>, prev: Option<&str>, d: &str) -> String {
    body.cloned().or_else(|| prev.map(str::to_owned)).unwrap_or_else(|| d.to_owned())
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // clamped to 1..=MAX_PARALLEL
fn parallel_of(body: Option<f64>, prev: Option<u32>) -> u32 {
    let v = body.or(prev.map(f64::from)).unwrap_or(2.0).floor();
    let v = if v.is_finite() && v != 0.0 { v } else { 2.0 };
    v.clamp(1.0, f64::from(MAX_PARALLEL)) as u32
}

/// Where it runs: `(sandbox, machine, agent, cwd)`, checked.
fn place(body: &MemberBody, prev: Option<&Member>, c: &Checks) -> Result<(String, String, String, String)> {
    let sandbox = pick(body.sandbox.as_ref(), prev.map(|p| p.sandbox.as_str()), "");
    let sandbox = if sandbox == "job" || sandbox == "own" { sandbox } else { String::new() };
    let machine = if sandbox.is_empty() { pick(body.machine.as_ref(), prev.map(|p| p.machine.as_str()), "") } else { String::new() };
    if !machine.is_empty() && (!is_place(&machine) || !(c.machine_ok)(&machine)) {
        return Err(bad("That machine isn’t one of yours. Add it in Machines first."));
    }
    // Auto off: `auto` is put away as the router is, so a member is never made or moved onto it (one already on it
    // keeps it, and runs on the default harness)
    if c.default_agent != "auto" && body.agent.as_deref() == Some("auto") && prev.is_none_or(|p| p.agent != "auto") {
        return Err(bad("Auto is off (runtime.auto): name a harness, or leave it out for the default one."));
    }
    let agent = pick(body.agent.as_ref().filter(|a| !a.is_empty()), prev.map(|p| p.agent.as_str()), c.default_agent);
    let agent = if agent.is_empty() { c.default_agent.to_owned() } else { agent };
    // any harness may run in a sandbox (ADR-0148, as wisp.sandbox's `may_start` says): Claude with the grid's sign-in
    // for sandboxes, the others signing in inside it, or needing none (opencode's free models on a team hub)
    let cwd = pick(body.cwd.as_ref(), prev.map(|p| p.cwd.as_str()), "");
    if !cwd.is_empty() && machine.is_empty() && !(c.exists)(&cwd) {
        return Err(bad(format!("Not a folder on this computer: {cwd}")));
    }
    if agent != "auto" && !HARNESSES.contains(&agent.as_str()) && !(c.agent_ok)(&agent) {
        return Err(bad(format!("Unknown harness: {agent}")));
    }
    Ok((sandbox, machine, agent, cwd))
}

/// What's wrong with one of `member`'s wakes, read as a trigger aimed at them (its target is the member, so "what it
/// does" is never missing). `None`: it's fine. The member's save and `wisp validate` read it alike.
pub fn wake_problem(member: &str, w: &wisp_automations_api::TriggerSpec) -> Option<String> {
    let mut t = w.clone();
    member.clone_into(&mut t.crew);
    wisp_automations_api::spec::check(&t).into_iter().find(|p| !p.starts_with("what it does"))
}

/// body → a clean member. `prev`: the member being edited (its memory and bookkeeping carry on).
/// The voice they speak with on a call: one wisp has, or '' for the usual one. An edit that leaves it out keeps theirs.
pub fn voice_of(want: Option<&str>, had: Option<&str>) -> Result<String> {
    let Some(v) = want.map(str::trim) else { return Ok(had.unwrap_or_default().to_owned()) };
    if v.is_empty() || wisp_call_api::VOICES.iter().any(|x| x.id == v) {
        return Ok(v.to_owned());
    }
    let all: Vec<_> = wisp_call_api::VOICES.iter().map(|x| x.id).collect();
    Err(bad(format!("voice: {v} isn't one wisp has: {}", all.join(", "))))
}

/// The task panel's tint (v1 crewEditor `bg`): their glow (''), none, or one of the crew colours; anything else keeps
/// what they had.
#[must_use]
pub fn bg_of(asked: Option<&str>, prev: Option<&str>) -> String {
    match asked {
        Some(b) if b.is_empty() || b == "none" || CREW_COLORS.contains(&b) => b.to_owned(),
        _ => prev.unwrap_or_default().to_owned(),
    }
}

/// At most this many more folders beside a member's own.
pub const MAX_DIRS: usize = 10;
/// At most this many fallbacks.
pub const MAX_FALLBACKS: usize = 5;

/// `/…`, or a Windows drive (`C:\\…`), whichever computer the member's jobs run on.
fn absolute(d: &str) -> bool {
    d.starts_with('/') || (d.len() > 2 && d.as_bytes().get(1) == Some(&b':'))
}

/// A member's other folders, checked: absolute, on this computer when their jobs run here, never their own folder
/// twice. Given, or what they had; a member with no folder of their own has none (a job starts in the first).
fn dirs_of(body: &MemberBody, prev: Option<&Member>, cwd: &str, machine: &str, c: &Checks) -> Result<Vec<String>> {
    let Some(given) = &body.dirs else {
        // their folder taken away takes the others with it; moved onto one of them, that one leaves the list
        let kept = prev.filter(|_| !cwd.is_empty()).map(|p| p.dirs.iter().filter(|d| d.as_str() != cwd).cloned().collect());
        return Ok(kept.unwrap_or_default());
    };
    let mut out: Vec<String> = Vec::new();
    for d in given {
        let d = d.trim();
        let d = if d.len() > 1 { d.trim_end_matches('/') } else { d };
        if d.is_empty() || d == cwd || out.iter().any(|x| x == d) {
            continue;
        }
        if !absolute(d) {
            return Err(bad(format!("dirs: give each folder as a full path ({d})")));
        }
        if machine.is_empty() && !(c.exists)(d) {
            return Err(bad(format!("Not a folder on this computer: {d}")));
        }
        out.push(d.to_owned());
    }
    if out.len() > MAX_DIRS {
        return Err(bad(format!("dirs: at most {MAX_DIRS} folders beside their own")));
    }
    if cwd.is_empty() && !out.is_empty() {
        return Err(bad("Give them their own folder first (cwd): their jobs start there, and may work in the others."));
    }
    Ok(out)
}

/// A member's fallbacks, checked: a harness wisp runs (never Auto, which moves on by itself), a model and a level
/// in their shapes, none twice, at most [`MAX_FALLBACKS`].
fn fallbacks_of(body: &MemberBody, prev: Option<&Member>) -> Result<Vec<Fallback>> {
    let Some(given) = &body.fallbacks else { return Ok(prev.map(|p| p.fallbacks.clone()).unwrap_or_default()) };
    let mut out: Vec<Fallback> = Vec::new();
    for f in given {
        let f = Fallback { agent: f.agent.trim().to_owned(), model: clip(f.model.trim(), 120), effort: f.effort.trim().to_owned() };
        if f.agent.is_empty() && f.model.is_empty() {
            continue;
        }
        if f.agent == "auto" {
            return Err(bad("fallbacks: Auto moves on by itself; name a harness"));
        }
        if !f.agent.is_empty() && !HARNESSES.contains(&f.agent.as_str()) {
            return Err(bad(format!("fallbacks: {} isn't a harness wisp runs ({})", f.agent, HARNESSES.join(", "))));
        }
        if !f.effort.is_empty() && !is_effort(&f.effort) {
            return Err(bad(format!("fallbacks: {} isn't a thinking level", f.effort)));
        }
        if !out.contains(&f) {
            out.push(f);
        }
    }
    if out.len() > MAX_FALLBACKS {
        return Err(bad(format!("fallbacks: at most {MAX_FALLBACKS}")));
    }
    Ok(out)
}

pub fn normalize_member(body: &MemberBody, prev: Option<&Member>, c: &Checks, ids: &mut dyn Ids, now: i64) -> Result<Member> {
    let name = squash(&pick(body.name.as_ref(), prev.map(|p| p.name.as_str()), ""));
    if name.is_empty() {
        return Err(bad("Give them a name."));
    }
    if !is_name(&name) {
        return Err(bad("A name is up to 24 letters, digits, spaces, dots, dashes or underscores, starting with a letter or digit."));
    }
    let prev_id = prev.map(|p| p.id.as_str());
    if c.taken.iter().any(|m| Some(m.id.as_str()) != prev_id && handle_of(&m.name) == handle_of(&name)) {
        return Err(bad(format!("{name} is already on your crew. Pick another name.")));
    }
    let (sandbox, machine, agent, cwd) = place(body, prev, c)?;
    let dirs = dirs_of(body, prev, &cwd, &machine, c)?;
    let fallbacks = fallbacks_of(body, prev)?;
    let mode = pick(body.mode.as_ref(), prev.map(|p| p.mode.as_str()), "auto");
    if !MODES.contains(&mode.as_str()) {
        return Err(bad("mode must be plan, edits or auto."));
    }
    let cron = read_schedule(&pick(body.cron.as_ref(), prev.map(|p| p.cron.as_str()), ""), c.words)?;
    let color = pick(body.color.as_ref(), prev.map(|p| p.color.as_str()), "");
    let color = if CREW_COLORS.contains(&color.as_str()) {
        color
    } else {
        prev.map(|p| p.color.clone()).filter(|c| !c.is_empty()).unwrap_or_else(|| CREW_COLORS[c.taken.len() % CREW_COLORS.len()].to_owned())
    };
    let kit = match &body.kit {
        Some(k) => normalize_kit(k, c.exists, ids)?,
        None => prev.map(|p| p.kit.clone()).unwrap_or_default(),
    };
    let team_src = match &body.team {
        // as its help says (`[{ crew, why? }]`): a member named by id or name, why it delegates to them (audit B #8)
        Some(t) => crew_refs(t, c.taken)?,
        None => serde_json::to_value(prev.map(|p| p.team.clone()).unwrap_or_default()).unwrap_or(Value::Null),
    };
    // Not itself: a member never delegates to itself.
    let team_src = match (team_src, prev_id) {
        (Value::Array(a), Some(id)) => Value::Array(a.into_iter().filter(|x| x.get("crew").and_then(Value::as_str) != Some(id)).collect()),
        (v, _) => v,
    };
    let effort = pick(body.effort.as_ref(), prev.map(|p| p.effort.as_str()), "");
    let same_place = prev.is_some_and(|p| p.machine == machine && p.sandbox == sandbox);
    let mut m = prev.cloned().unwrap_or_default();
    m.id = prev.map_or_else(|| ids.next_id(), |p| p.id.clone());
    m.name = name;
    m.role = clip(&squash(&pick(body.role.as_ref(), prev.map(|p| p.role.as_str()), "")), 60);
    m.avatar = avatar_of(&pick(body.avatar.as_ref(), prev.map(|p| p.avatar.as_str()), ""));
    m.color = color;
    m.voice = voice_of(body.voice.as_deref(), prev.map(|p| p.voice.as_str()))?;
    m.bg = bg_of(body.bg.as_deref(), prev.map(|p| p.bg.as_str()));
    m.brief = clip(pick(body.brief.as_ref(), prev.map(|p| p.brief.as_str()), "").trim(), BRIEF_MAX);
    m.model = clip(&pick(body.model.as_ref(), prev.map(|p| p.model.as_str()), ""), 120);
    m.effort = if is_effort(&effort) { effort } else { String::new() };
    m.parallel = parallel_of(body.parallel, prev.map(|p| p.parallel));
    (m.dirs, m.fallbacks) = (dirs, fallbacks);
    m.team = normalize_team(&team_src)?;
    m.paused = body.paused.or(prev.map(|p| p.paused)).unwrap_or(false);
    // wakes (ADR-0043): given, or v1's `on` read as wakes, or what it had
    let wakes = match (&body.wakes, &body.on) {
        (Some(w), _) => w.clone(),
        (None, Some(on)) => {
            // a word that wakes nothing is said, never dropped (audit I7: `--on task.done` was, and Bob never woke)
            if let Some(k) = on.iter().find(|k| wisp_automations_api::v1::wake_on(k).is_none()) {
                return Err(bad(format!(
                    "on: {k} wakes nothing: give {} or --wakes '[{{\"on\":\"…\"}}]' for any trigger",
                    wisp_automations_api::v1::WAKE_WORDS
                )));
            }
            wisp_automations_api::v1::member_wakes(&m.name, on)
        }
        (None, None) => prev.map(|p| p.wakes.clone()).unwrap_or_default(),
    };
    for w in &wakes {
        if let Some(p) = wake_problem(&m.name, w) {
            return Err(bad(format!("{}'s wake on {}: {p}", m.name, w.on)));
        }
    }
    m.wakes = wakes;
    if let Some(nb) = &body.notebook {
        m.notebook = clamp_notebook(nb);
    }
    if !same_place {
        m.away = BTreeMap::new(); // jobs it was waiting on elsewhere are gone; its memory stays
    }
    if body.wake_at == Some(None) {
        m.wake_at = None;
    }
    if prev.is_some_and(|p| p.cron != cron) {
        m.last_minute = None;
    }
    if prev.is_none() {
        m.created_at = now;
    }
    (m.sandbox, m.machine, m.agent, m.cwd, m.mode, m.cron, m.kit, m.updated_at) = (sandbox, machine, agent, cwd, mode, cron, kit, now);
    Ok(m)
}
