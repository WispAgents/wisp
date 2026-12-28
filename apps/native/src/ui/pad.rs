//! The Pad as a list: lines you write in place, the ones that can run with a circle before them and where they stand after.

use std::rc::Rc;

use rune::{El, Span, TextStyle, col, el, row, text, text_input};
use wisp_pad_api::{Goes, Line, Question, Sorted};
use wisp_pad_core::outline;
use wisp_pad_core::stand::{self, Stand, Where};
use wisp_pad_core::words::{self, Kind, kind};

use super::{COLUMN, Look, button, header, ic, icon_button, icons, key_hint, listen, pad_board, pad_tools};
use crate::pad::{EDIT, Prop, STEP_W, drawn};
use crate::state::App;
use crate::theme;

/// What a row keeps free at its sides, where its fill shows under the pointer.
const SIDE: f32 = 12.0;
/// Before a line's words: its mark and the room after it.
const MARK: f32 = 28.0;
/// How wide the button that runs a line is, with its keys.
const RUN: f32 = 76.0;

/// The four columns side by side.
const BOARD: f32 = 1248.0;

pub fn view(app: &App, l: &Look) -> El {
    let lines = Rc::new(app.pad_lines());
    let read = app.pad.reading.as_ref().and_then(|id| outline::at(&lines, id)).and_then(|i| Some((i, lines[i].heard.clone()?)));
    let board = app.pad.board && app.pad.sorting.is_none() && read.is_none();
    let pad = if l.phone { 4.0 } else { 12.0 };
    let wide = if board { BOARD } else { COLUMN + SIDE * 2.0 };
    let body = match () {
        () if read.is_some() => read.as_ref().map_or_else(el, |(i, h)| listen::page(app, &lines, *i, h, l)),
        () if app.pad.sorting.is_some() => sorting(app, &lines, l),
        () if board => pad_board::view(app, &lines, l),
        () => list(app, &lines, l),
    };
    let page = col()
        .w_full()
        .max_w(wide)
        .pt(if l.phone { 0.0 } else { 24.0 })
        .pb(60.0)
        .children((!l.phone && read.is_none()).then(|| top(app, l)))
        .children(listen::live(app, l))
        .child(body);
    let title = l.phone.then_some("Pad");
    let mut all = col()
        .w_full()
        .h_full()
        .child(header(title, None, Vec::new(), l))
        .children((l.phone && read.is_none()).then(|| ways(app, l).px(16.0).pb(8.0)));
    if l.phone && board {
        all = all.child(pad_board::tabs(app, &lines, l));
    }
    all.child(
        col()
            .key("pad")
            .grow(1.0)
            .min_h(0.0)
            .w_full()
            .scroll(rune::ScrollSpec::default())
            .child(row().w_full().justify_center().px(pad).child(page))
            .on_pointer_move_local(|s: &mut App, p: rune::PointerEvent, tx: &mut rune::Tx| {
                s.at.set([p.window_x, p.window_y]);
                tx.live_only();
            }),
    )
    .children(pad_tools::bottom(app, l))
}

/// The page's name, what it's for, and the way it's looked at.
fn top(app: &App, l: &Look) -> El {
    let n = app.pad.sorting.as_ref().map(|x| x.ids.len());
    let says = match n {
        Some(n) if app.pad.sorting.as_ref().is_some_and(|x| x.busy) => format!("You pasted {n} lines. Seeing where each would go."),
        Some(n) => format!("You pasted {n} lines. This is where each would go."),
        None if app.pad.board => "The same lines, by where they stand. Drag one to Working to start it.".to_owned(),
        None => "Write anything, markdown works. Run a line when it's ready.".to_owned(),
    };
    let name = super::words("line", "Pad".to_owned(), theme::title(), l.t.ink).grow(1.0);
    let line = row().w_full().gap(16.0).items_start().child(name).child(ways(app, l).shrink_by(0.0));
    // under both: a long project name takes nothing from it
    col().w_full().px(SIDE).mb(24.0).child(line).child(super::words("sub", says, theme::body(), l.t.mut_).mt(4.0))
}

fn ways(app: &App, l: &Look) -> El {
    let one = |board: bool, i: &'static rune::Icon, name: &'static str| {
        let on = app.pad.board == board;
        let c = if on { l.t.ink } else { l.t.mut_ };
        let b = row()
            .key(if board { "pad-board" } else { "pad-list" })
            .role("radio")
            .checked(on)
            .label(name)
            .focusable(true)
            .h(l.tall(32.0) - 4.0)
            .px(12.0)
            .gap(8.0)
            .center()
            .radius(theme::round(8.0))
            .child(ic(i, 16.0, c))
            .child(text(name).font(theme::row_b()).color(c).nowrap());
        let b = if on { b.fill(if l.t.dark { l.t.line } else { l.t.bg }) } else { b };
        b.on_press(move |s: &mut App| {
            s.pad_rest();
            s.pad.board = board;
            s.keep();
        })
    };
    let both = row()
        .key("pad-ways")
        .role("radiogroup")
        .label("How it's shown")
        .padding(2.0)
        .gap(2.0)
        .radius(theme::round(8.0))
        .fill(l.t.up)
        .shrink_by(0.0)
        .child(one(false, &icons::LIST, "List"))
        .child(one(true, &icons::BOARD, "Board"));
    let project = super::settings::shown("pad-project", Some((&icons::FOLDER, l.t.mut_)), app.pad_project_name(), l)
        .max_w(if l.phone { 160.0 } else { 220.0 })
        .shrink()
        .min_w(0.0)
        .on_press(|s: &mut App, tx: &mut rune::Tx| s.pad_projects_menu(tx));
    if l.phone {
        row().w_full().gap(8.0).justify_between().child(project).child(both)
    } else {
        row().gap(8.0).children(listen::begin(app, l)).child(both).child(project)
    }
}

/// A drag of a line, wherever it's let go.
pub struct Held;

fn list(app: &App, lines: &Rc<Vec<Line>>, l: &Look) -> El {
    // the note that listens is the row over them all
    let live = app.listen_here().and_then(|x| outline::at(lines, &x.id));
    let mut c = col().key("lines").w_full().selection_group(true).on_selection_change(App::pad_picking);
    let all = if lines.len() > crate::pad::MANY {
        let (keys, all, l) = (lines.clone(), lines.clone(), *l);
        let key = move |i: usize| keys.get(i).map_or_else(String::new, |x| format!("at-{}", x.id));
        let rows = col().w_full().growth(rune::GrowthSpec::default());
        vec![rows.virtual_rows(lines.len(), 36.0, move |_: &App, i| key(i).into(), move |s: &App, i| under(s, &all, i, &l))]
    } else {
        (0..lines.len()).filter(|i| live != Some(*i)).map(|i| under(app, lines, i, l)).collect()
    };
    c = c.children(all);
    let writes = app.pad.edit.is_some();
    let c = c.children((!l.phone && (!writes || !lines.last().is_some_and(blank))).then(|| add(lines.is_empty() && app.pad.heard, l)));
    c.children(noticed(app, l))
}

/// A line, and what's proposed for it.
pub fn under(app: &App, lines: &Rc<Vec<Line>>, i: usize, l: &Look) -> El {
    let r = one(app, lines, i, l);
    let r = match lines[i].heard.as_ref().and_then(|h| listen::todo(&lines[i], h, l)) {
        // on its own page they're in a place of their own
        Some(t) if app.pad.reading.is_none() => col().key(format!("of-{}", lines[i].id)).w_full().child(r).child(t),
        _ => r,
    };
    match app.pad.prop.as_ref().filter(|p| p.line == lines[i].id) {
        Some(p) => col().key(format!("of-{}", lines[i].id)).w_full().child(r).child(proposed(p, lines[i].depth, l)),
        None => r,
    }
}

fn blank(x: &Line) -> bool {
    kind(x) == Kind::Blank
}

fn add(first: bool, l: &Look) -> El {
    let words = if first { "Write the first thing on your mind" } else { "Add a line" };
    row()
        .key("pad-add")
        .role("button")
        .label("Add a line")
        .focusable(true)
        .w_full()
        .px(SIDE)
        .py(6.0)
        .gap(MARK - 16.0)
        .radius(theme::round(8.0))
        .hover_fill(l.t.up)
        .child(row().h(24.0).center_y().child(ic(&icons::PLUS, 16.0, l.t.mut_)))
        .child(text(words).font(body()).color(l.t.mut_).truncate())
        .on_press(|s: &mut App, tx: &mut rune::Tx| s.pad_add(tx))
}

/// A line's own words: a little more room between two of them than an answer has.
pub fn body() -> TextStyle {
    theme::body().lh(24.0)
}

fn one(app: &App, lines: &Rc<Vec<Line>>, i: usize, l: &Look) -> El {
    let x = &lines[i];
    let id = x.id.clone();
    let what = kind(x);
    let at = app.pad_stand(x);
    let deep = f32::from(x.depth) * if l.phone { 20.0 } else { STEP_W };
    let edits = app.pad.edit.as_ref().filter(|e| e.0 == id);
    let chosen = app.pad.chosen.contains(&id);
    let words = match (edits, &x.heard) {
        (_, Some(h)) => listen::note(app, x, h, l),
        (Some((_, e)), _) => writes(app, e, what, l),
        (None, _) => says(x, what, at.stand == Stand::Done, l),
    };
    let sub = if l.phone && what != Kind::Heard { state_under(app, lines, i, &at, l) } else { None };
    let mut r = row()
        .key(format!("pad-{id}"))
        .w_full()
        .pl(SIDE + deep)
        .pr(SIDE)
        .py(if l.phone { 8.0 } else { 6.0 })
        .gap(MARK - 16.0)
        .items_start()
        .radius(theme::round(8.0))
        .hover_group()
        .hover_fill(l.t.up)
        .child(mark(app, lines, i, &at, chosen, l))
        .child(col().grow(1.0).min_w(0.0).child(words).children(files(x, l)).children(sub))
        .child(end(app, lines, i, &at, edits.is_some(), l));
    if chosen {
        r = r.fill(l.t.up);
    }
    // a heading begins something: room over it, unless it's the first thing there
    if what == Kind::Heading && i > 0 {
        r = r.mt(20.0);
    }
    if app.pad.held.as_deref() == Some(id.as_str()) {
        r = r.dim(0.4);
    }
    let menu = id.clone();
    r = r.on_secondary_press(move |s: &mut App, at: rune::PointerPress, tx: &mut rune::Tx| s.pad_menu(&menu, at, tx));
    if !l.finger {
        r = r.child(grip(x, deep, l));
    }
    lands(app, lines, i, onto(r, &id, true), l)
}

/// What it's moved by: beside the row, only under the pointer.
fn grip(x: &Line, deep: f32, l: &Look) -> El {
    let menu = x.id.clone();
    let key = format!("grip-{}", x.id);
    let on = key.clone();
    held(
        row()
            .key(key)
            .role("button")
            .label("Move this line")
            .absolute(deep - 8.0, 6.0)
            .size(16.0, 24.0)
            .center()
            .cursor(rune::Cursor::Grab)
            .group_opacity(0.0, 1.0)
            .child(ic(&icons::GRIP, 14.0, l.t.mut_))
            .on_press(move |s: &mut App, tx: &mut rune::Tx| s.pad_menu(&menu, on.as_str(), tx)),
        x,
        l,
    )
}

/// Something a line is picked up by.
pub fn held(e: El, x: &Line, l: &Look) -> El {
    let (up, look, words) = (x.id.clone(), *l, words::title(&x.text));
    e.draggable(|_: &App| Some(rune::DragPayload::new(Held)))
        .drag_preview(move |_: &App| {
            let l = &look;
            row()
                .max_w(320.0)
                .px(12.0)
                .py(8.0)
                .radius(theme::round(8.0))
                .fill(l.t.bg)
                .border(1.0, l.t.line)
                .shadow(8.0, 24.0, l.t.shade)
                .child(text(words.clone()).font(theme::row()).color(l.t.ink).truncate())
        })
        .on_payload_drag_start(move |s: &mut App, _: &rune::DragPayload, _: &mut rune::Tx| {
            s.pad_rest();
            s.pad.held = Some(up.clone());
        })
        .on_payload_drag_end(|s: &mut App, _: rune::PayloadDragOutcome, _: &mut rune::Tx| s.pad_let_go())
}

/// Where a line in hand can be let go: over the first half of it goes before, over the rest after.
pub fn onto(e: El, id: &str, deep: bool) -> El {
    let (over, on) = (id.to_owned(), id.to_owned());
    let of = move |p: &rune::PointerEvent| (p.y > p.h / 2.0, deep.then_some(p.x + 8.0));
    e.accepts_payload(|_: &App, p: &rune::DragPayload| p.downcast_ref::<Held>().is_some())
        .on_payload_hover(move |s: &mut App, p: &rune::PayloadHover, _: &mut rune::Tx| match p.point() {
            Some(at) => {
                let (after, into) = of(&at);
                s.pad_over(&over, after, into);
            }
            None => s.pad.over = None,
        })
        .on_payload_drop(move |s: &mut App, _: &rune::DragPayload, at: rune::PointerEvent, _: &mut rune::Tx| {
            let (after, into) = of(&at);
            s.pad_over(&on, after, into);
            s.pad_land();
        })
}

/// A line where the one in hand would go, as far in as it would be.
fn lands(app: &App, lines: &[Line], i: usize, r: El, l: &Look) -> El {
    let Some((to, depth)) = app.pad.over.filter(|_| app.pad.held.is_some()) else { return r };
    let last = i + 1 == lines.len() && to == lines.len();
    if to != i && !last {
        return r;
    }
    let x = SIDE + MARK + f32::from(depth) * STEP_W;
    let bar = el().key("pad-lands").absolute(x, -1.0).w(240.0).h(2.0).radius(1.0).fill(l.t.run);
    if last { col().w_full().child(r).child(el().w_full().h(0.0).child(bar)) } else { r.child(bar) }
}

/// What stands before a line: a circle to choose it by, or how its task is.
fn mark(app: &App, lines: &[Line], i: usize, at: &Where, chosen: bool, l: &Look) -> El {
    let x = &lines[i];
    let cell = row().size(16.0, 24.0).center().shrink_by(0.0);
    let ring = || el().size(12.0, 12.0).radius(6.0).border(1.4, l.t.mut_);
    let sign = match at.stand {
        _ if kind(x) == Kind::Heard => x.heard.as_ref().map(|h| ic(listen::sign(h.hears), 16.0, l.t.mut_)),
        _ if kind(x) != Kind::Do => None,
        Stand::Working => Some(super::at_work(14.0, l)),
        Stand::Needs => Some(super::asks(l)),
        Stand::Done => Some(ic(&icons::CHECK, 16.0, l.t.fin)),
        Stand::Open if chosen => Some(super::leaves::tick(true, l)),
        Stand::Open => Some(ring()),
    };
    let choosable = at.stand == Stand::Open && !outline::leaves(lines, i).is_empty() && kind(x) == Kind::Do;
    let id = x.id.clone();
    let mut m = cell.key(format!("mark-{id}")).children(sign);
    if choosable {
        m = m
            .role("checkbox")
            .checked(chosen)
            .label(format!("Choose {}", words::title(&x.text)))
            .focusable(true)
            .on_press(move |s: &mut App| s.pad_choose(&id));
    }
    // under a finger its words are for selecting, so this end of it is what moves
    if l.finger && app.pad.edit.is_none() { held(m, x, l) } else { m }
}

/// The field, in the place and the letters of the line it writes.
pub fn writes(app: &App, e: &rune::TextEdit, what: Kind, l: &Look) -> El {
    text_input(e, if what == Kind::Heading { theme::strong().lh(24.0) } else { body() })
        .key(EDIT)
        .label("A line")
        .placeholder("Write a line, or # a heading", l.t.mut_)
        .spellcheck(app.spells)
        .color(l.t.ink)
        .w_full()
        .wrap()
        .min_h(24.0)
        .on_edit_opt(|s: &mut App| s.pad_edited())
        .on_input_change(|s: &mut App, _: &mut rune::Tx| s.pad_typed())
        .on_input_paste(|s: &mut App, c: &rune::ClipboardContent, tx: &mut rune::Tx| s.pad_pasted(c, tx))
        .on_input_key(|s: &mut App, k: &rune::KeyEvent, tx: &mut rune::Tx| s.pad_key(k, tx))
}

/// A line's words as they read. What's under the first is quieter.
pub fn says(x: &Line, what: Kind, done: bool, l: &Look) -> El {
    says_in(x, if what == Kind::Heading { theme::strong().lh(24.0) } else { body() }, done, l)
}

pub fn says_in(x: &Line, font: TextStyle, done: bool, l: &Look) -> El {
    let mut c = col().w_full().min_h(24.0);
    let mut code: Option<Vec<&str>> = None;
    let all: Vec<&str> = x.text.split('\n').collect();
    for (n, own) in all.iter().enumerate() {
        let press = {
            let id = x.id.clone();
            move |s: &mut App, tx: &mut rune::Tx| s.pad_pressed(&id, n, tx)
        };
        let key = format!("pt-{}/{n}", x.id);
        if own.trim_start().starts_with("```") {
            if let Some(held) = code.take() {
                c = c.child(fenced(&key, &held, l).on_press(press));
            } else {
                code = Some(Vec::new());
            }
            continue;
        }
        if let Some(held) = &mut code {
            held.push(own);
            // a fence nobody closed is code to the end
            if n + 1 == all.len() {
                c = c.child(fenced(&key, held, l).on_press(press));
            }
            continue;
        }
        let ink = if n > 0 || done { l.t.mut_ } else { l.t.ink };
        let words = rich(drawn(own, n == 0), if n == 0 { font } else { theme::row() }, ink, l).key(key).selectable(true);
        let bullet = n > 0 && matches!(own.trim_start().get(..2), Some("- " | "* "));
        let line = if bullet {
            let dot = row().h(20.0).center_y().shrink_by(0.0).child(el().size(4.0, 4.0).radius(2.0).fill(l.t.mut_));
            row().w_full().gap(12.0).pl(4.0).items_start().child(dot).child(words.wrap_anywhere().grow(1.0).min_w(0.0))
        } else {
            row().w_full().min_h(if n == 0 { 24.0 } else { 20.0 }).child(words.wrap_anywhere().w_full())
        };
        let line = if n > 0 { line.mt(2.0) } else { line };
        c = c.child(line.cursor(rune::Cursor::Text).on_press(press));
    }
    c
}

fn fenced(key: &str, held: &[&str], l: &Look) -> El {
    let words = text(held.join("\n")).key(key.to_owned()).font(theme::CODE).color(l.t.ink).selectable(true).nowrap();
    col().key(format!("code-{key}")).w_full().mt(4.0).px(12.0).py(8.0).radius(theme::round(8.0)).fill(l.t.up).scroll_x().child(words)
}

/// Inline markdown, set.
pub fn rich(said: &str, font: TextStyle, ink: rune::Color, l: &Look) -> El {
    let (mut all, mut spans) = (String::new(), Vec::new());
    let n = |x: usize| u32::try_from(x).unwrap_or(u32::MAX);
    for p in words::inline(said) {
        let from = all.len();
        all.push_str(&p.text);
        if p.bold || p.italic || p.code || p.strike || p.link.is_some() {
            spans.push(Span {
                start: n(from),
                end: n(all.len()),
                weight: p.bold.then_some(650.0),
                mono: p.code,
                size: p.code.then_some(13.0),
                color: p.strike.then_some(l.t.mut_),
                bg: p.code.then_some(l.t.hov),
                bg_pad: if p.code { 2.0 } else { 0.0 },
                underline: p.link.is_some().then_some(ink),
                italic: p.italic,
            });
        }
    }
    text(all).font(font).color(ink).spans(spans).span_radius(5.0)
}

fn files(x: &Line, l: &Look) -> Option<El> {
    if x.files.is_empty() {
        return None;
    }
    let one = |f: &wisp_pad_api::File| {
        let (id, file) = (x.id.clone(), f.id.clone());
        let icon = if f.mime.starts_with("image/") { &icons::PICTURE } else { &icons::FILE };
        row()
            .key(format!("file-{file}"))
            .h(28.0)
            .max_w(240.0)
            .pl(8.0)
            .gap(6.0)
            .center_y()
            .radius(theme::round(8.0))
            .fill(l.t.up)
            .child(ic(icon, 14.0, l.t.mut_))
            .child(text(f.name.clone()).font(theme::small()).color(l.t.ink).truncate().shrink().min_w(0.0))
            .child(
                icon_button(&format!("drop-{file}"), &icons::X, &format!("Take {} off", f.name), l)
                    .on_press(move |s: &mut App| s.pad_detach(&id, &file)),
            )
    };
    Some(row().w_full().mt(4.0).gap(8.0).flex_wrap().children(x.files.iter().map(one)))
}

/// The words on a line's right: how its task stands, how far its parts are, or that it's only a thought.
pub fn state_words(app: &App, lines: &[Line], i: usize, at: &Where) -> String {
    let x = &lines[i];
    match kind(x) {
        Kind::Heard => x.heard.as_ref().map_or_else(String::new, |h| listen::end_words(app, lines, i, h)),
        Kind::Heading | Kind::Blank => String::new(),
        Kind::Note if x.done.is_none() => "Just a thought".to_owned(),
        _ if !at.words.is_empty() => at.words.clone(),
        _ => stand::parts_done(lines, i, |t| app.task(t)).map_or_else(String::new, |(n, m)| format!("{n} of {m} done")),
    }
}

fn state_under(app: &App, lines: &[Line], i: usize, at: &Where, l: &Look) -> Option<El> {
    let said = state_words(app, lines, i, at);
    let c = if at.stand == Stand::Needs { l.t.ask } else { l.t.mut_ };
    (!said.is_empty()).then(|| text(said).font(theme::small()).color(c).truncate().w_full().mt(2.0))
}

/// Whether a line, or a part of it, can still start.
pub fn runs(lines: &[Line], i: usize) -> bool {
    lines[i].task.is_none()
        && lines[i].done.is_none()
        && kind(&lines[i]) == Kind::Do
        && outline::leaves(lines, i).iter().any(|k| lines[*k].task.is_none() && lines[*k].done.is_none())
}

/// Its right end: the way into its task, or what starts it.
fn end(app: &App, lines: &Rc<Vec<Line>>, i: usize, at: &Where, edits: bool, l: &Look) -> El {
    let x = &lines[i];
    let id = x.id.clone();
    if let Some(t) = x.task.clone() {
        return opens(app, lines, i, at, &t, !l.phone, l);
    }
    let run = runs(lines, i);
    if l.phone {
        return row().h(24.0).center_y().shrink_by(0.0).children(run.then(|| {
            icon_button(&format!("run-{id}"), &icons::PLAY, "Run it", l)
                .on_press(move |s: &mut App, tx: &mut rune::Tx| s.pad_run(std::slice::from_ref(&id), false, tx))
        }));
    }
    let said = state_words(app, lines, i, at);
    let words = (!said.is_empty()).then(|| text(said).font(theme::small()).color(l.t.mut_).nowrap());
    let r = row().h(24.0).gap(12.0).center_y().justify_end().shrink_by(0.0);
    if !run || l.finger || edits {
        return r.children(words).children(run.then(|| go(&id, true, l)));
    }
    // under the pointer the button is where the words are
    r.min_w(RUN)
        .children(words.map(|w| w.group_opacity(1.0, 0.0)))
        .child(row().pin_frac(None, Some(0.0), Some(0.0), None).child(go(&id, true, l).group_opacity(0.0, 1.0)))
}

/// The black button that starts a line.
pub fn go(id: &str, hint: bool, l: &Look) -> El {
    let id = id.to_owned();
    let b = row()
        .h(if l.finger { 32.0 } else { 24.0 })
        .px(if l.finger { 12.0 } else { 8.0 })
        .gap(8.0)
        .center()
        .radius(theme::round(6.0))
        .fill(l.t.main)
        .child(text("Run").font(theme::small_b()).color(l.t.on_main))
        .children((hint && !l.finger).then(|| key_hint("\u{2318}\u{21a9}", l).color(l.t.on_main.alpha(0.7))));
    // a finger's reach is taller than what's drawn
    row()
        .key(format!("run-{id}"))
        .role("button")
        .label("Run it")
        .focusable(true)
        .h(l.tall(24.0))
        .center_y()
        .child(b)
        .on_press(move |s: &mut App, tx: &mut rune::Tx| s.pad_run(std::slice::from_ref(&id), false, tx))
}

/// How a line's task stands, and the way into it.
pub fn opens(app: &App, lines: &[Line], i: usize, at: &Where, task: &str, says: bool, l: &Look) -> El {
    let x = &lines[i];
    let c = if at.stand == Stand::Needs { l.t.ask } else { l.t.mut_ };
    let said = state_words(app, lines, i, at);
    let to = task.to_owned();
    let r = row()
        .key(format!("open-{}", x.id))
        .role("button")
        .label(format!("Open its task. {said}"))
        .focusable(true)
        .h(24.0)
        .px(6.0)
        .gap(6.0)
        .center_y()
        .max_w(280.0)
        .shrink_by(0.0)
        .radius(theme::round(6.0))
        .hover_fill(l.t.hov)
        .children(says.then(|| text(said).font(theme::small()).color(c).truncate().shrink().min_w(0.0)))
        .child(ic(&icons::CHEV, 14.0, c));
    // asked for and not begun yet: there's nothing to open
    if to.is_empty() { r } else { r.on_press(move |s: &mut App| s.pad_open(&to)) }
}

/// What an agent proposes, right under the line.
fn proposed(p: &Prop, depth: u8, l: &Look) -> El {
    let deep = f32::from(depth) * STEP_W;
    let c = col().key("pad-prop").w_full().pl(SIDE + MARK + deep).pr(SIDE).pt(4.0).pb(12.0).gap(8.0);
    let split = p.what == Question::Split;
    let discard = || button("prop-no", if split { "Discard" } else { "Keep mine" }, false, l).on_press(App::pad_discard);
    if p.busy {
        let says = if split { "Reading the project to break it into tasks" } else { "Reading the project to say it better" };
        return c.child(
            row()
                .w_full()
                .gap(12.0)
                .center_y()
                .child(super::at_work(14.0, l))
                .child(super::shine(says, theme::row(), l))
                .child(button("prop-stop", "Stop", false, l).on_press(App::pad_discard)),
        );
    }
    if !p.bad.is_empty() {
        return c
            .child(super::wrong("prop-bad", p.bad.clone(), l))
            .child(row().child(button("prop-no", "Close", false, l).on_press(App::pad_discard)));
    }
    if !split {
        return c.child(rich(&p.text, body(), l.t.ink, l).key("prop-text").wrap_anywhere().w_full()).child(
            row()
                .gap(8.0)
                .child(button("prop-use", "Use this", true, l).on_press(|s: &mut App, tx: &mut rune::Tx| s.pad_accept(false, tx)))
                .child(discard()),
        );
    }
    let n = p.parts.iter().filter(|x| x.1).count();
    let one = |(i, (words, on)): (usize, &(String, bool))| {
        row()
            .key(format!("part-{i}"))
            .role("checkbox")
            .checked(*on)
            .label(words.clone())
            .focusable(true)
            .w_full()
            .min_h(l.tall(28.0))
            .gap(8.0)
            .items_start()
            .child(row().h(24.0).center_y().child(super::leaves::tick(*on, l)))
            .child(rich(words, body(), if *on { l.t.ink } else { l.t.mut_ }, l).wrap_anywhere().grow(1.0).min_w(0.0))
            .on_press(move |s: &mut App| {
                if let Some(x) = s.pad.prop.as_mut().and_then(|p| p.parts.get_mut(i)) {
                    x.1 = !x.1;
                }
            })
    };
    let mut acts = row().gap(8.0).flex_wrap();
    if n > 0 {
        acts = acts
            .child(button("prop-run", &format!("Run {n}"), true, l).on_press(|s: &mut App, tx: &mut rune::Tx| s.pad_accept(true, tx)))
            .child(button("prop-keep", "Keep as lines", false, l).on_press(|s: &mut App, tx: &mut rune::Tx| s.pad_accept(false, tx)));
    }
    c.children(p.parts.iter().enumerate().map(one)).child(acts.child(discard()))
}

/// What agents came across while they worked: yours only when you keep it.
fn noticed(app: &App, l: &Look) -> Option<El> {
    let all = app.pad_noticed();
    if all.is_empty() {
        return None;
    }
    let one = |x: &Line| {
        let (keep, drop) = (x.id.clone(), x.id.clone());
        let from = x.from.as_ref().map(|f| format!("from {}", f.title));
        row()
            .key(format!("noticed-{}", x.id))
            .w_full()
            .px(SIDE)
            .py(6.0)
            .gap(MARK - 16.0)
            .items_start()
            .radius(theme::round(8.0))
            .hover_fill(l.t.up)
            .child(row().size(16.0, 24.0).center().shrink_by(0.0).child(ic(&icons::PLUS, 16.0, l.t.mut_)))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .child(rich(&x.text, body(), l.t.ink, l).wrap_anywhere().w_full())
                    .children(from.map(|f| text(f).font(theme::small()).color(l.t.mut_).truncate().w_full())),
            )
            .child(
                row()
                    .h(24.0)
                    .gap(4.0)
                    .center_y()
                    .shrink_by(0.0)
                    .child(
                        row()
                            .key(format!("keep-{keep}"))
                            .role("button")
                            .label("Keep this line")
                            .focusable(true)
                            .h(l.tall(28.0))
                            .px(8.0)
                            .center()
                            .radius(theme::round(8.0))
                            .hover_fill(l.t.hov)
                            .child(text("Keep").font(theme::small_b()).color(l.t.ink))
                            .on_press(move |s: &mut App| s.pad_keep(&keep)),
                    )
                    .child(icon_button(&format!("no-{drop}"), &icons::X, "Not this", l).on_press(move |s: &mut App| s.pad_dismiss(&drop))),
            )
    };
    let head = text("Agents noticed").font(theme::small()).color(l.t.mut_).px(SIDE).pt(32.0).pb(8.0);
    Some(col().key("noticed").w_full().child(head).children(all.iter().map(one)))
}

/// Pasted lines, and where each would go: nothing starts before you say so.
fn sorting(app: &App, lines: &Rc<Vec<Line>>, l: &Look) -> El {
    let Some(x) = &app.pad.sorting else { return el() };
    let mut c = col().key("sorting").w_full();
    if l.phone {
        let says = if x.busy { "Seeing where each would go" } else { "This is where each would go" };
        c = c.child(text(says).font(theme::row()).color(l.t.mut_).px(SIDE).pb(8.0));
    }
    for id in &x.ids {
        let Some(line) = lines.iter().find(|l| l.id == *id) else { continue };
        let goes = x.goes.iter().find(|g| g.id == *id);
        let done = goes.is_some_and(|g| matches!(g.goes, Goes::Merged | Goes::Same));
        let sign = match goes.map(|g| g.goes) {
            Some(Goes::Merged) => Some(ic(&icons::CHECK, 16.0, l.t.fin)),
            Some(Goes::Note) => None,
            _ => Some(el().size(12.0, 12.0).radius(6.0).border(1.4, l.t.mut_)),
        };
        let words = says(line, Kind::Do, done, l).inert();
        let chip = goes.map(|g| chip(g, l));
        let mut r = row()
            .key(format!("sort-{id}"))
            .w_full()
            .px(SIDE)
            .py(6.0)
            .gap(MARK - 16.0)
            .items_start()
            .child(row().size(16.0, 24.0).center().shrink_by(0.0).children(sign));
        r = if l.phone {
            r.child(col().grow(1.0).min_w(0.0).child(words).children(chip))
        } else {
            r.child(col().grow(1.0).min_w(0.0).child(words)).children(chip)
        };
        c = c.child(r);
    }
    let (new, sent) = app.pad_counts();
    let mut acts = row().w_full().px(SIDE).pt(24.0).gap(8.0).center_y().flex_wrap();
    if x.busy {
        acts = acts.child(super::at_work(14.0, l));
    } else if x.bad.is_empty() {
        let says = match (new, sent) {
            (0, 0) => "Done".to_owned(),
            (n, 0) => format!("Start {n}"),
            (0, m) => format!("Send {m}"),
            (n, m) => format!("Start {n}, send {m}"),
        };
        acts = acts.child(button("sort-go", &says, true, l).on_press(|s: &mut App, tx: &mut rune::Tx| s.pad_sorted(tx)));
    }
    acts = acts
        .child(button("sort-keep", "Just keep them", false, l).on_press(App::pad_just_keep))
        .child(text("Nothing runs until you say so").font(theme::row()).color(l.t.mut_).pl(4.0));
    c.children((!x.bad.is_empty()).then(|| super::wrong("sort-bad", x.bad.clone(), l).px(SIDE).pt(16.0))).child(acts)
}

fn chip(g: &Sorted, l: &Look) -> El {
    let (icon, says) = match g.goes {
        Goes::New => (Some(&icons::PLUS), "New task".to_owned()),
        Goes::Task => (Some(&icons::BACK), format!("Follow-up to {}", g.name)),
        Goes::Same => (Some(&icons::LIST), "Same as a line you have".to_owned()),
        Goes::Merged => (None, g.pr.map_or_else(|| "Already merged".to_owned(), |n| format!("Already merged, #{n}"))),
        Goes::Note => (None, "Stays a note".to_owned()),
    };
    let id = g.id.clone();
    row()
        .key(format!("goes-{id}"))
        .role("button")
        .label(format!("{says}. Change where it goes"))
        .focusable(true)
        .h(l.tall(24.0))
        .max_w(if l.phone { l.width - 80.0 } else { 300.0 })
        .px(if l.phone { 0.0 } else { 6.0 })
        .gap(6.0)
        .center_y()
        .shrink_by(0.0)
        .radius(theme::round(6.0))
        .hover_fill(l.t.hov)
        .children(icon.map(|i| ic(i, 14.0, l.t.mut_)))
        .child(text(says).font(theme::small()).color(l.t.mut_).truncate().shrink().min_w(0.0))
        .child(ic(&icons::CHEV, 12.0, l.t.mut_).rotate(std::f32::consts::FRAC_PI_2))
        .on_press(move |s: &mut App, tx: &mut rune::Tx| s.pad_goes_menu(&id, tx))
}

/// A task's top, with the way back to its line when it was opened from here.
pub fn led(app: &App, head: El, lead: &str, l: &Look) -> El {
    if !app.pad.back || !lead.is_empty() {
        return head;
    }
    row().w_full().pl(12.0 + l.inset()).center_y().child(back(l)).child(head.shrink())
}

fn back(l: &Look) -> El {
    row()
        .key("to-pad")
        .role("button")
        .label("Back to the Pad")
        .focusable(true)
        .h(l.tall(32.0))
        .px(8.0)
        .gap(6.0)
        .center_y()
        .shrink_by(0.0)
        .radius(theme::round(8.0))
        .hover_fill(l.t.hov)
        .child(ic(&icons::CHEV, 14.0, l.t.mut_).rotate(std::f32::consts::PI))
        .child(text("Pad").font(theme::row()).color(l.t.mut_).nowrap())
        .on_press(|s: &mut App| s.go(crate::state::Page::Pad))
}

#[cfg(test)]
mod tests {
    use rune::{Env, Key, KeyEvent, Mods, Runtime};
    use serde_json::json;
    use wisp_protocol::Row;

    use crate::link::{Link, News};
    use crate::state::{App, Page};

    /// The Pad of `/code/app`, open: `(text, depth, task)`, named `a`, `b`, …
    fn open(lines: &[(&str, u8, Option<&str>)], size: (f32, f32)) -> Runtime<App> {
        let mut a = App::with(Link::offline());
        a.loaded = true;
        a.conf.insert(crate::pad::SHOW.to_owned(), json!(true));
        a.pad.project = Some("/code/app".to_owned());
        let mut rt = Runtime::new(a, crate::ui::view, size, Env::new(false, 1.0));
        let rows: Vec<Row> = (b'a'..)
            .zip(lines)
            .map(|(id, (text, depth, task))| {
                let id = char::from(id).to_string();
                let mut body =
                    json!({ "id": id, "project": "/code/app", "ord": f64::from(id.as_bytes()[0]), "text": text, "depth": depth });
                if let Some(t) = task {
                    body["task"] = json!(t);
                }
                Row { e: wisp_pad_api::KIND.to_owned(), id: id.clone(), v: json!({ "id": id, "project": "/code/app", "body": body }) }
            })
            .collect();
        let tasks = lines.iter().filter_map(|l| l.2).map(|t| Row {
            e: "session".to_owned(),
            id: t.to_owned(),
            v: json!({ "id": t, "state": "running", "title": format!("Task {t}"), "updated_at": 1, "cwd": "/code/app" }),
        });
        let tasks: Vec<Row> = tasks.collect();
        rt.update(move |s, _| {
            s.go(Page::Pad);
            s.hear(vec![News::Snapshot("list".to_owned(), tasks), News::Snapshot(wisp_pad_api::TOPIC.to_owned(), rows)]);
        });
        rest(&mut rt);
        rt
    }

    fn rest(rt: &mut Runtime<App>) {
        for _ in 0..8 {
            rt.frame(0.05);
        }
    }

    fn key(rt: &mut Runtime<App>, key: Key, mods: Mods) {
        rt.key(KeyEvent { key, mods });
        rest(rt);
    }

    fn press(rt: &mut Runtime<App>, k: &str) {
        let (x, y) = rt.find(k).unwrap_or_else(|| panic!("{k} isn't there"));
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rest(rt);
    }

    fn typed(rt: &mut Runtime<App>, words: &str) {
        for c in words.chars() {
            key(rt, Key::Text(c.to_string()), Mods::default());
        }
    }

    fn shape(rt: &Runtime<App>) -> Vec<(String, u8)> {
        rt.state.pad_lines().into_iter().map(|l| (l.text, l.depth)).collect()
    }

    const NONE: Mods = Mods { cmd: false, shift: false, alt: false, ctrl: false, logo: false };

    #[test]
    fn you_write_in_a_line_go_on_with_enter_and_make_a_subtask_with_tab() {
        let mut rt = open(&[("Fix the build", 0, None)], (1280.0, 800.0));
        press(&mut rt, "pt-a/0");
        assert_eq!(rt.state.pad.edit.as_ref().map(|e| e.0.as_str()), Some("a"), "a press on its words writes in it");
        rt.state.pad_edited().unwrap().set_caret(13);
        key(&mut rt, Key::Enter, NONE);
        typed(&mut rt, "on ci");
        key(&mut rt, Key::Tab, NONE);
        assert_eq!(shape(&rt), [("Fix the build".to_owned(), 0), ("on ci".to_owned(), 1)]);
        key(&mut rt, Key::Enter, Mods { shift: true, ..NONE });
        typed(&mut rt, "x");
        assert_eq!(shape(&rt)[1].0, "on ci\nx", "the same line goes on");
        key(&mut rt, Key::Tab, Mods { shift: true, ..NONE });
        assert_eq!(shape(&rt)[1].1, 0);
        key(&mut rt, Key::Escape, NONE);
        assert!(rt.state.pad.edit.is_none());
        assert_eq!(rt.state.page, Page::Pad, "only the line is left");
    }

    #[test]
    fn backspace_deletes_an_empty_first_line() {
        let mut rt = open(&[("x", 0, None), ("two", 0, None)], (1280.0, 800.0));
        press(&mut rt, "pt-a/0");
        rt.state.pad_edited().unwrap().set_caret(1);
        key(&mut rt, Key::Backspace, NONE);
        assert_eq!(shape(&rt), [(String::new(), 0), ("two".to_owned(), 0)]);
        key(&mut rt, Key::Backspace, NONE);
        assert_eq!(shape(&rt), [("two".to_owned(), 0)]);
        assert_eq!(rt.state.pad.edit.as_ref().map(|e| e.0.as_str()), Some("b"), "the next line has the caret");
        key(&mut rt, Key::Backspace, NONE);
        assert_eq!(shape(&rt), [("two".to_owned(), 0)], "a first line with words stays");
        rt.state.pad_edited().unwrap().set_caret(3);
        for _ in 0..4 {
            key(&mut rt, Key::Backspace, NONE);
        }
        assert!(shape(&rt).is_empty(), "the only line goes too");
        assert!(rt.state.pad.edit.is_none());
        assert!(rt.find("pad-add").is_some());
    }

    #[test]
    fn a_line_opens_its_task_and_the_way_back_is_there() {
        let mut rt = open(&[("Fix the build", 0, Some("t1"))], (1280.0, 800.0));
        press(&mut rt, "open-a");
        assert_eq!(rt.state.page, Page::Task("t1".to_owned()));
        press(&mut rt, "to-pad");
        assert_eq!(rt.state.page, Page::Pad);
        rt.update(|s, _| s.go(Page::Task("t1".to_owned())));
        rest(&mut rt);
        assert!(rt.find("to-pad").is_none(), "only when you came from there");
    }

    #[test]
    fn a_line_is_dragged_by_its_grip_and_as_deep_as_you_go() {
        let mut rt = open(&[("one", 0, None), ("two", 0, None), ("three", 0, None)], (1280.0, 800.0));
        let (x, y) = rt.find("grip-a").unwrap();
        let (_, to) = rt.find("pad-c").unwrap();
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        for i in 1..=10_u8 {
            rt.pointer_move(x + 4.0 * f32::from(i), y + (to + 8.0 - y) * f32::from(i) / 10.0);
            rt.frame(0.02);
        }
        assert!(rt.find("pad-lands").is_some(), "a line says where it lands");
        rt.pointer_up(x + 40.0, to + 8.0);
        rest(&mut rt);
        assert_eq!(shape(&rt), [("two".to_owned(), 0), ("three".to_owned(), 0), ("one".to_owned(), 1)]);
        assert!(rt.state.pad.held.is_none());
        assert!(rt.state.pad_undo());
        assert_eq!(shape(&rt)[0].0, "one");
    }

    #[test]
    fn a_card_dropped_on_done_is_done_and_one_on_working_starts() {
        let mut rt = open(&[("one", 0, None), ("two", 0, None)], (1280.0, 800.0));
        rt.update(|s, _| s.pad.board = true);
        rest(&mut rt);
        for (card, col) in [("pad-a", "col-Done"), ("pad-b", "col-Working")] {
            let ((x, y), (tx, ty)) = (rt.find(card).unwrap(), rt.find(col).unwrap());
            rt.pointer_move(x, y);
            rt.pointer_down(x, y);
            for i in 1..=10_u8 {
                let k = f32::from(i) / 10.0;
                rt.pointer_move(x + (tx - x) * k, y + (ty - y) * k);
                rt.frame(0.02);
            }
            rt.pointer_up(tx, ty);
            rest(&mut rt);
        }
        let all = rt.state.pad_lines();
        assert!(all[0].done.is_some());
        assert_eq!(all[1].task.as_deref(), Some(""), "asked for, and on its way");
    }

    #[test]
    fn selected_words_bring_the_tools_and_some_of_them_run_as_a_line_of_their_own() {
        let mut rt = open(&[("Fix the build and the docs", 0, None)], (1280.0, 800.0));
        press(&mut rt, "pt-a/0");
        rt.update(|s, _| s.pad_edited().unwrap().set_selection(18, 26));
        rest(&mut rt);
        assert!(rt.find("pad-tools").is_some());
        press(&mut rt, "pad-run");
        assert_eq!(shape(&rt), [("Fix the build and the docs".to_owned(), 0), ("the docs".to_owned(), 0)]);
        assert!(rt.find("pad-tools").is_none());
    }

    #[test]
    fn a_pasted_list_is_a_line_each_and_is_sorted() {
        let mut rt = open(&[], (1280.0, 800.0));
        press(&mut rt, "pad-add");
        rt.update(|s, tx| {
            let c = rune::ClipboardContent::new("- one\n- two\n  - half\n- [x] three");
            assert!(s.pad_pasted(&c, tx));
        });
        rest(&mut rt);
        assert_eq!(shape(&rt), [("one".to_owned(), 0), ("two".to_owned(), 0), ("half".to_owned(), 1), ("three".to_owned(), 0)]);
        assert!(rt.find("sort-keep").is_some());
        press(&mut rt, "sort-keep");
        assert_eq!(rt.state.pad_lines().len(), 4, "they're yours either way");
    }

    #[test]
    fn a_letter_with_nowhere_to_go_begins_a_line() {
        let mut rt = open(&[("one", 0, None)], (1280.0, 800.0));
        rt.update(|s, tx| s.pad_begin("q", tx));
        rest(&mut rt);
        typed(&mut rt, "uick");
        assert_eq!(shape(&rt)[1].0, "quick");
    }

    #[test]
    fn a_phone_has_a_box_to_add_from_and_the_tools_below() {
        let mut rt = open(&[("one two", 0, None)], (390.0, 844.0));
        press(&mut rt, "pad-add");
        typed(&mut rt, "new");
        assert_eq!(shape(&rt)[1].0, "new");
        press(&mut rt, "pad-in");
        assert_eq!(shape(&rt)[1].1, 1);
        rt.update(|s, _| s.pad_edited().unwrap().set_selection(0, 3));
        rest(&mut rt);
        assert!(rt.find("pad-strip").is_some() && rt.find("pad-run").is_some());
    }

    fn write(rt: &mut Runtime<App>, id: &str, words: &str) {
        press(rt, &format!("pt-{id}/0"));
        key(rt, Key::Text("a".to_owned()), Mods { cmd: true, ..Mods::default() });
        typed(rt, words);
        key(rt, Key::Escape, Mods::default());
    }

    #[test]
    fn a_step_taken_back_touches_no_other_project_and_nothing_that_came_after() {
        let mut rt = open(&[("one", 0, None), ("two", 0, None)], (1000.0, 700.0));
        rt.update(|s, _| s.pad_indent("b", false));
        rt.update(|s, tx| s.pad_begin("three", tx));
        rt.update(|s, _| s.pad_rest());
        write(&mut rt, "a", "one more");
        assert!(rt.state.pad_undo());
        assert_eq!(shape(&rt), [("one more".to_owned(), 0), ("two".to_owned(), 0), ("three".to_owned(), 0)]);
        rt.update(|s, _| s.pad_indent("b", false));
        rt.state.pad.project = Some("/code/other".to_owned());
        assert!(!rt.state.pad_undo(), "that step was on another page");
        rt.state.pad.project = Some("/code/app".to_owned());
        assert_eq!(shape(&rt).len(), 3);
    }

    #[test]
    fn a_line_put_back_has_its_task() {
        let mut rt = open(&[("one", 0, Some("t1")), ("two", 0, None)], (1000.0, 700.0));
        rt.update(|s, _| s.pad_remove(&["a".to_owned()]));
        assert_eq!(shape(&rt).len(), 1);
        assert!(rt.state.pad_undo());
        assert_eq!(rt.state.pad_lines()[0].task.as_deref(), Some("t1"));
    }

    #[test]
    fn a_word_picked_the_second_time_it_is_there_is_that_one() {
        let r = crate::pad::picked_in("Fix the build and the docs", 0, 18..21);
        assert_eq!(r, 18..21);
        assert_eq!(crate::pad::picked_in("# see **the** é\nthe", 0, 4..7), 8..11);
        assert_eq!(crate::pad::picked_in("one\n- the é the", 1, 7..10), 13..16);
        assert_eq!(crate::pad::picked_in("a **b** c", 0, 0..3), 0..9, "marks among them: all of the line");
    }

    #[test]
    fn a_card_let_go_beside_one_never_goes_into_it() {
        let mut rt = open(&[("one", 0, None), ("a thought", 1, None), ("two", 0, None), ("three", 0, None)], (1200.0, 700.0));
        rt.update(|s, _| {
            s.pad.held = Some("d".to_owned());
            s.pad_over("a", true, None);
            s.pad_land();
        });
        let words: Vec<(String, u8)> = shape(&rt);
        assert_eq!(words[2], ("three".to_owned(), 0));
        assert_eq!(words[1], ("a thought".to_owned(), 1), "it stays with its own");
    }

    #[test]
    fn a_long_pad_draws_what_is_in_sight() {
        let many: Vec<String> = (0..900).map(|i| format!("line {i}")).collect();
        let mut rt = open(&[("one", 0, None)], (1000.0, 700.0));
        rt.update(move |s, _| {
            for (i, text) in many.into_iter().enumerate() {
                let ord = 200.0 + f64::from(u32::try_from(i).unwrap());
                let l = wisp_pad_api::Line { id: format!("m{i}"), project: "/code/app".to_owned(), ord, text, ..Default::default() };
                s.pad.lines.push(l);
            }
        });
        rest(&mut rt);
        assert!(rt.find("pt-m3/0").is_some() && rt.find("pt-m800/0").is_none());
        press(&mut rt, "pt-m3/0");
        typed(&mut rt, "!");
        assert_eq!(rt.state.pad.edit.as_ref().unwrap().1.text.len(), "line 3!".len());
    }

    fn sent(rt: &mut Runtime<App>, ids: &[&str], r: Result<serde_json::Value, String>) {
        let ids = ids.iter().map(|x| (*x).to_owned()).collect();
        rt.update(move |s, _| s.pad_sent(ids, r));
        rest(rt);
    }

    #[test]
    fn a_wisp_thats_away_loses_nothing_and_one_that_refuses_only_that() {
        let mut rt = open(&[("one", 0, None), ("two", 0, None), ("three", 0, None)], (1000.0, 700.0));
        rt.update(|s, _| s.pad_indent("b", false));
        sent(&mut rt, &["b"], Err(crate::link::GONE.to_owned()));
        assert_eq!(shape(&rt)[1].1, 1, "it's sent again");
        rt.update(|s, _| s.pad_send());
        press(&mut rt, "pt-a/0");
        rt.update(|s, _| s.pad_indent("c", false));
        sent(&mut rt, &["a", "b"], Err("No room".to_owned()));
        assert_eq!(shape(&rt)[1].1, 0, "refused: as the wisp has it");
        assert_eq!(shape(&rt)[2].1, 1, "changed since");
        assert!(rt.state.pad.busy, "and on its way");
    }

    #[test]
    fn clearer_words_stay_when_you_go_on_typing() {
        let mut rt = open(&[("fix it", 0, None)], (1000.0, 700.0));
        press(&mut rt, "pt-a/0");
        rt.update(|s, tx| {
            s.pad.prop = Some(crate::pad::Prop {
                line: "a".to_owned(),
                what: wisp_pad_api::Question::Clear,
                of: 0..6,
                was: "fix it".to_owned(),
                run: String::new(),
                busy: false,
                bad: String::new(),
                parts: Vec::new(),
                text: "Fix the build".to_owned(),
            });
            s.pad_accept(false, tx);
        });
        rest(&mut rt);
        assert_eq!(shape(&rt)[0].0, "Fix the build");
        press(&mut rt, "pt-a/0");
        rt.update(|s, _| s.pad_edited().unwrap().set_caret(13));
        typed(&mut rt, "!");
        assert_eq!(shape(&rt)[0].0, "Fix the build!");
    }

    #[test]
    fn a_part_sent_to_a_task_never_starts_with_the_line_over_it() {
        let mut rt = open(&[("A", 0, None), ("B", 1, None), ("C", 0, None)], (1000.0, 700.0));
        rt.update(|s, tx| {
            let to = |id: &str, goes, task: Option<&str>| wisp_pad_api::Sorted {
                id: id.to_owned(),
                goes,
                task: task.map(str::to_owned),
                ..Default::default()
            };
            let goes = vec![
                to("a", wisp_pad_api::Goes::New, None),
                to("b", wisp_pad_api::Goes::Task, Some("t9")),
                to("c", wisp_pad_api::Goes::New, None),
            ];
            s.pad.sorting = Some(crate::pad::Sorting { goes, ..Default::default() });
            assert_eq!(s.pad_counts(), (1, 1), "a line is its parts: only C starts");
            s.pad_sorted(tx);
        });
        let on: Vec<bool> = rt.state.pad_lines().iter().map(|l| l.task.is_some()).collect();
        assert_eq!(on, [false, true, true]);
        assert!(rt.state.toasts.iter().all(|t| !t.text.contains("start")));
    }

    #[test]
    fn a_deleted_line_comes_back_from_another_projects_page() {
        let mut rt = open(&[("one", 0, None), ("two", 0, None)], (1000.0, 700.0));
        rt.update(|s, _| {
            s.pad_remove(&["a".to_owned()]);
            s.pad_look_at("/code/other".to_owned());
            let Some(crate::state::Undo::Do(back)) = s.toasts.last().and_then(|t| t.undo.clone()) else { panic!("no undo") };
            back(s);
            s.pad_look_at("/code/app".to_owned());
        });
        assert_eq!(shape(&rt).len(), 2);
    }

    #[test]
    fn a_new_line_in_a_long_pad_is_in_sight_to_write_in() {
        let many: Vec<String> = (0..400).map(|i| format!("line {i}")).collect();
        let lines: Vec<(&str, u8, Option<&str>)> = many.iter().take(20).map(|x| (x.as_str(), 0, None)).collect();
        let mut rt = open(&lines, (1000.0, 700.0));
        rt.update(move |s, _| {
            for (i, text) in many.into_iter().enumerate() {
                let ord = 300.0 + f64::from(u32::try_from(i).unwrap());
                let l = wisp_pad_api::Line { id: format!("m{i}"), project: "/code/app".to_owned(), ord, text, ..Default::default() };
                s.pad.lines.push(l);
            }
        });
        rest(&mut rt);
        rt.update(|s, tx| s.pad_begin("n", tx));
        rest(&mut rt);
        assert!(rt.find(crate::pad::EDIT).is_some(), "the field is there");
        typed(&mut rt, "ew");
        key(&mut rt, Key::Enter, NONE);
        typed(&mut rt, "next");
        let all = shape(&rt);
        assert_eq!((all[420].0.as_str(), all[421].0.as_str()), ("new", "next"));
    }

    #[test]
    fn a_card_let_go_on_its_own_thought_stays_where_it_is() {
        let mut rt = open(&[("one", 0, None), ("two", 0, None), ("a thought", 1, None)], (1200.0, 700.0));
        rt.update(|s, _| {
            s.pad.held = Some("b".to_owned());
            s.pad_over("c", true, None);
            s.pad_land();
        });
        assert_eq!(shape(&rt)[1], ("two".to_owned(), 0));
    }

    #[test]
    fn a_line_with_a_task_and_parts_is_a_card_too() {
        let mut rt = open(&[("one", 0, Some("t1")), ("half", 1, None), ("two", 0, None), ("part", 1, None)], (1280.0, 800.0));
        rt.update(|s, _| s.pad.board = true);
        rest(&mut rt);
        assert!(rt.find("pad-a").is_some() && rt.find("pad-b").is_some() && rt.find("pad-d").is_some());
        assert!(rt.find("pad-c").is_none(), "it is its parts");
    }
}
