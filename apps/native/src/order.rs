//! The order you give your tasks in the list: dragged, or moved by a key. One you never moved sorts itself.

use serde_json::json;

use crate::link::For;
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

impl App {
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
    use super::put;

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
