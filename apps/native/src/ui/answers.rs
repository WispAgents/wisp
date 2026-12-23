//! What crew members answered under the message that asked them, and a reply that carries on the same job.

use rune::{El, col, row, text};
use serde_json::{Value, json};
use wisp_view::model::s;

use super::desk::act;
use super::task::prose;
use super::{Look, words};
use crate::desk::{Kind, Sheet, field};
use crate::link::For;
use crate::state::{App, Page};
use crate::theme;

/// The answers kept on a turn, each thread together.
fn kept(app: &App, id: &str, turn: &str) -> Vec<Value> {
    let Some(row) = app.open_of(id).and_then(|o| o.row("turn", turn)) else { return Vec::new() };
    let list = row.pointer("/ext/wisp.crew/answers").or_else(|| row.pointer("/body/ext/wisp.crew/answers"));
    list.and_then(Value::as_array).cloned().unwrap_or_default()
}

pub fn under(app: &App, id: &str, turn: &str, l: &Look) -> Option<El> {
    let list = kept(app, id, turn);
    if list.is_empty() {
        return None;
    }
    let last = |x: &Value| {
        let of = |y: &Value| if s(y, "thread").is_empty() { s(y, "id").to_owned() } else { s(y, "thread").to_owned() };
        list.iter().rev().find(|y| of(y) == of(x)).is_some_and(|y| s(y, "id") == s(x, "id"))
    };
    Some(col().key("crew-said").w_full().mt(16.0).gap(12.0).children(list.iter().map(|x| one(app, id, x, last(x), l)).collect::<Vec<_>>()))
}

fn one(app: &App, task: &str, x: &Value, last: bool, l: &Look) -> El {
    let (me, name) = (s(x, "id").to_owned(), s(x, "member").to_owned());
    let goes_on = !s(x, "thread").is_empty() && s(x, "thread") != me;
    let job = s(x, "job").to_owned();
    let mut c = col().key(format!("said-{me}")).w_full().px(16.0).py(12.0).radius(theme::round(12.0)).border(1.0, l.t.line);
    if !goes_on {
        let mut head = row().gap(8.0).center_y();
        if let Some(m) = app.member(s(x, "crew")) {
            head = head.child(super::crew::face(m, 18.0));
        }
        head = head.child(text(name.clone()).font(theme::row_b()).color(l.t.ink));
        if !job.is_empty() {
            let to = job.clone();
            head = head.key("job").role("button").label(format!("Open {name}'s task")).focusable(true).help("Open their task");
            head = head.on_press(move |s: &mut App| s.go(Page::Task(to.clone())));
        }
        c = c.child(row().child(head));
    }
    c = c.child(words("asked", s(x, "question").to_owned(), theme::row(), l.t.mut_).mt(4.0));
    let said = s(x, "answer");
    c = c.child(match (s(x, "status"), said) {
        ("running", _) => row()
            .gap(8.0)
            .center_y()
            .mt(8.0)
            .child(super::ring(12.0, l))
            .child(text(format!("{name} is on it")).font(theme::row()).color(l.t.mut_)),
        ("error", "") => words("failed", format!("{name} couldn't answer"), theme::row(), l.t.bad).mt(6.0),
        ("error", e) => words("failed", e.to_owned(), theme::row(), l.t.bad).mt(6.0),
        (_, "") => words("empty", format!("{name} finished without an answer"), theme::row(), l.t.mut_).mt(6.0),
        (_, a) => prose(&format!("crew-{me}"), a, false, l),
    });
    if last && s(x, "status") != "running" && !job.is_empty() {
        let (task, title) = (task.to_owned(), format!("Reply to {name}"));
        let reply = act(&format!("reply-{me}"), "Reply", l).ml(-8.0).mt(4.0).on_press(move |s: &mut App, tx: &mut rune::Tx| {
            let (task, me) = (task.clone(), me.clone());
            let sheet = Sheet::new(&title, "Send", move |s, v| {
                let a = json!({ "sessionId": task, "entry": me, "text": wisp_view::model::s(&v, "text") });
                s.link.cmd("crew.reply", a, For::Said(String::new()));
                s.sheet = None;
            });
            s.open_sheet(sheet.with(field("text", "Your reply", Kind::Area).must()), tx);
        });
        c = c.child(row().child(reply));
    }
    c
}
