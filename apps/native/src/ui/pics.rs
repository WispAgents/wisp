//! A picture in the conversation: in its place at its own shape, and whole over the window when pressed.

use rune::{El, SurfaceFit, col, el, row, text};

use super::Look;
use crate::pics::Pic;
use crate::state::App;
use crate::theme;

/// The room a picture takes before its shape is known, so little moves when it comes.
const GUESS: f32 = 0.62;
/// The tallest one in the conversation: a phone's screen doesn't push the words off.
const TALL: f32 = 460.0;

pub fn view(app: &App, key: &str, name: &str, wide: f32, l: &Look) -> El {
    let want = key.to_owned();
    let base = || el().key("pic").role("img").label(name.to_owned()).radius(10.0);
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
                .pixels(i.pixels())
                .image_menu(rune::ImageMenu::new(i).file_name(name))
                .on_press(move |s: &mut App| s.zoom = Some(zoom.clone()))
        }
        _ => base().w(wide).max_w(wide).h(wide * GUESS).fill(l.t.up).on_layout(move |s: &mut App, _: [f32; 4]| s.want_pic(&want)),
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
        .h(34.0)
        .px(12.0)
        .center_y()
        .radius(10.0)
        .fill(l.t.up)
        .child(text(name.to_owned()).font(theme::SMALL).color(l.t.ink).truncate())
}

/// The one picked, as big as the window lets it be.
pub fn whole(app: &App, key: &str, _: &Look) -> El {
    let c = el()
        .key("whole")
        .role("dialog")
        .label("The whole picture")
        .modal(false, |s: &mut App| s.zoom = None)
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .center()
        .fill(rune::Color::BLACK.alpha(0.82))
        .on_press(|s: &mut App| s.zoom = None);
    match app.pics.get(key) {
        Some(Pic::Here(i)) => c.child(
            col()
                .w_full()
                .h_full()
                .padding(28.0)
                .child(el().grow(1.0).w_full().pixels_fit(i.pixels(), SurfaceFit::Fit).image_menu(rune::ImageMenu::new(i))),
        ),
        _ => c.child(text("It isn't here").font(theme::ROW).color(rune::Color::WHITE)),
    }
}
