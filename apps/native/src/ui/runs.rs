//! A run on a task: a workflow's steps or a factory's stations, each with where it stands, what it gave, and the way
//! into its own task.

use rune::{El, PopupItem, PopupMenu, Tx, col, el, row, text};
use serde_json::{Value, json};
use wisp_runtime_api::feed_words::duration;
use wisp_view::model::s;

use super::desk::act;
use super::{Look, ic, icon_button};
use crate::desk::Sheet;
use crate::icons;
use crate::link::For;
use crate::state::{App, Page, now_ms};
use crate::theme;

/// More runs of one step than this are one line until you open them.
const FAN: usize = 3;

fn list<'a>(v: &'a Value, k: &str) -> impl Iterator<Item = &'a Value> + use<'a> {
    v.get(k).and_then(Value::as_array).into_iter().flatten()
}

fn num(v: &Value, k: &str) -> Option<i64> {
    v.get(k).and_then(Value::as_i64)
}

/// Whether this task is one step of another's run: it's shown there, not among the helpers.
#[must_use]
pub fn is_step(t: &Value) -> bool {
    ["workflowStep", "factoryStation"].iter().any(|k| t.get(*k).is_some_and(Value::is_object))
}

/// The task is only the place its run stands: it has no conversation of its own to wait for.
#[must_use]
pub fn stands_alone(t: &Value) -> bool {
    t.get("factory").is_some_and(Value::is_object) || list(t, "workflowRuns").next().is_some()
}

fn state(s: &str, l: &Look) -> El {
    let m = match s {
        "done" => ic(&icons::CHECK, 14.0, l.t.fin),
        "failed" => ic(&icons::X, 14.0, l.t.bad),
        "running" => super::at_work(12.0, l),
        "asking" => super::mark(l.t.ask),
        "skipped" | "stopped" => el().size(9.0, 1.5).fill(l.t.mut_),
        _ => el().size(8.0, 8.0).radius(4.0).border(1.5, l.t.mut_),
    };
    el().size(16.0, 20.0).center().shrink_by(0.0).child(m)
}

struct Step<'a> {
    key: String,
    state: &'a str,
    name: String,
    says: String,
    end: String,
    task: Option<String>,
    acts: Vec<El>,
}

fn step(x: Step, l: &Look) -> El {
    let asks = x.state == "asking";
    let waits = matches!(x.state, "waiting" | "skipped");
    let mut names = col()
        .grow(1.0)
        .min_w(0.0)
        .child(text(x.name.clone()).font(theme::row_b()).color(if waits { l.t.mut_ } else { l.t.ink }).truncate());
    let heard = format!("{}, {}. {}", x.name, x.state, x.says);
    if !x.says.is_empty() {
        let c = if x.state == "failed" { l.t.bad } else { l.t.mut_ };
        names = names.child(text(x.says).font(theme::small()).color(c).wrap().max_lines(2).w_full());
    }
    let mut open = row().key("open").grow(1.0).min_w(0.0).gap(12.0).items_start().child(state(x.state, l)).child(names);
    if let Some(t) = x.task {
        open = open.role("button").label(heard).focusable(true).on_press(move |s: &mut App| s.go(Page::Task(t.clone())));
    }
    row()
        .key(x.key)
        .w_full()
        .px(12.0)
        .py(8.0)
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .my(1.0)
        .hover_fill(l.t.up)
        .hover_group()
        .child(open)
        .children(x.acts.into_iter().map(|a| {
            let a = a.shrink_by(0.0);
            if asks { a } else { a.group_opacity(l.kept(), 1.0) }
        }))
        .child(text(x.end).font(theme::small()).color(l.t.mut_).shrink_by(0.0).nowrap())
}

/// How long it took, or has been going; then what it cost.
fn took(x: &Value) -> String {
    // one that never said when it ended has no length to tell
    let end = num(x, "endedAt").or_else(|| (s(x, "state") == "running").then(now_ms));
    let time = num(x, "startedAt").zip(end).map(|(a, e)| {
        let ms = e - a;
        if ms < 1000 { "under a second".to_owned() } else { duration(ms) }
    });
    let cost = x.get("cost").and_then(Value::as_f64).filter(|c| *c >= 0.005).map(|c| format!("${c:.2}"));
    [time, cost].into_iter().flatten().collect::<Vec<_>>().join(", ")
}

pub fn step_name(x: &Value) -> String {
    let mut n = if s(x, "title").is_empty() { s(x, "step").to_owned() } else { s(x, "title").to_owned() };
    let of: Vec<String> = match x.get("matrix").and_then(Value::as_object).filter(|m| !m.is_empty()) {
        Some(m) => m.values().map(plain).collect(),
        None => x.get("item").filter(|i| !i.is_null()).map(plain).into_iter().collect(),
    };
    if !of.is_empty() {
        n = format!("{n}: {}", of.join(", "));
    }
    n
}

fn plain(v: &Value) -> String {
    let named = ["name", "title", "area", "file", "id"].iter().find_map(|k| v.get(*k).and_then(Value::as_str));
    let t = named.or_else(|| v.as_str()).map_or_else(|| v.to_string(), str::to_owned);
    if t.chars().count() > 60 { format!("{}…", t.chars().take(60).collect::<String>()) } else { t }
}

/// What a step is at: what it gave, why it failed, or what it waits on.
fn step_says(x: &Value, all: &[&Value]) -> String {
    match s(x, "state") {
        "failed" | "skipped" => crate::settings::capital(&crate::plain::plain(s(x, "why"))),
        "done" => super::home::first_line(s(x, "said")),
        _ if !s(x, "held").is_empty() => format!("Waiting: {}", s(x, "held")),
        "running" => num(x, "attempts").filter(|n| *n > 1).map_or_else(String::new, |n| format!("Try {n}")),
        _ => {
            let name = |id: &str| {
                all.iter()
                    .find(|a| s(a, "step") == id)
                    .map_or_else(|| id.to_owned(), |a| if s(a, "title").is_empty() { id.to_owned() } else { s(a, "title").to_owned() })
            };
            let after: Vec<String> = list(x, "needs").filter_map(Value::as_str).map(name).collect();
            if after.is_empty() { String::new() } else { format!("After {}", after.join(" and ")) }
        }
    }
}

impl App {
    fn run_edit(&self, on: &str, run: &str, what: &str, steps: &[String]) {
        self.on(on).cmd("workflows.edit", json!({ "id": run, what: steps }), For::Said(String::new()));
    }

    fn run_menu(&self, on: &str, run: &Value, tx: &mut Tx) {
        let id = s(run, "id").to_owned();
        let live = s(run, "state") == "running";
        let mut m = PopupMenu::new();
        if live {
            m = m.item(PopupItem::new("stop", "Stop it"));
        } else {
            m = m.item(PopupItem::new("again", "Run it again"));
        }
        m = m.item(PopupItem::new("why", "See how it went")).separator();
        let known = self
            .reads
            .get("flows")
            .and_then(|r| r.v.as_ref())
            .and_then(Value::as_array)
            .is_some_and(|l| l.iter().any(|w| s(w, "name") == s(run, "workflow")));
        m = m.item(PopupItem::new("keep", "Save it as a workflow").enabled(!known)).item(PopupItem::new("copy", "Copy everything it did"));
        let (on, run) = (on.to_owned(), run.clone());
        tx.popup_menu(m, format!("run-m-{id}").as_str(), move |a: &mut Self, picked, tx| match picked {
            Some("stop") => {
                a.say("Stopping".to_owned());
                a.press(&on, "workflows.stop", json!({ "id": id }), "");
            }
            Some("again") => {
                let args = json!({ "name": s(&run, "workflow"), "spec": run["spec"], "inputs": run["inputs"], "project": run["project"] });
                a.say("Starting it again".to_owned());
                a.then(&on, "workflows.run", args, |a, r| match r {
                    Ok(v) => a.go(Page::Task(s(&v, "id").to_owned())),
                    Err(e) => a.say(e),
                });
            }
            Some("why") => a.go(Page::Trace(on.clone(), id.clone())),
            Some("keep") => a.keep_flow(&run, tx),
            Some("copy") => {
                a.say("Copying".to_owned());
                a.then(&on, "workflows.export", json!({ "id": id }), |a, r| match r {
                    Ok(v) => {
                        a.clip = serde_json::to_string_pretty(&v).ok();
                        a.say("Copied".to_owned());
                    }
                    Err(e) => a.say(e),
                });
            }
            _ => {}
        });
    }

    fn keep_flow(&mut self, run: &Value, tx: &mut Tx) {
        use crate::desk::{Kind, field};
        let spec = run["spec"].clone();
        let sheet = Sheet::new("Save it as a workflow", "Save", move |a, v| {
            let mut w = spec.clone();
            w["name"] = json!(crate::autos::slug(s(&v, "name")));
            a.act("workflows.set", w, "Saved. It's under Automations", &["flows"]);
        });
        self.open_sheet(
            sheet.with(
                field("name", "Name", Kind::Line).must().is(Some(s(run, "workflow")).filter(|n| *n != "workflow").unwrap_or_default()),
            ),
            tx,
        );
    }
}

/// What a run is called: one made without a name says what it's for.
pub fn run_name(run: &Value) -> &str {
    match (s(run, "workflow"), s(run, "description")) {
        ("workflow", "") => "Workflow",
        ("workflow", d) => d,
        (n, _) => n,
    }
}

/// The runs a task holds: the last one with its steps, the ones before it folded.
pub fn view(app: &App, id: &str, t: &Value, l: &Look) -> Vec<El> {
    let mut out = Vec::new();
    if let Some(f) = t.get("factory").filter(|f| f.is_object()) {
        out.push(factory(app, id, f, l));
    }
    let runs: Vec<&Value> = list(t, "workflowRuns").collect();
    let n = runs.len();
    for (i, r) in runs.into_iter().rev().enumerate() {
        out.push(flow(app, id, r, i == 0 || s(r, "state") == "running", n > 1, l));
    }
    out
}

fn said(state: &str) -> &'static str {
    match state {
        "running" => "Working",
        "waiting" => "Waits for you",
        "done" => "Done",
        "failed" => "Failed",
        "stopped" => "Stopped",
        _ => "",
    }
}

/// Whether a task is only its workflow's run: its steps' agents work, it has none of its own to write to.
pub fn only(t: &Value) -> bool {
    let of = t.pointer("/ext/wisp.workflows/runs").or_else(|| t.pointer("/plugins/wisp.workflows/runs"));
    of.and_then(Value::as_array).into_iter().flatten().any(|r| s(r, "id") == s(t, "id") && r.get("held") == Some(&Value::Bool(true)))
}

fn head(key: &str, name: &str, line: &str, end: Vec<El>, l: &Look) -> El {
    row()
        .key(key.to_owned())
        .w_full()
        .min_h(32.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .child(text(name.to_owned()).font(theme::row_b()).color(l.t.ink).shrink().min_w(0.0).truncate())
        .child(text(line.to_owned()).font(theme::small()).color(l.t.mut_).grow(1.0).min_w(0.0).truncate())
        .children(end)
}

fn flow(app: &App, on: &str, r: &Value, latest: bool, many: bool, l: &Look) -> El {
    let id = s(r, "id").to_owned();
    let steps: Vec<&Value> = list(r, "steps").collect();
    let fold = (format!("run-{id}"), 0);
    // the last one is open until you close it, the others the other way round
    let open = !many || (latest != app.opened.contains(&fold));
    let (done, total) = (steps.iter().filter(|x| s(x, "state") == "done").count(), steps.len());
    let line = [said(s(r, "state")).to_owned(), format!("{done} of {total}"), took(r)]
        .into_iter()
        .filter(|x| !x.is_empty())
        .collect::<Vec<_>>()
        .join(", ");
    let (whole, task) = (r.clone(), on.to_owned());
    let mut top = head(
        &format!("run-top-{id}"),
        run_name(r),
        &line,
        vec![
            icon_button(&format!("run-m-{id}"), &icons::MORE, "More", l)
                .on_press(move |s: &mut App, tx: &mut Tx| s.run_menu(&task, &whole, tx)),
        ],
        l,
    );
    if many {
        top = top.on_press(move |s: &mut App| s.toggle_open(&fold));
    }
    let mut c = col().key(format!("run-{id}")).mx(-12.0).mt(12.0).child(top);
    if !open {
        return c;
    }
    let mut seen: Vec<&str> = Vec::new();
    let mut phase = "";
    let phases = list(r, "phases").count() > 1;
    for x in &steps {
        let name = s(x, "step");
        if seen.contains(&name) {
            continue;
        }
        seen.push(name);
        if phases && s(x, "phase") != phase {
            phase = s(x, "phase");
            let p = if phase.is_empty() { "Then" } else { phase };
            c = c.child(text(p.to_owned()).font(theme::small_b()).color(l.t.mut_).px(12.0).pt(8.0).pb(4.0));
        }
        let runs: Vec<&Value> = steps.iter().copied().filter(|y| s(y, "step") == name).collect();
        let fan = (format!("fan-{id}-{name}"), 0);
        if runs.len() > FAN {
            c = c.child(fan_line(on, &id, &fan, &runs, app.opened.contains(&fan), l));
            if !app.opened.contains(&fan) {
                continue;
            }
        }
        let deep = if runs.len() > FAN { 27.0 } else { 0.0 };
        for y in runs {
            c = c.child(el().w_full().pl(deep).child(one(on, &id, y, &steps, l)));
        }
    }
    for n in list(r, "notes").filter_map(Value::as_str) {
        c = c.child(text(crate::plain::plain(n)).font(theme::small()).color(l.t.mut_).wrap().px(12.0).pt(4.0));
    }
    c
}

/// Many runs of one step as one line, with what to do to all of them.
fn fan_line(on: &str, run: &str, fold: &(String, u64), runs: &[&Value], open: bool, l: &Look) -> El {
    let ids = |of: &[&str]| -> Vec<String> { runs.iter().filter(|x| of.contains(&s(x, "state"))).map(|x| s(x, "id").to_owned()).collect() };
    let (done, bad, live, wait) = (ids(&["done"]).len(), ids(&["failed"]), ids(&["running"]).len(), ids(&["waiting", "running"]));
    let mark = if live > 0 {
        "running"
    } else if !bad.is_empty() {
        "failed"
    } else if wait.is_empty() {
        "done"
    } else {
        "waiting"
    };
    let first = runs[0];
    let name = if s(first, "title").is_empty() { s(first, "step") } else { s(first, "title") };
    let mut bits = vec![format!("{done} of {}", runs.len())];
    if live > 0 {
        bits.push(format!("{live} working"));
    }
    if !bad.is_empty() {
        bits.push(format!("{} failed", bad.len()));
    }
    let mut acts = Vec::new();
    for (what, name, ids) in [("retry", "Retry the failed", bad), ("skip", "Skip the rest", wait)] {
        if !ids.is_empty() {
            let (on, run) = (on.to_owned(), run.to_owned());
            acts.push(act(&format!("{what}-all"), name, l).on_press(move |s: &mut App| s.run_edit(&on, &run, what, &ids)));
        }
    }
    let f = fold.clone();
    row()
        .key(fold.0.clone())
        .w_full()
        .px(12.0)
        .py(8.0)
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .my(1.0)
        .hover_fill(l.t.up)
        .hover_group()
        .child(
            row()
                .key("open")
                .role("button")
                .label(format!("{name}, {mark}, {}", bits.join(", ")))
                .expanded(open)
                .focusable(true)
                .grow(1.0)
                .min_w(0.0)
                .gap(12.0)
                .center_y()
                .child(state(mark, l))
                .child(text(name.to_owned()).font(theme::row_b()).color(l.t.ink).shrink().min_w(0.0).truncate())
                .child(text(bits.join(", ")).font(theme::small()).color(l.t.mut_).shrink_by(0.0))
                .child(ic(&icons::CHEV, 12.0, l.t.mut_).rotate(if open { std::f32::consts::FRAC_PI_2 } else { 0.0 }))
                .on_press(move |s: &mut App| s.toggle_open(&f)),
        )
        .children(acts.into_iter().map(|a| a.shrink_by(0.0).group_opacity(l.kept(), 1.0)))
}

fn one(on: &str, run: &str, x: &Value, all: &[&Value], l: &Look) -> El {
    let st = if s(x, "state") == "running" && !s(x, "held").is_empty() { "waiting" } else { s(x, "state") };
    let what = match s(x, "state") {
        "waiting" | "running" => Some(("skip", "Skip")),
        "failed" | "skipped" => Some(("retry", "Retry")),
        _ => None,
    };
    let acts = what.map(|(what, name)| {
        let (on, run, step) = (on.to_owned(), run.to_owned(), vec![s(x, "id").to_owned()]);
        act(what, name, l).on_press(move |s: &mut App| s.run_edit(&on, &run, what, &step))
    });
    step(
        Step {
            key: format!("step-{}", s(x, "id")),
            state: st,
            name: step_name(x),
            says: step_says(x, all),
            end: took(x),
            task: Some(s(x, "task").to_owned()).filter(|t| !t.is_empty()),
            acts: acts.into_iter().collect(),
        },
        l,
    )
}

fn factory(app: &App, on: &str, f: &Value, l: &Look) -> El {
    // settled as it stood: nothing waits for you any more
    let gone = app.task(on).is_some_and(|t| matches!(s(t, "state"), "done" | "archived")) && s(f, "state") == "waiting";
    let live = matches!(s(f, "state"), "running" | "waiting") && !gone;
    let mut bits = vec![if gone { "Settled" } else { said(s(f, "state")) }.to_owned()];
    if num(f, "round").unwrap_or(0) > 1 {
        let round = format!("ound {} of {}", num(f, "round").unwrap_or(0), num(f, "max").unwrap_or(0));
        // a phone has room for one of them, and what waits says so over the box
        if l.phone { bits = vec![format!("R{round}")] } else { bits.push(format!("r{round}")) }
    }
    let name = if s(f, "name") == "default" { "Factory" } else { s(f, "name") };
    let why = on.to_owned();
    let mut end = vec![act("factory-why", "What it did", l).on_press(move |s: &mut App| {
        s.reads.insert(super::rounds::READ.to_owned(), crate::desk::Read::default());
        s.then(&why, "factory.why", json!({ "id": why }), |s, r| s.read_came(super::rounds::READ, r));
        s.card = Some(super::Card::Rounds);
    })];
    // what it asks can be answered with it
    let asked = app.open_of(on).and_then(wisp_view::model::Transcript::ask).is_some_and(|a| a.options.iter().any(|x| x == "Stop"));
    if live && !(asked && s(f, "state") == "waiting") {
        end.push(super::parts::runs(app, act("factory-stop", "Stop", l), on, "factory.stop", json!({ "id": on }), "Stopping"));
    }
    let mut c = col().key("factory").mx(-12.0).mt(12.0).child(head("factory-top", name, &bits.join(", "), end, l));
    for x in list(f, "stations") {
        // what you stopped isn't what went wrong
        let st = match s(x, "state") {
            _ if s(x, "why") == "stopped" => "stopped",
            "asking" if gone => "waiting",
            st => st,
        };
        let says = match st {
            "stopped" => "You stopped it".to_owned(),
            // the question itself stands right under, with its answers
            "asking" => "Waits for your answer".to_owned(),
            "failed" | "skipped" => crate::settings::capital(&crate::plain::plain(s(x, "why"))),
            "running" | "waiting" => String::new(),
            _ => super::home::first_line(s(x, "output")),
        };
        let name = match s(x, "id") {
            "spec" => "Write the spec",
            "build" => "Build it",
            "checks" => "Run the checks",
            "review" => "Review it",
            "ship" => "Ship it",
            x => x,
        };
        let tasks: Vec<&str> = list(x, "tasks").filter_map(Value::as_str).collect();
        let more = tasks.iter().rev().skip(1).rev().enumerate().map(|(i, t)| {
            let t = (*t).to_owned();
            act(&format!("nth-{i}"), &format!("Try {}", i + 1), l).on_press(move |s: &mut App| s.go(Page::Task(t.clone())))
        });
        // what it asks about, before you say yes to it
        let read = tasks.last().filter(|_| st == "asking").map(|t| {
            let t = (*t).to_owned();
            act("station-read", "Read it", l).on_press(move |s: &mut App| s.go(Page::Task(t.clone())))
        });
        c = c.child(step(
            Step {
                key: format!("station-{}", s(x, "id")),
                state: st,
                name: name.to_owned(),
                says,
                end: String::new(),
                task: tasks.last().map(|t| (*t).to_owned()),
                acts: more.chain(read).collect(),
            },
            l,
        ));
    }
    let why = s(f, "why");
    if !why.is_empty() && !live && !list(f, "stations").any(|x| !s(x, "why").is_empty() && why.contains(s(x, "why"))) {
        c = c.child(text(crate::settings::capital(&crate::plain::plain(why))).font(theme::small()).color(l.t.mut_).wrap().px(12.0).pt(4.0));
    }
    c
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{is_step, step_name, step_says, took};

    #[test]
    fn a_step_says_what_it_waits_on_or_gave() {
        let a = json!({ "step": "read", "title": "Read the pages", "state": "done", "said": "3 dead links", "startedAt": 0, "endedAt": 65_000, "cost": 0.123 });
        let b = json!({ "step": "fix", "state": "waiting", "needs": ["read"], "matrix": { "agent": "claude" } });
        assert_eq!(step_says(&a, &[&a, &b]), "3 dead links");
        assert_eq!(step_says(&b, &[&a, &b]), "After Read the pages");
        assert_eq!(step_name(&b), "fix: claude");
        assert!(took(&a).ends_with("$0.12"));
        assert!(is_step(&json!({ "workflowStep": { "run": "r" } })) && !is_step(&json!({ "workflowStep": null })));
    }
}
