//! What a task took: how full its context is, its share of the plan with the agents it handed work to, and the agents it
//! started inside itself by model. And the line over the box when the context is nearly full.

use rune::{El, col, row, text};
use serde_json::{Value, json};
use wisp_view::model::s;

use super::context::{n, short};
use super::desk::{act, card, meter, quiet};
use super::{Look, button, ic, icon_button, words};
use crate::ends::pct;
use crate::icons;
use crate::link::For;
use crate::state::{App, Page};
use crate::theme;

/// From here on it's worth knowing: agents shorten what they hold by themselves not far above.
const FULL: f64 = 0.75;

fn share(t: &Value) -> Option<(i64, i64, f64)> {
    let c = t.get("context")?;
    let (has, of) = (n(c, "tokens"), n(c, "window"));
    #[expect(clippy::cast_precision_loss, reason = "a share of a window")]
    (of > 0 && has > 0).then(|| (has, of, (has as f64 / of as f64).min(1.0)))
}

/// 129.9k, 4.6M.
fn much(t: i64) -> String {
    if t < 1_000_000 { short(t) } else { format!("{}M", format!("{}.{}", t / 1_000_000, (t % 1_000_000) / 100_000).trim_end_matches(".0")) }
}

/// "4% of the weekly limit, 11% of the 5-hour limit".
fn of_plan(v: Option<&Value>) -> String {
    let all = v.and_then(Value::as_object).into_iter().flatten().filter_map(|(k, x)| Some((k.as_str(), x.as_f64()?)));
    let all = crate::ends::windows(all);
    all.into_iter().map(|(w, x)| format!("{} of the {w}", pct(x))).collect::<Vec<_>>().join(", ")
}

/// How full it is, and the way to make room, once it's nearly full.
pub fn nearly(app: &App, id: &str, t: &Value, l: &Look) -> Option<El> {
    let (_, _, p) = share(t).filter(|x| x.2 >= FULL)?;
    if s(t, "state") == "running" {
        return None;
    }
    // it comes back ten points on
    let (key, at) = (format!("full:{id}"), format!("{:.0}", (p * 10.0).floor()));
    if app.past.passed.get(&key) == Some(&at) {
        return None;
    }
    let (of, me) = (id.to_owned(), id.to_owned());
    Some(
        row()
            .key("full")
            .w_full()
            .min_h(34.0)
            .pl(16.0)
            .pr(4.0)
            .gap(10.0)
            .center_y()
            .child(ic(&icons::CLOCK, 15.0, l.t.mut_))
            .child(
                text(format!("Its context is {} full", pct(p)))
                    .key("full-what")
                    .role("button")
                    .focusable(true)
                    .py(7.0)
                    .font(theme::ROW)
                    .color(l.t.ink)
                    .grow(1.0)
                    .min_w(0.0)
                    .truncate()
                    .on_press(move |s: &mut App| s.show_used(&me)),
            )
            .child(act("full-compact", "Compact now", l).on_press(move |s: &mut App| s.compact(&of)))
            .child(
                icon_button("full-off", &icons::X, "Hide until it's fuller", l)
                    .size(28.0, 28.0)
                    .on_press(move |s: &mut App| drop(s.past.passed.insert(key.clone(), at.clone()))),
            ),
    )
}

/// `claude-opus-5-5` as "Opus 5.5"; a name it already has stays.
fn model(id: &str) -> String {
    let Some(rest) = id.strip_prefix("claude-") else { return id.to_owned() };
    let mut parts = rest.split('-');
    let mut name = parts.next().unwrap_or_default().to_owned();
    if let Some(c) = name.get_mut(..1) {
        c.make_ascii_uppercase();
    }
    // a date at its end says nothing here
    let n: Vec<&str> = parts.take_while(|p| p.len() < 3 && p.bytes().all(|b| b.is_ascii_digit())).collect();
    if n.is_empty() { name } else { format!("{name} {}", n.join(".")) }
}

fn head(name: &'static str, l: &Look) -> El {
    text(name).key(name).font(theme::SMALL_B).color(l.t.mut_).mt(20.0).mb(4.0)
}

fn one(k: String, a: &str, b: String, z: String, l: &Look) -> El {
    row()
        .key(k)
        .w_full()
        .min_h(30.0)
        .gap(12.0)
        .center_y()
        .child(text(a.to_owned()).font(theme::ROW).color(l.t.ink).shrink().min_w(0.0).truncate())
        .child(text(b).font(theme::SMALL).color(l.t.mut_).grow(1.0).min_w(0.0).truncate())
        .child(text(z).font(theme::ROW).color(l.t.mut_).nowrap().shrink_by(0.0))
}

pub fn view(app: &App, l: &Look) -> El {
    let close = |s: &mut App| s.card = None;
    let id = app.used_of.clone();
    let Some(t) = app.task(&id) else {
        return card("What it used", 520.0, quiet("That task is gone.", l), close, l);
    };
    let agent = s(t, "agent");
    let mut body = col().key("used").w_full();
    if let Some((has, of, p)) = share(t) {
        let says = format!("Its context holds {} of {} tokens, {}", much(has), much(of), pct(p));
        body = body.child(words("holds", says, theme::BODY, l.t.ink).mb(10.0)).child(meter(narrow(p), l));
        if s(t, "state") != "running" {
            let me = id.clone();
            body = body.child(act("compact", "Compact now", l).ml(-9.0).mt(6.0).self_start().on_press(move |s: &mut App| {
                s.card = None;
                s.compact(&me);
            }));
        }
    }
    let subs: Vec<&Value> = t.get("subUsage").and_then(Value::as_array).into_iter().flatten().collect();
    let total = t.get("usage").unwrap_or(&Value::Null);
    if n(total, "tokens") > 0 {
        let name = if subs.is_empty() { "In all" } else { "In all, with its helpers" };
        body = body.child(head(name, l));
        body = body.child(one("all".to_owned(), "Tokens read and written", String::new(), much(n(total, "tokens")), l));
        let plan = of_plan(total.get("plan"));
        if !plan.is_empty() {
            let on = t.get("planOn").and_then(Value::as_array).map_or(0, Vec::len);
            let what = if on > 1 { "Of your plans" } else { "Of your plan" };
            body = body.child(one("plan".to_owned(), what, String::new(), plan, l));
        }
    }
    if !subs.is_empty() {
        body = body.child(head("Helpers", l));
        body = body.children(subs.into_iter().map(|x| {
            let to = s(x, "id").to_owned();
            let who = if s(x, "name").is_empty() { s(x, "title") } else { s(x, "name") };
            let plan = of_plan(x.get("plan"));
            let took = much(n(x, "tokens"));
            let took = if plan.is_empty() { took } else { format!("{took}, {plan}") };
            one(format!("sub-{to}"), who, app.named(s(x, "agent"), "").0, took, l)
                .role("button")
                .focusable(true)
                .px(8.0)
                .mx(-8.0)
                .radius(7.0)
                .hover_fill(l.t.up)
                .on_press(move |s: &mut App| {
                    s.card = None;
                    s.go(Page::Task(to.clone()));
                })
        }));
    }
    let inner: Vec<&Value> = t.get("agents").and_then(Value::as_array).into_iter().flatten().collect();
    if !inner.is_empty() {
        body = body.child(head("Agents it started inside itself", l));
        body = body.children(inner.iter().enumerate().map(|(i, x)| {
            let calls = n(x, "calls").max(1);
            let kind = if s(x, "type").is_empty() { "agent" } else { s(x, "type") };
            let kind = if calls > 1 { format!("{calls} {kind}") } else { kind.to_owned() };
            one(format!("in-{i}"), &kind, model(&app.named(agent, s(x, "model")).1), format!("{} written", much(n(x, "output"))), l)
        }));
        // a cheaper model for them is a setting of every task's: offered where you see what they cost
        let dear = inner.iter().any(|x| !s(x, "model").contains("haiku"));
        if agent == "claude" && dear && app.conf("runtime.subagentModel").as_str() != Some("haiku") {
            body = body.child(
                row()
                    .key("cheaper")
                    .w_full()
                    .mt(10.0)
                    .gap(14.0)
                    .center_y()
                    .child(
                        words("cheaper-says", "Haiku costs less. It would be for every Claude Code task.", theme::SMALL, l.t.mut_)
                            .grow(1.0),
                    )
                    .child(button("haiku", "Use Haiku for these", false, l).shrink_by(0.0).on_press(|s: &mut App| {
                        let was = s.conf("runtime.subagentModel").clone();
                        s.set("runtime.subagentModel", &json!("haiku"));
                        s.undoable("Agents inside Claude Code run on Haiku from the next message", move |s| {
                            s.set("runtime.subagentModel", &was);
                        });
                    })),
            );
        }
    }
    card("What it used", 520.0, body, close, l)
}

#[expect(clippy::cast_possible_truncation, reason = "a bar's width")]
fn narrow(p: f64) -> f32 {
    p as f32
}

impl App {
    pub fn show_used(&mut self, id: &str) {
        id.clone_into(&mut self.used_of);
        self.card = Some(super::Card::Used);
    }

    /// Asks a task's agent to shorten what it holds.
    pub fn compact(&mut self, id: &str) {
        self.on(id).cmd("runtime.compact", json!({ "id": id }), For::Said("Shortening what it keeps in mind".to_owned()));
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{model, much, of_plan, share};

    #[test]
    fn a_task_says_how_full_it_is_and_what_it_took_of_the_plan() {
        let t = json!({ "context": { "tokens": 150_000, "window": 200_000 } });
        assert_eq!(share(&t), Some((150_000, 200_000, 0.75)));
        assert_eq!(share(&json!({ "context": { "tokens": 5 } })), None);
        assert_eq!((much(823), much(129_957), much(4_696_014)), ("823".to_owned(), "129.9k".to_owned(), "4.6M".to_owned()));
        assert_eq!(of_plan(Some(&json!({ "five_hour": 0.11, "seven_day": 0.04 }))), "4% of the weekly limit, 11% of the 5-hour limit");
        assert_eq!(of_plan(None), "");
        assert_eq!((model("claude-opus-5-5"), model("claude-haiku-5-5-20261001")), ("Opus 5.5".to_owned(), "Haiku 5.5".to_owned()));
        assert_eq!(model("gpt-6"), "gpt-6");
    }
}
