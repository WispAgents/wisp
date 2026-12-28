//! Your setup as one file (`wisp.yml`): what it holds, sharing all or some of it, and what someone else's would change.

use std::collections::BTreeSet;

use rune::{FileDialogOptions, Tx};
use serde_json::{Value, json};
use wisp_view::model::s;

use crate::desk::{Kind, Sheet, field};
use crate::state::App;
use crate::ui::Card;

#[derive(Default)]
pub struct Setup {
    /// kinds left out of what's shared
    pub out: BTreeSet<String>,
    /// a setup read from a file, and what it would change
    pub plan: Option<Planned>,
}

#[derive(Debug, Clone, Default)]
pub struct Planned {
    resources: Vec<Value>,
    pub ops: Vec<Value>,
    /// the ones you don't want
    pub off: BTreeSet<String>,
    pub same: u64,
    pub secrets: Vec<String>,
    /// what lets something act that couldn't before
    pub power: Vec<String>,
    pub problems: Vec<String>,
    pub busy: bool,
    pub bad: String,
}

/// JSON and TOML say so themselves; anything else is YAML.
#[must_use]
pub fn format_of(text: &str) -> &'static str {
    let t = text.trim_start();
    let toml = |l: &str| l.trim_start().strip_prefix("wisp").is_some_and(|x| x.trim_start().starts_with('='));
    if t.starts_with('{') {
        "json"
    } else if t.lines().any(toml) {
        "toml"
    } else {
        "yaml"
    }
}

/// A kind as a person would call it, one of them and several.
#[must_use]
pub fn called(kind: &str) -> (&str, &str) {
    match kind {
        "plugin" => ("Plugin", "Plugins"),
        "capability" => ("Permission", "Permissions"),
        "setting" => ("Setting", "Settings"),
        "machine" => ("Computer", "Computers"),
        "project" => ("Project", "Projects"),
        "harness" => ("Agent", "Agents"),
        "skill" => ("Skill", "Skills"),
        "connector" => ("Connector", "Connectors"),
        "acp" => ("Agent you added", "Agents you added"),
        "agent" => ("Subagent", "Subagents"),
        "tools" => ("Tool list", "Tool lists"),
        "team" => ("Team", "Teams"),
        "router" => ("Routing", "Routing"),
        "pipeline" => ("Pipeline", "Pipelines"),
        "budget" => ("Limit", "Limits"),
        "goal" => ("Goal", "Goals"),
        "channel" => ("Message channel", "Message channels"),
        "notification" => ("Notification", "Notifications"),
        "sandbox_destination" => ("Sandbox place", "Sandbox places"),
        "crew" => ("Crew member", "Crew"),
        "app" => ("App", "Apps"),
        "pane" => ("Panel", "Panels"),
        "task" => ("Scheduled task", "Scheduled tasks"),
        "trigger" => ("Trigger", "Triggers"),
        "factory" => ("Factory", "Factories"),
        "workflow" => ("Workflow", "Workflows"),
        k => (k, k),
    }
}

/// `kind/name`, which is one thing.
#[must_use]
pub fn key(x: &Value) -> String {
    format!("{}/{}", s(x, "kind"), s(x, "name"))
}

fn short(v: Option<&Value>) -> String {
    let t = match v {
        None | Some(Value::Null) => return "nothing".to_owned(),
        Some(Value::String(x)) if x.is_empty() => return "empty".to_owned(),
        Some(Value::String(x)) => x.clone(),
        Some(Value::Bool(b)) => return if *b { "on" } else { "off" }.to_owned(),
        Some(x) => x.to_string(),
    };
    if t.chars().count() > 40 { t.chars().take(39).chain(['…']).collect() } else { t }
}

/// What changes in it: "model from sonnet to opus".
#[must_use]
pub fn changes(op: &Value) -> Vec<String> {
    let one = |c: &Value| {
        let field = s(c, "path").trim_start_matches('/').replace(['/', '_'], " ");
        let to = format!("{} to {}", short(c.get("from")), short(c.get("to")));
        if field.is_empty() { format!("From {to}") } else { format!("{field} from {to}") }
    };
    op.get("changes").and_then(Value::as_array).into_iter().flatten().map(one).collect()
}

fn words(v: &Value, k: &str) -> Vec<String> {
    v.get(k).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect()
}

impl Planned {
    /// What's still wanted, as it's sent.
    fn wanted(&self) -> Vec<&Value> {
        let ops: BTreeSet<String> = self.ops.iter().map(key).filter(|k| !self.off.contains(k)).collect();
        self.resources.iter().filter(|r| ops.contains(&key(r))).collect()
    }

    #[must_use]
    pub fn count(&self) -> usize {
        self.wanted().len()
    }
}

impl App {
    /// What's shared: every kind there is, less the ones left out.
    #[must_use]
    pub fn setup_kinds(&self) -> Vec<(String, usize)> {
        let have = self.got("setup").as_array();
        let count = |k: &str| have.into_iter().flatten().filter(|r| s(r, "kind") == k).count();
        let kinds = self.got("setup-kinds").as_array().into_iter().flatten().filter(|k| s(k, "scope") == "shared");
        kinds.map(|k| (s(k, "kind").to_owned(), count(s(k, "kind")))).filter(|x| x.1 > 0).collect()
    }

    /// Your setup's text, then what's done with it.
    pub fn share_setup(&mut self, save: bool) {
        let kinds: Vec<String> = self.setup_kinds().into_iter().map(|x| x.0).filter(|k| !self.setup.out.contains(k)).collect();
        let done = crate::link::Then::new(move |me: &mut Self, r: Result<Value, String>| match r {
            Ok(v) if save => me.to_save = Some(("wisp.yml".to_owned(), s(&v, "text").to_owned())),
            Ok(v) => {
                me.clip = Some(s(&v, "text").to_owned());
                me.say("Copied your setup".to_owned());
            }
            Err(e) => me.say(e),
        });
        self.say("Writing down your setup".to_owned());
        self.link.cmd("resources.write", json!({ "kinds": kinds }), crate::link::For::Then(done));
    }

    pub fn paste_setup(&mut self, tx: &mut Tx) {
        let sheet = Sheet::new("Use a setup", "See what it changes", |a, v| a.read_setup(s(&v, "text")));
        let sheet = sheet.note("Paste a wisp.yml. Nothing changes until you've seen what would.");
        self.open_sheet(sheet.with(field("text", "The file", Kind::Area).must()), tx);
    }

    pub fn open_setup(tx: &mut Tx) {
        crate::pick::files(tx, FileDialogOptions::default(), |a, l, _| {
            a.words_of(l, |a, l| match l.first() {
                Some((_, words)) => a.read_setup(words),
                None => a.say("That file isn't text".to_owned()),
            });
        });
    }

    fn read_setup(&mut self, text: &str) {
        let failed = |me: &mut Self, e: String| if me.sheet.is_some() { me.sheet_says(e) } else { me.say(e) };
        let done = crate::link::Then::new(move |me: &mut Self, r: Result<Value, String>| match r {
            Err(e) => failed(me, e),
            Ok(v) => me.plan_setup(&v),
        });
        if let Some(x) = &mut self.sheet {
            x.busy = true;
        } else {
            self.say("Reading it".to_owned());
        }
        let a = json!({ "format": format_of(text), "text": text });
        self.link.cmd("resources.read", a, crate::link::For::Then(done));
    }

    fn plan_setup(&mut self, read: &Value) {
        let list = read.get("resources").and_then(Value::as_array).cloned().unwrap_or_default();
        let secrets = words(read, "secrets");
        let a = json!({ "resources": list, "foreign": true });
        let done = crate::link::Then::new(move |me: &mut Self, r: Result<Value, String>| match r {
            Err(e) if me.sheet.is_some() => me.sheet_says(e),
            Err(e) => me.say(e),
            Ok(v) => {
                me.sheet = None;
                let missing = words(&v, "missing_secrets");
                me.setup.plan = Some(Planned {
                    resources: list,
                    ops: v.get("ops").and_then(Value::as_array).cloned().unwrap_or_default(),
                    same: v.get("unchanged").and_then(Value::as_u64).unwrap_or(0),
                    secrets: secrets.into_iter().filter(|x| missing.contains(x)).collect(),
                    power: words(&v, "sensitive"),
                    problems: words(&v, "problems"),
                    ..Planned::default()
                });
                me.card = Some(Card::Setup);
            }
        });
        self.link.cmd("resources.plan", a, crate::link::For::Then(done));
    }

    pub fn use_setup(&mut self) {
        let Some(p) = self.setup.plan.as_mut().filter(|p| !p.busy) else { return };
        (p.busy, p.bad) = (true, String::new());
        let a = json!({ "resources": p.wanted(), "foreign": true, "trust": true });
        let done = crate::link::Then::new(|me: &mut Self, r: Result<Value, String>| match r {
            Ok(_) => {
                (me.setup.plan, me.card) = (None, None);
                me.say("Your setup has changed".to_owned());
                me.reread(&["setup".to_owned()]);
            }
            Err(e) => {
                if let Some(p) = &mut me.setup.plan {
                    (p.busy, p.bad) = (false, e);
                }
            }
        });
        self.link.cmd("resources.apply", a, crate::link::For::Then(done));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_still_ticked_is_sent() {
        let r = |k: &str, n: &str| json!({ "kind": k, "name": n, "spec": {} });
        let mut p = Planned { resources: vec![r("crew", "Ada"), r("goal", "x"), r("app", "same")], ..Planned::default() };
        p.ops = vec![json!({ "op": "create", "kind": "crew", "name": "Ada" }), json!({ "op": "update", "kind": "goal", "name": "x" })];
        assert_eq!(p.count(), 2);
        p.off.insert("goal/x".to_owned());
        assert_eq!(p.wanted(), vec![&r("crew", "Ada")]);
    }

    #[test]
    fn a_change_reads_as_words() {
        let op = json!({ "changes": [{ "path": "/model", "from": "sonnet", "to": "opus" }, { "path": "", "from": null, "to": true }] });
        assert_eq!(changes(&op), ["model from sonnet to opus", "From nothing to on"]);
        assert_eq!((format_of("{}"), format_of("wisp = 1"), format_of("wisp: 1")), ("json", "toml", "yaml"));
    }
}
