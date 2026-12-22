//! The places you go looking for something: For later, Settled, and what is scheduled.

use rune::{El, col, el, row, text};
use serde_json::{Value, json};
use wisp_view::model::s;
use wisp_view::sections::{Section, later as due};

use super::home::first_line;
use super::{Look, button, column, header, when, words};
use crate::clock::said;
use crate::link::For;
use crate::state::{App, Page, now_ms};
use crate::theme;

/// How many settled tasks one page holds.
const SETTLED: usize = 200;

#[must_use]
pub fn page(key: &str, title: &str, sub: &str, rows: Vec<El>, l: &Look) -> El {
    let c = col()
        .w_full()
        .child(words("line", title, theme::TITLE, l.t.ink))
        .child(words("sub", sub, theme::BODY, l.t.mut_).mt(4.0).mb(18.0))
        .children(rows);
    col().w_full().h_full().child(header(None, None, Vec::new(), l)).child(column(key, c, l))
}

/// A line with a way back at its end.
fn put_away(id: &str, title: &str, under: &str, back: &str, time: Option<El>, l: &Look) -> El {
    let (go, b) = (id.to_owned(), id.to_owned());
    let mut r = super::with_menu(row(), id)
        .key(format!("line-{id}"))
        .px(12.0)
        .py(9.0)
        .mx(-12.0)
        .gap(13.0)
        .center_y()
        .radius(10.0)
        .hover_fill(l.t.up)
        .child(
            col()
                .key("open")
                .role("button")
                .label(title.to_owned())
                .focusable(true)
                .grow(1.0)
                .min_w(0.0)
                .child(text(title.to_owned()).font(theme::ROW_B).color(l.t.ink).truncate())
                .child(text(under.to_owned()).font(theme::ROW).color(l.t.mut_).truncate())
                .on_press(move |s: &mut App| s.go(Page::Task(go.clone()))),
        )
        .child(button(&format!("back-{id}"), back, false, l).on_press(move |s: &mut App| s.bring_back(&b)));
    if let Some(t) = time {
        r = r.child(row().w(34.0).justify_end().child(t));
    }
    r
}

pub fn later(app: &App, l: &Look) -> El {
    let ids = app.list(Section::Later);
    let rows: Vec<El> = ids
        .iter()
        .filter_map(|id| {
            let t = app.task(id)?;
            let back = due(t)
                .iter()
                .filter(|x| x.get("remind") == Some(&Value::Bool(true)))
                .filter_map(|x| x.get("at").and_then(Value::as_i64))
                .min();
            let under = back.map_or_else(|| "Until you bring it back".to_owned(), |at| said(at, now_ms()));
            Some(put_away(id, s(t, "title"), &under, "Bring back", None, l))
        })
        .collect();
    let title = match rows.len() {
        0 => "Nothing for later".to_owned(),
        1 => "One task for later".to_owned(),
        n => format!("{} tasks for later", super::home::number(n)),
    };
    page("later", &title, "Each one comes back to Home by itself. If its agent needs you sooner, it comes back then.", rows, l)
}

pub fn settled(app: &App, l: &Look) -> El {
    // the archive's own come after, as they left sight long ago
    let ids: Vec<&String> = app.list(Section::Done).iter().chain(app.list(Section::Archived)).collect();
    let rows: Vec<El> = ids
        .iter()
        .take(SETTLED)
        .filter_map(|id| {
            let t = app.task(id)?;
            Some(put_away(id, s(t, "title"), &first_line(s(t, "preview")), "Reopen", Some(when(t, l)), l))
        })
        .collect();
    let mut sub = "Tasks move here when you settle them or their pull request merges. Search finds them too.".to_owned();
    if ids.len() > SETTLED {
        sub = format!("The latest {SETTLED} of {}. {sub}", ids.len());
    }
    page("settled", "Settled", &sub, rows, l)
}

/// One thing that will start by itself.
struct Soon {
    key: String,
    at: Option<i64>,
    title: String,
    under: String,
    to: Option<Page>,
    /// what stops it: a command and its arguments
    stop: Option<(&'static str, Value, String)>,
}

fn soon(app: &App) -> Vec<Soon> {
    let mut all: Vec<Soon> = app
        .plans
        .iter()
        .map(|p| {
            let words = p.pointer("/body/prompt").and_then(Value::as_str).unwrap_or_else(|| s(p, "text"));
            let title = if s(p, "title").is_empty() { first_line(words) } else { s(p, "title").to_owned() };
            Soon {
                key: s(p, "id").to_owned(),
                at: p.get("at").and_then(Value::as_i64),
                title,
                under: if s(p, "kind") == "reminder" { "A reminder" } else { "A new task" }.to_owned(),
                to: None,
                stop: Some(("later.cancelPlan", json!({ "id": s(p, "id") }), String::new())),
            }
        })
        .collect();
    for (id, t) in &app.tasks.rows {
        for x in due(t) {
            let item = s(x, "id").to_owned();
            let back = x.get("remind") == Some(&Value::Bool(true));
            let words = first_line(s(x, "text"));
            all.push(Soon {
                key: item.clone(),
                at: x.get("at").and_then(Value::as_i64),
                title: s(t, "title").to_owned(),
                under: if back {
                    "Comes back to Home".to_owned()
                } else if words.is_empty() {
                    "Carries on".to_owned()
                } else {
                    words
                },
                to: Some(Page::Task(id.clone())),
                stop: Some(("later.cancel", json!({ "sessionId": id, "item": item }), id.clone())),
            });
        }
    }
    for m in app.crew.iter().filter(|m| !s(m, "cron").is_empty()) {
        let off = m.get("paused") == Some(&Value::Bool(true));
        let every = crate::crew::cron_said(s(m, "cron"));
        all.push(Soon {
            key: s(m, "id").to_owned(),
            at: m.get("nextAt").and_then(Value::as_i64).filter(|_| !off),
            title: s(m, "name").to_owned(),
            under: if off { format!("{every}, paused") } else { every },
            to: Some(Page::Member(s(m, "id").to_owned())),
            stop: None,
        });
    }
    all.sort_by_key(|x| (x.at.is_none(), x.at));
    all
}

pub fn scheduled(app: &App, l: &Look) -> El {
    let all = soon(app);
    let title = match all.iter().filter(|x| x.at.is_some()).count() {
        0 => "Nothing is scheduled".to_owned(),
        1 => "One thing starts by itself".to_owned(),
        n => format!("{} things start by themselves", super::home::number(n)),
    };
    let rows = all.into_iter().map(|x| soon_line(x, l)).collect();
    page("scheduled", &title, "Prompts you sent for later, tasks that carry on, and the crew's own hours.", rows, l)
}

fn soon_line(x: Soon, l: &Look) -> El {
    let mut words = col()
        .key("open")
        .grow(1.0)
        .min_w(0.0)
        .child(text(x.title.clone()).font(theme::ROW_B).color(l.t.ink).truncate())
        .child(text(x.under).font(theme::ROW).color(l.t.mut_).truncate());
    if let Some(to) = x.to {
        words = words.role("button").label(x.title).focusable(true).on_press(move |s: &mut App| s.go(to.clone()));
    }
    let time = x.at.map_or_else(String::new, |at| said(at, now_ms()));
    let mut r = row()
        .key(format!("soon-{}", x.key))
        .px(12.0)
        .py(9.0)
        .mx(-12.0)
        .gap(13.0)
        .center_y()
        .radius(10.0)
        .hover_fill(l.t.up)
        .child(words)
        .child(text(time).font(theme::ROW).color(l.t.mut_).shrink_by(0.0));
    if let Some((cmd, args, task)) = x.stop {
        let key = x.key;
        r = r.child(button(&format!("stop-{key}"), "Cancel", false, l).on_press(move |s: &mut App| {
            let link = if task.is_empty() { s.link.clone() } else { s.on(&task).clone() };
            link.cmd(cmd, args.clone(), For::Said("Cancelled".to_owned()));
            s.plans.retain(|p| wisp_view::model::s(p, "id") != key);
        }));
    } else {
        r = r.child(el().w(1.0));
    }
    r
}
