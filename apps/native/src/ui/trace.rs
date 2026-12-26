//! A workflow's run from the inside: what happened in words, then each step on the run's own time. A step opens to what
//! it was asked, what it read and what it gave, and the run can go again from there.

use rune::{El, col, el, row, text};
use serde_json::Value;
use wisp_view::model::s;

use super::{Look, button, header, ic, icon_button, words};
use crate::icons;
use crate::review::took;
use crate::state::{App, Page, now_ms};
use crate::theme;
use crate::trace::{bar, brief, node, reads, slow};

/// The longest text a step shows of what it was asked or gave.
const LONG: usize = 1200;

fn list<'a>(v: Option<&'a Value>, k: &str) -> Vec<&'a Value> {
    v.and_then(|v| v.get(k)).and_then(Value::as_array).into_iter().flatten().collect()
}

pub fn view(app: &App, task: &str, run: &str, l: &Look) -> El {
    let back = task.to_owned();
    let head = row().w_full().pl(12.0 + l.inset()).center_y().children(
        (!l.phone)
            .then(|| icon_button("back", &icons::BACK, "Back to the task", l).on_press(move |s: &mut App| s.go(Page::Task(back.clone())))),
    );
    let head = head.child(header(None, None, Vec::new(), &l.led()).shrink());
    let inner = inside(app, task, run, l).w_full().max_w(860.0).px(if l.phone { 16.0 } else { 32.0 }).pt(12.0).pb(40.0);
    col().w_full().h_full().child(head).child(
        col()
            .key("trace")
            .grow(1.0)
            .min_h(0.0)
            .w_full()
            .scroll(rune::ScrollSpec::default())
            .child(row().w_full().justify_center().child(inner)),
    )
}

/// The steps in a sentence by the names you gave them, not their ids.
fn titled(x: &str, named: &[(String, String)]) -> String {
    let edge = |c: Option<char>| c.is_none_or(|c| !c.is_alphanumeric() && c != '-' && c != '_' && c != '[');
    let mut out = x.to_owned();
    for (id, name) in named {
        for k in [id.to_owned(), node(id)] {
            let Some(at) = out.find(&k) else { continue };
            if edge(out[..at].chars().next_back()) && edge(out[at + k.len()..].chars().next()) {
                out.replace_range(at..at + k.len(), name);
                break;
            }
        }
    }
    out
}

fn inside(app: &App, task: &str, run: &str, l: &Look) -> El {
    let t = &app.trace;
    let name = app.run_row(task, run).map_or("This run", super::runs::run_name).to_owned();
    let back = task.to_owned();
    let up = l.phone.then(|| {
        super::desk::act("back", "Back to the task", l).ml(-8.0).self_start().on_press(move |s: &mut App| s.go(Page::Task(back.clone())))
    });
    let c = col().children(up).child(words("title", format!("How {name} went"), theme::title(), l.t.ink));
    let (Some(why), Some(steps), Some(time)) = (&t.why, &t.steps, &t.time) else {
        return c.child(if t.bad.is_empty() {
            words("wait", "One moment", theme::body(), l.t.mut_).mt(8.0)
        } else {
            super::warned("wait", t.bad.clone(), l).mt(8.0)
        });
    };
    let named: Vec<(String, String)> =
        list(app.run_row(task, run), "steps").into_iter().map(|x| (s(x, "id").to_owned(), super::runs::step_name(x))).collect();
    let mut says: Vec<String> = Vec::new();
    for k in ["summary", "warnings"] {
        says.extend(list(Some(why), k).into_iter().filter_map(Value::as_str).map(str::to_owned));
    }
    if says.iter().any(|x| x.starts_with("it was stopped")) {
        says.retain(|x| !x.starts_with("skipped: "));
    }
    says.extend(slow(time));
    let says = says.iter().map(|x| x.replace("every step ended done", "every step went well"));
    let says: Vec<String> = says.collect();
    let says = says.iter().map(|x| crate::settings::capital(&crate::plain::plain(&titled(x, &named))));
    let mut c =
        c.child(col().w_full().mt(8.0).gap(4.0).children(says.map(|x| text(x).font(theme::body()).color(l.t.mut_).wrap().w_full())));
    let live = s(time, "state") == "running";
    if !live {
        c = c.child(
            row().mt(16.0).child(
                button("ask-run", "Ask an agent about it", false, l)
                    .help("A new task reads this run and proposes a fix. It changes nothing by itself.")
                    .on_press(|s: &mut App| s.ask_about_run()),
            ),
        );
    }
    let all = list(Some(steps), "steps");
    let whys = list(Some(why), "steps");
    let mut rows = col().w_full().mt(24.0).child(
        text("A thin line is waiting, a bar is working. The brightest ones made the run as long as it was.")
            .key("legend")
            .font(theme::small())
            .color(l.t.mut_)
            .wrap()
            .w_full()
            .pb(8.0),
    );
    for x in list(Some(time), "steps") {
        let id = s(x, "id");
        let of = |l: &[&Value]| l.iter().find(|y| s(y, "node") == id).map_or(Value::Null, |y| (*y).clone());
        let name = named.iter().find(|n| n.0 == id).map_or_else(|| node(id), |n| n.1.clone());
        rows = rows.child(step(app, (run, x, time), &name, &of(&all), &of(&whys), live, l));
    }
    c.child(rows)
}

fn step(app: &App, (run, x, time): (&str, &Value, &Value), title: &str, all: &Value, why: &Value, live: bool, l: &Look) -> El {
    let id = s(x, "id");
    let fold = (format!("trace-{run}-{id}"), 0);
    let open = app.opened.contains(&fold);
    let (at, wait, work) = bar(time, x, now_ms());
    let state = s(x, "state");
    let ran = x.get("startedAt").is_some_and(|v| !v.is_null());
    let c = match state {
        "failed" => l.t.bad,
        "running" => l.t.run,
        _ if x.get("critical") == Some(&Value::Bool(true)) => l.t.ink,
        _ => l.t.mut_,
    };
    let ms = |k: &str| x.get(k).and_then(Value::as_i64).unwrap_or(0);
    let end = match state {
        _ if ran && ms("waitMs") + ms("workMs") < 1000 => "Under 1s".to_owned(),
        _ if ran => took(ms("waitMs") + ms("workMs")),
        "skipped" => "Skipped".to_owned(),
        _ => "Not yet".to_owned(),
    };
    let part = |of: f32| el().flex_basis(0.0).grow(of).min_w(0.0);
    let mut track = row().grow(1.0).min_w(60.0).h(8.0).center_y().child(part(at));
    if ran {
        track = track.child(part(wait).h(2.0).fill(l.t.mut_.alpha(0.35))).child(part(work).min_w(4.0).h_full().radius(3.0).fill(c));
    }
    let track = track.child(part(1.0 - at - wait - work));
    let name = text(title.to_owned()).font(theme::row_b()).color(l.t.ink).truncate();
    let heard = format!("{title}, {end}");
    let end = text(end).font(theme::small()).color(if state == "failed" { l.t.bad } else { l.t.mut_ }).w(64.0).shrink_by(0.0).truncate();
    let chev = ic(&icons::CHEV, 12.0, l.t.mut_).rotate(if open { std::f32::consts::FRAC_PI_2 } else { 0.0 });
    let line = row().w_full().gap(12.0).center_y();
    // on a phone the bar is under the name, which has the whole line
    let line = if l.phone {
        let top = line.child(name.grow(1.0).min_w(0.0)).child(end).child(chev);
        col().w_full().gap(8.0).py(8.0).child(top).child(row().w_full().child(track))
    } else {
        line.h(40.0).child(name.w(190.0).shrink_by(0.0)).child(track).child(end).child(chev)
    };
    let head =
        line.key("open").role("button").label(heard).expanded(open).focusable(true).on_press(move |s: &mut App| s.toggle_open(&fold));
    let box_ = col().key(format!("step-{id}")).mx(-12.0).px(12.0).radius(theme::round(8.0)).child(head);
    if open { box_.fill(l.t.up).child(facts(all, why, live, l)) } else { box_.hover_fill(l.t.up) }
}

fn facts(x: &Value, why: &Value, live: bool, l: &Look) -> El {
    let reasons: Vec<String> = list(Some(why), "reasons")
        .into_iter()
        .filter_map(Value::as_str)
        .filter(|w| !w.starts_with("its output came from") && !w.ends_with(" allowed"))
        .map(crate::plain::plain)
        .collect();
    let mut c = col().w_full().pt(2.0).pb(12.0).gap(12.0);
    let part = |name: &str, body: String, code: bool| {
        let body = if body.chars().count() > LONG { format!("{}…", body.chars().take(LONG).collect::<String>()) } else { body };
        col().w_full().gap(4.0).child(text(name.to_owned()).font(theme::small_b()).color(l.t.mut_)).child(
            text(body)
                .key(name.to_owned())
                .font(if code { theme::CODE } else { theme::row() })
                .color(l.t.ink)
                .wrap()
                .w_full()
                .selectable(true),
        )
    };
    if !reasons.is_empty() {
        c = c.child(part("Why", crate::settings::capital(&reasons.join(". ")), false));
    }
    let tries = list(Some(x), "tries");
    if let Some(p) = tries.iter().rev().map(|t| s(t, "prompt")).find(|p| !p.is_empty()) {
        c = c.child(part("What it was asked", p.trim().to_owned(), false));
    }
    let read = reads(x);
    if !read.is_empty() {
        c = c.child(part("What it read", read.join("\n"), true));
    }
    if x.get("output").is_some_and(|v| !v.is_null()) {
        c = c.child(part(
            "What it gave",
            brief(&x["output"]),
            !matches!(x["output"], Value::String(_)) && x["output"].get("text").is_none(),
        ));
    }
    let used: Vec<String> = list(Some(x), "readBy")
        .into_iter()
        .map(|r| format!("{} read {}: {}", node(s(r, "node")), s(r, "path"), brief(&r["got"])))
        .collect();
    if !used.is_empty() {
        c = c.child(part("Who used it", used.join("\n"), true));
    }
    let mut bits = Vec::new();
    if let Some(n) = x.get("attempts").and_then(Value::as_u64).filter(|n| *n > 1) {
        bits.push(format!("{n} tries"));
    }
    if let Some(d) = x.get("cost").and_then(Value::as_f64).filter(|d| *d > 0.0) {
        bits.push(if d < 0.005 { "less than a cent".to_owned() } else { format!("${d:.2}") });
    }
    if !bits.is_empty() {
        c = c.child(text(crate::settings::capital(&bits.join(", "))).font(theme::small()).color(l.t.mut_));
    }
    let (from, task) = (s(x, "node").to_owned(), s(x, "task").to_owned());
    let mut acts = row().gap(8.0).mt(2.0).ml(-12.0);
    if !live {
        acts = acts.child(
            button("from", "Run again from here", false, l)
                .help("A new run from this step on. The steps before it keep what they gave.")
                .on_press(move |s: &mut App| s.run_from(&from)),
        );
    }
    if !task.is_empty() {
        acts = acts.child(button("task", "Open its task", false, l).on_press(move |s: &mut App| s.go(Page::Task(task.clone()))));
    }
    c.child(acts)
}

#[cfg(test)]
mod tests {
    use super::titled;

    #[test]
    fn a_sentence_names_the_steps_as_you_did() {
        let named = [("sum".to_owned(), "Say which is best".to_owned()), ("try[way=fast]".to_owned(), "Try it: fast".to_owned())];
        assert_eq!(titled("it was stopped: sum (never ran)", &named), "it was stopped: Say which is best (never ran)");
        assert_eq!(titled("a summary", &named), "a summary");
        assert_eq!(titled("try, fast waited 2m", &named), "Try it: fast waited 2m");
    }
}
