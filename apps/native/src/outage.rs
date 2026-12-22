//! One agent's maker not answering: the tasks stuck on it move to another in one press, never by themselves.

use std::collections::BTreeSet;

use rune::{PopupItem, PopupMenu, Tx};
use serde_json::{Value, json};
use wisp_view::model::s;

use crate::desk::Sheet;
use crate::link::{For, Then};
use crate::state::{App, now_ms};

const READ: &str = "outage";

#[derive(Default)]
pub struct Down {
    /// the tasks that stopped on their agent's maker, when it was last asked about
    seen: BTreeSet<String>,
    /// not now: hidden for this agent until another task stops on it after then
    put: Vec<(String, i64)>,
    /// tasks that stay where they are
    pub stay: BTreeSet<String>,
    /// where the others go, when you picked one
    to: String,
    pub busy: bool,
}

impl App {
    /// The list moved: asks again when another task got stuck, or one came loose.
    pub fn look_outage(&mut self) {
        if self.conf("runtime.vendorDown").as_bool() != Some(true) {
            return;
        }
        let stuck = |t: &&Value| !s(t, "stuck").is_empty();
        let now: BTreeSet<String> = self.tasks.rows.values().filter(stuck).map(|t| s(t, "id").to_owned()).collect();
        if now != self.down.seen {
            self.down.seen = now;
            self.read(READ, "runtime.vendorDown", json!({}));
        }
    }

    /// The agent most tasks are stuck on, unless you put it off.
    #[must_use]
    pub fn outage(&self) -> Option<&Value> {
        if self.conf("runtime.vendorDown").as_bool() != Some(true) {
            return None;
        }
        let last = |o: &Value| o.get("last").and_then(Value::as_i64).unwrap_or(0);
        let put = |o: &Value| self.down.put.iter().any(|(a, at)| a == s(o, "agent") && *at >= last(o));
        self.got(READ).get("outages").and_then(Value::as_array)?.iter().find(|o| !put(o))
    }

    /// The tasks of it that are still here, with their titles.
    #[must_use]
    pub fn stuck_on(&self, o: &Value) -> Vec<(String, String)> {
        let ids = o.get("tasks").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
        ids.filter_map(|id| Some((id.to_owned(), s(self.task(id)?, "title").to_owned()))).collect()
    }

    /// Where they'd go: what you picked, else the one with the most left.
    #[must_use]
    pub fn way_out(&self, from: &str) -> Option<String> {
        if !self.down.to.is_empty() && self.down.to != from {
            return Some(self.down.to.clone());
        }
        self.roomiest(from).map(|x| x.0)
    }

    pub fn way_out_menu(&mut self, from: &str, at: &str, tx: &mut Tx) {
        let now = self.way_out(from).unwrap_or_default();
        let others = self.agents.iter().filter(|a| a.id != from && !a.out && !matches!(a.id.as_str(), "auto" | "wisp"));
        let m = others.fold(PopupMenu::new(), |m, a| m.item(PopupItem::new(a.id.clone(), a.name.clone()).checked(a.id == now)));
        tx.popup_menu(m, at.to_owned(), |s: &mut Self, picked, _| {
            if let Some(p) = picked {
                p.clone_into(&mut s.down.to);
            }
        });
    }

    pub fn put_outage(&mut self, agent: &str) {
        self.down.put.retain(|x| x.0 != agent);
        self.down.put.push((agent.to_owned(), now_ms()));
    }

    pub fn move_stuck(&mut self, from: &str, to: &str, ids: &[String], anyway: bool) {
        self.down.busy = true;
        let name = self.named(to, "").0;
        let (a, b) = (from.to_owned(), to.to_owned());
        let done = Then::new(move |me: &mut Self, r: Result<Value, String>| {
            me.down.busy = false;
            match r {
                Ok(v) => {
                    let n = v.get("moved").and_then(Value::as_array).map_or(0, Vec::len);
                    let left: Vec<&Value> = v.get("skipped").and_then(Value::as_array).into_iter().flatten().collect();
                    let held = |x: &&&Value| x.get("held").and_then(Value::as_bool) == Some(true);
                    let held: Vec<String> = left.iter().filter(held).map(|x| s(x, "id").to_owned()).collect();
                    if !held.is_empty() {
                        me.near_limit(&a, &b, held);
                        return me.read(READ, "runtime.vendorDown", json!({}));
                    }
                    let why = left.first().map_or("", |x| s(x, "why"));
                    me.say(match (n, why) {
                        (0, w) if !w.is_empty() => w.to_owned(),
                        (n, "") => format!("Moved {} to {name}", crate::member::count(n, "task")),
                        (n, w) => format!("Moved {} to {name}. {w}", crate::member::count(n, "task")),
                    });
                    if n > 0 {
                        me.down.stay.clear();
                    }
                    me.read(READ, "runtime.vendorDown", json!({}));
                }
                Err(e) => me.say(e),
            }
        });
        let mut args = json!({ "agent": from, "to": { "agent": to }, "ids": ids });
        if anyway {
            args["confirmLimit"] = json!(true);
        }
        self.link.cmd("runtime.moveStuck", args, For::Then(done));
    }

    /// Where they'd go is close to the end of its own plan: that's yours to say.
    fn near_limit(&mut self, from: &str, to: &str, ids: Vec<String>) {
        let name = self.named(to, "").0;
        let (from, to) = (from.to_owned(), to.to_owned());
        let go = format!("Move {}", if ids.len() == 1 { "it" } else { "them" });
        let note = "Moving them uses more of it. You can pick another agent instead.";
        let sheet = Sheet::new(&format!("{name} is near the limit of its plan"), &go, move |s, _| s.move_stuck(&from, &to, &ids, true));
        self.sheet = Some(sheet.note(if go == "Move it" { note.replace("them", "it") } else { note.to_owned() }));
    }

    /// Every other agent's plan, for which one has room.
    pub fn read_ways_out(&mut self) {
        let Some(from) = self.outage().map(|o| s(o, "agent").to_owned()) else { return };
        let others: Vec<String> = self.agents.iter().filter(|a| a.id != from && !a.out).map(|a| a.id.clone()).collect();
        for id in others {
            let key = format!("room:{id}");
            if !self.reads.contains_key(&key) {
                self.read(&key, "budget.view", json!({ "agent": id }));
            }
        }
    }
}
