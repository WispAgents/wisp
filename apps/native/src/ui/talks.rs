//! The Side tab (ADR-0240): one of a task's side discussions, and a line over it that says which and picks another.

use rune::{El, PopupItem, PopupMenu, col, el, row, text, text_input};
use serde_json::Value;
use wisp_view::model::s;

use super::{Look, dot, ic, icon_button};
use crate::beside::{draft_of, news};
use crate::icons;
use crate::state::App;
use crate::theme;

pub fn view(app: &App, id: &str, l: &Look) -> El {
    let open = app.beside.as_ref().filter(|_| !app.panel.fresh).map(|b| b.t.task.as_str());
    let line = (open.is_some() || !app.sides_of(id).is_empty()).then(|| pick(app, id, open, l));
    let body = if open.is_some() { super::task::beside(app, l) } else { blank(app, id, l) };
    col().key("side-tab").grow(1.0).min_h(0.0).w_full().children(line).child(body.pt(8.0))
}

/// Which one is open. A press lists the others and a new one.
fn pick(app: &App, id: &str, open: Option<&str>, l: &Look) -> El {
    let t = open.and_then(|o| app.task(o));
    let title = t.map_or("New side discussion", |t| s(t, "title"));
    let others = app.sides_of(id).iter().any(|(k, t)| open != Some(k.as_str()) && news(t));
    let says = format!("{title}, pick a side discussion{}", if others { ", another has news" } else { "" });
    let of = id.to_owned();
    let name = row()
        .key("side-pick")
        .role("button")
        .label(says)
        .focusable(true)
        .min_w(0.0)
        .h(l.tall(32.0))
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .hover_fill(l.t.hov)
        .children(t.map(|t| dot(t, l)))
        .child(text(title.to_owned()).font(theme::row_b()).color(l.t.ink).truncate().shrink().min_w(0.0))
        .child(ic(&icons::CHEV, 14.0, l.t.mut_).rotate(std::f32::consts::FRAC_PI_2))
        .children(others.then(|| el().key("side-others").size(6.0, 6.0).radius(3.0).shrink_by(0.0).fill(l.t.fin)))
        .on_press(move |s: &mut App, tx: &mut rune::Tx| pick_menu(s, &of, tx));
    let more = open.map(|o| {
        let o = o.to_owned();
        icon_button("side-more", &icons::MORE, "What it can do", l)
            .help("What it can do")
            .on_press(move |s: &mut App, tx: &mut rune::Tx| s.open_task_menu(&o, "side-more", tx))
    });
    row().key("side-line").w_full().shrink_by(0.0).px(12.0).gap(8.0).center_y().child(row().grow(1.0).min_w(0.0).child(name)).children(more)
}

/// The task's side discussions, the last one first, and a new one.
fn picks(app: &App, id: &str) -> PopupMenu {
    let open = app.beside.as_ref().filter(|_| !app.panel.fresh).map(|b| b.t.task.as_str());
    let item = |k: &str, t: &Value| {
        let stands = match s(t, "state") {
            "waiting" | "asking" => "  (asks you)",
            "running" | "starting" | "queued" => "  (at work)",
            _ if news(t) => "  (new)",
            _ => "",
        };
        PopupItem::new(format!("t:{k}"), format!("{}{stands}", crate::pins::cut(s(t, "title"), 52))).checked(open == Some(k))
    };
    let sides = app.sides_of(id);
    let m = sides.iter().fold(PopupMenu::new(), |m, (k, t)| m.item(item(k, t)));
    let m = if sides.is_empty() { m } else { m.separator() };
    m.item(PopupItem::new("new", "New side discussion").checked(app.panel.fresh))
}

fn pick_menu(app: &App, id: &str, tx: &mut rune::Tx) {
    tx.popup_menu(picks(app, id), "side-pick", |s: &mut App, picked, tx| match picked {
        Some("new") => s.new_side(tx),
        Some(k) => s.open_beside(k.trim_start_matches("t:")),
        None => {}
    });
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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::link::{Link, News};
    use crate::state::Page;

    #[test]
    fn the_menu_has_each_of_them_how_it_stands_and_a_new_one() {
        let mut a = App::with(Link::offline());
        let row = |id: &str, state: &str, unread: bool| {
            let mut v = json!({ "id": id, "state": state, "title": id, "updated_at": 2, "unread": unread });
            if id != "t" {
                v["parentId"] = json!("t");
                v["sideOf"] = json!({ "id": "t", "title": "t" });
            }
            wisp_protocol::Row { e: "session".to_owned(), id: id.to_owned(), v }
        };
        let rows = vec![row("t", "review", false), row("a", "waiting", false), row("b", "review", true), row("c", "running", false)];
        a.hear(vec![News::Snapshot("list".to_owned(), rows)]);
        a.go(Page::Task("t".to_owned()));
        a.open_beside("c");
        let m = picks(&a, "t");
        let said = |k: &str| m.find(k).map(|i| (i.title().to_owned(), i.is_checked())).unwrap();
        assert_eq!(said("t:a"), ("a  (asks you)".to_owned(), false));
        assert_eq!(said("t:b"), ("b  (new)".to_owned(), false));
        assert_eq!(said("t:c"), ("c  (at work)".to_owned(), true));
        assert_eq!(said("new"), ("New side discussion".to_owned(), false));
    }
}
