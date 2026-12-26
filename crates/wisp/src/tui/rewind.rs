//! `/rewind`: Edit from here (ADR-0256) in the TUI. It lists what you sent on the open task, newest first; the one picked
//! says what would go, the files kept first in the list; then its words are in the box. `/rewind undo` brings the
//! messages back until you send the next one.

use serde_json::{Value, json};

use super::app::{App, Effect, For, Overlay, Then, Zone};
use super::palette::{Item, Palette, Pick};

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or_default()
}

fn many(n: u64, one: &str) -> String {
    if n == 1 { format!("1 {one}") } else { format!("{n} {one}s") }
}

/// What it does, a line each: only what's said here can be picked.
fn ways(task: &str, turn: &str, look: &Value) -> (String, Vec<Item>) {
    let n = look["messages"].as_u64().unwrap_or(1);
    let agent = s(look, "agent");
    let after = if s(look, "how") == "told" { "starts again, told what stays" } else { "forgets it" };
    let stops = if look["running"] == Value::Bool(true) { " · stops it first" } else { "" };
    let go = |files: bool| Pick::Rewind { task: task.into(), turn: turn.into(), files, stop: !stops.is_empty() };
    let mut out = vec![Item { label: "Keep the files as they are".into(), kind: s(look, "noFiles").into(), pick: go(false) }];
    if let Some(f) = look.get("files").filter(|f| f.is_object()) {
        let names: Vec<&str> = f["files"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
        let commits = f["commits"].as_u64().unwrap_or(0);
        let mut lost = Vec::new();
        if !names.is_empty() {
            lost.push(format!("changes to {}", many(names.len() as u64, "file")));
        }
        if commits > 0 {
            lost.push(many(commits, "commit"));
        }
        if !lost.is_empty() {
            let label = format!("Put the files back too: loses {}", lost.join(" and "));
            out.push(Item { label, kind: names.iter().take(3).copied().collect::<Vec<_>>().join(", "), pick: go(true) });
        }
    }
    (format!("Edit from here · {} out, {agent} {after}{stops}", many(n, "message")), out)
}

/// What going back to before `turn` would take, asked first.
pub(super) fn look(task: String, turn: String) -> Vec<Effect> {
    let args = json!({ "id": task, "turnId": turn });
    vec![Effect::Cmd { id: "runtime.rewindPreview".into(), args, then: Then::RewindLook(task, turn) }]
}

impl App {
    /// `/rewind`, `/rewind undo`.
    pub(super) fn rewind(&mut self, args: &str, task: Option<&str>) -> Vec<Effect> {
        let Some(task) = task else {
            self.toast("Open a task to go back in it", true);
            return Vec::new();
        };
        if args == "undo" {
            return vec![Effect::Cmd { id: "runtime.rewindUndo".into(), args: json!({ "id": task }), then: Then::RewindUndone }];
        }
        let yours: Vec<Item> = self
            .open
            .as_ref()
            .map(wisp_view::model::Transcript::turns)
            .unwrap_or_default()
            .iter()
            .rev()
            .filter(|t| s(t, "by").is_empty())
            .map(|t| Item {
                label: s(t, "prompt").lines().next().unwrap_or_default().to_owned(),
                kind: String::new(),
                pick: Pick::RewindTo { task: task.into(), turn: s(t, "id").into() },
            })
            .collect();
        if yours.is_empty() {
            self.toast("You haven't sent a message here", true);
            return Vec::new();
        }
        self.overlay = Some(Overlay::Palette(Palette::new("Edit from here", yours), For::Everything));
        Vec::new()
    }

    pub(super) fn rewind_answered(&mut self, then: Then, got: std::result::Result<Value, String>) {
        match (then, got) {
            (_, Err(e)) => self.toast(e, true),
            (Then::RewindLook(task, turn), Ok(look)) => self.rewind_looked(&task, &turn, &look),
            (Then::Rewound(task), Ok(v)) => self.rewound(&task, &v),
            (_, Ok(v)) => {
                let kept = v["kept"] == Value::Bool(true);
                self.toast(if kept { "Back. The files changed since, so they stay" } else { "Back as it was" }, false);
            }
        }
    }

    fn rewind_looked(&mut self, task: &str, turn: &str, look: &Value) {
        if self.sel.as_deref() == Some(task) {
            let (title, items) = ways(task, turn, look);
            self.overlay = Some(Overlay::Palette(Palette::new(&title, items), For::Everything));
        }
    }

    /// The message is in the box, over what was being written.
    fn rewound(&mut self, task: &str, v: &Value) {
        let n = v["messages"].as_u64().unwrap_or(1);
        self.toast(format!("{} out · /rewind undo brings {} back", many(n, "message"), if n == 1 { "it" } else { "them" }), false);
        if self.sel.as_deref() != Some(task) {
            return;
        }
        self.focus = Zone::Composer;
        let had = self.composer.text();
        let text = s(v, "text");
        self.composer.set(&if had.trim().is_empty() { text.to_owned() } else { format!("{text}\n\n{had}") });
        for path in v["attachments"].as_array().into_iter().flatten().map(|a| s(a, "path")).filter(|p| !p.is_empty()) {
            self.composer.insert(" ");
            self.composer.paste(path);
        }
    }
}
