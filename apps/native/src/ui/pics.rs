//! A picture in the conversation: in its place at its own shape, and whole over the window when pressed.

use rune::{El, SurfaceFit, col, el, row, text};

use super::{Look, icon_button, icons};
use crate::keeps::Part;
use crate::pics::Pic;
use crate::state::App;
use crate::theme;

/// The room a picture takes before its shape is known, so little moves when it comes.
const GUESS: f32 = 0.62;
/// The tallest one in the conversation: a phone's screen doesn't push the words off.
const TALL: f32 = 460.0;

/// How big a picture is drawn: never bigger than it is, never taller than the conversation likes.
fn fitted([w, h]: [f32; 2], wide: f32) -> [f32; 2] {
    let k = (wide / w).min(TALL / h).min(1.0);
    [w * k, h * k]
}

#[allow(clippy::cast_precision_loss)] // a picture's sides
fn sides([w, h]: [u32; 2]) -> [f32; 2] {
    [w as f32, h as f32]
}

/// `size`: what its wisp says of its shape. The place it gets while it loads is the one it has after.
pub fn view(app: &App, key: &str, name: &str, wide: f32, size: Option<[u32; 2]>, l: &Look) -> El {
    let here = match app.pics.get(key) {
        Some(Pic::Here(i)) => i.intrinsic_size(),
        _ => None,
    };
    let known = app.pics.shape(key).or(size).map(sides).or(here);
    let want = key.to_owned();
    let base = || el().key("pic").role("img").label(name.to_owned()).radius(theme::round(8.0));
    match app.pics.get(key) {
        Some(Pic::Gone(e)) => super::words("pic", e.clone(), theme::small(), l.t.mut_),
        Some(Pic::Here(i)) if i.error().is_some() => super::words("pic", "This picture can't be shown here.", theme::small(), l.t.mut_),
        // drawn once its shape is known: in the guessed place it would be there at another size first
        Some(Pic::Here(i)) if let Some(shape) = known => {
            let [w, h] = fitted(shape, wide);
            let zoom = key.to_owned();
            base()
                .role("button")
                .label(format!("Show whole: {name}"))
                .focusable(true)
                .size(w, h)
                .clip_rounded(10.0)
                .fill(if i.is_ready() { rune::Color::TRANSPARENT } else { l.t.up })
                // whatever its place turns out to be, it's never stretched to it
                .pixels_fit(i.pixels(), SurfaceFit::Fit)
                .on_press(move |s: &mut App| s.zoom = Some(zoom.clone()))
        }
        _ => {
            let [w, h] = known.map_or([wide, wide * GUESS], |x| fitted(x, wide));
            base().w(w).max_w(wide).h(h).fill(l.t.up).on_layout(move |s: &mut App, _: [f32; 4]| s.want_pic(&want))
        }
    }
}

/// A picture that changed: as it was, and as it is, the same room for both.
pub fn changed(app: &App, path: &str, room: f32, l: &Look) -> El {
    let keys = crate::pics::changed(path);
    let got = |i: usize| app.pics.get(&keys[i]);
    let none = |i: usize| matches!(got(i), Some(Pic::Gone(e)) if e.is_empty());
    let which: &[(usize, &str)] = match (none(0), none(1)) {
        (true, true) => return text("This picture can't be shown here").font(theme::small()).color(l.t.mut_),
        (true, false) => &[(1, "New")],
        (false, true) => &[(0, "Removed")],
        _ => &[(0, "Before"), (1, "Now")],
    };
    let each = (room - 12.0) / 2.0;
    let name = path.rsplit('/').next().unwrap_or(path);
    let mut c = row().key("changed").w_full().gap(12.0);
    for (i, what) in which {
        let size = match got(*i) {
            Some(Pic::Here(p)) => p.intrinsic_size().map_or_else(String::new, |[w, h]| format!("{w:.0} \u{d7} {h:.0}")),
            _ => String::new(),
        };
        let mut pic = view(app, &keys[*i], &format!("{name}, {}", what.to_lowercase()), each - 24.0, None, l);
        if got(*i).is_none() {
            let p = path.to_owned();
            pic = el().w(each - 24.0).h(120.0).on_layout(move |s: &mut App, _: [f32; 4]| s.want_changed(&p));
        } else if matches!(got(*i), Some(Pic::Coming)) {
            pic = el().w(each - 24.0).h(120.0);
        }
        c = c.child(
            col()
                .key(format!("side-{i}"))
                .w(each)
                .gap(8.0)
                .child(
                    row()
                        .gap(8.0)
                        .child(text(*what).font(theme::small_b()).color(l.t.ink))
                        .child(text(size).font(theme::small()).color(l.t.mut_)),
                )
                .child(el().w_full().radius(theme::round(8.0)).fill(l.t.up).padding(12.0).center().child(pic)),
        );
    }
    c
}

/// A block of an answer with what you can do to it: its menu, and over its corner while the pointer is on it, to keep
/// it and to copy a picture.
pub fn held(app: &App, id: &str, turn: &str, drawn: El, part: Part, l: &Look) -> El {
    let mut on = row().key("held").gap(2.0).padding(2.0).radius(theme::round(8.0)).fill(l.t.bg).border(1.0, l.t.line);
    let mut any = false;
    if let Some(k) = part.keep.clone() {
        any = true;
        let (kept, tip) = if app.kept_as(&k).is_some() { (true, "In My Stuff. Press to take it out") } else { (false, "Keep in My Stuff") };
        let i = if kept { &icons::CHECK } else { &icons::STUFF };
        on = on.child(icon_button("keep", i, tip, l).size(l.tall(28.0), l.tall(28.0)).on_press(move |s: &mut App| s.keep_or_not(&k)));
    }
    if let Some(p) = part.pic.clone().filter(|p| matches!(app.pics.get(p), Some(Pic::Here(_)))) {
        let b = icon_button("pic-copy", &icons::COPY, "Copy the picture", l).size(l.tall(28.0), l.tall(28.0));
        on = on.child(b.on_press(move |s: &mut App| s.copy_pic(&p)));
    }
    let (task, of) = (id.to_owned(), turn.to_owned());
    let drawn = drawn.on_secondary_press(move |s: &mut App, at: rune::PointerPress, tx: &mut rune::Tx| {
        s.turn_menu(&task, &of, Some(Part { at: [at.x, at.y], ..part.clone() }), at, tx);
    });
    if any && !l.phone {
        {
            let corner = row().key("corner").absolute(0.0, 0.0).w_full().px(8.0).py(8.0).justify_end();
            drawn.hover_group().child(corner.child(on.group_opacity(l.kept(), 1.0)))
        }
    } else {
        drawn
    }
}

/// How tall a picture sent alone is, and the sides of each when there are several.
const SENT: f32 = 200.0;
const SENT_ONE: f32 = 120.0;

/// A picture sent with a message: always as tall, here or not, so the conversation under it never moves. Its edges are
/// cut when it's much longer than the rest; a press shows it whole.
fn thumb(app: &App, key: &str, name: &str, many: bool, l: &Look) -> El {
    let (want, zoom) = (key.to_owned(), key.to_owned());
    let pic = app.pics.get(key);
    let shape = app.pics.shape(key).map(sides).or_else(|| match pic {
        Some(Pic::Here(i)) => i.intrinsic_size(),
        _ => None,
    });
    let [w, h] = if many { [SENT_ONE; 2] } else { [shape.map_or(SENT * 1.3, |[w, h]| (SENT * w / h).clamp(90.0, 320.0)), SENT] };
    let b = el().key("pic").label(name.to_owned()).size(w, h).clip_rounded(10.0).fill(l.t.up);
    let says = |e: &str| b.clone().role("img").center().padding(8.0).child(text(e.to_owned()).font(theme::small()).color(l.t.mut_).wrap());
    match pic {
        Some(Pic::Gone(e)) => says(e),
        Some(Pic::Here(i)) if i.error().is_some() => says("This picture can't be shown here."),
        Some(Pic::Here(i)) => b
            .role("button")
            .label(format!("Show whole: {name}"))
            .focusable(true)
            .pixels_fit(i.pixels(), SurfaceFit::Fill)
            .on_press(move |s: &mut App| s.zoom = Some(zoom.clone())),
        None => b.role("img").on_layout(move |s: &mut App, _: [f32; 4]| s.want_pic(&want)),
        Some(Pic::Coming) => b.role("img"),
    }
}

/// Something sent with a message: a picture as a small one, any other file by its name.
pub fn sent(app: &App, a: &serde_json::Value, many: bool, l: &Look) -> El {
    let s = |k: &str| a.get(k).and_then(serde_json::Value::as_str).unwrap_or_default();
    let (id, name) = (s("id"), s("name"));
    if s("mime").starts_with("image/") {
        let name = if name.is_empty() { "The picture sent" } else { name };
        return thumb(app, &format!("/api/uploads/{id}"), name, many, l).key(format!("sent-{id}"));
    }
    row()
        .key(format!("sent-{id}"))
        .h(32.0)
        .px(12.0)
        .center_y()
        .radius(theme::round(8.0))
        .fill(l.t.up)
        .child(text(name.to_owned()).font(theme::small()).color(l.t.ink).truncate())
}

/// How much to scale a picture so all of it is in the room there is: up to twice its size, for a small one.
fn inside([w, h]: [f32; 2], [wide, tall]: [f32; 2]) -> f32 {
    (wide / w.max(1.0)).min(tall / h.max(1.0)).min(2.0)
}

/// The one picked, as big as the window lets it be.
pub fn whole(app: &App, key: &str, l: &Look) -> El {
    let edge = if l.phone { 12.0 } else { 24.0 };
    // under the window's own buttons, not behind them
    let top = l.top + super::BAR;
    let c = el()
        .key("whole")
        .role("dialog")
        .label("The whole picture")
        .modal(false, |s: &mut App| s.zoom = None)
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .fill(rune::Color::BLACK.alpha(0.82));
    let here = app.pics.whole(key).or_else(|| match app.pics.get(key) {
        Some(Pic::Here(i)) => Some(i),
        _ => None,
    });
    let want = key.to_owned();
    let c = c.child(el().key("whole-ask").absolute(0.0, 0.0).size(1.0, 1.0).on_layout(move |s: &mut App, _: [f32; 4]| s.want_whole(&want)));
    match here {
        Some(i) => {
            // all of it in sight, whatever its shape: a phone's screen is as tall as the window lets it be
            let room = [(l.width - edge * 2.0).max(1.0), (l.height - top - edge.max(l.bottom)).max(1.0)];
            let [w, h] = i.intrinsic_size().unwrap_or(room);
            let k = inside([w, h], room);
            let (whole, near) = ([w * k, h * k], app.near_in([w * k, h * k], room));
            let [w, h] = [whole[0] * near.k(), whole[1] * near.k()];
            // from the middle of what there is under the bar
            let mid = [l.width / 2.0, top + room[1] / 2.0];
            let from = move |x: f32, y: f32| [x - mid[0], y - mid[1]];
            let on = move |[x, y]: [f32; 2], n: &crate::near::Near| {
                (x - n.at[0]).abs() <= whole[0] * n.k() / 2.0 && (y - n.at[1]).abs() <= whole[1] * n.k() / 2.0
            };
            let c = c.child(
                el().key("whole-pic")
                    .absolute(mid[0] + near.at[0] - w / 2.0, mid[1] + near.at[1] - h / 2.0)
                    .size(w, h)
                    .pixels_fit(i.pixels(), SurfaceFit::Fit)
                    .image_menu(rune::ImageMenu::new(i)),
            );
            c.on_magnify(move |s: &mut App, e: rune::MagnifyEvent, _: &mut rune::Tx| {
                s.closer(1.0 + e.delta, from(e.x, e.y), whole, room);
                true
            })
            .on_drag(move |s: &mut App, d: &mut rune::Drag, _: &mut rune::Tx| match d.phase {
                rune::Phase::Down => s.hold_pic(),
                rune::Phase::Move => s.drag_pic([d.dx, d.dy], whole, room),
                // a second finger came: it was the start of a pinch
                rune::Phase::Up if d.cancelled => {}
                rune::Phase::Up if d.dx.abs() + d.dy.abs() < 8.0 => {
                    let p = from(d.x, d.y);
                    if !on(p, &s.near()) {
                        s.zoom = None;
                    } else if d.clicks == 2 {
                        s.twice(p, whole, room);
                    }
                }
                rune::Phase::Up => s.swiped_pic([d.dx, d.dy]),
            })
            // over the picture, which may be under them by now
            .children(steps(app, top, l))
            .child(shut(top, l))
        }
        None => c.center().on_press(|s: &mut App| s.zoom = None).child(text("It isn't here").font(theme::row()).color(rune::Color::WHITE)),
    }
}

/// Which of them the open one is, and the ways to the one before and the one after.
pub(super) fn steps(app: &App, top: f32, l: &Look) -> Vec<El> {
    let Some((at, n)) = app.zoomed() else { return Vec::new() };
    let say = text(format!("{} of {n}", at + 1)).font(theme::row()).color(rune::Color::WHITE);
    let place = el().key("place").px(8.0).py(4.0).radius(theme::round(8.0)).fill(behind()).child(say);
    let side = l.tall(40.0);
    let edge = if l.phone { 8.0 } else { 16.0 };
    let way = |key: &'static str, name: &'static str, x: f32, turned: f32, by: isize| {
        el().key(key)
            .role("button")
            .label(name)
            .help(name)
            .focusable(true)
            .size(side, side)
            .center()
            .radius(side / 2.0)
            .fill(behind())
            .hover_fill(rune::Color::srgb(0x5a_5a5a))
            .child(super::ic(&icons::CHEV, 18.0, rune::Color::WHITE).rotate(turned))
            .absolute(x, top + (l.height - top - side) / 2.0)
            .on_press(move |s: &mut App| s.next_pic(by))
    };
    vec![
        place.absolute(16.0, top - side_of(l) / 2.0 - 14.0),
        way("pic-back", "The one before", edge, std::f32::consts::PI, -1),
        way("pic-next", "The next one", l.width - side - edge, 0.0, 1),
    ]
}

/// Under what's written over a picture, which may be white.
fn behind() -> rune::Color {
    rune::Color::BLACK.alpha(0.55)
}

fn side_of(l: &Look) -> f32 {
    l.tall(32.0)
}

/// Puts the open picture away, for a hand that doesn't know to press beside it.
fn shut(top: f32, l: &Look) -> El {
    let side = side_of(l);
    el().key("whole-shut")
        .role("button")
        .label("Close the picture")
        .focusable(true)
        .size(side, side)
        .center()
        .radius(theme::round(8.0))
        .fill(behind())
        .child(super::ic(&icons::X, 16.0, rune::Color::WHITE))
        .absolute(l.width - side - 12.0, top - side)
        .hover_fill(rune::Color::WHITE.alpha(0.16))
        .on_press(|s: &mut App| s.zoom = None)
}

#[cfg(test)]
mod places {
    #![allow(clippy::unwrap_used, reason = "a test")]
    use rune::{Env, Runtime};
    use serde_json::{Value, json};
    use wisp_protocol::Row;

    use crate::link::{Link, News};
    use crate::state::{App, Page};

    fn row(e: &str, id: &str, v: Value) -> Row {
        Row { e: e.to_owned(), id: id.to_owned(), v }
    }

    /// A task on screen with these in its one turn.
    fn shown(attachments: &Value, blocks: &Value) -> Runtime<App> {
        let mut rt = Runtime::new(App::with(Link::offline()), crate::ui::view, (1100.0, 1400.0), Env::default());
        rt.frame(0.02);
        let t = json!({ "id": "t", "state": "review", "title": "T", "created_at": 1, "updated_at": 2 });
        let turn = json!({ "id": "u", "idx": 0, "session_id": "t", "status": "done", "prompt": "Look", "started_at": 1, "ended_at": 2, "answer": "",
            "body": { "agent": "claude", "attachments": attachments }, "attachments": attachments, "presentation": { "blocks": blocks } });
        rt.update(move |s, _| {
            s.hear(vec![News::Snapshot("list".to_owned(), vec![row("session", "t", t.clone())])]);
            s.go(Page::Task("t".to_owned()));
            s.hear(vec![News::Snapshot("session:t".to_owned(), vec![row("session", "t", t.clone()), row("turn", "u", turn.clone())])]);
        });
        for _ in 0..30 {
            rt.frame(0.02);
        }
        rt
    }

    /// How tall each picture's place is, before any of them is here.
    fn places(attachments: &Value, blocks: &Value) -> Vec<f32> {
        shown(attachments, blocks).elements().iter().filter(|e| e.role == "img").map(|e| e.rect[3]).collect()
    }

    #[test]
    fn a_picture_has_its_place_before_it_loads() {
        let one = json!({ "id": "a", "name": "a.png", "mime": "image/png" });
        assert_eq!(places(&json!([one]), &json!([])), [super::SENT]);
        assert_eq!(places(&json!([one, one]), &json!([])), [super::SENT_ONE; 2]);
        // a phone's screen in an answer stands as tall as it will be, a banner as low
        let pic = |w: u32, h: u32| json!([{ "type": "image", "path": "/tmp/x.png", "size": [w, h] }]);
        assert_eq!(places(&json!([]), &pic(1290, 2796)), [super::TALL]);
        assert_eq!(places(&json!([]), &pic(400, 100)), [100.0]);
    }

    /// An SVG's first bytes don't say its shape the way a photo's do: it waits for it instead of filling the guess.
    #[test]
    fn a_picture_is_never_drawn_in_a_guessed_shape() {
        let blocks = json!([{ "type": "image", "path": "/tmp/x.svg" }]);
        let mut rt = shown(&json!([]), &blocks);
        let svg =
            br##"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="300"><rect width="100" height="300" fill="#f00"/></svg>"##;
        rt.update(move |s, _| {
            s.waker = Some(std::sync::Arc::new(|| {}));
            s.pic_came(&crate::pics::file_of("t", "/tmp/x.svg"), Ok(svg.to_vec()));
        });
        let drawn = |rt: &Runtime<App>| {
            rt.elements()
                .iter()
                .find(|e| e.role == "button" && e.label.as_deref().is_some_and(|x| x.starts_with("Show whole")))
                .map(|e| e.rect)
        };
        // decoded on a thread of its own: at every frame until it's there, it's at its shape or not drawn
        let until = std::time::Instant::now() + std::time::Duration::from_secs(20);
        let r = loop {
            rt.update(|_, _| {});
            rt.frame(0.02);
            if let Some(r) = drawn(&rt) {
                break r;
            }
            assert!(std::time::Instant::now() < until, "it never came");
            std::thread::sleep(std::time::Duration::from_millis(2));
        };
        assert_eq!([r[2], r[3]], [100.0, 300.0]);
    }

    #[test]
    fn a_shape_seen_once_is_known_the_next_time() {
        let mut a = App::with(Link::offline());
        let png = [&b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"[..], &300_u32.to_be_bytes(), &900_u32.to_be_bytes()].concat();
        a.want_pic("p");
        a.pic_came("p", Ok(png));
        a.pics.clear();
        assert_eq!(a.pics.shape("p"), Some([300, 900]));
    }
}

#[cfg(test)]
mod tests {
    use super::inside;

    #[test]
    fn a_phones_screen_is_whole_in_a_wide_window() {
        let (w, h) = (1170.0, 2532.0);
        let k = inside([w, h], [1232.0, 744.0]);
        assert!((h * k - 744.0).abs() < 0.01 && w * k < 345.0, "{} by {}", w * k, h * k);
        // a wide one fills the width, and a tiny one isn't blown up to it
        assert!((inside([2464.0, 700.0], [1232.0, 744.0]) - 0.5).abs() < 0.001);
        assert!((inside([16.0, 16.0], [1232.0, 744.0]) - 2.0).abs() < 0.001);
    }
}
