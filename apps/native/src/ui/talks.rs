//! The Side tab (ADR-0240): a task's side discussions, one line each, and the one that's open under them.

use rune::{El, col, el, row, text, text_input};
use serde_json::Value;
use wisp_view::model::s;

use super::{Look, ago, dot, icon_button};
use crate::beside::draft_of;
use crate::icons;
use crate::state::{App, Page};
use crate::theme;

/// The lines seen at once; the others scroll.
const SEEN: f32 = 5.5;

pub fn view(app: &App, id: &str, l: &Look) -> El {
    let sides = app.sides_of(id);
    let open = app.beside.as_ref().filter(|_| !app.panel.fresh).map(|b| b.t.task.as_str());
    let listed = open.is_some_and(|o| sides.iter().any(|x| x.0 == o));
    let high = l.tall(32.0);
    let rows: Vec<El> = sides.iter().map(|(k, t)| line(k, t, open == Some(k.as_str()), l).h(high)).collect();
    let list = (!rows.is_empty()).then(|| {
        let most = high * SEEN;
        let rows = col().key("sides").w_full().max_h(most).scroll(rune::ScrollSpec::default()).children(rows);
        col().w_full().px(12.0).pb(8.0).child(rows).child(new_one(app.panel.fresh, l).h(high))
    });
    let rule = list.is_some().then(|| el().w_full().h(1.0).shrink_by(0.0).fill(l.t.line));
    let body = if open.is_some() { super::task::beside(app, !listed, l) } else { blank(app, id, l) };
    col().key("side-tab").grow(1.0).min_h(0.0).w_full().children(list).children(rule).child(body.pt(8.0))
}

fn line(k: &str, t: &Value, on: bool, l: &Look) -> El {
    let (go, menu, page) = (k.to_owned(), k.to_owned(), k.to_owned());
    let unread = t.get("unread").and_then(Value::as_bool) == Some(true);
    let name = text(s(t, "title").to_owned()).font(if unread && !on { theme::row_b() } else { theme::row() }).color(l.t.ink);
    let r = row()
        .key(format!("side-{k}"))
        .role("button")
        .label(super::aloud(t, s(t, "title")))
        .checked(on)
        .focusable(true)
        .w_full()
        .shrink_by(0.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .hover_fill(l.t.hov)
        .child(dot(t, l))
        .child(name.truncate().grow(1.0).min_w(0.0))
        .child(text(ago(wisp_view::model::updated(t))).font(theme::small()).color(l.t.mut_).nowrap().shrink_by(0.0))
        .on_secondary_press(move |s: &mut App, at: rune::PointerPress, tx: &mut rune::Tx| s.open_task_menu(&menu, at, tx))
        .on_press(move |s: &mut App| s.open_beside(&go));
    if !on {
        return r;
    }
    let of = page.clone();
    r.fill(l.t.hov)
        .child(
            icon_button("side-more", &icons::MORE, "What it can do", l)
                .size(l.tall(28.0), l.tall(28.0))
                .on_press(move |s: &mut App, tx: &mut rune::Tx| s.open_task_menu(&of, "side-more", tx)),
        )
        .child(
            icon_button("beside-page", &icons::OPEN, "Open as the page", l)
                .size(l.tall(28.0), l.tall(28.0))
                .help("Open as the page")
                .on_press(move |s: &mut App| s.go(Page::Task(page.clone()))),
        )
}

fn new_one(on: bool, l: &Look) -> El {
    let r = row()
        .key("side-add")
        .role("button")
        .label("New side discussion")
        .focusable(true)
        .w_full()
        .shrink_by(0.0)
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .hover_fill(l.t.hov)
        .child(el().size(16.0, 16.0).center().shrink_by(0.0).child(super::ic(&icons::PLUS, 16.0, l.t.mut_)))
        .child(text("New side discussion").font(theme::row()).color(if on { l.t.ink } else { l.t.mut_ }).nowrap())
        .on_press(|s: &mut App, tx: &mut rune::Tx| s.new_side(tx));
    if on { r.fill(l.t.hov) } else { r }
}

/// One that isn't started: what it's for, and its box. Once sent, your words, until its first line comes.
fn blank(app: &App, id: &str, l: &Look) -> El {
    let c = col().key("side-blank").grow(1.0).min_h(0.0).w_full();
    if let Some(words) = &app.panel.asked {
        let said = row().w_full().justify_end().child(
            text(words.clone())
                .font(theme::body())
                .color(l.t.ink)
                .wrap()
                .px(14.0)
                .py(8.0)
                .radius(theme::round(14.0))
                .fill(l.t.up)
                .max_w(420.0),
        );
        let now = row().w_full().child(super::shine("Starting", theme::row(), l));
        return c.child(col().w_full().px(20.0).pt(12.0).gap(16.0).child(said).child(now));
    }
    let says = "Ask about this task without stopping it. The task doesn't hear what's said here.";
    let says = col()
        .grow(1.0)
        .w_full()
        .center()
        .px(32.0)
        .child(text(says).font(theme::row()).color(l.t.mut_).wrap().max_w(300.0).align(rune::Align::Center));
    let key = draft_of(id);
    let Some(d) = app.drafts.get(&key) else { return c.child(says) };
    let hint = "Ask on the side";
    let words = text_input(d, app.shape.prompt.typed())
        .key("side-new")
        .spellcheck(app.spells)
        .label(hint)
        .placeholder(hint, l.t.mut_)
        .color(l.t.ink)
        .grow(1.0)
        .min_w(0.0)
        .wrap()
        .min_h(app.shape.prompt.least().min(160.0))
        .on_edit_opt(move |s: &mut App| s.drafts.get_mut(&key))
        .on_submit(|s: &mut App, _: &mut rune::Tx| s.send_side());
    let empty = d.text.trim().is_empty();
    c.child(says)
        .child(col().w_full().px(16.0).pb(16.0 + if l.phone { l.bottom } else { 0.0 }).child(super::prompt::plain(app, words, empty, l)))
}
