//! What selected words can do on the Pad: the bar over them, and an agent's answer beside them.

use rune::{Align, El, Side, col, el, row, text, text_input};
use wisp_pad_api::Question;

use super::{Look, blocks, button, ic, icons, key_hint};
use crate::state::App;
use crate::theme;

type Act = fn(&mut App, &mut rune::Tx);

/// What the selected words can do, the likeliest first.
fn tools(several: Option<usize>) -> Vec<(&'static str, &'static rune::Icon, String, Act)> {
    let mut all: Vec<(&'static str, &'static rune::Icon, String, Act)> =
        vec![("pad-ask", &icons::ANSWER, "Ask".to_owned(), |s, tx| s.pad_ask(Question::Ask, tx))];
    if let Some(n) = several {
        all.push(("pad-run", &icons::PLAY, format!("Run {n} tasks"), |s, tx| s.pad_run_picked(false, tx)));
        all.push(("pad-run-one", &icons::PLAY, "Run as one".to_owned(), |s, tx| s.pad_run_picked(true, tx)));
    } else {
        all.push(("pad-run", &icons::PLAY, "Run as a task".to_owned(), |s, tx| s.pad_run_picked(false, tx)));
        all.push(("pad-split", &icons::SPLIT, "Break into tasks".to_owned(), |s, tx| s.pad_ask(Question::Split, tx)));
        all.push(("pad-clear", &icons::CLEARER, "Make it clearer".to_owned(), |s, tx| s.pad_ask(Question::Clear, tx)));
    }
    all
}

fn act(key: &'static str, icon: &'static rune::Icon, name: String, hint: Option<&str>, says: bool, l: &Look) -> El {
    row()
        .key(key)
        .role("button")
        .label(name.clone())
        .focusable(true)
        .h(l.tall(28.0))
        .px(8.0)
        .gap(6.0)
        .center_y()
        .shrink_by(0.0)
        .radius(theme::round(8.0))
        .hover_fill(l.t.hov)
        .child(ic(icon, 16.0, l.t.mut_))
        .children(says.then(|| text(name).font(theme::row()).color(l.t.ink).nowrap()))
        .children(hint.map(|h| key_hint(h, l)))
}

/// A mark of markdown, in the letters it makes.
fn letter(key: &'static str, name: &'static str, shown: El, m: &'static str, l: &Look) -> El {
    row()
        .key(key)
        .role("button")
        .label(name)
        .focusable(true)
        .size(l.tall(28.0), l.tall(28.0))
        .center()
        .shrink_by(0.0)
        .radius(theme::round(8.0))
        .hover_fill(l.t.hov)
        .child(shown)
        .on_press(move |s: &mut App| s.pad_mark(m))
}

fn marks(l: &Look) -> [El; 2] {
    [
        letter("pad-bold", "Bold", text("B").font(theme::row_b()).color(l.t.ink), "**", l),
        letter("pad-code", "Code", text("</>").font(theme::CODE).color(l.t.ink), "`", l),
    ]
}

/// Over the page: the bar right above the words' line, or the answer below it.
pub fn view(app: &App, l: &Look) -> Option<El> {
    if app.page != crate::state::Page::Pad || l.finger && l.phone {
        return None;
    }
    if app.pad.asked.is_some() {
        return asked(app, l);
    }
    if app.pad.chosen.len() > 1 || (app.pad.chosen.len() == 1 && app.pad_picked().is_none()) {
        return Some(chosen(app, l).absolute(l.side, l.height - 76.0).w(l.width - l.side));
    }
    let p = app.pad_picked().filter(|_| app.pad.held.is_none() && app.menu.is_none())?;
    let several = (p.parts.len() > 1).then_some(p.parts.len());
    // words beside each icon where there's room, else the icons say it
    let says = l.width - l.side > 700.0;
    let mut r = row()
        .key("pad-tools")
        .role("toolbar")
        .label("What to do with these words")
        .padding(4.0)
        .gap(2.0)
        .center_y()
        .radius(theme::round(12.0))
        .fill(l.t.bg)
        .border(1.0, l.t.line)
        .shadow(8.0, 24.0, l.t.shade)
        .hit()
        .keeps_text_selection();
    for (key, icon, name, does) in tools(several) {
        r = r.child(act(key, icon, name, (key == "pad-ask" && says).then_some("\u{2318}J"), says, l).on_press(does));
    }
    r = r
        .child(el().w(1.0).h(20.0).mx(4.0).fill(l.t.line))
        .children(marks(l))
        .child(act("pad-more", &icons::MORE, "More".to_owned(), None, false, l).on_press(|s: &mut App, tx: &mut rune::Tx| s.pad_more(tx)));
    let on = format!("pad-{}", p.parts.first()?.0);
    Some(r.anchored(on, Side::Top, Align::Start, 6.0))
}

/// Lines chosen by their circles.
fn chosen(app: &App, l: &Look) -> El {
    let n = app.pad.chosen.len();
    let ids = || |s: &App| -> Vec<String> { s.pad_lines().into_iter().filter(|x| s.pad.chosen.contains(&x.id)).map(|x| x.id).collect() };
    let (each, one) = (ids(), ids());
    let mut r = row()
        .key("pad-chosen")
        .role("toolbar")
        .label("The lines you chose")
        .padding(6.0)
        .gap(8.0)
        .center_y()
        .radius(theme::round(12.0))
        .fill(l.t.bg)
        .border(1.0, l.t.line)
        .shadow(8.0, 24.0, l.t.shade)
        .hit()
        .child(text(if n == 1 { "1 line".to_owned() } else { format!("{n} lines") }).font(theme::row()).color(l.t.mut_).px(8.0).nowrap())
        .child(button("chosen-run", if n == 1 { "Run it" } else { "Run each" }, true, l).on_press(
            move |s: &mut App, tx: &mut rune::Tx| {
                let ids = each(s);
                s.pad_run(&ids, false, tx);
            },
        ));
    if n > 1 {
        r = r.child(button("chosen-one", "Run as one", false, l).on_press(move |s: &mut App, tx: &mut rune::Tx| {
            let ids = one(s);
            s.pad_run(&ids, true, tx);
        }));
    }
    let r = r.child(button("chosen-no", "Cancel", false, l).on_press(|s: &mut App| s.pad.chosen.clear()));
    row().justify_center().child(r)
}

/// The question about some words, and what the agent says.
fn asked(app: &App, l: &Look) -> Option<El> {
    let a = app.pad.asked.as_ref()?;
    let quiet = |w: String| text(w).font(theme::small()).color(l.t.mut_);
    let about = format!("About \u{201c}{}\u{201d}", a.words.replace('\n', " "));
    let mut c = col()
        .key("pad-asked")
        .role("dialog")
        .label(if a.note.is_some() { "Ask an agent about this note" } else { "Ask an agent about these words" })
        .padding(16.0)
        .gap(8.0)
        .hit()
        .on_escape(|s: &mut App, _: &mut rune::Tx| s.pad_drop_ask())
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(quiet(about).truncate().grow(1.0).min_w(0.0))
                .child(super::icon_button("pad-ask-no", &icons::X, "Close", l).on_press(App::pad_drop_ask)),
        );
    match a.what {
        Question::Done => c = c.child(text("Is this already done?").font(theme::row_b()).color(l.t.ink)),
        Question::Message => c = c.child(text("The follow-up message").font(theme::row_b()).color(l.t.ink)),
        Question::Touch => c = c.child(text("What would it touch?").font(theme::row_b()).color(l.t.ink)),
        _ => {}
    }
    if a.busy {
        c = c.child(row().w_full().gap(8.0).center_y().child(super::at_work(14.0, l)).child(super::shine(
            if a.note.is_some() { "Reading what was said" } else { "Reading the project" },
            theme::row(),
            l,
        )));
    } else if !a.bad.is_empty() {
        c = c.child(super::wrong("pad-ask-bad", a.bad.clone(), l));
    } else if !a.answer.is_empty() {
        c = c.child(super::tall("pad-answer", 280.0, blocks::md("pad-said", &a.answer, l))).child(
            row()
                .gap(8.0)
                .flex_wrap()
                .child(button("pad-answer-copy", "Copy", false, l).on_press(|s: &mut App, tx: &mut rune::Tx| {
                    let said = s.pad.asked.as_ref().map(|a| a.answer.clone()).unwrap_or_default();
                    s.copied(said, "the answer", tx);
                }))
                .child(button("pad-answer-keep", "Add under the line", false, l).on_press(App::pad_keep_answer))
                .child(button("pad-answer-run", "Run as a task", false, l).on_press(|s: &mut App, tx: &mut rune::Tx| s.pad_run_answer(tx))),
        );
    }
    let ready = !a.busy && !a.q.text.trim().is_empty();
    let send = el()
        .key("pad-ask-go")
        .role("button")
        .label("Ask")
        .focusable(true)
        .size(l.tall(32.0), l.tall(32.0))
        .center()
        .shrink_by(0.0)
        .radius(l.tall(32.0) / 2.0)
        .fill(if ready { l.t.main } else { l.t.up })
        .child(ic(&icons::UP, 16.0, if ready { l.t.on_main } else { l.t.mut_ }))
        .on_press(App::pad_ask_more);
    let field = text_input(&a.q, theme::body())
        .key("pad-q")
        .label("Your question")
        .placeholder(
            if a.note.is_some() && a.answer.is_empty() {
                "Ask about this note"
            } else if a.answer.is_empty() {
                "Ask about these words"
            } else {
                "Ask more"
            },
            l.t.mut_,
        )
        .color(l.t.ink)
        .w_full()
        .wrap()
        .min_h(24.0)
        .on_edit_opt(|s: &mut App| s.pad.asked.as_mut().map(|a| &mut a.q))
        .on_submit(|s: &mut App, _: &mut rune::Tx| s.pad_ask_more());
    c = c.child(row().w_full().gap(8.0).items_end().child(super::tall("pad-q-box", 120.0, field).grow(1.0).min_w(0.0).pb(4.0)).child(send));
    if l.phone {
        return Some(c.w_full());
    }
    let c = c
        .w(440.0_f32.min(l.width - l.side - 24.0))
        .radius(theme::round(16.0))
        .fill(l.t.bg)
        .border(1.0, l.t.line)
        .shadow(12.0, 36.0, l.t.shade);
    let on = app.pad.lines.iter().any(|x| x.id == a.line).then(|| format!("pad-{}", a.line));
    Some(match on {
        Some(on) => c.anchored(on, Side::Bottom, Align::Start, 6.0),
        None => c.anchored_rect([a.at[0], a.at[1] - 8.0, 1.0, 16.0], Side::Bottom, Align::Start, 8.0),
    })
}

/// A phone's bottom: what the selected words can do, the answer about them, or where the next line is written.
pub fn bottom(app: &App, l: &Look) -> Option<El> {
    if !l.phone {
        return None;
    }
    let bar = |c: El| Some(col().w_full().shrink_by(0.0).fill(l.t.bg).pb(l.bottom).child(el().w_full().h(1.0).fill(l.t.line)).child(c));
    if app.pad.asked.is_some() {
        return bar(asked(app, l)?);
    }
    if !app.pad.chosen.is_empty() {
        return Some(col().w_full().shrink_by(0.0).pb(l.bottom + 8.0).child(chosen(app, l).w_full()));
    }
    let key = |key: &'static str, icon: &'static rune::Icon, name: String| {
        super::pressable(key, &name, false, l)
            .shrink_by(0.0)
            .child(ic(icon, 16.0, l.t.ink))
            .child(text(name.clone()).font(theme::row_b()).color(l.t.ink).nowrap())
    };
    let strip = |c: El| c.key("pad-strip").w_full().px(12.0).py(8.0).gap(8.0).scroll_x().keeps_text_selection();
    if let Some(p) = app.pad_picked() {
        let several = (p.parts.len() > 1).then_some(p.parts.len());
        let mut r = row();
        for (k, icon, name, does) in tools(several) {
            r = r.child(key(k, icon, name).on_press(does));
        }
        return bar(strip(
            r.children(marks(l))
                .child(key("pad-more", &icons::MORE, "More".to_owned()).on_press(|s: &mut App, tx: &mut rune::Tx| s.pad_more(tx))),
        ));
    }
    // writing: what a keyboard's Tab and ⇧↵ do
    if let Some((id, _)) = &app.pad.edit {
        let (a, b, run) = (id.clone(), id.clone(), id.clone());
        return bar(strip(
            row()
                .child(key("pad-out", &icons::BACK, "Out".to_owned()).on_press(move |s: &mut App| s.pad_indent(&a, true)))
                .child(key("pad-in", &icons::SPLIT, "Subtask".to_owned()).on_press(move |s: &mut App| s.pad_indent(&b, false)))
                .child(key("pad-break", &icons::LIST, "New row".to_owned()).on_press(App::pad_break))
                .child(key("pad-go", &icons::PLAY, "Run".to_owned()).on_press(move |s: &mut App, tx: &mut rune::Tx| s.pad_go(&run, tx))),
        ));
    }
    if app.pad.sorting.is_some() {
        return None;
    }
    if let Some(live) = super::listen::live_small(app, l) {
        return Some(live);
    }
    if app.pad.reading.is_some() {
        return None;
    }
    Some(
        row()
            .w_full()
            .px(12.0)
            .pt(8.0)
            .gap(8.0)
            .pb(l.bottom.max(12.0))
            .shrink_by(0.0)
            .child(
                row()
                    .key("pad-add")
                    .role("button")
                    .label("Add a line")
                    .focusable(true)
                    .grow(1.0)
                    .min_w(0.0)
                    .h(44.0)
                    .px(16.0)
                    .center_y()
                    .radius(theme::round(12.0))
                    .fill(l.t.up)
                    .child(text("Add a line").font(theme::body()).color(l.t.mut_))
                    .on_press(|s: &mut App, tx: &mut rune::Tx| s.pad_add(tx)),
            )
            .children(super::listen::begin_small(app, l)),
    )
}
