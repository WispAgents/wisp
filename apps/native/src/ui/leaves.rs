//! The question after a task is settled: remove the folder or sandbox it leaves, or keep it.

use rune::{El, col, el, row, text};

use super::desk::card;
use super::{Look, button, ic};
use crate::icons;
use crate::leaves::Left;
use crate::state::App;
use crate::theme;

pub fn view(app: &App, l: &Look) -> El {
    let Some(x) = &app.leaving else { return el() };
    let boxes = x.list.iter().all(|y| !y.machine.is_empty());
    let one = x.list.len() == 1;
    let title = match (boxes, one) {
        (true, true) => "Delete its sandbox?".to_owned(),
        (true, false) => format!("Delete {} sandboxes?", x.list.len()),
        (false, true) => "Remove its worktree?".to_owned(),
        (false, false) => format!("Remove {} worktrees?", x.list.len()),
    };
    let note = if boxes {
        "Its chat stays here. The sandbox, and what's only in it, doesn't come back."
    } else {
        "The chat and the branch stay. Reply to the task and its folder comes back."
    };
    let rows = x.list.iter().enumerate().map(|(i, y)| one_of(i, y, l)).collect::<Vec<_>>();
    let n = x.list.iter().filter(|y| y.ticked).count();
    let loses = x.list.iter().any(|y| y.ticked && y.holds());
    let word = if boxes { "Delete" } else { "Remove" };
    let go = if n > 1 { format!("{word} {n}") } else { word.to_owned() };
    let mut yes = button("left-go", &go, true, l);
    if loses {
        yes = yes.fill(l.t.bad);
    }
    yes = if n == 0 { yes.opacity(0.4) } else { yes.on_press(|s: &mut App| s.answer_left(true)) };
    let foot = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(
            row()
                .key("left-always")
                .role("checkbox")
                .checked(x.always)
                .label("Always do this")
                .focusable(true)
                .gap(8.0)
                .center_y()
                .child(tick(x.always, l))
                .child(text("Always do this").font(theme::small()).color(l.t.mut_).nowrap())
                .on_press(|s: &mut App| {
                    if let Some(x) = &mut s.leaving {
                        x.always = !x.always;
                    }
                }),
        )
        .child(el().grow(1.0))
        .child(button("left-keep", if one { "Keep it" } else { "Keep them" }, false, l).on_press(|s: &mut App| s.answer_left(false)))
        .child(yes);
    let body = col()
        .w_full()
        .gap(16.0)
        .child(text(note).font(theme::small()).color(l.t.mut_).wrap().w_full())
        .child(col().w_full().children(rows))
        .child(foot);
    card(&title, 480.0, body, |s: &mut App| (s.card, s.leaving) = (None, None), l)
}

/// A box to tick.
pub fn tick(on: bool, l: &Look) -> El {
    el().size(16.0, 16.0)
        .center()
        .radius(5.0)
        .fill(if on { l.t.ink } else { rune::Color::TRANSPARENT })
        .border(1.4, if on { l.t.ink } else { l.t.mut_.alpha(0.6) })
        .children(on.then(|| ic(&icons::CHECK, 12.0, l.t.bg)))
}

fn one_of(i: usize, y: &Left, l: &Look) -> El {
    let tone = if y.ticked && y.holds() { l.t.bad } else { l.t.mut_ };
    let size = y.size.filter(|b| *b > 0.0).map_or_else(String::new, |b| format!(", {}", super::trees::size(b)));
    let heard = format!("{}. {}{size}", y.name, y.says());
    let mut line = row()
        .key(format!("left-{i}"))
        .role("checkbox")
        .checked(y.ticked)
        .label(heard)
        .focusable(true)
        .w_full()
        .gap(12.0)
        .center_y()
        .py(8.0)
        .child(tick(y.ticked, l))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(text(y.name.clone()).font(theme::row()).color(l.t.ink).truncate())
                .child(text(y.says()).font(theme::small()).color(tone).truncate()),
        )
        .on_press(move |s: &mut App| with(s, i, |y| y.ticked = !y.ticked));
    if let Some(b) = y.size.filter(|b| *b > 0.0) {
        line = line.child(text(super::trees::size(b)).font(theme::small()).color(l.t.mut_).nowrap());
    }
    let mut c = col().w_full().child(line);
    if !y.files.is_empty() {
        let (shown, more) =
            if y.open { (y.files.len(), None) } else { (y.files.len().min(3), y.files.len().checked_sub(3).filter(|n| *n > 0)) };
        let mut list = col().w_full().pl(24.0).pb(6.0).gap(4.0);
        for f in &y.files[..shown] {
            list = list.child(text(f.clone()).font(theme::CODE).color(l.t.mut_).truncate());
        }
        if let Some(n) = more {
            list = list.child(
                super::desk::act(&format!("left-more-{i}"), &format!("{n} more"), l)
                    .ml(-8.0)
                    .on_press(move |s: &mut App| with(s, i, |y| y.open = true)),
            );
        }
        c = c.child(list);
    }
    c
}

fn with(s: &mut App, i: usize, f: impl FnOnce(&mut Left)) {
    if let Some(y) = s.leaving.as_mut().and_then(|x| x.list.get_mut(i)) {
        f(y);
    }
}
