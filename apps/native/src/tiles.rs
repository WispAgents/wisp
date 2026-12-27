//! Several tasks side by side (ADR-0285): columns of tasks, each as wide and as tall as you make it. The one you're in is
//! the page, whole, as when it's alone; the others are read, streamed and drawn beside it.

use std::collections::BTreeMap;

use serde_json::{Value, json};

use crate::beside::Seat;
use crate::link::For;
use crate::panel::Tab;
use crate::state::{App, Dirty, Page};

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

#[derive(Debug, Default)]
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

    /// The page is one of several.
    #[must_use]
    pub fn tiled(&self) -> bool {
        self.tiles_on() && self.page_task().is_some_and(|id| self.tile(id))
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
        let Page::Task(id) = page else { return false };
        if !self.tiles_on() || self.tiles.cols.is_empty() {
            return false;
        }
        let there = self.tile(id);
        if !there {
            let to = To { id: self.tiles.at.clone(), at: At::In };
            self.tiles.cols = with(&self.tiles.cols, id, &to);
        }
        if !self.tile(id) {
            // the one it was to take the place of is gone
            self.tiles.cols.clear();
            return false;
        }
        self.tiles.at.clone_from(id);
        self.tiles.reveal = Some(id.clone());
        was && there
    }

    /// Those on screen beside the page are listened to, and only those.
    pub(crate) fn seat(&mut self) {
        let on = if self.tiled() { ids(&self.tiles.cols).into_iter().map(str::to_owned).collect() } else { Vec::new() };
        let want: Vec<String> = on.into_iter().filter(|id| self.page_task() != Some(id)).collect();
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
        id.clone_into(&mut self.tiles.at);
        if page == id {
            self.seat();
            self.tiles.reveal = Some(id.to_owned());
            self.keep();
        } else {
            self.go(Page::Task(id.to_owned()));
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
        let i = ids(&self.tiles.cols).iter().position(|x| *x == id).unwrap_or_default();
        self.tiles.cols = without(&self.tiles.cols, id);
        self.tiles.full = false;
        let left: Vec<String> = ids(&self.tiles.cols).into_iter().map(str::to_owned).collect();
        let near = left.get(i.min(left.len().saturating_sub(1))).cloned();
        if left.len() < 2 {
            self.tiles.cols.clear();
        }
        if self.tiles.at == id {
            self.tiles.at = near.clone().unwrap_or_default();
        }
        if let Some(n) = near.filter(|_| self.page_task() == Some(id)) {
            self.go(Page::Task(n));
        } else {
            self.seat();
            self.keep();
        }
    }

    /// A task that was deleted leaves its place to the others.
    pub(crate) fn check_tiles(&mut self) {
        if !self.loaded || self.tiles.cols.is_empty() {
            return;
        }
        let gone: Vec<String> = ids(&self.tiles.cols).into_iter().filter(|id| self.task(id).is_none()).map(str::to_owned).collect();
        for id in gone {
            self.put_tile_away(&id);
        }
        self.seat();
    }

    /// To the one on that side.
    pub fn tile_to(&mut self, at: At) {
        let Some(id) = self.page_task().filter(|_| self.tiled()) else { return };
        if let Some(n) = next(&stand(&self.tiles.cols, self.tiles.room.get()).0, id, at) {
            self.go(Page::Task(n));
        }
    }

    /// One has the window to itself, or they all stand again.
    pub fn fill_tile(&mut self, id: &str) {
        if self.tiled() {
            self.tiles.full = !self.tiles.full;
            self.go(Page::Task(id.to_owned()));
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

    /// The side discussion in the panel stays with its task: the one you go to has its own, or the panel shows its changes.
    pub(crate) fn tiles_side(&mut self) {
        match self.page_task().map(|id| self.sides_of(id).is_empty()) {
            Some(false) => self.open_sides(),
            _ => self.show(Some(Tab::Review)),
        }
    }
}

#[cfg(test)]
mod tests {
    use rune::{Env, Key, KeyEvent, Mods, Runtime};

    use super::*;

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
}
