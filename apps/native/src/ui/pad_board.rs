//! The same lines as a board: a column for each way a line can stand.

use std::rc::Rc;

use rune::{El, col, row, text};
use wisp_pad_api::Line;
use wisp_pad_core::outline;
use wisp_pad_core::stand::{COLUMNS, Stand, Where};
use wisp_pad_core::words::{self, Kind, kind};

use super::pad::{Held, go, held, onto, opens, runs, says_in, state_words, writes};
use super::{Look, ic, icons};
use crate::state::App;
use crate::theme;

/// Narrower than this a column can't be read: they scroll sideways instead.
const NARROW: f32 = 220.0;
/// This many of what's done, the newest work; the list has them all.
const DONE: usize = 30;

/// The lines that are cards: a heading says where one belongs, and one with parts is its parts, unless it has a task.
fn cards(app: &App, lines: &[Line]) -> Vec<(usize, Where)> {
    let writes = |l: &Line| app.pad.edit.as_ref().is_some_and(|e| e.0 == l.id);
    let is = |i: &usize| match kind(&lines[*i]) {
        Kind::Heading | Kind::Blank => writes(&lines[*i]),
        // what's to do from it is a card, not that it was said
        Kind::Heard => false,
        Kind::Note | Kind::Do => lines[*i].task.is_some() || outline::parts(lines, *i).is_empty(),
    };
    (0..lines.len()).filter(is).map(|i| (i, app.pad_stand(&lines[i]))).collect()
}

pub fn view(app: &App, lines: &Rc<Vec<Line>>, l: &Look) -> El {
    let all = cards(app, lines);
    if l.phone {
        let (stand, _) = COLUMNS[app.pad.col.min(COLUMNS.len() - 1)];
        return column(app, lines, &all, stand, l).px(12.0);
    }
    let cols = COLUMNS.iter().map(|(stand, name)| {
        let n = all.iter().filter(|c| c.1.stand == *stand).count();
        let head = row()
            .h(28.0)
            .px(4.0)
            .gap(8.0)
            .center_y()
            .child(text(*name).font(theme::row_b()).color(l.t.ink).nowrap())
            .child(text(n.to_string()).font(theme::row()).color(l.t.mut_));
        col().grow(1.0).w(0.0).min_w(NARROW).gap(8.0).child(head).child(column(app, lines, &all, *stand, l))
    });
    col().key("board").w_full().px(12.0).scroll_x().child(row().w_full().min_w(NARROW * 4.0 + 48.0).gap(16.0).items_start().children(cols))
}

/// A phone shows one column, and the others' names.
pub fn tabs(app: &App, lines: &[Line], l: &Look) -> El {
    let all = cards(app, lines);
    let one = |(i, (stand, name)): (usize, &(Stand, &str))| {
        let on = app.pad.col == i;
        let n = all.iter().filter(|c| c.1.stand == *stand).count();
        row()
            .key(format!("tab-{i}"))
            .role("tab")
            .checked(on)
            .label(format!("{name}, {n}"))
            .focusable(true)
            .h(44.0)
            .px(12.0)
            .gap(6.0)
            .center()
            .radius(theme::round(8.0))
            .child(text(*name).font(theme::row_b()).color(if on { l.t.ink } else { l.t.mut_ }).nowrap())
            .child(text(n.to_string()).font(theme::small()).color(l.t.mut_))
            .on_press(move |s: &mut App| {
                s.pad_rest();
                s.pad.col = i;
            })
    };
    row().key("pad-tabs").role("tablist").w_full().px(4.0).pb(8.0).shrink_by(0.0).scroll_x().children(COLUMNS.iter().enumerate().map(one))
}

fn column(app: &App, lines: &Rc<Vec<Line>>, all: &[(usize, Where)], stand: Stand, l: &Look) -> El {
    let mine: Vec<&(usize, Where)> = all.iter().filter(|c| c.1.stand == stand).collect();
    let left = if stand == Stand::Done { mine.len().saturating_sub(DONE) } else { 0 };
    let over = app.pad.held.is_some() && app.pad.over_col == Some(stand) && app.pad_may(stand);
    let mut c = col()
        .key(format!("col-{stand:?}"))
        .w_full()
        .min_h(if l.phone { 0.0 } else { 320.0 })
        .gap(8.0)
        .radius(theme::round(12.0))
        .children(mine.iter().skip(left).map(|(i, at)| card(app, lines, *i, at, l)));
    if left > 0 {
        c = c.child(text(format!("{left} more in the list")).font(theme::small()).color(l.t.mut_).px(12.0));
    }
    if mine.is_empty() && stand != Stand::Open {
        let says = match stand {
            Stand::Working => "Nothing runs now",
            Stand::Needs => "Nothing waits for you",
            _ => "Nothing done yet",
        };
        c = c.child(text(says).font(theme::small()).color(l.t.mut_).px(12.0).py(8.0));
    }
    if over {
        c = c.fill(l.t.up);
    }
    if stand == Stand::Open && !l.phone {
        c = c.child(
            row()
                .key("pad-add")
                .role("button")
                .label("Add a line")
                .focusable(true)
                .h(l.tall(32.0))
                .px(8.0)
                .gap(8.0)
                .center_y()
                .radius(theme::round(8.0))
                .hover_fill(l.t.up)
                .child(ic(&icons::PLUS, 16.0, l.t.mut_))
                .child(text("Add").font(theme::row()).color(l.t.mut_))
                .on_press(|s: &mut App, tx: &mut rune::Tx| s.pad_add(tx)),
        );
    }
    c.accepts_payload(move |s: &App, p: &rune::DragPayload| p.downcast_ref::<Held>().is_some() && s.pad_may(stand))
        .on_payload_hover(move |s: &mut App, p: &rune::PayloadHover, _: &mut rune::Tx| s.pad.over_col = p.over().then_some(stand))
        .on_payload_drop(move |s: &mut App, _: &rune::DragPayload, _: rune::PointerEvent, tx: &mut rune::Tx| s.pad_drop(stand, tx))
}

fn card(app: &App, lines: &Rc<Vec<Line>>, i: usize, at: &Where, l: &Look) -> El {
    let x = &lines[i];
    let id = x.id.clone();
    let edits = app.pad.edit.as_ref().filter(|e| e.0 == id);
    // what it's a part of, or the heading it's under
    let over = outline::parent(lines, i).or_else(|| outline::heading(lines, i)).map(|k| words::title(&lines[k].text));
    let said = state_words(app, lines, i, at);
    let foot = if let Some(t) = &x.task {
        Some(row().w_full().child(opens(app, lines, i, at, t, true, l).pl(0.0).max_w_full()))
    } else {
        let run = runs(lines, i).then(|| go(&id, false, l));
        let run = run.map(|b| if edits.is_some() { b } else { b.group_opacity(l.kept(), 1.0) });
        (run.is_some() || !said.is_empty()).then(|| {
            let words = text(said).font(theme::small()).color(l.t.mut_).truncate().grow(1.0).min_w(0.0);
            row().w_full().min_h(24.0).gap(8.0).center_y().child(words).children(run)
        })
    };
    let words = if let Some((_, e)) = edits { writes(app, e, Kind::Do, l) } else { says_in(x, theme::row(), at.stand == Stand::Done, l) };
    let menu = id.clone();
    let mut c = col()
        .key(format!("pad-{id}"))
        .w_full()
        .px(12.0)
        .py(12.0)
        .gap(4.0)
        .radius(theme::round(12.0))
        .fill(l.t.up)
        .hover_group()
        .hover_fill(l.t.hov)
        .children(over.map(|w| text(w).font(theme::small()).color(l.t.mut_).truncate().w_full()))
        .child(words)
        .children(foot)
        .on_secondary_press(move |s: &mut App, at: rune::PointerPress, tx: &mut rune::Tx| s.pad_menu(&menu, at, tx));
    if app.pad.held.as_deref() == Some(id.as_str()) {
        c = c.dim(0.4);
    }
    if edits.is_some() {
        return c;
    }
    let c = held(c, x, l);
    let sorts = app.pad.held.as_ref().and_then(|h| lines.iter().find(|x| x.id == *h)).is_some_and(|h| app.pad_stand(h).stand == at.stand);
    if !sorts {
        return c;
    }
    let mut c = onto(c, &id, false);
    if let Some((_, after)) = app.pad.over_card.as_ref().filter(|o| o.0 == id) {
        let bar = rune::el().key("pad-lands").w_full().h(2.0).radius(1.0).fill(l.t.run);
        c = c.child(if *after { bar.absolute_frac(0.0, 1.0).mt(4.0) } else { bar.absolute(0.0, -4.0) });
    }
    c
}
