//! Who a task may hand parts of the work to: each on an agent of its own, by name, maybe in copies or on another
//! computer. The team you use every time comes with each new task; others are kept under a name.

use rune::{PopupAnchor, PopupItem, PopupMenu, Tx};
use serde_json::{Value, json};
use wisp_view::model::s;

use crate::desk::{Kind, Sheet, field};
use crate::state::{App, now_ms};

/// The most copies of one helper.
const COPIES: u64 = 5;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Helper {
    /// what the lead calls it; empty: its agent's name
    pub name: String,
    pub agent: String,
    pub model: String,
    pub effort: String,
    /// what it's for, in words the lead reads
    pub job: String,
    pub count: u64,
    /// another computer's id, `here` or `sandbox`; empty: beside the lead
    pub machine: String,
    /// the crew member it is, with their name and role
    pub crew: String,
    pub label: String,
    pub role: String,
}

impl Helper {
    fn from(v: &Value) -> Option<Self> {
        let of = |k: &str| s(v, k).to_owned();
        let count = v.get("count").and_then(Value::as_u64).unwrap_or(1).clamp(1, COPIES);
        let h = Self {
            name: of("name"),
            agent: of("agent"),
            model: of("model"),
            effort: of("effort"),
            job: of("use"),
            count,
            machine: of("machine"),
            crew: of("crew"),
            label: of("label"),
            role: of("role"),
        };
        (!h.agent.is_empty()).then_some(h)
    }

    fn sent(&self, name: &str) -> Value {
        let mut v = json!({ "name": name, "agent": self.agent });
        let words = [
            ("model", &self.model),
            ("effort", &self.effort),
            ("use", &self.job),
            ("machine", &self.machine),
            ("crew", &self.crew),
            ("label", &self.label),
            ("role", &self.role),
        ];
        for (k, x) in words.into_iter().filter(|x| !x.1.trim().is_empty()) {
            v[k] = json!(x.trim());
        }
        if self.count > 1 {
            v["count"] = json!(self.count);
        }
        v
    }
}

/// The helpers a list of them names.
#[must_use]
pub fn read(v: &Value) -> Vec<Helper> {
    v.as_array().into_iter().flatten().filter_map(Helper::from).collect()
}

fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    out.truncate(24);
    out.trim_end_matches('-').to_owned()
}

/// The team as the wisp takes it: each under a name of its own.
#[must_use]
pub fn sent(team: &[Helper]) -> Vec<Value> {
    let mut taken: Vec<String> = Vec::new();
    team.iter()
        .map(|h| {
            let own = slug(&h.name);
            let base = if own.is_empty() { h.agent.clone() } else { own };
            let mut name = base.clone();
            let mut n = 2;
            while taken.contains(&name) {
                name = format!("{base}-{n}");
                n += 1;
            }
            taken.push(name.clone());
            h.sent(&name)
        })
        .collect()
}

impl App {
    /// Who the next message's work may go to: as picked, else the task's own team, else the one you always use.
    #[must_use]
    pub fn team(&self) -> Vec<Helper> {
        if let Some(t) = &self.extra.team {
            return t.clone();
        }
        if self.starts() {
            return read(self.conf("runtime.subagents"));
        }
        let had = self.task(self.draft_key()).and_then(|t| t.pointer("/ext/wisp.runtime/subagents"));
        had.map_or_default(read)
    }

    /// The team as it's sent, when there's one to send: a task keeps its own unless you change it.
    pub fn team_rows(&self) -> Option<Vec<Value>> {
        let t = self.team();
        if self.starts() { (!t.is_empty()).then(|| sent(&t)) } else { self.extra.team.as_ref().map(|t| sent(t)) }
    }

    pub fn add_helper(&mut self, h: Helper) {
        let mut t = self.team();
        t.push(h);
        self.extra.team = Some(t);
    }

    pub fn drop_helper(&mut self, i: usize) {
        let mut t = self.team();
        if i < t.len() {
            t.remove(i);
        }
        self.extra.team = Some(t);
    }

    /// One helper's name, job, copies, thinking and computer.
    pub fn edit_helper(&mut self, i: usize, tx: &mut Tx) {
        let team = self.team();
        let Some(h) = team.get(i).cloned() else { return };
        let run = format!("{}|{}", h.agent, h.model);
        let copies = (1..=COPIES).map(|n| (n.to_string(), if n == 1 { "Just one".to_owned() } else { n.to_string() })).collect();
        let mut at = vec![(String::new(), "Beside the task".to_owned()), ("sandbox".to_owned(), "A sandbox".to_owned())];
        at.extend(self.machines.iter().filter(|m| s(m, "kind") != "sandbox").map(|m| (s(m, "id").to_owned(), s(m, "name").to_owned())));
        if !at.iter().any(|x| x.0 == h.machine) {
            at.push((h.machine.clone(), if h.machine == "here" { "This computer".to_owned() } else { h.machine.clone() }));
        }
        let (runs, hard) = (self.runs(&run), self.how_hard(&h.agent, &h.effort));
        let who = h.clone();
        let mut sheet = Sheet::new("What this helper is for", "Done", move |a, v| {
            let mut t = a.team();
            let Some(x) = t.get_mut(i) else { return };
            let of = |k: &str| s(&v, k).trim().to_owned();
            *x = Helper { name: of("name"), job: of("use"), count: of("count").parse().unwrap_or(1), effort: of("effort"), ..who.clone() };
            x.machine = of("machine");
            if let Some((agent, model)) = s(&v, "run").split_once('|') {
                (x.agent, x.model) = (agent.to_owned(), model.to_owned());
            }
            a.extra.team = Some(t);
            a.sheet = None;
        })
        .with(field("name", "Name", Kind::Line).hint(&h.agent).is(&h.name))
        .with(field("use", "Give it", Kind::Area).hint("Tests, and anything that needs a browser").is(&h.job));
        if h.crew.is_empty() {
            sheet = sheet.with(field("run", "Runs on", Kind::Pick(runs)).is(&run));
        }
        sheet = sheet
            .with(field("effort", "How hard it thinks", Kind::Pick(hard)).is(&h.effort))
            .with(field("count", "Copies, side by side", Kind::Pick(copies)).is(&h.count.to_string()))
            .with(field("machine", "Works", Kind::Pick(at)).is(&h.machine));
        self.pop = None;
        self.open_sheet(sheet, tx);
    }

    /// The team kept under a name; a name it had already takes this one's place.
    pub fn keep_team(&mut self, tx: &mut Tx) {
        let team = sent(&self.team());
        let sheet = Sheet::new("Keep this team", "Keep it", move |a, v| {
            let mut all = a.conf("runtime.teams").as_array().cloned().unwrap_or_default();
            let name = s(&v, "name").trim().to_owned();
            if let Some(x) = all.iter_mut().find(|x| s(x, "name").eq_ignore_ascii_case(&name)) {
                x["members"] = json!(team);
                x["name"] = json!(name);
            } else {
                all.push(json!({ "id": format!("t{:x}", now_ms()), "name": name, "members": team }));
            }
            a.set("runtime.teams", &json!(all));
            a.sheet = None;
            a.say(format!("{name} is kept"));
        });
        self.pop = None;
        self.open_sheet(sheet.with(field("name", "Name", Kind::Line).hint("Reviewers").must()), tx);
    }

    pub fn use_team(&mut self, team: &Value) {
        self.extra.team = Some(read(team.get("members").unwrap_or(&Value::Null)));
    }

    /// What a kept team offers besides being used: gone, or gone and back.
    pub fn team_menu(&mut self, team: &Value, at: impl Into<PopupAnchor>, tx: &mut Tx) {
        let (id, name) = (s(team, "id").to_owned(), s(team, "name").to_owned());
        let menu = PopupMenu::new().item(PopupItem::new("drop", format!("Delete {name}")).destructive(true));
        tx.popup_menu(menu, at, move |a: &mut Self, got: Option<&str>, _: &mut Tx| {
            if got == Some("drop") {
                let all = a.conf("runtime.teams").as_array().cloned().unwrap_or_default();
                a.set("runtime.teams", &json!(all.into_iter().filter(|x| s(x, "id") != id).collect::<Vec<_>>()));
            }
        });
    }

    /// Whether this is the team every new task starts with.
    pub fn always_team(&self) -> bool {
        sent(&self.team()) == sent(&read(self.conf("runtime.subagents")))
    }

    pub fn use_always(&mut self) {
        let t = sent(&self.team());
        self.say(if t.is_empty() { "New tasks start without helpers" } else { "Every new task starts with them" }.to_owned());
        self.set("runtime.subagents", &json!(t));
    }

    /// The last pick, kept: the next new task, here or in a browser, starts on it.
    pub fn keep_pick(&mut self) {
        let p = self.pick.clone();
        if p.agent.is_empty() || matches!(self.place, crate::compose::Place::Far(_)) {
            return;
        }
        let mut v = self.conf("runtime.launch").clone();
        if !v.is_object() {
            v = json!({});
        }
        v["agent"] = json!(p.agent);
        let label = self.named(&p.agent, &p.model).1;
        for (k, x) in [("models", &p.model), ("labels", &label), ("efforts", &p.effort), ("modes", &p.mode)] {
            if !v.get(k).is_some_and(Value::is_object) {
                v[k] = json!({});
            }
            if k != "modes" || !x.is_empty() {
                v[k][p.agent.as_str()] = json!(x);
            }
        }
        if v != *self.conf("runtime.launch") {
            self.set("runtime.launch", &v);
        }
    }

    /// The pick kept last time, once the agents and the settings are both here and nothing was picked since.
    pub fn last_pick(&mut self) {
        if self.pick_kept || self.agents.is_empty() || self.settings.is_empty() {
            return;
        }
        self.pick_kept = true;
        let v = self.conf("runtime.launch").clone();
        let agent = s(&v, "agent").to_owned();
        let auto = agent == crate::ui::picker::AUTO && self.conf("runtime.auto") == &json!(true);
        if !auto && !self.agents.iter().any(|a| a.id == agent) {
            return;
        }
        let of = |k: &str| v.get(k).map_or("", |x| s(x, &agent)).to_owned();
        (self.pick.model, self.pick.effort) = (of("models"), of("efforts"));
        if !of("modes").is_empty() {
            self.pick.mode = of("modes");
        }
        self.pick.agent = agent;
    }
}

#[cfg(test)]
mod tests {
    use super::{Helper, read, sent, slug};
    use serde_json::json;

    fn on(agent: &str, name: &str) -> Helper {
        Helper { agent: agent.into(), name: name.into(), count: 1, ..Helper::default() }
    }

    #[test]
    fn every_helper_gets_a_name_of_its_own() {
        let v = sent(&[on("codex", ""), on("codex", ""), on("claude", "UI & tests!"), on("claude", "ui tests")]);
        let names: Vec<&str> = v.iter().map(|x| x["name"].as_str().unwrap_or("")).collect();
        assert_eq!(names, ["codex", "codex-2", "ui-tests", "ui-tests-2"]);
        assert_eq!(slug("--"), "");
    }

    #[test]
    fn a_team_comes_back_as_it_was_sent() {
        let v = json!([
            { "name": "tests", "agent": "claude", "model": "opus", "effort": "high", "use": "Tests", "count": 3, "machine": "m1" },
            { "name": "docs", "agent": "claude", "crew": "c1", "label": "Docs", "role": "Keeps the guides true" },
        ]);
        assert_eq!(json!(sent(&read(&v))), v);
        assert_eq!(read(&json!([{ "name": "no agent" }, 3])), []);
        assert_eq!(read(&json!([{ "agent": "a", "count": 99 }]))[0].count, 5);
    }
}
