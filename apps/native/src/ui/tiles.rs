//! Several tasks side by side (ADR-0285), as they're drawn: no bar and no boxes of their own, a line between two, and the
//! others making room under a task in hand.

use rune::{Cursor, Drag, DragPayload, El, PayloadHover, Phase, PointerButton, PointerEvent, Spring, Tx, col, el, row, text};
use serde_json::Value;
use wisp_view::model::s;

use super::side::{Held, in_hand};
use super::task::{self, Stands};
use super::{BAR, Look, dot_of, icon_button, prompt};
use crate::icons;
use crate::state::{App, Page};
use crate::theme;
use crate::tiles::{Aim, Tile, aimed, ids, stand, with};

/// They make room and close up at this pace.
const MOVES: Spring = Spring::new(0.3, 0.0);
/// The box of one you're not in, and what's around it: a press there is to write.
const LINE_H: f32 = 40.0;
/// With less than this, a bar has room for its title only.
const NAMED: f32 = 620.0;

/// One of them in hand, by its title.
pub struct Carried(pub String);

#[must_use]
pub fn key(id: &str) -> String {
    format!("tile-{id}")
}

fn held(p: &DragPayload) -> Option<&str> {
    p.downcast_ref::<Held>().map(|x| x.0.as_str()).or_else(|| p.downcast_ref::<Carried>().map(|x| x.0.as_str()))
}

pub fn view(app: &App, page: &str, l: &Look) -> El {
    let room = l.width - l.side;
    let panel = app.panel.tab.is_some().then(|| super::panel::view(app, page, room, l));
    if super::panel::wide(app, room) {
        return row().w_full().h_full().children(panel);
    }
    let taken = super::panel::taken(app, room, l);
    let board = board(app, page, [room - taken, l.height - app.tiles.top.get()], panel.is_some(), l);
    let board = super::activity::beside(app, page, board, room, l);
    row().w_full().h_full().child(col().grow(1.0).min_w(0.0).h_full().child(board)).children(panel)
}

fn board(app: &App, page: &str, size: [f32; 2], panel: bool, l: &Look) -> El {
    app.tiles.room.set(size);
    let cols = app.cols();
    let shown = app.tiles.aim.as_ref().map_or_else(|| cols.clone(), |a| with(&cols, &a.id, &a.to));
    let (mut tiles, wide) = stand(&shown, size);
    let many = tiles.len() > 1;
    let full = app.tiles.full && app.tiled();
    if full {
        tiles.retain(|t| t.id == page);
        for t in &mut tiles {
            (t.x, t.y, t.w, t.h) = (0.0, 0.0, size[0], size[1]);
        }
    }
    let wide = if full { size[0] } else { wide };
    let slides = wide > size[0];
    let hand = app.tiles.aim.as_ref().map(|a| a.id.as_str());
    let mut inside = el().key("tiles-in").w(wide).h_full().shrink_by(0.0);
    for t in &tiles {
        // where the one in hand would stand: over it, if it stands here already
        let there = app.task(&t.id).filter(|_| hand != Some(t.id.as_str()) || app.tile(&t.id) || t.id == page);
        let of = there.map(|v| one(app, v, t, many, slides, page, panel, size, l));
        let lands = (hand == Some(t.id.as_str())).then(|| {
            let mark = el().w_full().h_full().radius(theme::round(12.0)).fill(l.t.hov);
            el().key("lands-here").absolute(0.0, 0.0).w_full().h_full().padding(6.0).fill(l.t.bg).child(mark)
        });
        let edge = |k: &'static str, w: f32, h: f32| el().key(k).absolute(0.0, 0.0).size(w, h).fill(l.t.line);
        inside = inside.child(
            el().key(key(&t.id))
                .absolute(t.x, t.y)
                .size(t.w, t.h)
                .fill(l.t.bg)
                .clip_rounded(0.0)
                .animated_changes()
                .motion(MOVES)
                .child(el().key("in").w_full().h_full().instant_changes().children(of).children(lands))
                .children((t.col > 0 && !full).then(|| edge("edge", 1.0, t.h)))
                .children((t.row > 0 && !full).then(|| edge("top-edge", t.w, 1.0))),
        );
    }
    if hand.is_none() && !full {
        inside = inside.children(lines(&tiles, slides));
    }
    let inside = inside
        .accepts_payload(|_: &App, p| held(p).is_some())
        .on_payload_hover(|s: &mut App, p: &PayloadHover, tx: &mut Tx| s.over_tiles(held(p.payload()), p.point(), tx))
        .on_payload_drop(|s: &mut App, p: &DragPayload, at: PointerEvent, tx: &mut Tx| {
            s.over_tiles(held(p), Some(at), tx);
            if let Some(a) = s.tiles.aim.take() {
                s.land_tile(&a.id, &a.to);
            }
            tx.animated();
        });
    // a page has its words fade out under what floats over it; here only what's past the edge is cut
    let out = row().key("tiles").w(size[0]).grow(1.0).h_full().clip_rounded(0.0).on_layout(|s: &mut App, at| {
        s.tiles.top.set(at[1]);
        // less room, as when the panel opens: the one you're in stays in sight
        if s.tiles.wide.replace(at[2]) > at[2] {
            s.tiles.reveal = s.page_task().map(str::to_owned);
        }
    });
    if slides { out.scroll_x().child(inside) } else { out.child(inside) }
}

#[allow(clippy::too_many_arguments, reason = "what a tile is drawn from")]
fn one(app: &App, v: &Value, t: &Tile, many: bool, slides: bool, page: &str, panel: bool, size: [f32; 2], l: &Look) -> El {
    // the window's own buttons are over the first one's bar and the last one's; over any once they slide under them
    let first = t.row == 0 && (slides || t.x <= 0.0);
    let last = t.x + t.w >= size[0] - 1.0 && t.row == 0 && !panel;
    let side = if first { l.side } else { l.side.max(1.0) };
    let look = Look {
        side,
        width: t.w + side,
        height: t.h,
        col: app.reading(t.w),
        trail: if last { l.trail } else { 0.0 },
        clock: if t.row == 0 { l.clock } else { 0.0 },
        top: if t.row == 0 { l.top } else { 0.0 },
        ..*l
    };
    if t.id == page {
        return task::middle(app, &t.id, v, 0.0, if many { Stands::One } else { Stands::Alone }, &look).w_full();
    }
    let go = t.id.clone();
    let talk = if crate::term::in_terminal(v) {
        super::words("in-terminal", "It runs in its own terminal. Press to open it here", theme::row(), l.t.mut_).px(24.0).grow(1.0)
    } else {
        task::feed(app, &t.id, &look)
    };
    let talk = col().grow(1.0).min_w(0.0).h_full().child(talk).child(line(app, &t.id, &look));
    col()
        .w_full()
        .h_full()
        .child(bar(app, &t.id, v, false, Vec::new(), Vec::new(), &look))
        // its words move as its box opens under the press: that's not you selecting them
        .child(row().key("talk").w_full().grow(1.0).min_h(0.0).keeps_text_selection().child(talk))
        // you're in the one you press, whatever you press in it, before that does what it does
        .on_any_press(move |s: &mut App, b: PointerButton, p: PointerEvent, tx: &mut Tx| {
            let inside = p.x >= 0.0 && p.y >= BAR && p.x < p.w && p.y < p.h;
            if !inside || b != PointerButton::Primary || s.tiles_covered() {
                return tx.live_only();
            }
            if p.y > p.h - LINE_H - 16.0 {
                s.focus = Some("prompt");
            }
            tx.clear_text_selection();
            s.go(Page::Task(go.clone()));
        })
}

/// The bar of one of several: its title is what you take hold of.
pub fn bar(app: &App, id: &str, t: &Value, on: bool, under: Vec<(usize, El)>, acts: Vec<El>, l: &Look) -> El {
    let (me, title, look) = (id.to_owned(), s(t, "title").to_owned(), *l);
    let carried = id.to_owned();
    let name = row()
        .key(format!("take-{id}"))
        // where its words begin
        .ml(-8.0)
        .role("button")
        .label(title.clone())
        .h(32.0)
        .min_w(0.0)
        .shrink()
        .gap(8.0)
        .center_y()
        .child(dot_of(app, id, t, l))
        .child(text(title.clone()).font(theme::head()).color(if on { l.t.ink } else { l.t.mut_ }).shrink().truncate())
        .children(app.doer(t).map(|m| super::crew::doer(m, l)))
        // the first press goes to it, and its bar is another one then: a double press is counted here
        .on_press(move |s: &mut App, tx: &mut Tx| if tx.press_clicks() == 2 { s.fill_tile(&me) } else { s.go(Page::Task(me.clone())) })
        .draggable(move |_: &App| Some(DragPayload::new(Carried(carried.clone()))))
        .drag_preview(move |_: &App| in_hand(&title, &look))
        .on_payload_drag_end(|s: &mut App, _, _: &mut Tx| s.tiles.aim = None);
    let mut acts = acts;
    let away = id.to_owned();
    acts.push(if app.tiles.full {
        icon_button("tiles-all", &icons::SHRINK, "Show them all", l).help("Show them all").on_press(move |s: &mut App| s.fill_tile(&away))
    } else {
        icon_button(&format!("away-{id}"), &icons::X, "Put it away", l)
            .help("Put it away. The task goes on")
            .group_opacity(if on { 1.0 } else { l.kept() }, 1.0)
            .on_press(move |s: &mut App| s.put_tile_away(&away))
    });
    let under = if l.width - l.side < NAMED { Vec::new() } else { under };
    let head = super::header_by(None, Some(name), under, acts, l).hover_group();
    if on { head } else { super::with_menu(head, id) }
}

/// Where you'd write to one you're not in: a line, so what you type can only go to the one you are in.
fn line(app: &App, id: &str, l: &Look) -> El {
    let said = app.drafts.get(id).map_or("", |d| d.text.trim()).lines().next().unwrap_or_default();
    let go = id.to_owned();
    let words = if said.is_empty() { "Follow up" } else { said };
    let field = row()
        .key("line")
        .role("button")
        .label(format!("Write to {}", app.task(id).map_or("it", |t| s(t, "title"))))
        .w_full()
        .h(LINE_H)
        .px(16.0)
        .center_y()
        .radius(theme::round(12.0))
        .border(1.0, l.t.line)
        .child(text(words.to_owned()).font(theme::row()).color(l.t.mut_).truncate())
        .on_press(move |s: &mut App| {
            s.go(Page::Task(go.clone()));
            s.focus = Some("prompt");
        });
    row().key("dock").w_full().justify_center().child(prompt::dock(l).child(field))
}

/// The lines between two, to pull: side by side, or one over the other.
fn lines(tiles: &[Tile], slides: bool) -> Vec<El> {
    let mut out = Vec::new();
    for t in tiles {
        if t.row == 0 && !slides && tiles.iter().any(|x| x.col == t.col + 1) {
            let g = el().key(format!("pull-{}", t.col)).absolute(t.x + t.w - 4.0, 0.0).w(9.0).h_full().cursor(Cursor::ResizeColumn);
            out.push(pulls(g, t.col, None));
        }
        if tiles.iter().any(|x| x.col == t.col && x.row == t.row + 1) {
            let g = el().key(format!("pull-{}-{}", t.col, t.row)).absolute(t.x, t.y + t.h - 4.0).size(t.w, 9.0).cursor(Cursor::ResizeRow);
            out.push(pulls(g, t.col, Some(t.row)));
        }
    }
    out
}

fn pulls(grip: El, col: usize, after: Option<usize>) -> El {
    grip.on_drag(move |s: &mut App, d: &mut Drag, tx: &mut Tx| match d.phase {
        Phase::Down if d.clicks == 2 => {
            s.even(col, after.is_some());
            s.hold_line(col, after);
            tx.animated();
        }
        Phase::Down => s.hold_line(col, after),
        _ => {
            if d.dx != 0.0 || d.dy != 0.0 {
                s.pull_line(col, after, if after.is_some() { d.dy } else { d.dx });
            }
            if d.phase == Phase::Up {
                s.keep();
            }
        }
    })
}

impl App {
    /// A task in hand is over the page, or not any more.
    fn over_tiles(&mut self, id: Option<&str>, at: Option<PointerEvent>, tx: &mut Tx) {
        let cols = self.cols();
        // from how they stand without it: what moves out of its way can't change where it goes
        let to = at.and_then(|p| aimed(&stand(&cols, self.tiles.room.get()).0, p.x, p.y));
        let aim = to.zip(id).map(|(to, id)| Aim { id: id.to_owned(), to }).filter(|a| {
            let now = with(&cols, &a.id, &a.to);
            now != cols && ids(&now).len() <= crate::tiles::MOST
        });
        if aim == self.tiles.aim {
            return tx.live_only();
        }
        self.tiles.aim = aim;
        tx.animated();
    }

    /// Something is over them: a press there isn't theirs.
    fn tiles_covered(&self) -> bool {
        self.find.is_some()
            || self.card.is_some()
            || self.sheet.is_some()
            || self.ask.is_some()
            || self.pop.is_some()
            || self.suggest.is_some()
            || self.zoom.is_some()
            || self.watching.is_some()
            || self.login.is_some()
            || self.keys_of.is_some()
            || self.noting.is_some()
            || self.menu.is_some()
            || self.nav.card.is_some()
            || self.lit.is_some()
            || self.on_call().is_some()
    }
}
