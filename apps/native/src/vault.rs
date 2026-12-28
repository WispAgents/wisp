//! What an agent asks you for by name: you type it, or pick it from 1Password. The value goes to the wisp once and is
//! kept nowhere here; the picker only ever holds names and references.

use rune::{TextEdit, Tx};
use serde_json::{Value, json};
use wisp_view::model::{merged, s};

use crate::desk::{Kind, Sheet, field};
use crate::link::{For, Then};
use crate::state::App;

/// Shorter than this it's a slip, or something too easy to find again in what the agent prints.
const LEAST: usize = 8;

/// Who the picked field is for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum To {
    /// a request of this task: its id, and the name it asks for
    Ask(String, String, String),
    /// one kept under this name, for settings and connectors
    Keep(String),
}

/// Walking down to a field: a vault, an item in it, and there its fields.
#[derive(Debug, Clone)]
pub struct Picking {
    pub to: To,
    pub vault: Option<(String, String)>,
    pub item: Option<(String, String)>,
    pub q: TextEdit,
    pub at: usize,
    pub busy: bool,
    pub bad: String,
}

/// One line of it: what it's called, what it is, and what picking it means.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub id: String,
    pub name: String,
    pub says: String,
}

impl Picking {
    /// What it's reading: its key among the reads, the command and what it asks.
    fn asks(&self) -> (&'static str, &'static str, Value) {
        match (&self.vault, &self.item) {
            (None, _) => ("op-vaults", "secrets.vaults", json!({})),
            (Some(v), None) => ("op-items", "secrets.items", json!({ "vault": v.0 })),
            (Some(v), Some(i)) => ("op-fields", "secrets.fields", json!({ "vault": v.0, "item": i.0 })),
        }
    }
}

/// The lines of a step that match what's typed.
fn choices(v: &Value, q: &str) -> Vec<Choice> {
    let q = q.trim().to_lowercase();
    let one = |x: &Value| {
        let field = !s(x, "reference").is_empty();
        Choice {
            id: s(x, if field { "reference" } else { "id" }).to_owned(),
            name: [s(x, "name"), s(x, "title"), s(x, "label")].into_iter().find(|t| !t.is_empty()).unwrap_or("Unnamed").to_owned(),
            says: if !field {
                String::new()
            } else if x.get("concealed").and_then(Value::as_bool) == Some(true) {
                "Hidden".to_owned()
            } else {
                "Plain text".to_owned()
            },
        }
    };
    v.as_array().into_iter().flatten().map(one).filter(|c| q.is_empty() || c.name.to_lowercase().contains(&q)).collect()
}

impl App {
    /// The secrets asked for in the open task, the oldest first.
    #[must_use]
    pub fn asked_secrets(&self, id: &str) -> Vec<Value> {
        let Some(o) = self.open_of(id) else { return Vec::new() };
        let mut out: Vec<Value> = o.rows_of("secrets_request").map(merged).filter(|r| task_of(r) == id).collect();
        out.sort_by_key(|r| r.get("at").and_then(Value::as_i64).unwrap_or(0));
        out
    }

    /// 1Password can be read on the computer you're on.
    fn has_vault(&self, task: Option<&str>) -> bool {
        task.is_none_or(|t| self.machine_of(t).is_none())
            && self.got("vaults").get("providers").and_then(Value::as_array).is_some_and(|l| l.iter().any(|p| s(p, "state") == "ok"))
    }

    pub fn answer_secret(&mut self, task: &str, r: &Value, tx: &mut Tx) {
        if self.reads.get("vaults").is_none_or(|x| x.v.is_none()) {
            self.read("vaults", "secrets.status", json!({}));
        }
        let (id, name) = (s(r, "id").to_owned(), s(r, "name").to_owned());
        let (task, ask) = (task.to_owned(), id.clone());
        let to = To::Ask(task.clone(), id, name.clone());
        let sheet = Sheet::new(&name, "Give it", {
            let task = task.clone();
            move |me, v| {
                let value = s(&v, "value").to_owned();
                if value.chars().count() < LEAST {
                    if let Some(x) = &mut me.sheet {
                        x.bad = format!("That's shorter than {LEAST} characters. Is it all there?");
                    }
                    return;
                }
                me.give(&task, json!({ "id": ask, "value": value }));
            }
        })
        .note(format!("\u{201c}{}\u{201d}\n\nOnly this task's agent gets it. It's never shown in the conversation.", s(r, "reason").trim()))
        .with(field("value", "Its value", Kind::Secret).must());
        self.open_sheet(
            if self.has_vault(Some(&task)) { sheet.also("Pick it from 1Password", move |me| me.pick_secret(to.clone())) } else { sheet },
            tx,
        );
    }

    fn give(&mut self, task: &str, args: Value) {
        if let Some(x) = &mut self.sheet {
            x.busy = true;
        }
        let came = Then::new(|me: &mut Self, r: Result<Value, String>| match r {
            Ok(_) => {
                me.sheet = None;
                if me.picking.take().is_some() {
                    me.card = None;
                }
            }
            Err(e) => match (&mut me.sheet, &mut me.picking) {
                (Some(x), _) => (x.busy, x.bad) = (false, e),
                (_, Some(p)) => (p.busy, p.bad) = (false, e),
                _ => me.say(e),
            },
        });
        self.on(task).cmd("secrets.provide", args, For::Then(came));
    }

    pub fn refuse_secret(&mut self, task: &str, id: &str) {
        let own = id.to_owned();
        if !self.answered.insert(own.clone()) {
            return;
        }
        self.then(task, "secrets.decline", json!({ "id": id }), move |a, r| {
            if let Err(e) = r {
                a.answered.remove(&own);
                a.say(e);
            }
        });
    }

    pub fn pick_secret(&mut self, to: To) {
        self.sheet = None;
        self.picking = Some(Picking { to, vault: None, item: None, q: TextEdit::default(), at: 0, busy: false, bad: String::new() });
        self.card = Some(crate::ui::Card::Vault);
        self.focus = Some("vault-q");
        self.read_step();
    }

    fn read_step(&mut self) {
        let Some((key, cmd, args)) = self.picking.as_ref().map(Picking::asks) else { return };
        self.read(key, cmd, args);
    }

    /// What to choose from now; `Err` says why there's nothing yet.
    pub fn secret_choices(&self) -> Result<Vec<Choice>, String> {
        let Some(p) = &self.picking else { return Ok(Vec::new()) };
        let key = p.asks().0;
        match self.unread(key) {
            Some(say) => Err(say),
            None => Ok(choices(self.got(key), &p.q.text)),
        }
    }

    pub fn move_secret(&mut self, by: isize) {
        let n = self.secret_choices().map_or(0, |l| l.len());
        if let Some(p) = self.picking.as_mut().filter(|_| n > 0) {
            p.at = p.at.saturating_add_signed(by).min(n - 1);
        }
    }

    pub fn choose_secret(&mut self, i: usize) {
        let Some(c) = self.secret_choices().ok().and_then(|l| l.get(i).cloned()) else { return };
        let Some(p) = self.picking.as_mut().filter(|p| !p.busy) else { return };
        (p.q, p.at) = (TextEdit::default(), 0);
        p.bad.clear();
        let Some(item) = p.item.clone() else {
            let next = Some((c.id, c.name));
            if p.vault.is_none() {
                p.vault = next;
            } else {
                p.item = next;
            }
            return self.read_step();
        };
        p.busy = true;
        match p.to.clone() {
            To::Ask(task, id, _) => self.give(&task, json!({ "id": id, "reference": c.id, "item": item.1 })),
            To::Keep(name) => {
                (self.picking, self.card) = (None, None);
                self.act("secrets.setRef", json!({ "name": name, "reference": c.id }), "Saved", &["secrets", "vaults"]);
            }
        }
    }

    /// Up to the step before. False: there's none, so it closes.
    pub fn secret_back(&mut self) -> bool {
        let Some(p) = &mut self.picking else { return false };
        (p.q, p.at) = (TextEdit::default(), 0);
        p.bad.clear();
        if p.item.take().is_none() && p.vault.take().is_none() {
            (self.picking, self.card) = (None, None);
            return false;
        }
        self.read_step();
        true
    }
}

fn task_of(r: &Value) -> &str {
    if s(r, "task_id").is_empty() { s(r, "taskId") } else { s(r, "task_id") }
}

#[cfg(test)]
mod tests {
    use super::choices;
    use serde_json::json;

    #[test]
    fn a_step_lists_names_and_a_field_answers_with_its_reference() {
        let vaults = json!([{ "id": "v1", "name": "Work" }, { "id": "v2", "name": "Home" }]);
        assert_eq!(choices(&vaults, "wo").iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["v1"]);
        let fields = json!([{ "id": "f", "label": "credential", "reference": "op://Work/Linear/credential", "concealed": true }]);
        let c = &choices(&fields, "")[0];
        assert_eq!((c.id.as_str(), c.says.as_str()), ("op://Work/Linear/credential", "Hidden"));
        assert_eq!(choices(&json!(null), "").len(), 0);
    }
}
