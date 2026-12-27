//! A project in hand: the list is down to its headings, and a line says between which two it lands.

use rune::{El, col, el, row, text};

use super::Look;
use crate::state::App;
use crate::theme;

/// What's dragged: a project, by its name.
struct Held(String);

/// The heading's own button, which you can also drag. What has the press is what's dragged, so it's this, not its row.
pub fn grip(name: El, id: &str, l: &Look) -> El {
    // under a finger a long press opens its menu, which moves it too
    if l.finger {
        return name;
    }
    let (me, says, l) = (id.to_owned(), id.to_owned(), *l);
    name.draggable(move |_: &App| Some(rune::DragPayload::new(Held(me.clone()))))
        .drag_preview(move |_: &App| {
            row()
                .h(32.0)
                .max_w(240.0)
                .px(12.0)
                .center_y()
                .radius(theme::round(8.0))
                .fill(l.t.bg)
                .border(1.0, l.t.line)
                .shadow(4.0, 16.0, l.t.shade)
                .child(text(says.clone()).font(theme::small_b()).color(l.t.ink).truncate())
        })
        .on_payload_drag_start(|s: &mut App, p: &rune::DragPayload, tx: &mut rune::Tx| {
            if let Some(x) = p.downcast_ref::<Held>() {
                s.lift(&x.0, tx);
            }
        })
        .on_payload_drag_end(|s: &mut App, _: rune::PayloadDragOutcome, tx: &mut rune::Tx| s.set_down(false, tx))
}

/// A heading while one is held: the one in your hand is faint where it was, and the line is where it lands.
pub fn mark(app: &App, id: &str, r: El, l: &Look) -> El {
    let Some(held) = app.lifted() else { return r };
    let r = if held.id == id { r.opacity(0.4) } else { r };
    let Some(after) = app.lands_by(id) else { return r };
    // in the room between two names
    let y = if after { held.h + 3.0 } else { 3.0 };
    r.child(el().key("lands").absolute(12.0, y).w(l.side - 40.0).h(2.0).radius(1.0).fill(l.t.run))
}

fn is_ours(p: &rune::DragPayload) -> bool {
    p.downcast_ref::<Held>().is_some()
}

/// The list as the place to let it go: between any two headings, or under the last.
pub fn onto(app: &App, list: El) -> El {
    let room = |key: &'static str, h: f32| el().key(key).w_full().h(h).shrink_by(0.0);
    // no key of its own: a row is `tasks/<id>` to whoever brings it into view
    let all = match app.lifted() {
        // under the last there's room for the line
        Some(x) => col().w_full().min_h(x.tall).child(room("above", x.pad)).child(list).child(room("under", 8.0)),
        None => col().w_full().child(room("above", 0.0)).child(list),
    };
    all.accepts_payload(|_: &App, p: &rune::DragPayload| is_ours(p))
        .on_payload_hover(|s: &mut App, p: &rune::PayloadHover, _: &mut rune::Tx| s.over_list(p.point().map(|at| at.y)))
        .on_payload_drop(|s: &mut App, _: &rune::DragPayload, at: rune::PointerEvent, tx: &mut rune::Tx| {
            // letting go says it left first
            s.over_list(Some(at.y));
            s.set_down(true, tx);
        })
}

/// Past the list's ends, over the rest of the sidebar, it lands first or last.
pub fn around(side: El) -> El {
    side.accepts_payload(|_: &App, p: &rune::DragPayload| is_ours(p) || p.is::<super::tiles::Carried>())
        .on_payload_hover(|s: &mut App, p: &rune::PayloadHover, tx: &mut rune::Tx| {
            if is_ours(p.payload()) {
                s.over_end(p.point().map(|at| at.y > at.h / 2.0), tx);
            }
        })
        .on_payload_drop(|s: &mut App, p: &rune::DragPayload, at: rune::PointerEvent, tx: &mut rune::Tx| {
            // the list takes back one that stands on the page: it's put away
            if let Some(x) = p.downcast_ref::<super::tiles::Carried>() {
                s.put_tile_away(&x.0);
                return tx.animated();
            }
            s.over_end(Some(at.y > at.h / 2.0), tx);
            s.set_down(true, tx);
        })
}

#[cfg(test)]
mod tests {
    use std::sync::{Mutex, MutexGuard, PoisonError};

    use rune::{Env, Key, KeyEvent, Mods, Runtime};
    use serde_json::json;
    use wisp_protocol::Row;

    use crate::link::{Link, News};
    use crate::state::App;

    /// What's dragged is one for the whole process: one test at a time.
    static HAND: Mutex<()> = Mutex::new(());

    fn alone() -> MutexGuard<'static, ()> {
        HAND.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// A sidebar of projects: `(name, tasks)`. Only `api` and `web` were added; the rest are folders tasks name.
    fn open(all: &[(&str, usize)], size: (f32, f32)) -> Runtime<App> {
        let mut rt = Runtime::new(App::with(Link::offline()), crate::ui::view, size, Env::new(false, 1.0));
        rt.frame(0.02);
        let rows = all.iter().flat_map(|(p, n)| {
            (0..*n).map(move |i| {
                let id = format!("{p}-{i}");
                let v =
                    json!({ "id": id, "state": "review", "title": format!("{p} {i}"), "updated_at": 100 - i, "cwd": format!("/code/{p}") });
                Row { e: "session".to_owned(), id, v }
            })
        });
        let rows: Vec<Row> = rows.collect();
        rt.update(move |s, _| {
            s.hear(vec![News::Snapshot("list".to_owned(), rows)]);
        });
        rest(&mut rt);
        rt
    }

    fn rest(rt: &mut Runtime<App>) {
        for _ in 0..8 {
            rt.frame(0.05);
        }
    }

    /// Presses a heading and pulls it `by` points down, in small steps.
    fn pull(rt: &mut Runtime<App>, p: &str, by: f32) -> (f32, f32) {
        let (x, y) = rt.find(&format!("fold-{p}")).unwrap();
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        for i in 1..=10_u8 {
            rt.pointer_move(x, y + by * f32::from(i) / 10.0);
            rt.frame(0.02);
        }
        rest(rt);
        (x, y + by)
    }

    fn names(rt: &Runtime<App>) -> String {
        rt.state.movable().join(" ")
    }

    const FEW: [(&str, usize); 4] = [("api", 3), ("docs", 2), ("infra", 3), ("web", 2)];

    #[test]
    fn a_heading_is_dragged_by_its_name_and_lands_where_the_line_is() {
        let _one = alone();
        let mut rt = open(&FEW, (1280.0, 800.0));
        assert_eq!(names(&rt), "api docs infra web");
        let was = rt.find("fold-docs").unwrap().1;
        // the list is down to its headings, and the one in hand is still where it was
        let (x, y) = pull(&mut rt, "docs", 10.0);
        assert!(rt.state.lifted().is_some(), "it wasn't picked up");
        assert_eq!(rt.state.side.len(), 4);
        assert!((rt.find("fold-docs").unwrap().1 - was).abs() < 1.5);
        assert!(rt.find("lands").is_none(), "it would stay where it is");
        // two headings on
        rt.pointer_move(x, y + 60.0);
        rest(&mut rt);
        assert_eq!(rt.state.lands_by("web"), Some(true));
        assert!(rt.find("lands").is_some());
        rt.pointer_up(x, y + 60.0);
        rest(&mut rt);
        assert_eq!(names(&rt), "api infra web docs");
        assert_eq!((rt.state.side.len(), rt.state.moved_to.as_str()), (14, "docs, 4 of 4"));
        assert!(rt.state.folded.is_empty(), "letting go isn't a press");
    }

    #[test]
    fn escape_and_letting_go_elsewhere_change_nothing() {
        let _one = alone();
        for esc in [true, false] {
            let mut rt = open(&FEW, (1280.0, 800.0));
            let (x, y) = pull(&mut rt, "docs", 80.0);
            assert_eq!((rt.state.side.len(), rt.state.lands_by("web").is_some()), (4, true));
            if esc {
                rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
            } else {
                rt.pointer_move(900.0, 400.0);
            }
            rest(&mut rt);
            rt.pointer_up(if esc { x } else { 900.0 }, y);
            rest(&mut rt);
            assert!(rt.state.lift.is_none());
            assert_eq!((names(&rt).as_str(), rt.state.side.len()), ("api docs infra web", 14));
        }
    }

    #[test]
    fn over_the_rest_of_the_sidebar_it_lands_first_or_last() {
        let _one = alone();
        for (to, says) in [(60.0, "infra api docs web"), (770.0, "api docs web infra")] {
            let mut rt = open(&FEW, (1280.0, 800.0));
            let (x, _) = pull(&mut rt, "infra", 10.0);
            rt.pointer_move(x, to);
            rest(&mut rt);
            rt.pointer_up(x, to);
            rest(&mut rt);
            assert_eq!(names(&rt), says);
        }
    }

    #[test]
    fn far_down_a_long_list_it_stays_under_the_pointer_and_comes_back() {
        let _one = alone();
        let all: Vec<(String, usize)> = (0..30).map(|i| (format!("p{i:02}"), 6)).collect();
        let all: Vec<(&str, usize)> = all.iter().map(|x| (x.0.as_str(), x.1)).collect();
        let mut rt = open(&all, (1280.0, 700.0));
        rt.update(|_, tx| tx.scroll_to_instant("tasks", 0.0, 4000.0));
        rest(&mut rt);
        let seen = rt.state.movable().iter().filter_map(|p| Some(((*p).to_owned(), rt.find(&format!("fold-{p}"))?.1))).collect::<Vec<_>>();
        let (p, was) = seen.into_iter().find(|x| x.1 > 330.0 && x.1 < 600.0).unwrap();
        // past where a drag starts on every system: 4 points, and 8 on Linux
        let (x, y) = pull(&mut rt, &p, 10.0);
        assert!(rt.state.lifted().is_some(), "it wasn't picked up");
        assert!((rt.find(&format!("fold-{p}")).unwrap().1 - was).abs() < 1.5, "{p} jumped");
        // held at the bottom edge, the list goes on under it
        rt.pointer_move(x, 610.0);
        assert!((0..200).any(|_| {
            rt.frame(0.05);
            rt.find("fold-p29").is_some()
        }));
        rt.key(KeyEvent { key: Key::Escape, mods: Mods::default() });
        rest(&mut rt);
        rt.pointer_up(x, y);
        rest(&mut rt);
        let now = rt.find(&format!("fold-{p}")).unwrap().1;
        assert!((now - was).abs() < 1.5, "it opens again where you were: {p} was at {was}, now at {now}");
    }

    #[test]
    fn the_keyboard_moves_the_heading_it_is_on() {
        let mut rt = open(&FEW, (1280.0, 800.0));
        rt.update(|_, tx| tx.focus("fold-docs", true));
        rest(&mut rt);
        let go = |rt: &mut Runtime<App>, down: bool| {
            rt.update(move |s, tx| {
                let on = s.on_heading(tx.focused()).unwrap();
                s.shift_project(&on, down);
            });
            rest(rt);
        };
        go(&mut rt, true);
        go(&mut rt, true);
        assert_eq!((names(&rt).as_str(), rt.state.moved_to.as_str()), ("api infra web docs", "docs, 4 of 4"));
        go(&mut rt, false);
        assert_eq!(names(&rt), "api infra docs web");
    }
}
