//! Calls: whom to call, a crew member or an agent in one of your projects, beside the calls you have (ADR-0295).

use rune::{El, col, row, text};
use wisp_view::model::s;

use super::{Look, column, header, header_by, ic, words};
use crate::icons;
use crate::state::{App, Page};
use crate::theme;

pub fn view(app: &App, l: &Look) -> El {
    let any = app.calls_on().next().is_some();
    let head =
        if any { header_by(None, Some(super::call::tabs(app, l)), Vec::new(), Vec::new(), l) } else { header(None, None, Vec::new(), l) };
    let crew = app.crew.iter().map(|m| {
        let (id, name) = (s(m, "id").to_owned(), s(m, "name"));
        let under = match app.calls_on().find(|c| c.member == id) {
            Some(c) if c.held => "On hold".to_owned(),
            Some(_) => "On a call with you".to_owned(),
            None => super::home::first_line(s(m, "role")),
        };
        whom(&format!("call-{id}"), super::crew::face(m, 28.0), name, &under, l).on_press(move |s: &mut App| s.call_member(&id))
    });
    let none = app.crew.is_empty().then(|| {
        let r = whom("crew-first", ic(&icons::PLUS, 16.0, l.t.mut_), "Add someone to your crew", "", l);
        r.label("Add someone to your crew").on_press(|s: &mut App| s.go(Page::Crew))
    });
    let projects = app.call_projects();
    let first = projects.is_empty().then(|| {
        let r = whom("project-first", ic(&icons::PLUS, 16.0, l.t.mut_), "Add a project", "", l);
        r.label("Add a project").on_press(|s: &mut App, tx: &mut rune::Tx| s.new_project(tx))
    });
    let projects = projects.into_iter().map(|(p, busy, at)| {
        let under = match (busy, at) {
            (0, 0) => String::new(),
            (0, at) => super::ago(at),
            (1, _) => "1 task at work".to_owned(),
            (n, _) => format!("{n} tasks at work"),
        };
        let path = p.path.clone();
        whom(&format!("call-in-{}", p.id), ic(&icons::FOLDER, 16.0, l.t.mut_), &p.id, &under, l)
            .on_press(move |s: &mut App| s.call_in(&path))
    });
    let part = |name: &str| text(name.to_owned()).font(theme::small()).color(l.t.mut_).truncate().grow(1.0).min_w(0.0);
    let top = |e: El| row().w_full().min_h(l.tall(32.0)).gap(12.0).center_y().child(e);
    let page = col()
        .w_full()
        .child(words("line", "Call someone", theme::title(), l.t.ink))
        .child(top(part("Your crew")).mt(16.0))
        .children(crew)
        .children(none)
        .child(top(part("An agent in a project")).mt(16.0).children(agent(app, l)))
        .children(projects)
        .children(first);
    col().w_full().h_full().child(head).child(column("calls", page, l))
}

/// One a press calls.
fn whom(key: &str, face: El, name: &str, under: &str, l: &Look) -> El {
    let r = row().key(key.to_owned()).role("button").label(format!("Call {name}")).focusable(true).h(l.line(52.0, 48.0)).px(12.0).mx(-12.0);
    r.gap(12.0)
        .center_y()
        .radius(theme::round(8.0))
        .hover_fill(l.t.up)
        .child(row().w(28.0).shrink_by(0.0).justify_center().child(face))
        .child(text(name.to_owned()).font(theme::row_b()).color(l.t.ink).truncate().min_w(0.0).shrink())
        .child(text(under.to_owned()).font(theme::row()).color(l.t.mut_).truncate().grow(1.0).min_w(0.0).shrink_by(4.0))
        .child(ic(&icons::CALL, 16.0, l.t.mut_))
}

/// Which agent answers there; nothing to pick with one.
fn agent(app: &App, l: &Look) -> Option<El> {
    let now = app.calls_agent()?;
    let (id, name) = (now.id.clone(), now.name.clone());
    let r = row().key("call-agent").role("button").label(format!("Agent: {name}")).focusable(true).h(l.tall(32.0)).px(12.0).mr(-12.0);
    let r = r.gap(4.0).center_y().shrink_by(0.0).radius(theme::round(8.0)).child(text(name).font(theme::row()).color(l.t.ink).nowrap());
    if app.agents.iter().filter(|a| !a.out).count() < 2 {
        return Some(r.role("text"));
    }
    let r = r.hover_fill(l.t.up).child(ic(&icons::CHEV, 12.0, l.t.mut_).rotate(std::f32::consts::FRAC_PI_2));
    Some(r.on_press(move |s: &mut App, tx: &mut rune::Tx| {
        let one = |a: &crate::state::Agent| rune::PopupItem::new(a.id.clone(), a.name.clone()).checked(a.id == id);
        let menu = s.agents.iter().filter(|a| !a.out).fold(rune::PopupMenu::new(), |m, a| m.item(one(a)));
        tx.popup_menu(menu, "call-agent", |s: &mut App, picked, _| {
            if let Some(id) = picked {
                id.clone_into(&mut s.call_agent);
            }
        });
    }))
}
