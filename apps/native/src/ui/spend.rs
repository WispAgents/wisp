//! Settings, Usage and limits: how much of each plan is gone, when it comes back, and where it went.

use rune::{El, col, el, row, text};
use serde_json::{Value, json};
use wisp_view::model::s;

use super::desk::{act, meter, part, quiet};
use super::parts::note;
use super::settings::{chooses, segments};
use super::{Look, ic};
use crate::icons;
use crate::state::{App, now_ms};
use crate::theme;

const NUMBER: rune::TextStyle = rune::TextStyle::new(22.0, 600.0).lh(28.0).tracking(-0.3);

/// The agents whose accounts have a plan with limits to stop at, and the name their stop line goes by.
const STOPS: [(&str, &str); 7] = [
    ("claude", "autoStopClaude"),
    ("codex", "autoStopCodex"),
    ("antigravity", "autoStopAntigravity"),
    ("opencode", "autoStopOpencode"),
    ("cursor", "autoStopCursor"),
    ("copilot", "autoStopCopilot"),
    ("grok", "autoStopGrok"),
];

impl App {
    pub fn ask_spend(&mut self) {
        for (id, _) in STOPS {
            let key = format!("plan-{id}");
            self.follow("plugin:wisp.budget:plan", &key);
            self.read(&key, "budget.view", json!({ "agent": id, "named": true }));
            self.read(&format!("turns-{id}"), "budget.compare", json!({ "agent": id }));
        }
        self.read("stops", "resources.export", json!({ "kinds": ["budget"] }));
        self.read("accounts", "accounts.harnesses", Value::Null);
        self.ask_spent();
    }

    fn ask_spent(&mut self) {
        let east = rune::LocalTime::at(now_ms()).offset / 60;
        self.read("spent", "runtime.usage", json!({ "days": self.span, "tz_offset_min": east }));
    }
}

pub fn view(app: &App, l: &Look) -> Vec<El> {
    let mut plans = Vec::new();
    for a in &app.agents {
        for v in app.got(&format!("plan-{}", a.id)).as_array().into_iter().flatten() {
            if v.get("windows").and_then(Value::as_array).is_some_and(|w| !w.is_empty()) {
                plans.push(plan(app, &a.id, &a.name, v, l));
            }
        }
    }
    for a in &app.agents {
        plans.extend(compare(app, &a.id, &a.name, l));
    }
    if plans.is_empty() {
        plans.push(quiet("Each plan's limits show here after its agent's next task.", l));
    }
    let mut out = vec![part("Your plans", Vec::new(), plans, l).mt(12.0)];
    out.push(stops(app, l));
    out.extend(super::settings::group_of(app, "Limits", l));
    out.push(spent(app, l));
    out
}

/// "resets Tomorrow at 9:00" reads as a sentence.
pub fn at(ms: i64) -> String {
    let w = crate::clock::said(ms, now_ms());
    let mut c = w.chars();
    c.next().map_or_else(String::new, |f| {
        if w.contains("day at") && !w.starts_with("Tod") { w.clone() } else { f.to_lowercase().chain(c).collect() }
    })
}

fn plan(app: &App, agent: &str, name: &str, v: &Value, l: &Look) -> El {
    let logo = crate::logos::of(agent, &l.t).unwrap_or((&icons::CREW, l.t.mut_));
    let account = s(v, "account");
    let all = app.got("accounts").as_array().and_then(|x| x.iter().find(|x| s(x, "agent") == agent));
    let mine = all.and_then(|x| x.get("accounts")).and_then(Value::as_array);
    let label = mine
        .filter(|x| x.len() > 1)
        .and_then(|x| x.iter().find(|x| s(x, "id") == account))
        .map_or_else(String::new, |x| s(x, "label").to_owned());
    let mut head =
        row().gap(8.0).center_y().child(ic(logo.0, 20.0, logo.1)).child(text(name.to_owned()).font(theme::row_b()).color(l.t.ink).nowrap());
    if !label.is_empty() {
        head = head.child(note(&label, l));
    }
    if !s(v, "plan").is_empty() {
        head = head.child(note(s(v, "plan"), l));
    }
    let mut c = col().key(format!("plan-{agent}-{account}")).w_full().gap(8.0).py(8.0).child(head);
    for w in v.get("windows").and_then(Value::as_array).into_iter().flatten() {
        c = c.child(window(w, l));
    }
    let tasks: Vec<&Value> = v.pointer("/where/tasks").and_then(Value::as_array).into_iter().flatten().collect();
    if !tasks.is_empty() {
        c = c.child(col().key("went").w_full().children(super::desk::few(
            app,
            &format!("went-{agent}-{account}"),
            tasks.into_iter().map(|x| went(x, l)).collect(),
            3,
            l,
        )));
    }
    for x in v.get("notices").and_then(Value::as_array).into_iter().flatten() {
        let (id, a, b) = (s(x, "window").to_owned(), agent.to_owned(), account.to_owned());
        let what = match s(x, "kind") {
            "new" => "A new limit was added to this plan".to_owned(),
            "gone" => "One of this plan's limits is gone".to_owned(),
            "reset" => "Its reset moved".to_owned(),
            _ => "One of this plan's limits changed its length".to_owned(),
        };
        c = c.child(said(&format!("n-{id}"), &what, l.t.mut_, "Hide", l, move |s: &mut App| {
            let k = format!("plan-{a}");
            s.act("budget.dismissNotice", json!({ "agent": a, "account": b, "window": id }), "", &[&k]);
        }));
    }
    if let Some(d) = v.get("drain").filter(|d| d.is_object()) {
        let (id, a, b) = (s(d, "id").to_owned(), agent.to_owned(), account.to_owned());
        let x = d.get("ratio").and_then(Value::as_f64).unwrap_or(0.0);
        c = c.child(said(
            "drain",
            &format!("The last two hours took {x:.1} times what the same work usually takes"),
            l.t.ask,
            "Hide",
            l,
            move |s: &mut App| {
                let k = format!("plan-{a}");
                s.act("budget.dismissDrain", json!({ "agent": a, "account": b, "window": id }), "", &[&k]);
            },
        ));
    }
    if let Some(j) = v.get("burnJump").filter(|d| d.is_object()) {
        let (from, a, n) = (s(j, "from").to_owned(), agent.to_owned(), name.to_owned());
        let x = j.get("ratio").and_then(Value::as_f64).unwrap_or(0.0);
        let says = format!("Version {} takes {x:.1} times the plan {from} did", s(j, "to"));
        c = c.child(said("burn", &says, l.t.ask, &format!("Go back to {from}"), l, move |s: &mut App| {
            let (a, from) = (a.clone(), from.clone());
            let note = "It's installed again the way it was. Updating it in Agents brings the newest back.";
            s.sure(&format!("Install {n} {from}?"), note, "Install", move |s| {
                s.act("accounts.upgrade", json!({ "agent": a, "version": from }), "Installed", &["accounts", "agents"]);
            });
        }));
    }
    if let Some(n) = v.pointer("/banked/count").and_then(Value::as_i64).filter(|n| *n > 0) {
        c = c.child(note(&format!("{n} saved {} you can use in {name}", if n == 1 { "reset" } else { "resets" }), l));
    }
    if let Some(n) = v.pointer("/overage/runs").and_then(Value::as_i64).filter(|n| *n > 0) {
        c = c.child(super::warned("past", format!("{n} {} billed past the plan this week", if n == 1 { "run" } else { "runs" }), l));
    }
    c
}

/// What the same model takes a turn on each of your accounts, once each has enough turns to say.
fn compare(app: &App, agent: &str, name: &str, l: &Look) -> Option<El> {
    let list = app.got(&format!("turns-{agent}")).as_array().filter(|x| !x.is_empty())?;
    let all = app.got("accounts").as_array().and_then(|x| x.iter().find(|x| s(x, "agent") == agent));
    let label = |id: &str| {
        let mine = all.and_then(|x| x.get("accounts")).and_then(Value::as_array);
        mine.and_then(|x| x.iter().find(|x| s(x, "id") == id)).map_or_else(|| "Your first account".to_owned(), |x| s(x, "label").to_owned())
    };
    let mut c = col().key(format!("turns-{agent}")).w_full().gap(4.0).py(8.0);
    let mut report = vec![format!("{name}: the middle finished turn of the last 7 days, by account")];
    for x in list {
        let model = if s(x, "model").is_empty() { "Its own choice".to_owned() } else { app.named(agent, s(x, "model")).1 };
        let of: Vec<&Value> = x.get("accounts").and_then(Value::as_array).into_iter().flatten().collect();
        let n = |a: &Value, k: &str| a.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        let by = |a: &&&Value, b: &&&Value| n(a, "output").total_cmp(&n(b, "output"));
        let (Some(hi), Some(lo)) = (of.iter().max_by(by), of.iter().min_by(by)) else { continue };
        let times = if n(lo, "output") > 0.0 { n(hi, "output") / n(lo, "output") } else { 0.0 };
        let says = if times < 1.2 {
            format!("{model} takes about the same on each account")
        } else {
            format!("{model} writes {times:.1} times as much a turn on {} as on {}", label(s(hi, "account")), label(s(lo, "account")))
        };
        c = c.child(text(says.clone()).font(theme::row()).color(l.t.ink).wrap().w_full());
        report.extend([String::new(), says]);
        for a in &of {
            let cache = a.get("cache").and_then(Value::as_f64).map_or_else(String::new, |x| format!(", {} from its cache", pct(x)));
            let row = format!(
                "{}: {} out, {} in{cache}, {}",
                label(s(a, "account")),
                short(n(a, "output")),
                short(n(a, "input")),
                count(n(a, "turns"), "turn")
            );
            c = c.child(note(&row, l));
            report.push(row);
        }
    }
    let words = report.join("\n");
    Some(
        c.child(
            act("copy-turns", "Copy this", l)
                .ml(-8.0)
                .self_start()
                .on_press(move |s: &mut App, tx: &mut rune::Tx| s.copied(words.clone(), "it", tx)),
        ),
    )
}

/// One task and how much of the window it took.
fn went(x: &Value, l: &Look) -> El {
    let (id, title) = (s(x, "id").to_owned(), s(x, "title").to_owned());
    let used = format!("{} of it", pct(x.get("used").and_then(Value::as_f64).unwrap_or(0.0)));
    row()
        .key(id.clone())
        .role("button")
        .label(format!("{title}, {used}"))
        .focusable(true)
        .h(l.tall(28.0))
        .px(8.0)
        .mx(-8.0)
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .my(1.0)
        .hover_fill(l.t.up)
        .child(text(title).font(theme::row()).color(l.t.mut_).truncate().grow(1.0).min_w(0.0))
        .child(note(&used, l))
        .on_press(move |s: &mut App| s.go(crate::state::Page::Task(id.clone())))
}

fn said(key: &str, what: &str, c: rune::Color, go: &str, l: &Look, does: impl Fn(&mut App) + 'static) -> El {
    row()
        .key(key.to_owned())
        .w_full()
        .gap(8.0)
        .center_y()
        .children((c == l.t.ask).then(|| ic(&crate::icons::ALERT, 16.0, c)))
        .child(text(what.to_owned()).font(theme::row()).color(if c == l.t.ask { l.t.ink } else { c }).wrap().shrink().min_w(0.0))
        .child(act("go", go, l).on_press(does))
}

fn window(w: &Value, l: &Look) -> El {
    let used = w.get("used").and_then(Value::as_f64).unwrap_or(0.0);
    let ms = |k: &str| w.get(k).and_then(Value::as_i64);
    let now = now_ms();
    let when = match (ms("hitAt").filter(|t| *t > now), ms("resetsAt").filter(|t| *t > now)) {
        (_, Some(r)) if used >= 0.995 => format!("Back {}", at(r)),
        (Some(h), _) => format!("Runs out {} at this pace", at(h)),
        (_, Some(r)) => format!("Resets {}", at(r)),
        _ => String::new(),
    };
    let soon = when.starts_with("Runs out") || used >= 0.995;
    #[expect(clippy::cast_possible_truncation, reason = "a part of one")]
    let bar = meter(used as f32, l).grow(1.0).min_w(60.0);
    let name = text(s(w, "label").to_owned()).font(theme::row()).color(l.t.ink).truncate();
    let word = note(&when, l).color(if soon { l.t.ask } else { l.t.mut_ });
    let share = text(pct(used)).font(theme::row()).color(l.t.ink).nowrap();
    let r = row().key(format!("w-{}", s(w, "id"))).w_full().gap(12.0).center_y();
    if l.width - l.side < 1000.0 {
        return col()
            .key(format!("w-{}", s(w, "id")))
            .w_full()
            .gap(4.0)
            .child(row().w_full().child(name.grow(1.0)).child(word))
            .child(r.child(bar).child(row().w(42.0).justify_end().child(share)));
    }
    r.child(name.w(120.0).shrink_by(0.0))
        .child(bar)
        .child(row().w(42.0).justify_end().shrink_by(0.0).child(share))
        .child(word.w(230.0).shrink_by(0.0))
}

fn pct(x: f64) -> String {
    let p = x * 100.0;
    if p > 0.0 && p < 1.0 { "<1%".to_owned() } else { format!("{p:.0}%") }
}

/// Where work that starts by itself waits for the next reset.
fn stops(app: &App, l: &Look) -> El {
    let spec = app.got("stops").pointer("/0/spec").unwrap_or(&Value::Null);
    let now = |k: &str, or: &'static str| spec.get(k).and_then(Value::as_str).unwrap_or(or).to_owned();
    let some = |first: &[(&str, &str)]| -> Vec<(String, String)> {
        let rest = [("off", "Never"), ("50", "At 50%"), ("75", "At 75%"), ("90", "At 90%")];
        first.iter().chain(rest.iter()).map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect()
    };
    let to = |k: &'static str| move |s: &mut App, v: &str| s.act("budget.setStop", json!({ "key": k, "value": v }), "", &["stops"]);
    let mut rows = vec![super::settings::setting(
        "stop",
        "Every agent",
        "Check-ins, triggers and goals wait for the reset once a plan is this far gone. What you send always runs",
        chooses("stop", some(&[]), &now("stopAt", "off"), l, to("autoStop")),
        l,
    )];
    for (id, key) in STOPS {
        let Some(a) = app.agents.iter().find(|a| a.id == id) else { continue };
        let list = some(&[("same", "Like the rest")]);
        rows.push(super::settings::setting(id, &a.name, "", chooses(&format!("stop-{id}"), list, &now(id, "same"), l, to(key)), l));
    }
    part("Automations stop", Vec::new(), rows, l)
}

/// 1234567 as "1.2M".
pub fn short(n: f64) -> String {
    for (at, name) in [(1e9, "B"), (1e6, "M"), (1e3, "k")] {
        if n >= at {
            let x = n / at;
            return if x >= 100.0 { format!("{x:.0}{name}") } else { format!("{x:.1}{name}") };
        }
    }
    format!("{n:.0}")
}

/// 1234.5 as "$1,234.50"; a guess at list price says so.
pub fn money(n: f64, about: bool) -> String {
    let whole = n.trunc();
    let mut digits = format!("{whole:.0}");
    let mut at = digits.len();
    while at > 3 {
        at -= 3;
        digits.insert(at, ',');
    }
    let cents = if n >= 1000.0 { String::new() } else { format!("{:.2}", n - whole).trim_start_matches('0').to_owned() };
    format!("{}${digits}{cents}", if about { "about " } else { "" })
}

/// 453545 ms as "7m 33s".
fn took(ms: f64) -> String {
    #[expect(clippy::cast_possible_truncation, reason = "milliseconds of a turn")]
    let sec = (ms / 1000.0) as i64;
    match (sec / 3600, sec % 3600 / 60, sec % 60) {
        (0, 0, x) => format!("{x}s"),
        (0, m, x) => format!("{m}m {x}s"),
        (h, m, _) => format!("{h}h {m}m"),
    }
}

fn spent(app: &App, l: &Look) -> El {
    let spans = [("7", "7 days"), ("30", "30 days"), ("90", "90 days")].map(|(a, b)| (a.to_owned(), b.to_owned()));
    let pick = segments("span", &spans, &app.span.to_string(), l, |s: &mut App, v: &str| {
        s.span = v.parse().unwrap_or(7);
        s.ask_spent();
    });
    // beside its title on a small phone it would run off the page
    let (pick, under) = if l.width < 360.0 { (None, Some(pick)) } else { (Some(pick), None) };
    let whole = |rows: Vec<El>| part("What it went on", pick.into_iter().collect(), under.into_iter().chain(rows).collect(), l);
    let u = app.got("spent");
    let n = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    if let Some(say) = app.unread("spent") {
        return whole(vec![super::desk::unread(app, "spent", &say, l)]);
    }
    if n(u, "turns") < 1.0 {
        return whole(vec![quiet("Nothing ran in this time.", l)]);
    }
    let about = u.get("costEstimated") == Some(&Value::Bool(true));
    let priced = n(u, "priced") > 0.0;
    let mut nums = row().w_full().flex_wrap().gap(32.0).py(12.0);
    let mut put = |v: String, k: &str| {
        let c = col().key(k.to_owned()).child(text(v).font(NUMBER).color(l.t.ink).nowrap()).child(note(k, l));
        nums = std::mem::replace(&mut nums, el()).child(c);
    };
    if priced {
        put(money(n(u, "spend"), about), "at API prices");
    }
    put(short(n(u, "turns")), "turns");
    put(short(n(u, "sessions")), "tasks");
    put(short(n(u, "tokens")), "tokens");
    if let Some(w) = u.get("worked").and_then(Value::as_f64) {
        put(format!("{w:.0}%"), "worked the first time");
    }
    let mut lines = vec![nums, days(u, priced, l)];
    for (title, key) in [("By project", "projects"), ("By agent and model", "runners")] {
        let list: Vec<Value> =
            u.get(key).and_then(Value::as_array).into_iter().flatten().filter(|x| n(x, "turns") > 0.0).cloned().collect();
        let mut list = if key == "projects" { by_project(list) } else { list };
        let by = if priced { "cost" } else { "turns" };
        list.sort_by(|a, b| n(b, by).total_cmp(&n(a, by)));
        let most = list.iter().map(|x| n(x, by)).fold(0.0, f64::max);
        let c = col().key(key).w_full().mt(20.0).child(text(title).font(theme::small_b()).color(l.t.mut_).mb(4.0));
        let mut rows = Vec::new();
        for x in &list {
            let name = if key == "projects" { s(x, "name").to_owned() } else { runner(app, x) };
            let mut says = vec![count(n(x, "turns"), "turn"), format!("{} tokens", short(n(x, "tokens")))];
            // what there is room for; the rest is in the numbers above
            let roomy = l.width - l.side > 960.0;
            if let Some(w) = x.get("worked").and_then(Value::as_f64).filter(|_| roomy) {
                says.push(format!("{w:.0}% worked"));
            }
            if let Some(m) = x.get("avgMs").and_then(Value::as_f64).filter(|_| roomy) {
                says.push(format!("{} each", took(m)));
            }
            let sum =
                if n(x, "priced") > 0.0 { money(n(x, "cost"), x.get("costEstimated") == Some(&Value::Bool(true))) } else { String::new() };
            rows.push(share(&name, &says.join(", "), &sum, if most > 0.0 { n(x, by) / most } else { 0.0 }, l));
        }
        lines.push(c.children(super::desk::few(app, key, rows, 6, l)));
    }
    whole(lines)
}

/// A task's worktree is its project's; a task without one worked in a folder of its own.
fn project_of(key: &str, name: &str) -> String {
    if key.contains("/.wisp/scratch/") {
        return "No project".to_owned();
    }
    let id = |x: &str| x.len() == 32 && x.bytes().all(|b| b.is_ascii_hexdigit());
    // a folder a task was given for itself
    if id(name) {
        return "No project".to_owned();
    }
    match name.rsplit_once('-') {
        Some((p, x)) if key.contains("/worktrees/") && id(x) => p.to_owned(),
        _ => name.to_owned(),
    }
}

/// One line a project, its worktrees' work taken together.
fn by_project(list: Vec<Value>) -> Vec<Value> {
    let mut out: Vec<Value> = Vec::new();
    let n = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    for mut x in list {
        let name = project_of(s(&x, "key"), s(&x, "name"));
        let Some(o) = out.iter_mut().find(|o| s(o, "name") == name) else {
            x["name"] = json!(name);
            out.push(x);
            continue;
        };
        let (a, b) = (n(o, "turns"), n(&x, "turns"));
        for k in ["worked", "avgMs"] {
            o[k] = match (o.get(k).and_then(Value::as_f64), x.get(k).and_then(Value::as_f64)) {
                (Some(p), Some(q)) => json!((p * a + q * b) / (a + b).max(1.0)),
                (p, q) => json!(p.or(q)),
            };
        }
        for k in ["cost", "turns", "tokens", "priced"] {
            o[k] = json!(n(o, k) + n(&x, k));
        }
        if x.get("costEstimated") == Some(&Value::Bool(true)) {
            o["costEstimated"] = json!(true);
        }
    }
    out
}

fn count(n: f64, what: &str) -> String {
    format!("{} {what}{}", short(n), if (n - 1.0).abs() < 0.5 { "" } else { "s" })
}

fn runner(app: &App, x: &Value) -> String {
    let (agent, model) = (s(x, "agent"), s(x, "name"));
    let a = app.agents.iter().find(|a| a.id == agent);
    let name = a.map_or_else(|| agent.to_owned(), |a| a.name.clone());
    if model.is_empty() {
        return format!("{name}, its own choice");
    }
    let m = a.and_then(|a| a.models.iter().find(|m| m.0 == model)).map_or_else(|| model.to_owned(), |m| m.1.clone());
    format!("{name}, {m}")
}

fn share(name: &str, under: &str, sum: &str, part: f64, l: &Look) -> El {
    #[expect(clippy::cast_possible_truncation, reason = "a part of one")]
    let w = (part as f32).clamp(0.004, 1.0);
    col()
        .key(name.to_owned())
        .w_full()
        .py(8.0)
        .gap(6.0)
        .child(
            row()
                .w_full()
                .gap(12.0)
                .center_y()
                .child(text(name.to_owned()).font(theme::row_b()).color(l.t.ink).truncate().shrink().min_w(80.0))
                .child(note(under, l).grow(1.0).min_w(0.0).truncate())
                .child(text(sum.to_owned()).font(theme::row()).color(l.t.ink).nowrap()),
        )
        .child(el().w_full().h(3.0).radius(1.5).fill(l.t.up).child(el().w_frac(w).h(3.0).radius(1.5).fill(l.t.mut_)))
}

/// A bar a day; the day and what it took on pointing at it.
fn days(u: &Value, priced: bool, l: &Look) -> El {
    let list: Vec<&Value> = u.get("daily").and_then(Value::as_array).into_iter().flatten().collect();
    let by = if priced { "cost" } else { "turns" };
    let n = |v: &Value, k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
    let most = list.iter().map(|x| n(x, by)).fold(0.0, f64::max).max(0.0001);
    let gap = if list.len() > 40 { 1.0 } else { 4.0 };
    let mut r = row().key("days").w_full().h(96.0).gap(gap).items_end().mt(6.0);
    let tag = |v: &Value| s(v, "date").get(5..).map_or_else(String::new, |d| d.replace('-', "/"));
    for x in &list {
        #[expect(clippy::cast_possible_truncation, reason = "a height in points")]
        let h = (n(x, by) / most * 90.0) as f32;
        let tip = format!(
            "{}: {}{}",
            tag(x),
            if priced { format!("{}, ", money(n(x, "cost"), x.get("cost_estimated") == Some(&Value::Bool(true)))) } else { String::new() },
            count(n(x, "turns"), "turn")
        );
        r = r.child(
            col()
                .key(s(x, "date").to_owned())
                .grow(1.0)
                .flex_basis(0.0)
                .h_full()
                .justify_end()
                .help(tip)
                .child(el().w_full().h(h.max(2.0)).radius(2.0).fill(if h > 0.0 { l.t.run } else { l.t.line }).hover_fill(l.t.ink)),
        );
    }
    let ends = match (list.first(), list.last()) {
        (Some(a), Some(b)) => row().w_full().justify_between().child(note(&tag(a), l)).child(note(&tag(b), l)),
        _ => row(),
    };
    col().w_full().gap(6.0).child(r).child(ends)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{by_project, money, pct, short, took};

    #[test]
    fn a_projects_worktrees_are_one_line() {
        let row = |k: &str, cost: f64, turns: i64, worked: Option<f64>| json!({ "key": k, "name": k.rsplit('/').next().unwrap(), "cost": cost, "turns": turns, "worked": worked });
        let id = "01a28a7d67667c4aa5de22d5e362c28b";
        let out = by_project(vec![
            row(&format!("/h/.wisp/worktrees/wisp-{id}"), 2.0, 1, Some(100.0)),
            row("/h/wisp", 1.0, 3, Some(60.0)),
            row(&format!("/h/.wisp/scratch/{id}"), 5.0, 1, None),
            row("/h/my-app", 1.0, 1, None),
        ]);
        let names: Vec<_> = out.iter().map(|x| x["name"].as_str().unwrap()).collect();
        assert_eq!(names, ["wisp", "No project", "my-app"]);
        assert_eq!((out[0]["cost"].as_f64(), out[0]["turns"].as_f64(), out[0]["worked"].as_f64()), (Some(3.0), Some(4.0), Some(70.0)));
    }

    #[test]
    fn numbers_read_at_a_glance() {
        assert_eq!([short(999.0), short(1500.0), short(5_310_680_347.0), short(123_400_000.0)], ["999", "1.5k", "5.3B", "123M"]);
        assert_eq!(
            [money(0.5, false), money(12.345, true), money(2346.56, false), money(1_234_567.0, false)],
            ["$0.50", "about $12.35", "$2,346", "$1,234,567"]
        );
        assert_eq!([pct(0.004), pct(0.0), pct(0.51)], ["<1%", "0%", "51%"]);
        assert_eq!([took(59_000.0), took(453_545.0), took(7_260_000.0)], ["59s", "7m 33s", "2h 1m"]);
    }
}
