//! What shows more than words can: a before and after you slide between, a walk through code that lights up the lines it
//! talks about, and ways to go with a picture on each. The same in an answer and on a call (ADR-0272).

use rune::{Color, El, col, el, row, text};
use serde_json::Value;
use wisp_view::model::s;

use super::{Look, blocks, ic, icon_button, icons, reads as words};
use crate::pics::{Pic, file_of};
use crate::shown::{LIT, key, sides, stops};
use crate::state::App;
use crate::theme;

const ROUND: f32 = 12.0;
/// Where the walk's list stands beside its code instead of under it.
const BESIDE: f32 = 860.0;

/// A side's name over its picture: readable on a page of any colour.
fn plate(says: &str) -> El {
    row()
        .h(24.0)
        .px(8.0)
        .radius(12.0)
        .center_y()
        .fill(Color::BLACK.alpha(0.62))
        .child(text(says.to_owned()).font(theme::small_b()).color(Color::WHITE).nowrap())
}

fn named<'a>(b: &'a Value, or: &'a str) -> &'a str {
    if s(b, "label").is_empty() { or } else { s(b, "label") }
}

/// Two pictures in one frame, and an edge between them you drag. Of two shapes, they stand beside each other.
pub fn swipe(app: &App, id: &str, b: &Value, l: &Look) -> Option<El> {
    let two = sides(b)?;
    let keys = two.map(|x| file_of(id, s(x, "path")));
    let wide = blocks::wide(l);
    let shape = |i: usize| super::pics::shape(app, &keys[i], serde_json::from_value(two[i]["size"].clone()).ok());
    let names = [named(two[0], "Before"), named(two[1], "After")];
    let whole = |i: usize| matches!(app.pics.get(&keys[i]), Some(Pic::Gone(_)));
    let (a, z) = (shape(0), shape(1));
    let alike = match (a, z) {
        (Some([w, h]), Some([x, y])) => (w / h - x / y).abs() < 0.02 * (x / y),
        // told once both are here
        _ => true,
    };
    if !alike || whole(0) || whole(1) {
        let each = if l.phone { wide } else { (wide - 16.0) / 2.0 };
        let side = |i: usize| {
            col()
                .key(names[i].to_owned())
                .w(each)
                .gap(6.0)
                .child(text(names[i].to_owned()).font(theme::small_b()).color(l.t.mut_))
                .child(super::pics::view(app, &keys[i], names[i], each, serde_json::from_value(two[i]["size"].clone()).ok(), l))
        };
        let all = if l.phone { col() } else { row().items_start() };
        return Some(all.key("sides").w_full().gap(16.0).child(side(0)).child(side(1)));
    }
    let [w, h] = super::pics::place(z.or(a), wide, l);
    let of = key(id, b);
    let part = app.slid.swipe(&of);
    let at = w * part;
    let pic = |i: usize| super::pics::still(app, &keys[i], [w, h], l);
    // light within dark: it's there on a page of any colour
    let line = el().absolute(at - 2.0, 0.0).size(4.0, h).fill(Color::BLACK.alpha(0.35)).inert();
    let line = line.child(el().absolute(1.0, 0.0).size(2.0, h).fill(Color::WHITE));
    let grip = row().absolute(at - 18.0, h / 2.0 - 18.0).size(36.0, 36.0).radius(18.0).center().fill(Color::WHITE);
    let grip = grip.shadow(1.0, 6.0, l.t.shade).inert().child(ic(&icons::SWIPE, 18.0, Color::BLACK));
    let (drag, step) = (of.clone(), of);
    Some(
        el().key("swipe")
            .role("slider")
            .label(format!("{} and {}, drag to compare", names[0], names[1]))
            .focusable(true)
            .size(w, h)
            .radius(ROUND)
            .clip_rounded(ROUND)
            .fill(l.t.up)
            .cursor(rune::Cursor::ResizeEw)
            .child(pic(1))
            .child(el().absolute(w - 8.0, h - 32.0).child(row().absolute(-120.0, 0.0).w(120.0).justify_end().child(plate(names[1]))))
            .child(
                el().absolute(0.0, 0.0)
                    .size(at, h)
                    .clip_rounded(0.0)
                    .child(pic(0).absolute(0.0, 0.0))
                    .child(el().absolute(8.0, h - 32.0).child(plate(names[0]))),
            )
            .child(line)
            .child(grip)
            .child(el().absolute(0.0, 0.0).w_full().h_full().radius(ROUND).border(1.0, l.t.line).inert())
            .on_drag(move |s: &mut App, d: &mut rune::Drag, _: &mut rune::Tx| s.slid.swipe_to(&drag, d.x / d.w.max(1.0)))
            .on_key(move |s: &mut App, e: &rune::KeyEvent, _: &mut rune::Tx| {
                let by = match e.key {
                    rune::Key::Left => -0.05,
                    rune::Key::Right => 0.05,
                    _ => return false,
                };
                let now = s.slid.swipe(&step);
                s.slid.swipe_to(&step, now + by);
                true
            }),
    )
}

/// `line 5` or `lines 5 to 8`.
fn lines(x: &Value) -> Option<(u64, u64)> {
    let of = |i: usize| x["lines"].get(i).and_then(Value::as_u64);
    let a = of(0)?;
    Some((a, of(1).unwrap_or(a).max(a)))
}

/// The code of one stop: its lines are lit, those around them step back.
fn code(x: &Value, l: &Look) -> El {
    let (from, lit) = (x["line"].as_u64().unwrap_or(1), lines(x));
    let tone = l.t.run.alpha(if l.t.dark { 0.24 } else { 0.13 });
    let rows = s(x, "code").lines().zip(from..).map(|(t, n)| {
        let on = lit.is_some_and(|(a, z)| (a..=z).contains(&n));
        let num = text(n.to_string()).font(theme::CODE).color(l.t.mut_);
        let r = row().key(format!("l{n}")).w_full().min_h(20.0).pr(16.0);
        let r = r.child(row().w(44.0).shrink_by(0.0).justify_end().pr(12.0).child(num));
        // an empty line still has its height
        let t = if t.trim().is_empty() { " ".to_owned() } else { t.replace('\t', "    ") };
        let r = r.child(super::review::code(s(x, "file"), &t, l).wrap_anywhere().grow(1.0).min_w(0.0));
        (on, if on { r } else { r.opacity(0.5) })
    });
    let (mut before, mut on, mut after) = (Vec::new(), Vec::new(), Vec::new());
    for (is, r) in rows {
        if is {
            on.push(r);
        } else if on.is_empty() {
            before.push(r);
        } else {
            after.push(r);
        }
    }
    let lit = (!on.is_empty()).then(|| col().key(LIT).w_full().fill(tone).children(on));
    col().key("walk-code").w_full().py(8.0).children(before).children(lit).children(after)
}

/// A walk through code, one stop at a time. `aloud`: its words are heard, so they aren't written here too.
pub fn walk(app: &App, id: &str, b: &Value, aloud: bool, l: &Look) -> El {
    let all: Vec<&Value> = stops(b).collect();
    let of = key(id, b);
    let at = app.slid.stop(&of).min(all.len().saturating_sub(1));
    let Some(x) = all.get(at) else { return el() };
    let go = |i: usize| {
        let of = of.clone();
        move |s: &mut App| s.slid.stop_at(&of, i)
    };
    let step = |k: &str, i: &'static rune::Icon, says: &str, to: Option<usize>| {
        let b = icon_button(k, i, says, l);
        match to {
            Some(to) => b.on_press(go(to)),
            None => b.focusable(false).opacity(0.35),
        }
    };
    let many = all.len() > 1;
    let file = blocks::inside(app.task(id).map_or("", |t| s(t, "cwd")), s(x, "file"));
    let mut head = row()
        .key("walk-head")
        .w_full()
        .h(l.tall(40.0))
        .pl(16.0)
        .pr(4.0)
        .gap(4.0)
        .center_y()
        .child(text(file.to_owned()).font(theme::CODE).color(l.t.ink).truncate_head().grow(1.0).min_w(0.0));
    if many {
        head = head
            .child(text(format!("{} of {}", at + 1, all.len())).font(theme::small()).color(l.t.mut_).nowrap().shrink_by(0.0).mr(4.0))
            .child(step("walk-back", &icons::BACK, "The stop before", at.checked_sub(1)))
            .child(step("walk-next", &icons::NEXT, "The next stop", (at + 1 < all.len()).then_some(at + 1)));
    }
    let wide = blocks::wide(l);
    let beside = many && wide >= BESIDE;
    // as tall as the tallest: what's under it stays where it is from stop to stop
    #[allow(clippy::cast_precision_loss)] // a screen of lines
    let tall = all.iter().map(|x| s(x, "code").lines().count()).max().unwrap_or(0) as f32 * 20.0 + 16.0;
    let body = code(x, l).min_h(tall);
    let frame = col().key("walk-frame").radius(theme::round(ROUND)).clip_rounded(ROUND).fill(l.t.up).child(head).child(body);
    let list = all.iter().enumerate().map(|(i, x)| {
        let on = i == at;
        let where_ = lines(x).map_or_else(String::new, |(a, z)| if a == z { format!("line {a}") } else { format!("lines {a} to {z}") });
        let ink = if on { l.t.ink } else { l.t.mut_ };
        let font = if on { theme::row_b() } else { theme::row() };
        let title = if s(x, "title").is_empty() { s(x, "file") } else { s(x, "title") };
        let top = row()
            .w_full()
            .min_h(l.tall(32.0))
            .gap(12.0)
            .center_y()
            .child(text((i + 1).to_string()).font(font).color(ink).w(12.0).shrink_by(0.0))
            .child(text(title.to_owned()).font(font).color(ink).truncate().grow(1.0).min_w(0.0))
            .child(text(where_.clone()).font(theme::small()).color(l.t.mut_).nowrap().shrink_by(0.0));
        let say = (on && !aloud && !s(x, "say").is_empty()).then(|| words("say", s(x, "say"), theme::body(), l.t.ink).pl(24.0).pb(8.0));
        col()
            .key(format!("stop-{i}"))
            .role("button")
            .label(format!("{}. {title}, {where_}", i + 1))
            .focusable(true)
            .w_full()
            .px(8.0)
            .mx(-8.0)
            .radius(theme::round(8.0))
            .hover_fill(l.t.hov)
            .child(top)
            .children(say)
            .on_press(go(i))
    });
    let shows = many || !aloud;
    let list = col().key("walk-stops").children(list.filter(|_| shows));
    if beside {
        row().w_full().gap(32.0).items_start().child(frame.grow(1.0).min_w(0.0)).child(list.w(300.0).shrink_by(0.0))
    } else {
        col().w_full().gap(8.0).child(frame.w_full()).child(list.w_full().px(8.0))
    }
}

/// What the ways to go have to say beyond their names: a picture, or a note.
#[must_use]
pub fn rich(b: &Value) -> bool {
    options(b).any(|o| !s(o, "path").is_empty() || !s(o, "note").is_empty())
}

fn options(b: &Value) -> impl Iterator<Item = &Value> {
    b.get("options").and_then(Value::as_array).into_iter().flatten()
}

/// Ways to go, numbered so they can be said: beside each other where there's room, else one under the other. Pressing the
/// words picks one, pressing its picture shows it whole. `picked`: the one that was pressed.
pub fn ways(
    app: &App,
    id: &str,
    b: &Value,
    picked: Option<&str>,
    l: &Look,
    pick: impl Fn(&mut App, usize, &mut rune::Tx) + Clone + 'static,
) -> El {
    let all: Vec<&Value> = options(b).collect();
    let wide = blocks::wide(l);
    let pics = all.iter().any(|o| !s(o, "path").is_empty());
    #[allow(clippy::cast_precision_loss)] // a handful
    let n = all.len().max(1) as f32;
    let each = (wide - 24.0 * (n - 1.0)) / n;
    let all_has = picked.is_some_and(|p| all.iter().any(|o| s(o, "label") == p));
    let across = pics && !l.phone && each >= 200.0;
    let first = all.iter().find(|o| !s(o, "path").is_empty());
    let first = first.and_then(|o| super::pics::shape(app, &file_of(id, s(o, "path")), serde_json::from_value(o["size"].clone()).ok()));
    // one of a phone's screen is tall, and none is a strip
    let shape = first.map_or(0.625, |[w, h]| (h / w.max(1.0)).clamp(0.45, 1.5));
    let one = |(i, o): (usize, &&Value)| {
        let label = s(o, "label");
        let on = picked == Some(label);
        let called = text(format!("{}. {label}", i + 1)).font(theme::row_b()).color(l.t.ink).wrap().min_w(0.0).shrink_by(1.0);
        let mut name = row().w_full().gap(8.0).center_y().child(called);
        if on {
            name = name.child(ic(&icons::CHECK, 16.0, l.t.fin));
        }
        let note = (!s(o, "note").is_empty()).then(|| {
            let note = text(s(o, "note").to_owned()).font(theme::row()).color(l.t.mut_).wrap();
            // a call has only so much room
            if l.most.is_some() { note.max_lines(3) } else { note }
        });
        let said = col()
            .key(format!("way-{i}"))
            .role("button")
            .label(format!("{}. {label}. {}", i + 1, s(o, "note")).trim_end_matches([' ', '.']).to_owned())
            .focusable(true)
            .min_w(0.0)
            .gap(2.0)
            .child(name)
            .children(note);
        let pick = pick.clone();
        let said = if picked.is_some() {
            said
        } else {
            said.px(8.0)
                .mx(-8.0)
                .py(4.0)
                .radius(theme::round(8.0))
                .hover_fill(l.t.hov)
                .press_scale(0.985)
                .on_press(move |s: &mut App, tx: &mut rune::Tx| pick(s, i, tx))
        };
        let room = if across { each } else { (wide * 0.38).min(220.0) };
        // all in one shape, so their names stand in a line
        let tall = if across { (room * shape).min(super::pics::most(l) - 88.0).max(90.0) } else { room * shape };
        let pic = pics.then(|| {
            let of = file_of(id, s(o, "path"));
            let inner = if s(o, "path").is_empty() { el().size(room, tall) } else { super::pics::still(app, &of, [room, tall], l) };
            let frame = el()
                .key(format!("way-pic-{i}"))
                .size(room, tall)
                .shrink_by(0.0)
                .radius(theme::round(ROUND))
                .clip_rounded(ROUND)
                .fill(l.t.up)
                .child(inner)
                .child(el().absolute(0.0, 0.0).w_full().h_full().radius(ROUND).border(1.0, l.t.line).inert());
            if !matches!(app.pics.get(&of), Some(Pic::Here(p)) if p.error().is_none()) {
                return frame;
            }
            frame
                .role("button")
                .label(format!("Show whole: {label}"))
                .help("Show whole")
                .focusable(true)
                .on_press(move |s: &mut App| s.zoom = Some(of.clone()))
        });
        let dim = !on && all_has;
        let x = if across { col().w(each).gap(8.0) } else { row().w_full().gap(16.0).center_y().min_h(l.tall(32.0)) };
        x.key(format!("way-box-{i}")).opacity(if dim { 0.45 } else { 1.0 }).children(pic).child(if across { said } else { said.grow(1.0) })
    };
    let all = all.iter().enumerate().map(one);
    if across {
        row().key("ways").w_full().gap(24.0).items_start().children(all)
    } else {
        col().key("ways").w_full().gap(12.0).children(all)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "a test")]
    use rune::{Env, Runtime};
    use serde_json::json;
    use wisp_protocol::Row;

    use crate::link::{Link, News};
    use crate::pics::file_of;
    use crate::state::{App, Page};
    use crate::ui;

    /// Whether the second way was picked.
    fn said(asked: &[(String, serde_json::Value, crate::link::For)]) -> bool {
        asked.iter().any(|(cmd, args, _)| cmd == "runtime.followUp" && args["text"] == "B. The message")
    }

    fn at(rt: &Runtime<App>, key: &str) -> Option<[f32; 4]> {
        rt.elements().iter().find(|e| !e.exiting && e.key.as_deref() == Some(key)).map(|e| e.rect)
    }

    /// A task that asks which of three pictures to build, all of them here.
    fn pictured(size: (f32, f32), link: Link) -> Runtime<App> {
        let mut rt = Runtime::new(App::with(link), ui::view, size, Env::new(true, 2.0));
        let row = |e: &str, id: &str, v| Row { e: e.to_owned(), id: id.to_owned(), v };
        let task = json!({ "id": "t", "agent": "claude", "state": "idle", "title": "Goals", "created_at": 1, "updated_at": 2,
        "body": { "cwd": "/code/web" }, "summary": { "project": "web", "status": "done" } });
        let way = |label: &str, path: &str| {
            json!({ "label": label, "reply": label, "path": path,
            "note": "Goal is a switch: what you type is what has to hold. Least to fill in, but the job and the finish line are one, so a long one is harder to read." })
        };
        let blocks = json!([{ "type": "question", "question": "Which design?", "options": [
        way("A. A line in the box, under your words (recommended)", "/tmp/a.svg"), way("B. The message", "/tmp/b.svg"), way("C. Pick", "/tmp/c.svg")] }]);
        let turn = json!({ "id": "u0", "idx": 0, "session_id": "t", "status": "done", "by": "user", "prompt": "Mock it",
        "started_at": 1, "answer": "Done.", "presentation": { "blocks": blocks } });
        rt.update(move |s, _| {
        s.waker = Some(std::sync::Arc::new(|| {}));
        s.hear(vec![News::Snapshot("list".to_owned(), vec![row("session", "t", task.clone())])]);
        s.go(Page::Task("t".to_owned()));
        s.hear(vec![News::Snapshot("session:t".to_owned(), vec![row("session", "t", task), row("turn", "u0", turn)])]);
        for p in ["a", "b", "c"] {
            let key = file_of("t", &format!("/tmp/{p}.svg"));
            let svg = r##"<svg xmlns="http://www.w3.org/2000/svg" width="1400" height="1000"><rect width="1400" height="1000" fill="#888"/></svg>"##;
            s.want_pic(&key);
            s.pic_came(&key, Ok(svg.as_bytes().to_vec()));
        }
    });
        for _ in 0..60 {
            std::thread::sleep(std::time::Duration::from_millis(2));
            if rt.state.pics.read() {
                rt.update(|_, _| {});
            }
            rt.frame(0.02);
        }
        rt
    }

    fn press(rt: &mut Runtime<App>, key: &str) {
        let r = at(rt, key).unwrap_or_else(|| panic!("no {key}"));
        let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
        rt.pointer_move(x, y);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(0.02);
    }

    #[test]
    fn a_choices_picture_opens_whole_and_its_words_pick_it() {
        for size in [(1280.0, 1000.0), (390.0, 1100.0)] {
            let (link, mut asked) = Link::caught();
            let mut rt = pictured(size, link);
            press(&mut rt, "way-pic-0");
            assert!(rt.state.zoom.as_deref().is_some_and(|z| z.contains("a.svg")), "{size:?}: {:?}", rt.state.zoom);
            assert!(!said(&asked()), "{size:?}: looking isn't answering");
            assert_eq!(rt.state.zoomed(), Some((0, 3)), "{size:?}");
            rt.update(|s, _| s.next_pic(1));
            assert!(rt.state.zoom.as_deref().is_some_and(|z| z.contains("b.svg")), "{size:?}");
            rt.update(|s, _| s.zoom = None);
            for _ in 0..30 {
                rt.frame(0.02);
            }
            press(&mut rt, "way-1");
            assert!(rt.state.zoom.is_none(), "{size:?}");
            assert!(said(&asked()), "{size:?}: the words answer");
        }
    }

    #[test]
    fn an_open_choice_is_picked_from_its_picture() {
        for size in [(1280.0, 1000.0), (390.0, 844.0), (320.0, 640.0)] {
            let (link, mut asked) = Link::caught();
            let mut rt = pictured(size, link);
            rt.update(|s, _| {
                s.zoom = Some(file_of("t", "/tmp/a.svg"));
                s.next_pic(1);
            });
            for _ in 0..30 {
                rt.frame(0.02);
            }
            let (pic, button) = (at(&rt, "whole-pic").unwrap(), at(&rt, "pic-pick").unwrap());
            assert!(pic[1] + pic[3] <= button[1], "{size:?}: under the picture");
            assert!(button[0] >= 0.0 && button[0] + button[2] <= size.0 && button[1] + button[3] <= size.1, "{size:?}: {button:?}");
            press(&mut rt, "pic-pick");
            assert!(rt.state.zoom.is_none(), "{size:?}");
            assert!(said(&asked()), "{size:?}: the one that was open");
        }
    }

    #[test]
    fn a_picture_that_is_no_open_choice_has_nothing_to_pick() {
        let mut rt = pictured((1280.0, 1000.0), Link::offline());
        rt.update(|s, _| s.zoom = Some("/api/uploads/up".to_owned()));
        assert!(rt.state.open_choice().is_none());
        rt.update(|s, _| s.zoom = Some(file_of("t", "/tmp/a.svg")));
        assert!(rt.state.open_choice().is_some());
        let turn = |i: usize, blocks| {
            let v = json!({ "id": format!("u{i}"), "idx": i, "session_id": "t", "status": "done", "by": "user", "prompt": "A",
                "started_at": i + 1, "answer": "Done.", "presentation": { "blocks": blocks } });
            Row { e: "turn".to_owned(), id: format!("u{i}"), v }
        };
        let ask = json!([{ "type": "question", "question": "Which?", "options": [{ "label": "A", "path": "/tmp/a.svg" }] }]);
        let rows = vec![turn(0, ask), turn(1, json!([]))];
        rt.update(move |s, _| {
            s.hear(vec![News::Snapshot("session:t".to_owned(), rows)]);
        });
        assert_eq!(rt.state.turns.len(), 2);
        assert!(rt.state.open_choice().is_none(), "it was answered");
    }

    #[test]
    fn a_long_choice_stays_in_its_own_column() {
        let rt = pictured((1280.0, 1000.0), Link::offline());
        let (pic, next) = (at(&rt, "way-pic-0").unwrap(), at(&rt, "way-pic-1").unwrap());
        let below = pic[1] + pic[3];
        let words: Vec<_> = rt.elements().iter().map(|e| e.rect).collect();
        let words: Vec<_> = words.into_iter().filter(|r| r[0] >= pic[0] - 9.0 && r[0] < next[0] - 9.0 && r[2] < 600.0).collect();
        let words: Vec<_> = words.into_iter().filter(|r| r[1] >= below && r[1] < below + 60.0).collect();
        assert_ne!(words.len(), 0);
        assert!(words.iter().all(|r| r[0] + r[2] <= next[0]), "{words:?} {next:?}");
    }
}
