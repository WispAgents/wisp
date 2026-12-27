//! Several tasks side by side (ADR-0285): columns of tasks, each as wide and as tall as you make it. The one you're in is
//! the page, whole, as when it's alone; the others are read, streamed and drawn beside it.

use std::collections::BTreeMap;

use rune::{Key, KeyEvent};
use serde_json::{Value, json};

use crate::beside::Seat;
use crate::halves::{Spot, of_kind};
use crate::link::For;
use crate::panel::{Panel, Tab};
use crate::state::{App, Dirty, Page};
use crate::term::{Kind, Room, Term};

/// The setting: off until you want it.
pub const SHOW: &str = "runtime.sideBySide";
/// Narrower than this a conversation can't be read: the others go on past the edge, a scroll away.
pub const LEAST: f32 = 360.0;
/// How wide they are once they do.
const SLIM: f32 = 380.0;
/// Lower than this there's no room for words between the title and the box.
pub const LOW: f32 = 190.0;
/// As many as stay whole in memory once you leave them.
pub const MOST: usize = 8;
/// How much of a task's side makes room beside it; the rest is the task itself.
const EDGE: f32 = 0.3;

#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub id: String,
    pub h: f32,
}

/// One column. Widths and heights are shares, of the columns' and of its rows'.
#[derive(Debug, Clone, PartialEq)]
pub struct Col {
    pub w: f32,
    pub rows: Vec<Row>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum At {
    Left,
    Right,
    Over,
    Under,
    /// its own place: the two change places, or it goes
    In,
}

/// Where a task in hand would land: by which one, and on what side of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct To {
    pub id: String,
    pub at: At,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tile {
    pub id: String,
    pub col: usize,
    pub row: usize,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// A task over the page, in hand.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aim {
    pub id: String,
    pub to: To,
}

#[derive(Default)]
pub struct Tiles {
    pub cols: Vec<Col>,
    /// the ones that aren't the page
    pub seats: BTreeMap<String, Seat>,
    /// the one you were in last: what opens next takes its place
    pub at: String,
    /// it has the window to itself for now
    pub full: bool,
    pub aim: Option<Aim>,
    /// the shares as they were when you took hold of a line between two
    pull: (f32, f32),
    /// how much room there is, as it's laid out
    pub room: std::cell::Cell<[f32; 2]>,
    /// how wide it was when last laid out, to tell when there's less
    pub wide: std::cell::Cell<f32>,
    /// where they start in the window: a call's line may be over them
    pub top: std::cell::Cell<f32>,
    /// the one to bring into sight
    pub reveal: Option<String>,
    /// the tab's own place you're in, when it isn't the task itself
    pub part: Option<String>,
    enter: Option<String>,
    /// the same as you left the tasks for another page, for when you're back
    pub back: Option<String>,
    /// what was read of the changes of those that aren't the page, by task
    pub outs: BTreeMap<String, Panel>,
    pub shells: BTreeMap<String, Own>,
    /// the shell that takes the keys once it's there
    pub typing: Option<String>,
}

/// A shell that stands among the tasks, and the room it has there.
#[derive(Default)]
pub struct Own {
    pub term: Option<Term>,
    pub room: Option<Room>,
}

/// A tab of a task's panel that has a place of its own (ADR-0289): `<task>#shell-2`.
#[must_use]
pub fn part_id(task: &str, x: &Spot) -> String {
    format!("{task}#{}", x.key().trim_start_matches("tab-"))
}

/// Whose it is, and which of its tabs; none for a task itself.
#[must_use]
pub fn part_of(id: &str) -> Option<(&str, Spot)> {
    let (task, key) = id.split_once('#')?;
    let (kind, n) = key.split_once('-').map_or((key, Some(1)), |(k, n)| (k, n.parse::<u32>().ok()));
    let tab = of_kind(kind).filter(|t| stands(*t))?;
    Some((task, Spot { tab, nth: n?.checked_sub(1)?, app: String::new() }))
}

/// What its title says: Review, Shell 2.
#[must_use]
pub fn name(x: &Spot) -> String {
    if x.tab == Tab::Review { "Review".to_owned() } else { crate::more::name(x.tab, x.nth) }
}

#[must_use]
pub fn task_of(id: &str) -> &str {
    id.split('#').next().unwrap_or(id)
}

/// The ones that can have a place of their own.
#[must_use]
pub fn stands(tab: Tab) -> bool {
    matches!(tab, Tab::Review | Tab::Preview | Tab::Shell)
}

fn alone(id: &str, w: f32) -> Col {
    Col { w, rows: vec![Row { id: id.to_owned(), h: 1.0 }] }
}

#[allow(clippy::cast_precision_loss)] // a handful
fn mean(all: impl ExactSizeIterator<Item = f32>) -> f32 {
    let n = all.len().max(1) as f32;
    all.sum::<f32>() / n
}

#[must_use]
pub fn ids(cols: &[Col]) -> Vec<&str> {
    cols.iter().flat_map(|c| c.rows.iter().map(|r| r.id.as_str())).collect()
}

fn find(cols: &[Col], id: &str) -> Option<(usize, usize)> {
    cols.iter().enumerate().find_map(|(c, x)| Some((c, x.rows.iter().position(|r| r.id == id)?)))
}

/// Without that one: the rest of its column takes its room, or the columns beside it do.
#[must_use]
pub fn without(cols: &[Col], id: &str) -> Vec<Col> {
    let mut out = cols.to_vec();
    for c in &mut out {
        c.rows.retain(|r| r.id != id);
    }
    out.retain(|c| !c.rows.is_empty());
    out
}

/// With that one there, new or moved.
#[must_use]
pub fn with(cols: &[Col], id: &str, to: &To) -> Vec<Col> {
    if to.id == id || find(cols, &to.id).is_none() {
        return cols.to_vec();
    }
    if to.at == At::In {
        let mut out = cols.to_vec();
        for r in out.iter_mut().flat_map(|c| &mut c.rows) {
            if r.id == to.id {
                id.clone_into(&mut r.id);
            } else if r.id == id {
                r.id.clone_from(&to.id);
            }
        }
        return out;
    }
    let mut out = without(cols, id);
    let Some((c, r)) = find(&out, &to.id) else { return out };
    match to.at {
        At::Left | At::Right => {
            let w = mean(out.iter().map(|c| c.w));
            out.insert(c + usize::from(to.at == At::Right), alone(id, w));
        }
        _ => {
            let h = mean(out[c].rows.iter().map(|r| r.h));
            out[c].rows.insert(r + usize::from(to.at == At::Under), Row { id: id.to_owned(), h });
        }
    }
    out
}

/// Each share as points of `all`, none under `least` while they all fit.
fn shared(shares: &[f32], all: f32, least: f32) -> Vec<f32> {
    let sum = shares.iter().sum::<f32>().max(f32::EPSILON);
    let v: Vec<f32> = shares.iter().map(|s| s / sum * all).collect();
    let short: f32 = v.iter().map(|x| (least - x).max(0.0)).sum();
    let spare: f32 = v.iter().map(|x| (x - least).max(0.0)).sum();
    if short <= 0.0 || spare < short {
        return v;
    }
    v.iter().map(|x| if *x < least { least } else { x - (x - least) * short / spare }).collect()
}

/// Where each stands in a room that big, and how wide they are together: more than the room when they'd be too narrow in it.
#[must_use]
#[allow(clippy::cast_precision_loss)] // a handful of columns
pub fn stand(cols: &[Col], room: [f32; 2]) -> (Vec<Tile>, f32) {
    let over = cols.len() > 1 && cols.len() as f32 * LEAST > room[0];
    let widths = if over { vec![SLIM; cols.len()] } else { shared(&cols.iter().map(|c| c.w).collect::<Vec<_>>(), room[0], LEAST) };
    let (mut out, mut x) = (Vec::new(), 0.0);
    for (i, (c, w)) in cols.iter().zip(widths).enumerate() {
        let mut y = 0.0;
        for (j, (r, h)) in c.rows.iter().zip(shared(&c.rows.iter().map(|r| r.h).collect::<Vec<_>>(), room[1], LOW)).enumerate() {
            out.push(Tile { id: r.id.clone(), col: i, row: j, x, y, w, h });
            y += h;
        }
        x += w;
    }
    (out, x.max(room[0]))
}

/// Where a task let go at that point lands. The place it has already is nowhere to go.
#[must_use]
pub fn aimed(tiles: &[Tile], x: f32, y: f32) -> Option<To> {
    let t = tiles.iter().find(|t| x >= t.x && x < t.x + t.w && y >= t.y && y < t.y + t.h)?;
    let (fx, fy) = ((x - t.x) / t.w, (y - t.y) / t.h);
    let sides = [(At::Left, fx), (At::Right, 1.0 - fx), (At::Over, fy), (At::Under, 1.0 - fy)];
    let (at, far) = sides.into_iter().min_by(|a, b| a.1.total_cmp(&b.1))?;
    Some(To { id: t.id.clone(), at: if far < EDGE { at } else { At::In } })
}

/// The one on that side of this one, the nearest by where its middle is.
#[must_use]
pub fn next(tiles: &[Tile], id: &str, at: At) -> Option<String> {
    let me = tiles.iter().find(|t| t.id == id)?;
    let mid = me.y + me.h / 2.0;
    let there = |t: &&Tile| match at {
        At::Left => t.col + 1 == me.col,
        At::Right => t.col == me.col + 1,
        At::Over => t.col == me.col && t.row + 1 == me.row,
        At::Under => t.col == me.col && t.row == me.row + 1,
        At::In => false,
    };
    let off = |t: &&Tile| (t.y + t.h / 2.0 - mid).abs();
    tiles.iter().filter(there).min_by(|a, b| off(a).total_cmp(&off(b))).map(|t| t.id.clone())
}

/// Written down, and read again: what isn't as it should be is left out.
#[must_use]
pub fn kept(cols: &[Col]) -> Value {
    cols.iter().map(|c| json!([c.w, c.rows.iter().map(|r| json!([r.id, r.h])).collect::<Vec<_>>()])).collect::<Vec<_>>().into()
}

#[must_use]
#[allow(clippy::cast_possible_truncation)] // shares and points
pub fn taken(v: &Value) -> Vec<Col> {
    let share = |v: Option<&Value>| v.and_then(Value::as_f64).map(|x| x as f32).filter(|x| x.is_finite() && *x > 0.0);
    let mut seen = std::collections::BTreeSet::new();
    let mut row = |v: &Value| {
        let id = v.get(0)?.as_str()?.to_owned();
        let h = share(v.get(1))?;
        seen.insert(id.clone()).then_some(Row { id, h })
    };
    let mut col = |v: &Value| Some(Col { w: share(v.get(0))?, rows: v.get(1)?.as_array()?.iter().filter_map(&mut row).collect() });
    let mut out: Vec<Col> = v.as_array().into_iter().flatten().filter_map(&mut col).filter(|c| !c.rows.is_empty()).collect();
    if ids(&out).len() < 2 || ids(&out).len() > MOST {
        out.clear();
    }
    out
}

impl App {
    /// Tasks may stand side by side here: you asked for it, and there's a list to take them from.
    #[must_use]
    pub fn tiles_on(&self) -> bool {
        self.conf(SHOW) == &Value::Bool(true) && !self.narrow.get() && !self.solo
    }

    #[must_use]
    pub fn tile(&self, id: &str) -> bool {
        find(&self.tiles.cols, id).is_some()
    }

    /// The page is one of several, or a tab of it is.
    #[must_use]
    pub fn tiled(&self) -> bool {
        let part = self.tiles.part.as_deref();
        self.tiles_on() && self.page_task().is_some_and(|id| self.tile(id) || part.is_some_and(|x| task_of(x) == id && self.tile(x)))
    }

    /// A task or something of it has a place.
    #[must_use]
    pub fn stands(&self, task: &str) -> bool {
        ids(&self.tiles.cols).into_iter().any(|x| task_of(x) == task)
    }

    /// The one you're in.
    #[must_use]
    pub fn in_tile(&self) -> Option<&str> {
        self.tiles.part.as_deref().or_else(|| self.page_task())
    }

    /// The place this tab of the open task has among the tasks.
    #[must_use]
    pub fn out(&self, tab: Tab, nth: u32) -> Option<String> {
        let id = part_id(self.page_task()?, &Spot { tab, nth, app: String::new() });
        (stands(tab) && self.tiled() && self.tile(&id)).then_some(id)
    }

    /// Every tab with a place of its own: its id, its task, and which it is.
    fn parts(&self) -> Vec<(String, String, Spot)> {
        ids(&self.tiles.cols).into_iter().filter_map(|x| part_of(x).map(|(t, s)| (x.to_owned(), t.to_owned(), s))).collect()
    }

    /// Which of this kind the open task has out, the first of them.
    #[must_use]
    pub fn out_nth(&self, tab: Tab) -> Option<u32> {
        let page = self.page_task().filter(|_| self.tiled())?;
        let mine = |x: &str| part_of(x).filter(|(t, s)| *t == page && s.tab == tab).map(|x| x.1.nth);
        self.tiles.part.as_deref().and_then(mine).or_else(|| ids(&self.tiles.cols).into_iter().find_map(mine))
    }

    /// The columns on screen: the page's own when it's alone.
    #[must_use]
    pub fn cols(&self) -> Vec<Col> {
        if self.tiled() { self.tiles.cols.clone() } else { self.page_task().map(|id| alone(id, 1.0)).into_iter().collect() }
    }

    /// Going to a page: a task takes the place of the one you were in last, unless it stands there already. True: it's
    /// only from one of them to another.
    pub(crate) fn tiles_go(&mut self, page: &Page) -> bool {
        let was = self.tiled();
        let left = self.tiles.part.take();
        let enter = self.tiles.enter.take();
        let Page::Task(id) = page else {
            self.tiles.back = left.or_else(|| self.tiles.back.take());
            return false;
        };
        if !self.tiles_on() || self.tiles.cols.is_empty() {
            self.tiles.back = left.or_else(|| self.tiles.back.take());
            return false;
        }
        self.tiles.part = enter.or_else(|| self.come_back(id));
        self.tiles.back = None;
        if self.tiles.part.is_some() {
            self.tiles.reveal.clone_from(&self.tiles.part);
            return was;
        }
        let there = self.tile(id);
        self.make_place(id);
        if !self.tile(id) {
            // the one it was to take the place of is gone
            self.tiles.cols.clear();
            return false;
        }
        self.tiles.at.clone_from(id);
        self.tiles.reveal = Some(id.clone());
        was && there
    }

    /// The tab of this task you were in, when it's all of it that stands there.
    fn come_back(&self, id: &str) -> Option<String> {
        self.tiles.back.clone().filter(|x| task_of(x) == id && !self.tile(id) && self.tile(x))
    }

    /// Where a task that opens goes: the place of the one you were in last. Only tabs of others stand there: beside them.
    fn make_place(&mut self, id: &str) {
        if self.tile(id) {
            return;
        }
        let all = ids(&self.tiles.cols);
        let to = match all.first().filter(|_| !self.tile(&self.tiles.at)) {
            Some(x) => To { id: (*x).to_owned(), at: if all.len() < MOST { At::Left } else { At::In } },
            None => To { id: self.tiles.at.clone(), at: At::In },
        };
        self.tiles.cols = with(&self.tiles.cols, id, &to);
    }

    /// To the task you're in already: out of the tab of it you were in, with a place of its own if it had none.
    pub(crate) fn tiles_same(&mut self) {
        let Some(id) = self.page_task().map(str::to_owned) else { return };
        if !self.tiles_on() || self.tiles.cols.is_empty() || self.tiles.part.take().is_none() && self.tile(&id) {
            return;
        }
        self.make_place(&id);
        self.tiles.at.clone_from(&id);
        self.tiles.reveal = Some(id);
        self.seat();
        self.keep();
    }

    /// To one of them: a task, or a tab with a place of its own, which takes you to its task.
    pub fn go_tile(&mut self, id: &str) {
        let Some((task, spot)) = part_of(id) else { return self.go(Page::Task(id.to_owned())) };
        if !self.tile(id) || self.tiles.part.as_deref() == Some(id) && self.page_task() == Some(task) {
            return;
        }
        if self.page_task() == Some(task) {
            self.tiles.part = Some(id.to_owned());
            self.tiles.reveal = Some(id.to_owned());
        } else {
            self.tiles.enter = Some(id.to_owned());
            self.go(Page::Task(task.to_owned()));
        }
        match spot.tab {
            Tab::Preview => self.take_page(spot.nth),
            Tab::Shell => self.tiles.typing = Some(id.to_owned()),
            _ => {}
        }
        self.read_panel();
    }

    /// Those on screen beside the page are listened to, and only those.
    pub(crate) fn seat(&mut self) {
        let parts = self.parts();
        let page = self.page_task().unwrap_or_default().to_owned();
        // back in the panel, it still has what you were doing there
        let mut outs = std::mem::take(&mut self.tiles.outs);
        outs.retain(|id, p| {
            let yours = p.writing.is_some() || p.commit.is_some() || !p.viewed.is_empty();
            parts.iter().any(|x| x.1 == *id) || yours && self.task(id).is_some()
        });
        self.tiles.outs = outs;
        for (_, id, _) in parts.iter().filter(|p| p.1 != page) {
            if !self.tiles.outs.contains_key(id) {
                self.tiles.outs.insert(id.clone(), self.panel.next());
            }
        }
        let tiled = self.tiled();
        self.tiles.shells.retain(|id, _| tiled && parts.iter().any(|p| p.0 == *id));
        let mut want: Vec<String> = Vec::new();
        for id in ids(&self.tiles.cols).into_iter().map(task_of).filter(|id| tiled && *id != page) {
            if !want.iter().any(|x| x == id) {
                want.push(id.to_owned());
            }
        }
        let gone: Vec<String> = self.tiles.seats.keys().filter(|id| !want.contains(id)).cloned().collect();
        for id in gone {
            if let Some(s) = self.tiles.seats.remove(&id) {
                self.put_by(s.t, s.turns);
            }
        }
        for id in want {
            if self.tiles.seats.contains_key(&id) {
                continue;
            }
            // open in the panel or in a conversation too, it's read once
            if self.beside.as_ref().is_some_and(|b| b.t.task == id) {
                self.leave_beside();
            }
            if let Some(b) = self.talks.remove(&id) {
                self.put_by(b.t, b.turns);
            }
            self.wake_for(&id);
            self.on(&id).watch(format!("session:{id}"), true);
            let (t, turns) = self.from_kept(&id);
            self.drafts.entry(id.clone()).or_insert_with(|| rune::TextEdit::new(""));
            if self.task(&id).is_some_and(|t| t.get("unread").and_then(Value::as_bool) == Some(true)) {
                self.on(&id).cmd("runtime.markRead", json!({ "id": id, "unread": false }), For::Other);
            }
            self.tiles.seats.insert(id, Seat { t, turns, dirty: Dirty::No, settled: true });
        }
    }

    /// Puts a task where it was let go, and you in it.
    pub fn land_tile(&mut self, id: &str, to: &To) {
        self.tiles.aim = None;
        let Some(page) = self.page_task().map(str::to_owned).filter(|_| self.tiles_on()) else { return };
        let was = self.cols();
        let now = with(&was, id, to);
        if now == was {
            return;
        }
        if ids(&now).len() > MOST {
            return self.say(format!("{MOST} tasks are side by side. Put one away first"));
        }
        self.tiles.cols = if ids(&now).len() > 1 { now } else { Vec::new() };
        self.tiles.full = false;
        if let Some((task, spot)) = part_of(id) {
            if !self.tile(&self.tiles.at) && self.tile(&page) {
                self.tiles.at.clone_from(&page);
            }
            if find(&was, id).is_none() && task == page {
                self.leave_panel(id, &spot);
            }
            self.go_tile(id);
            self.seat();
            return self.keep();
        }
        id.clone_into(&mut self.tiles.at);
        if page == id {
            self.seat();
            self.tiles.reveal = Some(id.to_owned());
            self.keep();
        } else {
            self.go(Page::Task(id.to_owned()));
        }
    }

    /// The panel is without that tab from here on: closed, if it was all it showed.
    fn leave_panel(&mut self, id: &str, spot: &Spot) {
        self.panel.wide = false;
        if spot.tab == Tab::Shell {
            let of = task_of(id);
            let is = |t: &mut Term| t.kind == Kind::Shell && t.task == of && t.nth == spot.nth;
            let term = self.shell.take_if(is).or_else(|| self.shell_by.take_if(is));
            self.tiles.shells.entry(id.to_owned()).or_default().term = term;
        }
        self.leave_half(spot);
    }

    /// A tab of the open task gets a place of its own, on the right of the one you're in.
    pub fn stand_tab(&mut self, spot: &Spot) {
        let (Some(task), Some(at)) = (self.page_task(), self.in_tile()) else { return };
        let to = To { id: at.to_owned(), at: At::Right };
        self.land_tile(&part_id(task, spot), &to);
    }

    /// Back among the tabs of its task's panel, and open there.
    pub fn back_beside(&mut self, id: &str) {
        let Some((task, spot)) = part_of(id) else { return };
        self.go(Page::Task(task.to_owned()));
        self.put_tile_away(id);
        self.show_nth(spot.tab, spot.nth);
    }

    /// What's read of a task that isn't the page goes in its own panel's place: `f` runs as if you were in it.
    pub(crate) fn in_out(&mut self, id: &str, f: impl FnOnce(&mut Self)) {
        let Some(mut out) = self.tiles.outs.remove(id) else { return };
        // no panel shows it
        out.tab = None;
        let page = std::mem::replace(&mut self.page, Page::Task(id.to_owned()));
        let panel = std::mem::replace(&mut self.panel, out);
        let (t, turns, dirty, settled) = match self.tiles.seats.remove(id) {
            Some(x) => (Some(x.t), x.turns, x.dirty, x.settled),
            None => (None, Vec::new(), Dirty::No, true),
        };
        let (open, mine) = (std::mem::replace(&mut self.open, t), std::mem::replace(&mut self.turns, turns));
        f(self);
        let (t, turns) = (std::mem::replace(&mut self.open, open), std::mem::replace(&mut self.turns, mine));
        if let Some(t) = t {
            self.tiles.seats.insert(id.to_owned(), Seat { t, turns, dirty, settled });
        }
        self.page = page;
        let out = std::mem::replace(&mut self.panel, panel);
        self.tiles.outs.insert(id.to_owned(), out);
    }

    /// Asks again for what the tabs out there show, when it moved.
    pub(crate) fn read_outs(&mut self) {
        if !self.tiled() {
            return;
        }
        for (_, task, x) in self.parts() {
            if x.tab == Tab::Shell || x.tab == Tab::Preview && !self.page_free(&task, x.nth) {
                continue;
            }
            if self.page_task() == Some(&task) {
                self.read_tab(x.tab, x.nth);
            } else {
                self.in_out(&task, move |s| s.read_tab(x.tab, x.nth));
            }
        }
    }

    /// Changes are laid out the same everywhere.
    pub(crate) fn look_alike(&mut self) {
        let look = self.panel.look;
        for id in self.tiles.outs.keys().cloned().collect::<Vec<_>>() {
            self.in_out(&id, |s| {
                s.panel.look = look;
                s.relay();
            });
        }
    }

    /// One page is live at a time: this one is it, or none is on screen.
    #[must_use]
    pub fn page_free(&self, task: &str, nth: u32) -> bool {
        let p = &self.preview;
        if p.task.is_empty() || p.task == task && p.nth == nth {
            return true;
        }
        let x = Spot { tab: Tab::Preview, nth: p.nth, app: String::new() };
        let among = self.tiled() && self.tile(&part_id(&p.task, &x));
        !(among || self.page_task() == Some(&p.task) && self.shown_spots().any(|s| s == x))
    }

    /// The live page is this one of the open task's from here on.
    pub(crate) fn take_page(&mut self, nth: u32) {
        let Some(id) = self.page_task().map(str::to_owned) else { return };
        if !self.page_free(&id, nth) {
            self.panel.page_again();
            self.read_tab(Tab::Preview, nth);
        }
    }

    /// Opens a task on the right of the one you're in.
    pub fn open_tile(&mut self, id: &str) {
        let Some(at) = self.page_task().filter(|_| self.tiles_on()).map(str::to_owned) else {
            return self.go(Page::Task(id.to_owned()));
        };
        if self.tile(id) || at == id {
            return self.go(Page::Task(id.to_owned()));
        }
        self.land_tile(id, &To { id: at, at: At::Right });
    }

    /// Takes one away; the task goes on. You're in the one that takes its room.
    pub fn put_tile_away(&mut self, id: &str) {
        self.tiles.aim = None;
        if !self.tile(id) {
            return;
        }
        let was = self.tiled();
        let i = ids(&self.tiles.cols).iter().position(|x| *x == id).unwrap_or_default();
        self.tiles.cols = without(&self.tiles.cols, id);
        self.tiles.full = false;
        let left: Vec<String> = ids(&self.tiles.cols).into_iter().map(str::to_owned).collect();
        let near = left.get(i.min(left.len().saturating_sub(1))).cloned();
        let has = |x: &str| x != id && left.iter().any(|l| l == x);
        let stays = !was || self.page_task().is_none_or(|p| has(p) || self.tiles.part.as_deref().is_some_and(has));
        self.tiles.part.take_if(|x| x == id || left.len() < 2);
        if left.len() < 2 {
            self.tiles.cols.clear();
        }
        if self.tiles.at == id {
            let task = |x: &&String| part_of(x).is_none();
            self.tiles.at = near.as_ref().filter(task).or_else(|| left.iter().find(task)).cloned().unwrap_or_default();
        }
        if let Some(n) = near.filter(|_| !stays) {
            if self.tile(&n) {
                self.go_tile(&n);
            } else {
                self.go(Page::Task(task_of(&n).to_owned()));
            }
        }
        self.seat();
        self.read_panel();
        self.keep();
    }

    /// Its tabs that have a place of their own go with it.
    pub(crate) fn put_parts_away(&mut self, task: &str) {
        for (id, ..) in self.parts().into_iter().filter(|p| p.1 == task) {
            self.put_tile_away(&id);
        }
    }

    /// A task that was deleted leaves its place to the others.
    pub(crate) fn check_tiles(&mut self) {
        if !self.loaded || self.tiles.cols.is_empty() {
            return;
        }
        // the app opened on it before the setting was here
        if self.tiles_on() && self.tiles.part.is_none() {
            self.tiles.part = self.page_task().and_then(|id| self.come_back(id));
        }
        let shut = |id: &str| {
            let there = |(task, x): (&str, Spot)| x.nth == 0 || self.more_tabs(task).iter().any(|m| m.tab == x.tab && m.nth == x.nth);
            id.contains('#') && !part_of(id).is_some_and(there)
        };
        let gone = ids(&self.tiles.cols).into_iter().filter(|id| self.task(task_of(id)).is_none() || shut(id));
        let gone: Vec<String> = gone.map(str::to_owned).collect();
        for id in gone {
            self.put_tile_away(&id);
        }
        self.seat();
    }

    /// ⌥⌘ is theirs: ⌘ alone goes by the sidebar. True: nothing else has the key.
    pub(crate) fn tile_key(&mut self, e: &KeyEvent) -> bool {
        // where ⌘ is Control both are said; on a Mac they're two keys
        if e.mods.shift || e.mods.ctrl && e.mods.logo || !self.tiled() || self.tiles_covered() {
            return false;
        }
        let Some(id) = self.in_tile().map(str::to_owned) else { return false };
        match e.key {
            Key::Left => self.tile_to(At::Left),
            Key::Right => self.tile_to(At::Right),
            Key::Up => self.tile_to(At::Over),
            Key::Down => self.tile_to(At::Under),
            Key::Enter => self.fill_tile(&id),
            Key::Command('x') => self.put_tile_away(&id),
            Key::Command(c @ '1'..='9') => {
                let n = usize::from(c as u8 - b'1');
                if let Some(to) = ids(&self.tiles.cols).get(n).map(|x| (*x).to_owned()) {
                    self.go_tile(&to);
                }
            }
            _ => return false,
        }
        // you came by the keyboard: what you type next is for it
        if self.tiled() && self.in_tile().is_some_and(|x| part_of(x).is_none()) {
            let own = self.page_task().and_then(|id| self.task(id)).is_some_and(crate::term::in_terminal);
            self.focus = Some(if own { "screen" } else { "prompt" });
        }
        true
    }

    /// To the one on that side.
    pub fn tile_to(&mut self, at: At) {
        let Some(id) = self.in_tile().filter(|_| self.tiled()) else { return };
        if let Some(n) = next(&stand(&self.tiles.cols, self.tiles.room.get()).0, id, at) {
            self.go_tile(&n);
        }
    }

    /// One has the window to itself, or they all stand again.
    pub fn fill_tile(&mut self, id: &str) {
        if self.tiled() {
            self.tiles.full = !self.tiles.full;
            self.go_tile(id);
        }
    }

    /// Takes hold of the line after a column, or after a row of it.
    pub fn hold_line(&mut self, col: usize, row: Option<usize>) {
        let (all, _) = stand(&self.tiles.cols, self.tiles.room.get());
        // as they're drawn: a share too small to be had is what you see
        for t in &all {
            let c = &mut self.tiles.cols[t.col];
            if row.is_none() {
                c.w = t.w;
            } else if t.col == col {
                c.rows[t.row].h = t.h;
            }
        }
        self.tiles.pull = self.line(col, row).map_or_default(|(a, b, _)| (*a, *b));
    }

    fn line(&mut self, col: usize, row: Option<usize>) -> Option<(&mut f32, &mut f32, f32)> {
        if let Some(r) = row {
            let [a, b] = self.tiles.cols.get_mut(col)?.rows.get_mut(r..r + 2)? else { return None };
            return Some((&mut a.h, &mut b.h, LOW));
        }
        let [a, b] = self.tiles.cols.get_mut(col..col + 2)? else { return None };
        Some((&mut a.w, &mut b.w, LEAST))
    }

    /// It's `by` points from where you took hold of it.
    pub fn pull_line(&mut self, col: usize, row: Option<usize>, by: f32) {
        let (a0, b0) = self.tiles.pull;
        if let Some((a, b, least)) = self.line(col, row) {
            let by = by.clamp((least - a0).min(0.0), (b0 - least).max(0.0));
            (*a, *b) = (a0 + by, b0 - by);
        }
    }

    pub fn even(&mut self, col: usize, row: bool) {
        if row {
            self.tiles.cols.get_mut(col).into_iter().flat_map(|c| &mut c.rows).for_each(|r| r.h = 1.0);
        } else {
            self.tiles.cols.iter_mut().for_each(|c| c.w = 1.0);
        }
        self.keep();
    }
}

#[cfg(test)]
mod tests {
    use rune::{Env, Mods, Runtime};

    use super::*;
    use crate::link::Link;

    #[test]
    fn the_arrows_go_from_one_to_another_and_escape_lets_them_all_stand() {
        let mut a = App::at("http://127.0.0.1:9");
        a.loaded = true;
        a.conf.insert(SHOW.to_owned(), json!({ "value": true }));
        for id in ["a", "b"] {
            a.tasks.rows.insert(id.to_owned(), json!({ "id": id, "title": id, "state": "review" }));
        }
        let mut rt = Runtime::new(a, crate::ui::view, (1400.0, 800.0), Env::default());
        rt.frame(0.0);
        rt.update(|s, _| {
            s.go(Page::Task("a".to_owned()));
            s.open_tile("b");
        });
        rt.frame(0.1);
        let far = Mods { alt: true, cmd: true, ..Mods::default() };
        for (key, there) in [(Key::Left, "a"), (Key::Left, "a"), (Key::Right, "b")] {
            rt.update(move |s, tx| assert!(crate::on_key(s, &KeyEvent { key, mods: far }, tx)));
            assert_eq!(rt.state.page_task(), Some(there));
        }
        rt.update(|s, tx| {
            s.fill_tile("b");
            assert!(crate::on_key(s, &KeyEvent { key: Key::Escape, mods: Mods::default() }, tx));
        });
        assert!(!rt.state.tiles.full && rt.state.tiled());
    }

    fn row(id: &str) -> wisp_protocol::Row {
        let v = json!({ "id": id, "agent": "claude", "state": "review", "title": id,
            "ext": { "wisp.worktrees": { "path": format!("/code/{id}") } } });
        wisp_protocol::Row { e: "session".to_owned(), id: id.to_owned(), v }
    }

    /// A and b beside each other, with a's Review standing there too, and you in a.
    fn two(link: Link) -> App {
        let mut s = App::with(link);
        s.conf.insert(SHOW.to_owned(), json!({ "value": true }));
        s.hear(vec![crate::link::News::Snapshot("list".to_owned(), ["a", "b", "c"].map(row).to_vec())]);
        s.tiles.cols = taken(&json!([[1.0, [["a", 1.0]]], [1.0, [["b", 1.0]]], [1.0, [["a#review", 1.0]]]]));
        s.go(Page::Task("a".to_owned()));
        let mut d = wisp_git_api::FileDiff::new("x.rs", 'M');
        d.staged = Some(true);
        s.panel_came(crate::link::For::Files("a".to_owned()), Ok(json!({ "body": { "files": [d] } })));
        s
    }

    #[test]
    fn an_answer_that_comes_late_is_for_the_task_that_asked() {
        let (link, mut asked) = Link::caught();
        let mut s = two(link);
        let mut answer = |s: &mut App, name: &str, r: Result<Value, String>| {
            let (_, args, why) = asked().into_iter().find(|x| x.0 == name).unwrap_or_else(|| panic!("no {name}"));
            s.hear(vec![crate::link::News::Answer(why, r)]);
            args
        };
        s.hear(vec![crate::link::News::Snapshot("session:a".to_owned(), vec![row("a")])]);
        s.revert("x.rs", None);
        s.panel.commit = Some(rune::TextEdit::new("words"));
        s.go(Page::Task("b".to_owned()));
        answer(&mut s, "worktrees.source", Ok(json!({ "text": "was" })));
        let args = answer(&mut s, "git.revert", Ok(json!({ "hash": "h" })));
        assert_eq!(args["dir"], json!("/code/a"), "its own folder");
        // refused once you're in another task: the words are back where they were
        s.go(Page::Task("a".to_owned()));
        s.commit();
        assert_eq!(s.panel.asking, "commit");
        s.go(Page::Task("b".to_owned()));
        answer(&mut s, "git.commit", Err("no".to_owned()));
        assert!(s.panel.commit.is_none() && s.panel.asking.is_empty());
        s.go(Page::Task("a".to_owned()));
        assert_eq!((s.panel.asking.as_str(), s.panel.commit.as_ref().map(|c| c.text.as_str())), ("", Some("words")));
        // the same with its Review in the panel, which another task has by then
        s.put_tile_away("a#review");
        s.commit();
        s.go(Page::Task("b".to_owned()));
        answer(&mut s, "git.commit", Err("no".to_owned()));
        s.go(Page::Task("a".to_owned()));
        assert_eq!(s.panel.commit.as_ref().map(|c| c.text.as_str()), Some("words"));
    }

    #[test]
    fn what_was_written_in_a_review_outlives_its_place() {
        let mut s = two(Link::offline());
        s.panel.commit = Some(rune::TextEdit::new("half"));
        s.go(Page::Task("b".to_owned()));
        s.put_tile_away("a#review");
        assert!(!s.tile("a#review"));
        s.go(Page::Task("a".to_owned()));
        assert_eq!(s.panel.commit.as_ref().map(|c| c.text.as_str()), Some("half"));
    }

    #[test]
    fn a_task_that_only_has_its_tab_there_is_still_there_after_another_page() {
        let mut s = two(Link::offline());
        s.go_tile("a#review");
        s.put_tile_away("a");
        assert!(s.tiled() && s.page_task() == Some("a"));
        let was = kept(&s.tiles.cols);
        s.go(Page::Settings(crate::settings::Part::default()));
        s.go(Page::Task("a".to_owned()));
        assert_eq!((s.in_tile(), kept(&s.tiles.cols)), (Some("a#review"), was));
        // away from them while the setting was off, then pressed again: it takes a place
        s.tiles.part = None;
        assert!(!s.tiled());
        s.go(Page::Task("a".to_owned()));
        assert!(s.tiled() && s.tile("a") && s.tile("a#review"));
    }

    #[test]
    fn with_the_setting_off_one_put_away_moves_you_nowhere() {
        let mut s = two(Link::offline());
        s.conf.insert(SHOW.to_owned(), json!({ "value": false }));
        s.go(Page::Task("c".to_owned()));
        s.put_tile_away("b");
        assert_eq!(s.page_task(), Some("c"));
    }

    #[test]
    fn their_keys_go_to_any_of_them_and_leave_the_list_its_own() {
        let mut s = two(Link::offline());
        s.stand_tab(&part_of("a#shell").unwrap().1);
        let all: Vec<String> = ids(&s.tiles.cols).into_iter().map(str::to_owned).collect();
        assert_eq!(all.len(), 4);
        let mut rt = Runtime::new(s, crate::ui::view, (1800.0, 900.0), Env::default());
        rt.frame(0.0);
        let far = Mods { alt: true, cmd: true, ..Mods::default() };
        let press = |rt: &mut Runtime<App>, key: Key, mods: Mods| {
            rt.update(move |s, tx| assert!(crate::on_key(s, &KeyEvent { key, mods }, tx)));
            rt.frame(0.1);
        };
        // each by its place, from a shell too
        for i in [0u8, 3, 1, 2, 0] {
            press(&mut rt, Key::Command(char::from(b'1' + i)), far);
            assert_eq!(rt.state.in_tile(), Some(all[usize::from(i)].as_str()));
        }
        assert_eq!(rt.state.focus, Some("prompt"), "what you type next is for it");
        // Control and Alt, where there's no Command
        press(&mut rt, Key::Command('2'), Mods { ctrl: true, ..far });
        assert_eq!(rt.state.in_tile(), Some(all[1].as_str()));
        press(&mut rt, Key::Command('1'), Mods { ctrl: true, ..far });
        press(&mut rt, Key::Command('9'), far);
        assert_eq!(rt.state.in_tile(), Some("a"), "there's no ninth, and it's not the list's");
        // without the other key it's the list's, by its own order
        let third = rt.state.listed().nth(2).cloned().unwrap();
        press(&mut rt, Key::Command('3'), Mods { cmd: true, ..Mods::default() });
        assert_eq!(rt.state.page_task(), Some(third.as_str()));
        press(&mut rt, Key::Enter, far);
        assert!(rt.state.tiles.full);
        press(&mut rt, Key::Enter, far);
        assert!(!rt.state.tiles.full);
        // while they're held each says its number, and the list doesn't
        rt.update(move |s, _| s.hold(far));
        std::thread::sleep(std::time::Duration::from_millis(260));
        rt.update(|s, _| assert!(s.numbers_waited()));
        rt.frame(0.1);
        assert!(rt.find("nth").is_some());
        let s = &rt.state;
        assert_eq!((s.number_in(ids(&s.tiles.cols)[0]), (0..9).find_map(|i| s.number_of(i))), (Some(1), None));
        press(&mut rt, Key::Command('x'), far);
        assert!(!rt.state.tile(&third));
    }
}
