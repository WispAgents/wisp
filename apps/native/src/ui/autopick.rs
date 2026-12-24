//! What Auto would run for the words in the box: its pick and why, a better one worth trying, the others, and a way to
//! never see that model on this kind of task again.

use rune::{El, col, row, text};
use serde_json::{Value, json};
use wisp_view::model::s;

use super::picker::AUTO;
use super::{Look, ic, icons, words};
use crate::state::App;
use crate::theme;

fn n(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(Value::as_f64).unwrap_or(0.0)
}

/// "Claude Code · Opus · High" as "Claude Code, Opus, High".
fn name(x: &Value) -> String {
    s(x, "label").replace(" \u{b7} ", ", ")
}

/// 80% likely to work, about $0.13, 1 minute.
fn facts(v: &Value, why: &str) -> String {
    let mut out = Vec::new();
    if n(v, "chance") > 0.0 && !why.contains('%') {
        out.push(format!("{:.0}% likely to work", n(v, "chance") * 100.0));
    }
    if n(v, "usd") > 0.0 {
        out.push(format!("about {}", super::spend::money(n(v, "usd"), false)));
    }
    if n(v, "minutes") > 0.0 {
        let m = n(v, "minutes").max(1.0);
        out.push(format!("{m:.0} {}", if m < 1.5 { "minute" } else { "minutes" }));
    }
    out.join(", ")
}

/// Its reason, without the thinking level its name already says.
fn reason(v: &Value) -> String {
    let parts: Vec<&str> = s(v, "why").split(" \u{b7} ").filter(|x| !x.contains(" thinking for ")).collect();
    crate::compose::sentence(&parts.join(", ")).trim_end_matches('.').to_owned()
}

/// How Auto came to it, for the task's first message: none when somebody else picked, or you moved it since.
pub fn picked(t: &Value) -> Option<String> {
    let r = t.pointer("/ext/wisp.router/route").filter(|r| r.is_object() && r.get("switched") != Some(&Value::Bool(true)))?;
    let why = reason(r);
    let why = match why.as_str() {
        "" if r.get("trying") == Some(&Value::Bool(true)) => "to try it".to_owned(),
        "" if n(r, "chance") > 0.0 => format!("{:.0}% likely to work", n(r, "chance") * 100.0),
        "" => return Some("picked by Auto".to_owned()),
        // "your usual pick (66 of yours)": the count is in Auto's own list
        w => crate::compose::lower(w.split(" (").next().unwrap_or(w)),
    };
    Some(format!("picked by Auto ({why})"))
}

/// The others it weighed: the one worth a try first, then up to four.
fn others(v: &Value) -> Vec<(&Value, bool)> {
    let key = v.pointer("/pick/key").and_then(Value::as_str).unwrap_or_default();
    let best = v.get("suggest").filter(|x| x.is_object() && s(x, "key") != key);
    let rest = v.get("alternatives").and_then(Value::as_array).into_iter().flatten();
    let rest = rest.filter(|a| s(a, "key") != key && best.is_none_or(|b| s(b, "key") != s(a, "key"))).take(4);
    best.into_iter().map(|b| (b, true)).chain(rest.map(|a| (a, false))).collect()
}

/// "bug" as "bug fixes", for "never on …".
fn kind(t: &str) -> String {
    match t {
        "bug" | "bugfix" => "bug fixes".to_owned(),
        "ui" => "UI work".to_owned(),
        "" => "tasks like this".to_owned(),
        _ => format!("{} tasks", t.replace('-', " ")),
    }
}

impl App {
    /// Your own pick after Auto showed one: the task says so, and Auto learns from it.
    #[must_use]
    pub fn instead_of_auto(&self) -> Option<Value> {
        let v = self.got("auto-pick");
        let p = v.get("pick").filter(|p| p.is_object())?;
        if !self.auto_shown || self.pick.agent == AUTO || self.pick.agent.is_empty() {
            return None;
        }
        let same = self.pick.agent == s(p, "agent") && (self.pick.model.is_empty() || self.pick.model == s(p, "model"));
        (!same).then(|| json!({ "key": s(p, "key"), "type": s(v, "type") }))
    }

    /// Auto leaves this model out for this kind of task. The rules are read first: a failed read changes nothing.
    fn never_auto(&mut self, rule: String, label: &str, what: &str) {
        let say = format!("Auto won't use {label} for {what}");
        let done = crate::link::Then::new(move |me: &mut Self, r: Result<Value, String>| match r {
            Err(e) => me.say(e),
            Ok(v) => {
                let had: Vec<String> =
                    crate::member::all(&v["settings"], "blocked").iter().filter_map(Value::as_str).map(str::to_owned).collect();
                let mut now = had.clone();
                if !now.contains(&rule) {
                    now.push(rule.clone());
                }
                me.auto_set(json!({ "blocked": now }));
                me.preview_auto();
                me.undoable(&say, move |s| s.auto_set(json!({ "blocked": had })));
            }
        });
        self.link.cmd("router.view", json!({}), crate::link::For::Then(done));
    }
}

pub fn view(app: &App, l: &Look) -> El {
    let c = col().w_full().px(12.0).py(8.0).gap(6.0);
    let v = app.got("auto-pick");
    let say = |k, w: String, f, ink| words(k, w, f, ink);
    let Some(p) = v.get("pick").filter(|p| p.is_object()) else {
        let why = if app.unread("auto-pick").is_some() || s(v, "why").is_empty() {
            "Reads what you ask and picks the agent, the model and how hard it thinks.".to_owned()
        } else {
            crate::compose::sentence(s(v, "why"))
        };
        return c.child(say("auto-says", why, theme::row(), l.t.mut_));
    };
    let why = reason(v);
    let about = facts(v, &why);
    let logo = |x: &Value| crate::logos::of(s(x, "agent"), &l.t).unwrap_or((&icons::CREW, l.t.mut_));
    let lines = [why, about].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(". ");
    let mark = logo(p);
    let mut c = c
        .child(text("For this it would run").font(theme::small_b()).color(l.t.mut_))
        .child(row().w_full().gap(8.0).center_y().child(ic(mark.0, 16.0, mark.1)).child(text(name(p)).font(theme::row_b()).color(l.t.ink)))
        .child(say("auto-why", lines, theme::row(), l.t.mut_));
    let list = others(v);
    if !list.is_empty() {
        c = c.child(text("Or run").font(theme::small_b()).color(l.t.mut_).mt(8.0));
    }
    for (x, best) in list {
        let m = logo(x);
        let pick = x.clone();
        let odds = if best { format!("{:.0}%, worth a try", n(x, "chance") * 100.0) } else { format!("{:.0}%", n(x, "chance") * 100.0) };
        c = c.child(
            row()
                .key(format!("or-{}", s(x, "key")))
                .role("menuitem")
                .label(format!("Run {}, {odds}", name(x)))
                .focusable(true)
                .w_full()
                .min_h(if l.finger { 44.0 } else { 32.0 })
                .px(8.0)
                .mx(-8.0)
                .gap(8.0)
                .center_y()
                .radius(theme::round(8.0))
                .my(1.0)
                .hover_fill(l.t.hov)
                .child(ic(m.0, 16.0, m.1))
                .child(text(name(x)).font(theme::row()).color(l.t.ink).grow(1.0).min_w(0.0).truncate())
                .child(text(odds).font(theme::small()).color(l.t.mut_).nowrap())
                .on_press(move |s: &mut App, tx: &mut rune::Tx| {
                    s.auto_shown = true;
                    s.run_on(
                        None,
                        wisp_view::model::s(&pick, "agent"),
                        wisp_view::model::s(&pick, "model"),
                        wisp_view::model::s(&pick, "effort"),
                    );
                    s.pop = None;
                    tx.focus("prompt", false);
                }),
        );
    }
    let (rule, label, what) = (format!("{}:{}@{}", s(p, "agent"), s(p, "model"), s(v, "type")), name(p), kind(s(v, "type")));
    c.child(
        super::desk::act("never", &format!("Never {label} for {what}"), l)
            .ml(-8.0)
            .mt(6.0)
            .on_press(move |s: &mut App| s.never_auto(rule.clone(), &label, &what)),
    )
}

#[cfg(test)]
mod tests {
    use super::{facts, others, reason};
    use serde_json::json;

    #[test]
    fn the_pick_its_reason_and_the_ones_worth_trying() {
        let v = json!({ "pick": { "key": "claude:" }, "chance": 0.8, "usd": 0.13, "minutes": 0.8,
            "why": "High thinking for Balanced \u{b7} your usual pick", "suggest": { "key": "claude:opus:high" },
            "alternatives": [{ "key": "claude:opus:high" }, { "key": "codex:" }, { "key": "claude:" }] });
        assert_eq!(reason(&v), "Your usual pick");
        assert!(facts(&v, "").starts_with("80% likely to work, about $0.13, 1 minute"), "{}", facts(&v, ""));
        assert_eq!(facts(&v, "89% expected").matches('%').count(), 0);
        let o: Vec<_> = others(&v).into_iter().map(|(x, b)| (x["key"].as_str().unwrap().to_owned(), b)).collect();
        assert_eq!(o, [("claude:opus:high".to_owned(), true), ("codex:".to_owned(), false)]);
    }
}
