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

pub fn view(app: &App, key: &str, name: &str, wide: f32, l: &Look) -> El {
    let want = key.to_owned();
    let base = || el().key("pic").role("img").label(name.to_owned()).radius(8.0);
    match app.pics.get(key) {
        Some(Pic::Gone(e)) => super::words("pic", e.clone(), theme::SMALL, l.t.mut_),
        Some(Pic::Here(i)) if i.error().is_some() => super::words("pic", "This picture can't be shown here.", theme::SMALL, l.t.mut_),
        Some(Pic::Here(i)) => {
            let [w, h] = i.intrinsic_size().unwrap_or([wide, wide * GUESS]);
            // never bigger than it is, never taller than the conversation likes
            let k = (wide / w).min(TALL / h).min(1.0);
            let zoom = key.to_owned();
            base()
                .role("button")
                .label(format!("Show whole: {name}"))
                .focusable(true)
                .size(w * k, h * k)
                .clip_rounded(10.0)
                .fill(if i.is_ready() { rune::Color::TRANSPARENT } else { l.t.up })
                .pixels(i.pixels())
                .on_press(move |s: &mut App| s.zoom = Some(zoom.clone()))
        }
        _ => base().w(wide).max_w(wide).h(wide * GUESS).fill(l.t.up).on_layout(move |s: &mut App, _: [f32; 4]| s.want_pic(&want)),
    }
}

/// A picture that changed: as it was, and as it is, the same room for both.
pub fn changed(app: &App, path: &str, room: f32, l: &Look) -> El {
    let keys = crate::pics::changed(path);
    let got = |i: usize| app.pics.get(&keys[i]);
    let none = |i: usize| matches!(got(i), Some(Pic::Gone(e)) if e.is_empty());
    let which: &[(usize, &str)] = match (none(0), none(1)) {
        (true, true) => return text("This picture can't be shown here").font(theme::SMALL).color(l.t.mut_),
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
        let mut pic = view(app, &keys[*i], &format!("{name}, {}", what.to_lowercase()), each - 24.0, l);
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
                        .child(text(*what).font(theme::SMALL_B).color(l.t.ink))
                        .child(text(size).font(theme::SMALL).color(l.t.mut_)),
                )
                .child(el().w_full().radius(8.0).fill(l.t.up).padding(12.0).center().child(pic)),
        );
    }
    c
}

/// A block of an answer with what you can do to it: its menu, and over its corner while the pointer is on it, to keep
/// it and to copy a picture.
pub fn held(app: &App, id: &str, turn: &str, drawn: El, part: Part, l: &Look) -> El {
    let mut on = row().key("held").gap(2.0).padding(2.0).radius(8.0).fill(l.t.bg).border(1.0, l.t.line);
    let mut any = false;
    if let Some(k) = part.keep.clone() {
        any = true;
        let (kept, tip) = if app.kept_as(&k).is_some() { (true, "In My Stuff. Press to take it out") } else { (false, "Keep in My Stuff") };
        let i = if kept { &icons::CHECK } else { &icons::STUFF };
        on = on.child(icon_button("keep", i, tip, l).size(28.0, 28.0).on_press(move |s: &mut App| s.keep_or_not(&k)));
    }
    if let Some(p) = part.pic.clone().filter(|p| matches!(app.pics.get(p), Some(Pic::Here(_)))) {
        let b = icon_button("pic-copy", &icons::COPY, "Copy the picture", l).size(28.0, 28.0);
        on = on.child(b.on_press(move |s: &mut App| s.copy_pic(&p)));
    }
    let (task, of) = (id.to_owned(), turn.to_owned());
    let drawn = drawn.on_secondary_press(move |s: &mut App, at: rune::PointerPress, tx: &mut rune::Tx| {
        s.turn_menu(&task, &of, Some(Part { at: [at.x, at.y], ..part.clone() }), at, tx);
    });
    if any && !l.phone {
        {
            let corner = row().key("corner").absolute(0.0, 0.0).w_full().px(8.0).py(8.0).justify_end();
            drawn.hover_group().child(corner.child(on.group_opacity(0.0, 1.0)))
        }
    } else {
        drawn
    }
}

/// Something sent with a message: a picture as a small one, any other file by its name.
pub fn sent(app: &App, a: &serde_json::Value, l: &Look) -> El {
    let s = |k: &str| a.get(k).and_then(serde_json::Value::as_str).unwrap_or_default();
    let (id, name) = (s("id"), s("name"));
    if s("mime").starts_with("image/") {
        let name = if name.is_empty() { "The picture sent" } else { name };
        return view(app, &format!("/api/uploads/{id}"), name, 200.0, l).key(format!("sent-{id}"));
    }
    row()
        .key(format!("sent-{id}"))
        .h(32.0)
        .px(12.0)
        .center_y()
        .radius(8.0)
        .fill(l.t.up)
        .child(text(name.to_owned()).font(theme::SMALL).color(l.t.ink).truncate())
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
        .center()
        .pt(top)
        .pb(edge)
        .fill(rune::Color::BLACK.alpha(0.82))
        .on_press(|s: &mut App| s.zoom = None);
    let here = app.pics.whole(key).or_else(|| match app.pics.get(key) {
        Some(Pic::Here(i)) => Some(i),
        _ => None,
    });
    let want = key.to_owned();
    let c = c.child(el().key("whole-ask").absolute(0.0, 0.0).size(1.0, 1.0).on_layout(move |s: &mut App, _: [f32; 4]| s.want_whole(&want)));
    match here {
        Some(i) => c
            .children(app.zoomed().map(|(at, n)| {
                let say = format!("{} of {n}", at + 1);
                text(say).key("place").font(theme::ROW).color(rune::Color::WHITE).absolute(24.0, top - 4.0)
            }))
            .child({
                // all of it in sight, whatever its shape: a phone's screen is as tall as the window lets it be
                let room = [(l.width - edge * 2.0).max(1.0), (l.height - top - edge).max(1.0)];
                let [w, h] = i.intrinsic_size().unwrap_or(room);
                let k = inside([w, h], room);
                el().key("whole-pic").size(w * k, h * k).pixels_fit(i.pixels(), SurfaceFit::Fit).image_menu(rune::ImageMenu::new(i))
            }),
        None => c.child(text("It isn't here").font(theme::ROW).color(rune::Color::WHITE)),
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
