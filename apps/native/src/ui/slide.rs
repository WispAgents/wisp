//! What a finger drags: the list in from the left and back, the panel in from the right and back, a task's row to the
//! right to settle or pin it, a sheet down. All of it stays under the finger, goes where a flick was taking it, and has a
//! button or a menu that does the same (ADR-0259).

use std::rc::Rc;

use rune::{Drag, El, Haptic, Icon, ImpactStrength, Live, Phase, Spring, Transition, Tx, col, el, row, text};
use wisp_view::model::s;
use wisp_view::sections::truthy;

use super::{Look, ic};
use crate::icons;
use crate::panel::Tab;
use crate::state::{App, Page};
use crate::theme;

/// The screen's own edges are the system's Back.
const EDGE: f32 = 24.0;
/// How far a row goes for each thing it can do.
const STEP: f32 = 96.0;
/// No bounce: it lands where it's going.
const LANDS: Spring = Spring::new(0.3, 0.0);

/// How far one thing is from its place, and how dark it makes what's behind.
#[derive(Clone)]
pub struct Way {
    pub at: Live<[f32; 2]>,
    pub dim: Live<f32>,
}

impl Default for Way {
    fn default() -> Self {
        Self { at: Live::new([0.0, 0.0]), dim: Live::new(1.0) }
    }
}

impl Way {
    fn held(&self, at: [f32; 2], dim: f32) {
        self.at.snap(at);
        self.dim.snap(dim);
    }

    fn lands(&self, v: [f32; 2]) {
        self.at.set_with_velocity([0.0, 0.0], v);
        self.dim.set(1.0);
    }

    /// `e` where it is, and on its way from and to `off` when it comes and goes by itself.
    fn moves(&self, e: El, off: [f32; 2]) -> El {
        e.live_offset(self.at.smooth(LANDS)).transition(Transition::offset(off[0], off[1]))
    }

    pub fn dims(&self, e: El) -> El {
        e.live_opacity(self.dim.smooth(LANDS))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Held {
    ListIn,
    ListOut,
    SideIn,
    SideOut,
    Row,
    /// nothing goes that way
    Nothing,
}

/// What a row does when it's let go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    Settle,
    Pin,
    Unpin,
    Back,
}

impl Act {
    fn says(self) -> (&'static Icon, &'static str) {
        match self {
            Self::Settle => (&icons::SETTLED, "Settle"),
            Self::Pin => (&icons::PIN, "Pin"),
            Self::Unpin => (&icons::PIN, "Unpin"),
            Self::Back => (&icons::BACK, "Bring back"),
        }
    }

    fn does(self, s: &mut App, id: &str) {
        match self {
            Self::Settle => s.settle(id),
            Self::Pin | Self::Unpin => s.mark(id, "pinned", "runtime.pin"),
            Self::Back => s.bring_back(id),
        }
    }
}

#[derive(Default)]
pub struct Slide {
    held: Option<Held>,
    pub list: Way,
    pub side: Way,
    pub sheet: Way,
    /// the row last held, how far it is, and which of its acts letting go does
    row: Option<(String, Way, usize)>,
    /// what the panel last showed
    pub tab: Option<Tab>,
}

/// Where it would come to rest: a flick goes on as a scroll does.
fn rests(at: f32, v: f32) -> f32 {
    at + v / 1000.0 * 0.998 / (1.0 - 0.998)
}

/// How many of a row's `n` acts it has been pulled past.
fn armed(dx: f32, n: usize) -> usize {
    (1..=n).rev().find(|i| dx >= STEP * f32::from(u8::try_from(*i).unwrap_or(u8::MAX))).unwrap_or(0)
}

/// Past the last act it gives less and less.
fn pulled(dx: f32, n: usize) -> f32 {
    let most = STEP * f32::from(u8::try_from(n).unwrap_or(u8::MAX));
    let over = (dx - most).max(0.0);
    dx.clamp(0.0, most) + over * 0.55 * most / (most + 0.55 * over)
}

/// What a swipe does to a task in a list, nearest first.
pub fn acts(app: &App, id: &str) -> Vec<Act> {
    let Some(t) = app.task(id) else { return Vec::new() };
    let pin = if truthy(t, "pinned") { Act::Unpin } else { Act::Pin };
    if s(t, "state") == "running" { vec![pin] } else { vec![Act::Settle, pin] }
}

impl Slide {
    /// The list is on its way in under a finger: what holds the page back comes once it's let go, as it would take the
    /// finger from the page.
    pub fn list_coming(&self) -> bool {
        self.held == Some(Held::ListIn)
    }
}

impl App {
    /// Which way it goes is settled by its first move.
    fn holds(&mut self, dx: f32, row: Option<(&str, usize)>) -> Held {
        match row {
            Some((_, 0)) if dx > 0.0 => return Held::Nothing,
            Some((id, _)) if dx > 0.0 => {
                self.slide.row = Some((id.to_owned(), Way::default(), 0));
                return Held::Row;
            }
            _ => {}
        }
        if self.drawer {
            return if dx < 0.0 { Held::ListOut } else { Held::Nothing };
        }
        let beside = matches!(self.page, Page::Task(_)) && !self.panel.activity;
        if dx > 0.0 {
            if beside && self.panel.tab.is_some() {
                return Held::SideOut;
            }
            self.drawer = true;
            return Held::ListIn;
        }
        if !beside || self.panel.tab.is_some() || !self.draft_is_task() {
            return Held::Nothing;
        }
        self.show(Some(self.slide.tab.unwrap_or(Tab::Review)));
        // looking isn't typing: no keyboard comes up
        self.focus = None;
        Held::SideIn
    }

    /// The open page is a task that's there, so there's something to show beside it.
    fn draft_is_task(&self) -> bool {
        matches!(&self.page, Page::Task(id) if self.task(id).is_some_and(|t| !crate::term::in_terminal(t)))
    }

    /// A finger across the page, the list or a row (`row`: whose, and what it can do).
    fn dragged(&mut self, d: &Drag, wide: f32, list: f32, row: Option<(&str, &[Act])>, tx: &mut Tx) {
        if d.phase == Phase::Down {
            let from = d.window_point()[0] - d.dx;
            let ours = d.touch() && (self.drawer || (EDGE..=wide - EDGE).contains(&from));
            self.slide.held = (!ours).then_some(Held::Nothing);
            return;
        }
        let held = match self.slide.held {
            Some(h) => h,
            None if d.dx == 0.0 || d.phase == Phase::Up => return,
            None => {
                let h = self.holds(d.dx, row.map(|(id, a)| (id, a.len())));
                self.slide.held = Some(h);
                h
            }
        };
        let (from, off) = match held {
            Held::ListIn => (-list, -list),
            Held::ListOut => (0.0, -list),
            Held::SideIn => (wide, wide),
            Held::SideOut => (0.0, wide),
            Held::Row => return self.row_dragged(d, row, tx),
            Held::Nothing => return,
        };
        let at = (from + d.dx).clamp(off.min(0.0), off.max(0.0));
        let is_list = matches!(held, Held::ListIn | Held::ListOut);
        let way = if is_list { &self.slide.list } else { &self.slide.side };
        if d.phase == Phase::Move {
            way.held([at, 0.0], 1.0 - at / off);
            return;
        }
        self.slide.held = None;
        let v = d.velocity()[0];
        let stays = if d.cancelled() { from == 0.0 } else { rests(at, v) / off < 0.5 };
        tx.animated();
        if stays {
            way.lands([v, 0.0]);
        } else if is_list {
            // it leaves from where the finger left it; the next one starts in its place
            (self.drawer, self.slide.list) = (false, Way::default());
        } else {
            self.show(None);
            self.slide.side = Way::default();
        }
        if stays != (from == 0.0) {
            tx.haptic(Haptic::Impact(ImpactStrength::Light));
        }
    }

    fn row_dragged(&mut self, d: &Drag, row: Option<(&str, &[Act])>, tx: &mut Tx) {
        let (Some((id, acts)), Some((_, way, on))) = (row, &mut self.slide.row) else { return };
        if d.phase == Phase::Move {
            way.held([pulled(d.dx, acts.len()), 0.0], (d.dx / STEP).clamp(0.0, 1.0));
            let now = armed(d.dx, acts.len());
            if now != *on {
                *on = now;
                tx.haptic(Haptic::Selection);
            }
            return;
        }
        self.slide.held = None;
        way.at.set([0.0, 0.0]);
        way.dim.set(0.0);
        let does = if d.cancelled() { None } else { on.checked_sub(1).and_then(|i| acts.get(i)) };
        tx.animated();
        if let Some(a) = does {
            // where it goes next, it's in its place: what it had been pulled to is done
            self.slide.row = None;
            a.does(self, id);
        }
    }
}

/// What puts a sheet away.
pub type Close = Rc<dyn Fn(&mut App, &mut Tx)>;

/// The page, or what's over it, dragged sideways on a phone.
pub fn across(e: El, l: &Look) -> El {
    if !l.phone {
        return e;
    }
    let (wide, list) = (l.width, super::side::over_w(l));
    sideways(e).on_drag(move |s: &mut App, d: &mut Drag, tx: &mut Tx| s.dragged(d, wide, list, None, tx))
}

/// Only a finger, and only once it goes sideways: up and down is the page's own scrolling.
fn sideways(e: El) -> El {
    e.touch_drag_axis(true).claims_drag_axis(true).drag_threshold(f32::INFINITY)
}

/// A task's row that goes to the right under a finger, with what letting go does in the room it leaves, `pad` in from its
/// start.
pub fn swiped(app: &App, id: &str, acts: Vec<Act>, r: El, pad: f32, l: &Look) -> El {
    if !l.phone {
        return r;
    }
    let (wide, list, me) = (l.width, super::side::over_w(l), id.to_owned());
    let mut r = sideways(r);
    for a in &acts {
        let (a, id) = (*a, id.to_owned());
        r = r.a11y_action(a.says().1, a.says().1, move |s: &mut App, _: &mut Tx| a.does(s, &id));
    }
    // always there: one that came with the finger would make the row another, and end its drag
    let mut under = el().key("swipe-says").absolute(0.0, 0.0).h_full().inert().a11y_hidden();
    if let Some((_, way, on)) = app.slide.row.as_ref().filter(|x| x.0 == id) {
        r = r.live_offset(way.at.smooth(LANDS));
        if let Some(a) = acts.get(on.saturating_sub(1)) {
            let (i, says) = a.says();
            let c = if *on > 0 { l.t.ink } else { l.t.mut_ };
            let words =
                row().h_full().pl(pad).center_y().gap(6.0).child(ic(i, 16.0, c)).child(text(says).font(theme::small()).color(c).nowrap());
            under = way.dims(under.child(words));
        }
    }
    let r = r.on_drag(move |s: &mut App, d: &mut Drag, tx: &mut Tx| s.dragged(d, wide, list, Some((&me, &acts)), tx));
    col().key(format!("swipe-{id}")).w_full().child(under).child(r)
}

/// The list over a phone's page, and what's dark behind it.
pub fn list(app: &App, veil: El, side: El, l: &Look) -> [El; 2] {
    let way = &app.slide.list;
    [way.dims(veil), way.moves(side, [-super::side::over_w(l), 0.0])]
}

/// The panel over a phone's task, which stays under it.
pub fn beside(app: &App, under: El, panel: Option<El>, l: &Look) -> El {
    if !l.phone {
        return under;
    }
    let covered = panel.is_some();
    let under = el().key("under").w_full().h_full().child(under);
    let under = if covered { under.inert().a11y_hidden() } else { under };
    let over = panel.map(|p| {
        let p = el().key("over-task").absolute(0.0, 0.0).w_full().h_full().fill(l.t.bg).child(p);
        app.slide.side.moves(p, [l.width, 0.0])
    });
    el().w_full().h_full().child(under).children(over)
}

/// A sheet that goes down with the finger. Its handle always does; its rows do once they have nothing left to scroll.
pub fn down(app: &App, sheet: El, close: Close, l: &Look) -> El {
    let tall = l.height;
    let grab = row().key("sheet-grab").w_full().h(16.0).center().shrink_by(0.0).a11y_hidden();
    let grab = grab.child(el().size(36.0, 4.0).radius(2.0).fill(l.t.line));
    let sheet = sheet.touch_drag_axis(false).claims_drag_axis(false).drag_threshold(f32::INFINITY);
    let sheet = sheet.on_drag(move |s: &mut App, d: &mut Drag, tx: &mut Tx| {
        if !d.touch() || d.phase == Phase::Down {
            return;
        }
        let at = d.dy.max(0.0);
        if d.phase == Phase::Move {
            s.slide.sheet.held([0.0, at], 1.0 - at / tall);
            return;
        }
        let v = d.velocity()[1];
        tx.animated();
        if !d.cancelled() && rests(at, v) > d.h / 2.0 {
            s.slide.sheet = Way::default();
            close(s, tx);
        } else {
            s.slide.sheet.lands([0.0, v]);
        }
    });
    app.slide.sheet.moves(sheet.child(grab), [0.0, tall * 0.72])
}

#[cfg(test)]
mod tests {
    use rune::{Env, Runtime, TouchPhase};
    use serde_json::json;

    use super::{Act, STEP, acts, armed, pulled, rests};
    use crate::panel::Tab;
    use crate::state::{App, Page};

    #[test]
    fn a_flick_goes_on_and_a_slow_drag_stays_where_it_is() {
        assert!((rests(40.0, 0.0) - 40.0).abs() < 0.01);
        assert!(rests(40.0, 600.0) > 300.0);
        assert!(rests(200.0, -600.0) < 0.0, "turning back takes it back");
    }

    #[test]
    fn a_row_does_what_it_was_pulled_past() {
        assert_eq!([10.0, STEP, STEP * 1.9, STEP * 2.0, 900.0].map(|x| armed(x, 2)), [0, 1, 1, 2, 2]);
        assert_eq!(armed(900.0, 1), 1);
        assert!(pulled(900.0, 1) < STEP * 2.0 && (pulled(40.0, 1) - 40.0).abs() < 0.01 && pulled(-9.0, 1).abs() < 0.01);
    }

    #[test]
    fn one_at_work_cannot_be_settled_by_a_swipe() {
        let mut a = App::at("http://127.0.0.1:9");
        a.tasks.rows.insert("a".to_owned(), json!({ "id": "a", "state": "running" }));
        a.tasks.rows.insert("b".to_owned(), json!({ "id": "b", "state": "review", "pinned": true }));
        assert_eq!(acts(&a, "a"), [Act::Pin]);
        assert_eq!(acts(&a, "b"), [Act::Settle, Act::Unpin]);
    }

    fn on_a_task() -> Runtime<App> {
        let mut a = App::at("http://127.0.0.1:9");
        a.loaded = true;
        a.tasks.rows.insert("a".to_owned(), json!({ "id": "a", "title": "a", "state": "review" }));
        a.arrange();
        a.page = Page::Task("a".to_owned());
        let mut rt = Runtime::new(a, crate::ui::view, (390.0, 844.0), Env::default());
        rt.frame(0.0);
        rt
    }

    /// A finger from one place to another, held at the end: where it lets go is what counts.
    fn swipe(rt: &mut Runtime<App>, t0: f64, from: [f32; 2], to: [f32; 2]) {
        rt.touch(1, TouchPhase::Started, from[0], from[1], t0);
        for i in 1_u8..=10 {
            let k = f32::from(i) / 10.0;
            let at = [from[0] + (to[0] - from[0]) * k, from[1] + (to[1] - from[1]) * k];
            rt.touch(1, TouchPhase::Moved, at[0], at[1], t0 + f64::from(i) * 0.05);
            rt.frame(0.05);
        }
        rt.touch(1, TouchPhase::Moved, to[0], to[1], t0 + 0.9);
        rt.touch(1, TouchPhase::Ended, to[0], to[1], t0 + 1.0);
        rests_now(rt);
    }

    fn rests_now(rt: &mut Runtime<App>) {
        for _ in 0..40 {
            rt.frame(0.02);
        }
    }

    #[test]
    fn the_list_comes_in_and_goes_back_with_the_finger() {
        let mut rt = on_a_task();
        swipe(&mut rt, 1.0, [60.0, 300.0], [110.0, 300.0]);
        assert!(!rt.state.drawer, "too little: it goes back");
        swipe(&mut rt, 3.0, [60.0, 300.0], [330.0, 300.0]);
        assert!(rt.state.drawer);
        swipe(&mut rt, 5.0, [300.0, 700.0], [40.0, 700.0]);
        assert!(!rt.state.drawer);
    }

    #[test]
    fn the_panel_comes_in_from_the_right_and_goes_back_there() {
        let mut rt = on_a_task();
        swipe(&mut rt, 1.0, [340.0, 300.0], [60.0, 300.0]);
        assert_eq!((rt.state.panel.tab, rt.state.drawer), (Some(Tab::Review), false));
        swipe(&mut rt, 3.0, [60.0, 400.0], [340.0, 400.0]);
        assert_eq!((rt.state.panel.tab, rt.state.drawer), (None, false), "the panel goes before the list comes");
    }

    #[test]
    fn the_screens_edges_and_a_scroll_are_left_alone() {
        let mut rt = on_a_task();
        swipe(&mut rt, 1.0, [6.0, 300.0], [330.0, 300.0]);
        swipe(&mut rt, 3.0, [386.0, 300.0], [60.0, 300.0]);
        swipe(&mut rt, 5.0, [200.0, 600.0], [230.0, 200.0]);
        assert!(!rt.state.drawer && rt.state.panel.tab.is_none());
    }

    /// Where the task's row is in the open list.
    fn row_at(rt: &mut Runtime<App>) -> [f32; 2] {
        rt.update(|s, _| s.drawer = true);
        rests_now(rt);
        let at = rt.find("swipe-a");
        assert!(at.is_some(), "it's in the list");
        [60.0, at.unwrap_or_default().1]
    }

    #[test]
    fn a_row_is_settled_by_one_step_and_pinned_by_two() {
        for (far, state, pinned) in [(50.0, "review", false), (100.0, "done", false), (200.0, "review", true)] {
            let mut rt = on_a_task();
            let [x, y] = row_at(&mut rt);
            swipe(&mut rt, 1.0, [x, y], [x + far, y]);
            let t = rt.state.task("a").cloned().unwrap_or_default();
            assert_eq!((&t["state"], t["pinned"] == true), (&json!(state), pinned), "{far} points");
        }
    }

    #[test]
    fn a_row_pulled_to_the_left_takes_the_list_with_it() {
        let mut rt = on_a_task();
        let [x, y] = row_at(&mut rt);
        swipe(&mut rt, 1.0, [x + 220.0, y], [x - 30.0, y]);
        assert!(!rt.state.drawer && rt.state.task("a").is_some_and(|t| t["state"] == "review"));
    }

    #[test]
    fn a_sheet_goes_down_with_the_finger() {
        let mut rt = on_a_task();
        rt.update(|s, _| s.back = Some("a".to_owned()));
        rests_now(&mut rt);
        let at = rt.find("sheet-grab");
        assert!(at.is_some(), "it has a handle");
        let (x, y) = at.unwrap_or_default();
        swipe(&mut rt, 1.0, [x, y], [x, y + 32.0]);
        assert!(rt.state.back.is_some(), "too little: it stays");
        swipe(&mut rt, 3.0, [x, y], [x, y + 392.0]);
        assert!(rt.state.back.is_none());
    }
}
