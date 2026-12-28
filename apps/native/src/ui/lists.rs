//! The places you go looking for something: For later, Settled, and what is scheduled.

use rune::{El, col, el, row, text};
use serde_json::{Value, json};
use wisp_view::model::s;
use wisp_view::sections::{Section, later as due};

use super::home::first_line;
use super::{Look, column, header, when, words};
use crate::clock::said;
use crate::link::For;
use crate::state::{App, Page, now_ms};
use crate::theme;

/// How many settled tasks one page holds.
pub const SETTLED: usize = 200;

#[must_use]
pub fn page(key: &str, title: &str, sub: &str, rows: Vec<El>, l: &Look) -> El {
    let c = col()
        .w_full()
        .child(words("line", title, theme::title(), l.t.ink))
        .child(words("sub", sub, theme::body(), l.t.mut_).mt(4.0).mb(16.0))
        .children(rows);
    col().w_full().h_full().child(header(None, None, Vec::new(), l)).child(column(key, c, l))
}

/// A line with a way back at its end.
fn put_away(app: &App, id: &str, title: &str, under: &str, back: &str, time: Option<El>, l: &Look) -> El {
    let (go, b) = (id.to_owned(), id.to_owned());
    let r = super::with_menu(row(), id)
        .key(format!("line-{id}"))
        .px(12.0)
        .py(8.0)
        .mx(-12.0)
        .gap(12.0)
        .center_y()
        .radius(theme::round(8.0))
        .hover_group()
        .my(1.0)
        .hover_fill(l.t.up)
        .child(
            col()
                .key("open")
                .role("button")
                .label(format!("{title}. {under}"))
                .focusable(true)
                .grow(1.0)
                .min_w(0.0)
                .child(text(title.to_owned()).font(theme::row_b()).color(l.t.ink).truncate())
                .child(text(under.to_owned()).font(theme::row()).color(l.t.mut_).truncate())
                .on_press(move |s: &mut App| s.go(Page::Task(go.clone()))),
        );
    let back = super::desk::act(&format!("back-{id}"), back, l).on_press(move |s: &mut App| s.bring_back(&b));
    if l.finger {
        return super::slide::swiped(app, id, vec![super::slide::Act::Back], r.child(back.mr(-8.0)), 0.0, l);
    }
    // the same word on every line would outweigh their names: it comes where the time stood, on the line you point at
    let time = row().w_full().h(32.0).justify_end().center_y().children(time).group_opacity(1.0, 0.0);
    r.child(
        el().min_w(88.0)
            .h(32.0)
            .shrink_by(0.0)
            .child(time)
            .child(row().absolute(0.0, 0.0).w_full().justify_end().group_opacity(l.kept(), 1.0).child(back.mr(-8.0))),
    )
}

/// When it comes back by itself.
pub fn back(t: &Value) -> Option<i64> {
    let all = due(t);
    let at = |x: &Value| x.get("at").and_then(Value::as_i64);
    // it's back when it carries on by itself too, if that's sooner
    all.iter().any(|x| x.get("remind") == Some(&Value::Bool(true))).then(|| all.iter().filter_map(at).min()).flatten()
}

/// What's put away until a time, or until you want it: what was settled with a time to come back at waits here too, as it
/// does under Scheduled.
pub fn for_later(app: &App) -> Vec<&String> {
    app.list(Section::Later).iter().chain(&app.back_later).collect()
}

/// The settled ones with a time to come back at. It looks at every task, so it's asked when one changes, not as it's drawn.
pub fn settled_until(app: &App) -> Vec<String> {
    let ids: std::collections::HashSet<&String> = app.list(Section::Later).iter().collect();
    let all = app.tasks.rows.iter().filter(|(id, t)| s(t, "state") == "done" && back(t).is_some() && !ids.contains(id));
    all.map(|x| x.0.clone()).collect()
}

pub fn later(app: &App, l: &Look) -> El {
    let rows: Vec<El> = for_later(app)
        .into_iter()
        .filter_map(|id| {
            let t = app.task(id)?;
            let back = back(t);
            let under = back.map_or_else(|| "Until you bring it back".to_owned(), |at| said(at, now_ms()));
            Some(put_away(app, id, s(t, "title"), &under, "Bring back", None, l))
        })
        .collect();
    let title = match rows.len() {
        0 => "Nothing for later".to_owned(),
        1 => "One task for later".to_owned(),
        n => format!("{} tasks for later", super::home::number(n)),
    };
    page("later", &title, "Each one comes back to New task by itself. If its agent needs you sooner, it comes back then.", rows, l)
}

/// How many its page lists: the settled ones and the archive's.
pub fn settled_count(app: &App) -> usize {
    app.list(Section::Done).len() + app.list(Section::Archived).len()
}

pub fn settled(app: &App, l: &Look) -> El {
    // the archive's own come after, as they left sight long ago
    let mut ids: Vec<&String> = app.list(Section::Done).iter().chain(app.list(Section::Archived)).collect();
    ids.sort_by_key(|id| std::cmp::Reverse(app.task(id).map_or(0, wisp_view::model::updated)));
    let mut rows: Vec<El> = ids
        .iter()
        .take(app.settled_to)
        .filter_map(|id| {
            let t = app.task(id)?;
            Some(put_away(app, id, s(t, "title"), &first_line(s(t, "preview")), "Bring back", Some(when(t, l)), l))
        })
        .collect();
    let mut sub = "Tasks move here when you settle them or their pull request merges. Search finds them too.".to_owned();
    if ids.len() > app.settled_to {
        sub = format!("The latest {} of {}. {sub}", app.settled_to, ids.len());
        rows.push(super::desk::act("settled-more", "Show more", l).self_start().on_press(|s: &mut App| s.settled_to += SETTLED));
    }
    page("settled", "Settled", &sub, rows, l)
}

/// One thing that will start by itself.
pub struct Soon {
    key: String,
    pub at: Option<i64>,
    title: String,
    under: String,
    to: Option<Page>,
    /// what can be done to it: the task it's on ("" for a plan of its own) and its words
    own: Option<(String, String)>,
}

pub fn soon(app: &App) -> Vec<Soon> {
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
                under: if s(p, "kind") == "reminder" {
                    "A reminder".to_owned()
                } else if wisp_view::sections::truthy(p, "draft") {
                    "A draft. It waits until you start it".to_owned()
                } else if let Some(t) = p.pointer("/after/title").and_then(Value::as_str) {
                    format!("Starts once “{t}” is settled")
                } else {
                    "A new task".to_owned()
                },
                to: None,
                own: Some((String::new(), words.to_owned())),
            }
        })
        .collect();
    for (id, t) in &app.tasks.rows {
        let first = back(t);
        for x in due(t) {
            // it carries on before that, so it's back by then
            if x.get("remind") == Some(&Value::Bool(true)) && x.get("at").and_then(Value::as_i64) != first {
                continue;
            }
            let back = x.get("remind") == Some(&Value::Bool(true));
            let words = first_line(s(x, "text"));
            all.push(Soon {
                key: s(x, "id").to_owned(),
                at: x.get("at").and_then(Value::as_i64),
                title: s(t, "title").to_owned(),
                under: if back {
                    "Comes back to New task".to_owned()
                } else if words.is_empty() {
                    "Carries on".to_owned()
                } else {
                    words
                },
                to: Some(Page::Task(id.clone())),
                own: Some((id.clone(), if back { String::new() } else { s(x, "text").to_owned() })),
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
            own: None,
        });
    }
    all.sort_by_key(|x| (x.at.is_none(), x.at));
    all
}

impl App {
    /// Changes one thing that's coming up. The list is read again: a refusal leaves it as it was.
    fn soon_edit(&mut self, key: &str, task: &str, change: &Value) {
        let (mut args, cmd) = if task.is_empty() {
            (json!({ "id": key }), "later.editPlan")
        } else {
            (json!({ "sessionId": task, "item": key }), "later.edit")
        };
        for (k, v) in change.as_object().into_iter().flatten() {
            // a plan of its own holds a prompt, a task's holds the words it's sent
            args[if k == "text" && task.is_empty() { "prompt" } else { k.as_str() }] = v.clone();
        }
        self.say("Changing it".to_owned());
        self.on(task).cmd(
            cmd,
            args,
            For::Then(crate::link::Then::new(|a: &mut App, r| {
                match r {
                    Ok(_) => a.say("Changed".to_owned()),
                    Err(e) => a.say(e),
                }
                a.link.cmd("later.plans", json!({}), For::Plans);
            })),
        );
    }

    pub fn soon_menu(key: &str, task: &str, words: &str, timed: bool, tx: &mut rune::Tx) {
        use rune::{PopupItem, PopupMenu};
        let mut m = PopupMenu::new().item(PopupItem::new("when", if timed { "Another time…" } else { "Start it at a time…" }));
        if !words.is_empty() {
            m = m
                .item(PopupItem::new("words", "Change what it says…"))
                .item(PopupItem::new("now", if task.is_empty() { "Start it now" } else { "Send it now" }));
        }
        m = m.separator().item(PopupItem::new("stop", "Cancel it").destructive(true));
        let (key, task, words) = (key.to_owned(), task.to_owned(), words.to_owned());
        let at = format!("soon-m-{key}");
        tx.popup_menu(m, at.as_str(), move |a: &mut Self, picked, tx| {
            let (k, t) = (key.clone(), task.clone());
            match picked {
                Some("when") => a.ask_time("Another time", "Save", move |a, at| a.soon_edit(&k, &t, &json!({ "at": at })), tx),
                Some("words") => {
                    use crate::desk::{Kind, Sheet, field};
                    let sheet = Sheet::new("What it says", "Save", move |a, v| a.soon_edit(&k, &t, &v))
                        .with(field("text", "Prompt", Kind::Area).must().is(&words));
                    a.open_sheet(sheet, tx);
                }
                Some("now") => a.soon_edit(&k, &t, &json!({ "now": true })),
                Some("stop") => {
                    let (cmd, args) = if t.is_empty() {
                        ("later.cancelPlan", json!({ "id": k }))
                    } else {
                        ("later.cancel", json!({ "sessionId": t, "item": k }))
                    };
                    a.say("Cancelled".to_owned());
                    a.on(&t).cmd(cmd, args, For::Other);
                    a.plans.retain(|p| s(p, "id") != k);
                }
                _ => {}
            }
        });
    }
}

pub fn soon_line(x: Soon, l: &Look) -> El {
    let heard = format!("{}. {}", x.title, x.under);
    let mut words = col()
        .key("open")
        .grow(1.0)
        .min_w(0.0)
        .child(text(x.title).font(theme::row_b()).color(l.t.ink).truncate())
        .child(text(x.under).font(theme::row()).color(l.t.mut_).truncate());
    let time = x.at.map_or_else(String::new, |at| if at > now_ms() { said(at, now_ms()) } else { "In a moment".to_owned() });
    // side by side they'd cut each other short
    let under = l.width < 360.0;
    if under && !time.is_empty() {
        words = words.child(text(time.clone()).font(theme::row()).color(l.t.mut_).truncate());
    }
    if let Some(to) = x.to {
        words = words.role("button").label(heard).focusable(true).on_press(move |s: &mut App| s.go(to.clone()));
    }
    let mut r = row()
        .key(format!("soon-{}", x.key))
        .px(12.0)
        .py(8.0)
        .mx(-12.0)
        .gap(12.0)
        .center_y()
        .radius(theme::round(8.0))
        .my(1.0)
        .hover_fill(l.t.up)
        .child(words)
        .children((!under).then(|| text(time).font(theme::row()).color(l.t.mut_).shrink_by(0.0)));
    if let Some((task, words)) = x.own {
        let (key, timed) = (x.key, x.at.is_some());
        r = r.child(
            super::icon_button(&format!("soon-m-{key}"), &crate::icons::MORE, "More", l)
                .on_press(move |_: &mut App, tx: &mut rune::Tx| App::soon_menu(&key, &task, &words, timed, tx)),
        );
    } else if !under {
        // the others' times line up with it
        r = r.child(el().w(l.tall(32.0)));
    }
    r
}
