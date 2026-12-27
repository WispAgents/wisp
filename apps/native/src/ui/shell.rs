//! A program's screen, drawn: each line one text, its colours as spans, the cursor a box over its cell.

use rune::{Color, El, Span, TextStyle, col, el, hex, row, text};
use vt100::Screen;

use super::{Look, button};
use crate::state::App;
use crate::term::{Kind, Place, Room, Term, key_bytes};
use crate::theme::{self, Theme};

const TYPE: TextStyle = TextStyle::new(13.0, 400.0).lh(LINE).mono();
const LINE: f32 = 18.0;
/// A text this long is measured for the width of one cell.
const RULE: &str = "00000000000000000000000000000000000000000000000000";

const DARK: [&str; 16] = [
    "#1e1e1e", "#f0524f", "#5fb34a", "#d9a521", "#4f8ef7", "#c26fe0", "#2fb6c4", "#c8c8c6", "#6e6e6e", "#ff7672", "#7fd667", "#f2c94c",
    "#7aa9ff", "#dc95f2", "#5fd6e2", "#f2f2f0",
];
/// The same colours for ink on white: what a program calls white has to be readable there.
const LIGHT: [&str; 16] = [
    "#1b1b1b", "#bd3a2c", "#147a4e", "#8a5a00", "#2f5bea", "#8b3fb0", "#0b7285", "#666666", "#8a8a88", "#d0483a", "#1b8f5d", "#a06a00",
    "#4a72f0", "#a052c8", "#0f8aa0", "#1b1b1b",
];

fn color(c: vt100::Color, t: &Theme) -> Option<Color> {
    match c {
        vt100::Color::Default => None,
        vt100::Color::Rgb(r, g, b) => hex(&format!("#{r:02x}{g:02x}{b:02x}")),
        vt100::Color::Idx(n) if n < 16 => hex(if t.dark { DARK } else { LIGHT }[usize::from(n)]),
        vt100::Color::Idx(n) if n >= 232 => {
            let v = 8 + (n - 232) * 10;
            hex(&format!("#{v:02x}{v:02x}{v:02x}"))
        }
        vt100::Color::Idx(n) => {
            let c = |k: u8| if k == 0 { 0 } else { 55 + k * 40 };
            let i = n - 16;
            hex(&format!("#{:02x}{:02x}{:02x}", c(i / 36), c(i / 6 % 6), c(i % 6)))
        }
    }
}

/// How one run of cells looks, worked out once per run.
#[derive(Clone, Copy, PartialEq)]
struct Pen {
    fg: Option<Color>,
    bg: Option<Color>,
    bold: bool,
    italic: bool,
    under: bool,
}

fn line(s: &Screen, r: u16, cols: u16, t: &Theme) -> (String, Vec<Span>) {
    let mut words = String::with_capacity(usize::from(cols));
    let mut spans: Vec<(Pen, usize, usize)> = Vec::new();
    for c in 0..cols {
        let Some(x) = s.cell(r, c) else { break };
        if x.is_wide_continuation() {
            continue;
        }
        let (mut fg, mut bg) = (color(x.fgcolor(), t), color(x.bgcolor(), t));
        if x.inverse() {
            (fg, bg) = (Some(bg.unwrap_or(t.bg)), Some(fg.unwrap_or(t.ink)));
        }
        if x.dim() {
            fg = Some(fg.unwrap_or(t.ink).alpha(0.6));
        }
        let pen = Pen { fg, bg, bold: x.bold(), italic: x.italic(), under: x.underline() };
        let from = words.len();
        words.push_str(if x.has_contents() { x.contents() } else { " " });
        match spans.last_mut() {
            Some((p, _, to)) if *p == pen => *to = words.len(),
            _ => spans.push((pen, from, words.len())),
        }
    }
    let plain = Pen { fg: None, bg: None, bold: false, italic: false, under: false };
    let end = words.trim_end().len();
    let n = |x: usize| u32::try_from(x).unwrap_or(u32::MAX);
    let spans: Vec<Span> = spans
        .into_iter()
        .filter(|(p, from, _)| *p != plain && (p.bg.is_some() || *from < end))
        .map(|(p, from, to)| Span {
            start: n(from),
            end: n(to),
            weight: p.bold.then_some(650.0),
            mono: true,
            color: p.fg,
            bg: p.bg,
            underline: p.under.then(|| p.fg.unwrap_or(t.ink)),
            italic: p.italic,
            ..Span::default()
        })
        .collect();
    // spaces after the last word only matter where they're coloured
    let keep = spans.iter().filter(|x| x.bg.is_some()).map(|x| x.end as usize).max().unwrap_or(0).max(end);
    words.truncate(keep);
    (words, spans)
}

/// The lines of a program's screen; `cell` is known once the first frame was measured.
#[must_use]
pub fn lines(term: &Term, cell: Option<(f32, f32)>, typing: bool, l: &Look) -> El {
    let s = term.screen();
    let (cols, rows) = term.size();
    let mut c = col().key("lines").w_full().selection_group(true);
    // an app's words end where they end; a shell is as tall as its box
    let end = if term.kind == Kind::Run { s.cursor_position().0 + 1 } else { rows };
    for r in 0..rows.min(end) {
        let (words, spans) = line(s, r, cols, &l.t);
        let style = text(words).key(format!("l{r}")).font(TYPE).color(l.t.ink).h(LINE).nowrap().span_radius(0.0).selectable(true);
        c = c.child(if spans.is_empty() { style } else { style.spans(spans) });
    }
    let hidden = s.hide_cursor() || s.scrollback() != 0;
    if let (Some((w, _)), false) = (cell, term.ended || (hidden && !typing)) {
        let (r, at) = s.cursor_position();
        let mark = el().key("cursor").absolute(f32::from(at) * w, f32::from(r) * LINE).size(w, LINE);
        let mark = if hidden { mark } else { mark.fill(l.t.ink.alpha(if typing { 0.45 } else { 0.0 })).border(1.0, l.t.ink.alpha(0.5)) };
        // it's there for the keyboard even when a program hides it: commands get no capitals and no suggestions
        c = c.child(if typing { mark.ime_cursor().ime_purpose(rune::ImePurpose::Terminal) } else { mark });
    }
    c
}

pub fn view(app: &App, id: &str, nth: u32, place: &Place, l: &Look) -> El {
    let cell = app.room_in(place).map(|r| r.cell);
    let (of, on) = (place.clone(), (id, nth, place));
    // one line of zeros nobody sees says how wide a cell is
    let rule = text(RULE).key("rule").font(TYPE).nowrap().absolute(0.0, 0.0).opacity(0.0).on_layout(move |s: &mut App, r: [f32; 4]| {
        let one = r[2] / 50.0;
        let at = s.room_in(&of).map_or([0.0; 4], |x| x.at);
        s.shell_room(&of, Room { at, cell: (one, LINE) });
    });
    let Some(term) = app.shell_of(place, id, nth) else {
        // settled: it stays closed until you want it
        if app.task(id).is_some_and(|t| crate::term::in_terminal(t) && wisp_view::model::s(t, "state") == "done") {
            let id = id.to_owned();
            let open = button("again", "Open it again", false, l).on_press(move |s: &mut App| s.start_cli(&id));
            let c = col().grow(1.0).w_full().center().gap(12.0);
            let say = text("The agent's terminal is closed.").font(theme::row()).color(l.t.mut_);
            return screen(None, on, l).child(rule).child(c.absolute(0.0, 0.0).h_full().child(say).child(open));
        }
        return screen(None, on, l).child(rule);
    };
    if term.ended {
        let (id, again) = (id.to_owned(), place.clone());
        let cli = term.kind == Kind::Cli;
        let ended = if cli { "The agent's terminal is closed." } else { "The shell has ended." };
        let said = if term.wrong.is_empty() { ended } else { &term.wrong };
        return col()
            .key("shell")
            .grow(1.0)
            .min_h(0.0)
            .w_full()
            .px(20.0)
            .pb(16.0)
            .child(screen(Some(lines(term, cell, false, l)), on, l).px(0.0).pb(0.0).opacity(0.6))
            .child(
                row()
                    .w_full()
                    .pt(12.0)
                    .gap(12.0)
                    .center_y()
                    .child(super::words("ended", said.to_owned(), theme::row(), l.t.mut_).grow(1.0).min_w(0.0))
                    .child(button("again", if cli { "Open it again" } else { "Start again" }, false, l).on_press(
                        move |s: &mut App, tx: &mut rune::Tx| {
                            if cli {
                                s.start_cli(&id);
                            } else {
                                s.start_shell(&id, nth, true);
                            }
                            tx.focus(again.screen(), false);
                        },
                    )),
            );
    }
    // its agent takes a moment to draw anything
    let quiet = term.kind == Kind::Cli && term.screen().contents().trim().is_empty();
    let name = app.task(id).map_or_else(String::new, |t| app.named(wisp_view::model::s(t, "agent"), "").0);
    let starts = quiet.then(|| {
        let says = text(format!("Starting {name}")).font(theme::row()).color(l.t.mut_);
        row().key("starts").absolute(20.0, 20.0).child(says)
    });
    screen(Some(lines(term, cell, !quiet, l)), on, l).child(rule).children(starts)
}

/// The box a screen sits in: it takes the keys, the wheel and what's pasted.
fn screen(inside: Option<El>, (task, nth, place): (&str, u32, &Place), l: &Look) -> El {
    let (key, of, wheel, task) = (place.screen(), place.clone(), place.clone(), task.to_owned());
    let (press, typed, paste) = (key.clone(), key.clone(), key.clone());
    let body = el().key("cells").w_full().h_full().clip_x().clip_y().children(inside).on_layout(move |s: &mut App, r: [f32; 4]| {
        let cell = s.room_in(&of).map_or((0.0, LINE), |x| x.cell);
        s.shell_room(&of, Room { at: r, cell });
    });
    el().key(key)
        .role("terminal")
        .label("Shell")
        .focusable(true)
        .focus_ring(0.0, 0.0, l.t.bg)
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .px(20.0)
        .pb(16.0)
        .fill(l.t.bg)
        .child(body)
        .on_press(move |_: &mut App, tx: &mut rune::Tx| tx.focus(press.clone(), false))
        .on_key(move |s: &mut App, e: &rune::KeyEvent, _: &mut rune::Tx| {
            if e.is_command('v') {
                return false;
            }
            let Some((key, bytes)) = s.shell_in(&typed).and_then(|t| key_bytes(e, t.screen().application_cursor()).map(|b| (t.key, b)))
            else {
                return false;
            };
            s.type_in(key, &bytes);
            true
        })
        .on_paste(move |s: &mut App, t: &str, _: &mut rune::Tx| s.paste_in(&paste, t))
        .on_wheel(move |s: &mut App, e: rune::WheelEvent, _: &mut rune::Tx| {
            let Some(r) = s.room_in(&wheel) else { return false };
            let Some(t) = s.shell_of_mut(&wheel, &task, nth) else { return false };
            let (key, send) = (t.key, t.scroll(&e, r.cell, (e.x - r.at[0], e.y - r.at[1])));
            s.type_in(key, &send);
            true
        })
}
