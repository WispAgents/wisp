//! The order you give your tasks in the list: dragged, or moved by a key. One you never moved sorts itself.

use rune::Tx;
use serde_json::json;

use crate::link::{For, Then};
use crate::state::{App, Side};

/// `ids` as they're shown, with `moved` put before `before` (last without one), as an order to keep: only what has to
/// be told apart from the tasks' own order is named, and other lists keep theirs.
#[must_use]
pub fn put(order: &[String], ids: &[String], moved: &str, before: Option<&str>) -> Vec<String> {
    let mut next: Vec<&String> = ids.iter().filter(|x| *x != moved).collect();
    let Some(me) = ids.iter().find(|x| *x == moved) else { return order.to_vec() };
    let at = before.and_then(|b| next.iter().position(|x| *x == b)).unwrap_or(next.len());
    next.insert(at, me);
    if next.iter().copied().eq(ids) {
        return order.to_vec();
    }
    let last = next.iter().rposition(|x| order.contains(x)).unwrap_or(0).max(at);
    let head = next[..=last].iter().map(|x| (*x).clone());
    let first = order.iter().position(|x| ids.contains(x)).unwrap_or(0);
    let others = |r: &[String]| r.iter().filter(|x| !ids.contains(x)).cloned().collect::<Vec<_>>();
    others(&order[..first]).into_iter().chain(head).chain(others(&order[first..])).collect()
}

/// The setting that keeps the order of your projects.
pub const PROJECTS: &str = "runtime.projectOrder";

/// A project in hand: the list is down to its headings until it's let go.
#[derive(Debug, Clone, Default)]
pub struct Lift {
    pub id: String,
    /// how high a heading is; none until the list was measured
    pub h: f32,
    /// the room over the first heading and the least height of it all, which keep the one you hold under the pointer
    pub pad: f32,
    pub tall: f32,
    /// the list's top and height in the window, and where its content was scrolled to
    list: [f32; 2],
    from: f32,
    /// before which of [`App::movable`] it lands
    to: Option<usize>,
}

/// The key of the button in a project's heading.
#[must_use]
pub fn heading(project: &str) -> String {
    format!("fold-{project}")
}

/// What's always first, whatever you put where.
#[must_use]
pub fn stays(project: &str) -> bool {
    matches!(project, "Pinned" | "No project")
}

/// `all` with `moved` right before or after `on`.
fn beside(all: Vec<String>, moved: &str, on: &str, after: bool) -> Option<Vec<String>> {
    let mut all: Vec<String> = all.into_iter().filter(|x| x != moved).collect();
    let i = all.iter().position(|x| x == on)?;
    all.insert(i + usize::from(after), moved.to_owned());
    Some(all)
}

/// The place a pointer `y` down the headings is nearest to, after the `fixed` ones, of `n` you can move.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss, clippy::cast_precision_loss)] // a few headings
fn slot(y: f32, h: f32, fixed: usize, n: usize) -> usize {
    let i = (y / h.max(1.0)).round().clamp(0.0, (fixed + n) as f32) as usize;
    i.saturating_sub(fixed)
}

impl App {
    /// The names you put in an order, as they're kept.
    #[must_use]
    pub fn project_order(&self) -> Vec<String> {
        self.conf(PROJECTS).as_array().into_iter().flatten().filter_map(serde_json::Value::as_str).map(str::to_owned).collect()
    }

    /// Your projects as you put them; the ones you never moved come after, by name.
    pub fn order_projects(&mut self) {
        let rank = self.project_order();
        let at = |id: &str| rank.iter().position(|x| x == id).unwrap_or(usize::MAX);
        self.tasks.projects.list.sort_by(|a, b| at(&a.id).cmp(&at(&b.id)).then_with(|| a.id.cmp(&b.id)));
    }

    /// The headings you can move, as they're shown.
    #[must_use]
    pub fn movable(&self) -> Vec<&str> {
        self.side.iter().filter_map(|x| if let Side::Project(p) = x { Some(p.as_str()) } else { None }).filter(|p| !stays(p)).collect()
    }

    /// Every name in its order: the ones you put somewhere, also while they have no task to show, then your projects,
    /// then the folders that only a task names.
    fn all_projects(&self) -> Vec<String> {
        let mut all = self.project_order();
        for p in self.tasks.projects.list.iter().map(|p| p.id.as_str()).chain(self.movable()) {
            if !all.iter().any(|x| x == p) {
                all.push(p.to_owned());
            }
        }
        all
    }

    /// Kept by the wisp, so every window and phone has it.
    fn keep_projects(&mut self, order: &[String]) {
        self.conf.insert(PROJECTS.to_owned(), json!({ "value": order }));
        self.arrange();
        self.moving.0 += 1;
        let came = Then::new(|a: &mut Self, r| {
            a.moving.0 -= 1;
            // moved again since: that one has its own answer
            if a.moving.0 == 0 && (std::mem::take(&mut a.moving.1) || r.is_err()) {
                a.as_said(PROJECTS);
                a.arrange();
            }
            if let Err(e) = r {
                a.say(if e == crate::link::GONE { format!("Not moved: can't reach {}", a.home_said()) } else { e });
            }
        });
        self.link.cmd("settings.set", json!({ "key": PROJECTS, "value": order }), For::Then(came));
    }

    /// Lands a project before or after that one.
    pub fn land_project(&mut self, moved: &str, on: &str, after: bool) {
        let Some(all) = beside(self.all_projects(), moved, on, after) else { return };
        self.keep_projects(&all);
        let shown = self.movable();
        if let Some(i) = shown.iter().position(|x| *x == moved) {
            self.moved_to = format!("{moved}, {} of {}", i + 1, shown.len());
        }
    }

    /// The project shown above or below this one in the sidebar.
    #[must_use]
    pub fn project_by(&self, id: &str, down: bool) -> Option<String> {
        let shown = self.movable();
        let i = shown.iter().position(|x| *x == id)?;
        let at = if down { i + 1 } else { i.checked_sub(1)? };
        shown.get(at).map(|x| (*x).to_owned())
    }

    /// One up, one down.
    pub fn shift_project(&mut self, id: &str, down: bool) {
        if let Some(on) = self.project_by(id, down) {
            self.land_project(id, &on, down);
            self.reveal = Some(format!("tasks/p:{id}"));
        }
    }

    /// The project whose heading has the keyboard.
    #[must_use]
    pub fn on_heading(&self, focused: Option<&str>) -> Option<String> {
        let on = focused?;
        self.movable().into_iter().find(|p| heading(p) == on).map(str::to_owned)
    }

    /// The project in hand, once the list is down to its headings.
    #[must_use]
    pub fn lifted(&self) -> Option<&Lift> {
        self.lift.as_ref().filter(|x| x.h > 0.0)
    }

    /// Picks a project up. The list folds to its headings around the one you hold, which stays under the pointer.
    pub fn lift(&mut self, id: &str, tx: &mut Tx) {
        self.lift = Some(Lift { id: id.to_owned(), ..Lift::default() });
        tx.read_layout("tasks", |s: &mut Self, at, _| {
            if let (Some(x), Some([_, y, _, h])) = (&mut s.lift, at) {
                x.list = [y, h];
            }
        });
        tx.read_layout("tasks/above", |s: &mut Self, at, _| {
            // where the content begins, scrolled out of sight or not
            if let (Some(x), Some([_, y, ..])) = (&mut s.lift, at) {
                x.from = x.list[0] - y;
            }
        });
        tx.read_presented(format!("tasks/p:{id}"), |s: &mut Self, at, tx| {
            if let Some(([_, y, _, h], _)) = at {
                s.gather(y, h, tx);
            }
        });
    }

    /// Folds the list to its headings, each `h` high, with the held one still at `y` in the window.
    #[allow(clippy::cast_precision_loss)] // a few headings
    fn gather(&mut self, y: f32, h: f32, tx: &mut Tx) {
        let Some(x) = &mut self.lift else { return };
        let heads = self.side.iter().filter_map(|x| if let Side::Project(p) = x { Some(p) } else { None });
        let above = heads.take_while(|p| **p != x.id).count() as f32 * h;
        let from_top = y - x.list[0];
        x.h = h;
        x.pad = (from_top - above).max(0.0);
        x.tall = x.list[1] + (above - from_top).max(0.0);
        let id = x.id.clone();
        self.arrange();
        tx.scroll_key_center_at(format!("tasks/p:{id}"), from_top + h / 2.0);
    }

    /// The pointer is this far down the list, or no longer over it.
    pub fn over_list(&mut self, y: Option<f32>) {
        let fixed = self.side.iter().filter(|x| matches!(x, Side::Project(p) if stays(p))).count();
        let n = self.movable().len();
        if let Some(x) = self.lift.as_mut().filter(|x| x.h > 0.0) {
            x.to = y.map(|y| slot(y - x.pad, x.h, fixed, n));
        }
    }

    /// Over the rest of the sidebar: above the list it lands first, under it last.
    pub fn over_end(&mut self, last: Option<bool>, tx: &mut Tx) {
        let n = self.movable().len();
        if let Some(x) = self.lift.as_mut().filter(|x| x.h > 0.0) {
            x.to = last.map(|last| if last { n } else { 0 });
            if let Some(last) = last {
                tx.scroll_to("tasks", 0.0, if last { f32::MAX } else { 0.0 });
            }
        }
    }

    /// The heading it lands by, and on which side: none where it would stay as it is.
    fn landing(&self) -> Option<(&str, bool)> {
        let (x, all) = (self.lifted()?, self.movable());
        let (to, me) = (x.to?, all.iter().position(|p| *p == x.id)?);
        if to == me || to == me + 1 {
            return None;
        }
        all.get(to).map(|p| (*p, false)).or_else(|| all.last().map(|p| (*p, true)))
    }

    /// Whether it lands by this heading, and after it.
    #[must_use]
    pub fn lands_by(&self, id: &str) -> Option<bool> {
        self.landing().filter(|x| x.0 == id).map(|x| x.1)
    }

    /// Let go: it lands where the line is, or stays, and the list opens again.
    #[allow(clippy::cast_precision_loss)] // a few headings
    pub fn set_down(&mut self, land: bool, tx: &mut Tx) {
        let on = self.landing().filter(|_| land).map(|(p, after)| (p.to_owned(), after));
        let Some(x) = self.lift.take() else { return };
        if let Some((on, after)) = on {
            self.land_project(&x.id, &on, after);
            // still where you let it go, as far as the list goes
            tx.scroll_into_view(format!("tasks/p:{}", x.id));
        } else {
            self.arrange();
            tx.scroll_to_instant("tasks", 0.0, x.from);
        }
    }

    /// The tasks under the same heading as this one, as they're shown.
    fn beside_it(&self, id: &str) -> Vec<String> {
        let mut list = Vec::new();
        for x in &self.side {
            match x {
                Side::Project(_) if list.iter().any(|x| x == id) => break,
                Side::Project(_) => list.clear(),
                Side::Task(t) => list.push(t.clone()),
            }
        }
        if list.iter().any(|x| x == id) { list } else { Vec::new() }
    }

    /// One dragged over another may land there: they're in the same list.
    #[must_use]
    pub fn may_land(&self, moved: &str, on: &str) -> bool {
        moved != on && self.beside_it(on).iter().any(|x| x == moved)
    }

    fn keep_order(&mut self, order: Vec<String>) {
        if order == self.tasks.order {
            return;
        }
        // tasks that are gone have no place to keep
        let order: Vec<String> = order.into_iter().filter(|x| self.tasks.rows.contains_key(x)).collect();
        self.link.cmd("settings.set", json!({ "key": "runtime.taskOrder", "value": order }), For::Quiet);
        self.tasks.order = order;
        self.arrange();
    }

    /// Lands it next to that one.
    pub fn land(&mut self, moved: &str, on: &str, after: bool) {
        let ids = self.beside_it(on);
        let at = ids.iter().position(|x| x == on).map_or(0, |i| i + usize::from(after));
        let before = ids[at.min(ids.len())..].iter().find(|x| *x != moved).cloned();
        self.keep_order(put(&self.tasks.order, &ids, moved, before.as_deref()));
    }

    /// One up, one down.
    pub fn shift(&mut self, id: &str, down: bool) {
        let ids = self.beside_it(id);
        let Some(at) = ids.iter().position(|x| x == id) else { return };
        let on = if down { ids.get(at + 1) } else { at.checked_sub(1).and_then(|i| ids.get(i)) };
        if let Some(on) = on.cloned() {
            self.land(id, &on, down);
            self.reveal = Some(format!("tasks/{id}"));
        }
    }

    pub fn lead(&mut self, id: &str) {
        if let Some(first) = self.beside_it(id).first().filter(|x| *x != id).cloned() {
            self.land(id, &first, false);
            self.reveal = Some(format!("tasks/{id}"));
        }
    }

    /// Back to where it sorts itself.
    pub fn unmoved(&mut self, id: &str) {
        let order = self.tasks.order.iter().filter(|x| *x != id).cloned().collect();
        self.keep_order(order);
        self.reveal = Some(format!("tasks/{id}"));
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{PROJECTS, beside, put, slot};
    use crate::link::{Link, News};
    use crate::state::App;

    fn row(id: &str, cwd: &str) -> wisp_protocol::Row {
        let v = json!({ "id": id, "state": "review", "title": id, "updated_at": 1, "cwd": cwd });
        wisp_protocol::Row { e: "session".to_owned(), id: id.to_owned(), v }
    }

    #[test]
    fn the_nearest_gap_is_where_it_lands() {
        // one heading that stays first, then three
        let at = |y: f32| slot(y, 32.0, 1, 3);
        assert_eq!([at(-50.0), at(10.0), at(40.0), at(50.0), at(100.0), at(900.0)], [0, 0, 0, 1, 2, 3]);
    }

    #[test]
    fn a_name_keeps_its_place_while_it_has_no_task() {
        let mut a = App::with(Link::offline());
        a.hear(vec![News::Snapshot("list".to_owned(), vec![row("1", "/c/api"), row("2", "/c/docs"), row("3", "/c/web")])]);
        a.land_project("web", "api", false);
        assert_eq!(a.movable(), ["web", "api", "docs"]);
        // its last task goes, others move, and one comes back
        a.hear(vec![News::Snapshot("list".to_owned(), vec![row("1", "/c/api"), row("2", "/c/docs")])]);
        a.land_project("docs", "api", false);
        a.hear(vec![News::Snapshot(
            "list".to_owned(),
            vec![row("1", "/c/api"), row("2", "/c/docs"), row("4", "/c/web"), row("5", "/c/new")],
        )]);
        assert_eq!(a.movable(), ["web", "docs", "api", "new"]);
        // another window's order is this one's too
        let came = |change: serde_json::Value| {
            let mut op = json!({ "topic": "config", "e": "setting", "id": PROJECTS, "op": "patch", "ops": change });
            if change.is_object() {
                op = json!({ "topic": "config", "e": "setting", "id": PROJECTS, "op": "upsert", "v": change });
            }
            vec![News::Ops(vec![serde_json::from_value(op).unwrap()])]
        };
        a.moving = (0, false);
        a.hear(came(json!({ "value": ["new", "api"] })));
        assert_eq!(a.movable(), ["new", "api", "docs", "web"]);
        // what the wisp says of a move changes its own copy, not the one already shown
        a.land_project("web", "new", false);
        a.hear(came(json!([{ "op": "add", "path": "/value/0", "value": "docs" }])));
        assert_eq!(a.movable(), ["web", "new", "api", "docs"]);
        a.moving = (0, false);
        a.hear(came(json!([{ "op": "replace", "path": "/value/0", "value": "web" }])));
        assert_eq!(a.movable(), ["web", "new", "api", "docs"]);
    }

    #[test]
    fn it_lands_beside_one_that_is_there() {
        assert_eq!(beside(v("abc"), "a", "c", true), Some(v("bca")));
        assert_eq!(beside(v("abc"), "a", "x", true), None);
    }

    fn v(x: &str) -> Vec<String> {
        x.chars().map(|c| c.to_string()).collect()
    }

    #[test]
    fn only_what_has_to_be_named_is() {
        // the third to the top: the rest still sort themselves
        assert_eq!(put(&[], &v("abcd"), "c", Some("a")), v("c"));
        // the first under the second: both are named
        assert_eq!(put(&[], &v("abcd"), "a", Some("c")), v("ba"));
        assert_eq!(put(&v("xcy"), &v("cabd"), "d", Some("c")), v("xdcy"));
        assert_eq!(put(&v("c"), &v("cab"), "c", None), v("abc"));
        assert_eq!(put(&v("c"), &v("cab"), "c", Some("a")), v("c"));
    }
}
