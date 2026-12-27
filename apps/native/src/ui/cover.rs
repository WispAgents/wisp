//! A web page or a small app in an answer: a blurred look at it with its name, and a press that brings it to life there.

use rune::{Color, El, NativeView, SurfaceFit, col, el, row, text};
use serde_json::Value;
use wisp_view::model::s;

use super::{Look, blocks, ic, icon_button, icons};
use crate::cover::{DESK, PHONE, Phase, short, size};
use crate::pics::Pic;
use crate::portrait::{Part, Portrait, Rgb};
use crate::state::{App, Turn};
use crate::theme;

/// The tallest a page is in the conversation: a phone's is taller, or nothing on it could be read.
const TALL: f32 = 440.0;
const TALLER: f32 = 600.0;
/// How soft the look at it is.
const SOFT: f32 = 9.0;
const ROUND: f32 = 12.0;
/// A page over its bar is round at its top alone.
const TOP: [f32; 4] = [ROUND, ROUND, 0.0, 0.0];

/// The bar at a page's foot, in one card with it: its name and what you can do with it. A cover has the same bar, so
/// opening one moves nothing.
fn foot(l: &Look) -> f32 {
    8.0 + l.tall(32.0)
}

/// The room a page of `size` takes: the whole box, and the page's own part of it.
fn room(size: (u16, u16), wide: f32, most: Option<f32>) -> ([f32; 2], [f32; 2]) {
    let (w, h) = (f32::from(size.0), f32::from(size.1));
    let most = most.unwrap_or(if h > w { TALLER } else { TALL });
    let k = (wide / w).min(most / h);
    let page = [(w * k).round(), (h * k).round()];
    ([wide, page[1]], page)
}

/// Where a page is shown.
pub struct At<'a> {
    /// the task it's of: its computer is where a local address is
    pub task: &'a str,
    /// this place, among all there are
    pub key: String,
    /// what's shown with it: its picture is the look at the page before it's there
    pub with: &'a [Value],
    /// it opens as it comes on screen, when it's a page of the task's own computer
    pub opens: bool,
}

/// A page the answer names, or a call shows.
pub fn page(app: &App, on: &At, b: &Value, i: usize, l: &Look) -> El {
    let (id, opens) = (on.task, on.opens);
    let url = s(b, "url").to_owned();
    let title = s(b, "title");
    let mut c = col().key(format!("block-{i}")).w_full().mt(16.0).gap(8.0);
    if !title.is_empty() {
        c = c.child(super::reads("title", title, theme::row_b(), l.t.ink));
    }
    if !(url.starts_with("http://") || url.starts_with("https://")) {
        return c.child(super::reads("path", &url, theme::CODE, l.t.mut_));
    }
    let at = on.key.clone();
    let wide = blocks::wide(l);
    let most = l.most.map(|m| m - foot(l));
    let c = if let Some(x) = app.covers.live.as_ref().filter(|x| x.at == at) {
        let (whole, own) = room(x.size, wide, most);
        let up = x.phase == Phase::Up;
        let mut stage = el().key("live").size(whole[0], whole[1]).clip_corners(TOP).fill(l.t.up).center();
        if own[0] < whole[0] - 1.0 || !up {
            stage = stage.child(blurred(app, on.with, &url, whole, l));
        }
        if let Some(w) = &x.web {
            let k = own[0];
            // not zero while it loads: a web view nobody could see is never put in the window, and never loads
            let hold = el().key("live-page").size(own[0], own[1]).opacity(if up { 1.0 } else { 0.02 });
            let hold = if own[0] < whole[0] - 1.0 { hold.radius(ROUND).clip_rounded(ROUND) } else { hold };
            stage = stage.child(host(hold, &w.slot).on_layout(move |s: &mut App, _: [f32; 4]| s.fit_live(k)));
        }
        stage = stage.children(match &x.phase {
            Phase::Up => None,
            Phase::Gone(why) => Some(gone(why, id, &at, &url, x.size, l)),
            _ => Some(centre(text("Loading").font(theme::row()).color(l.t.mut_))),
        });
        let name = app.covers.look(&url).map(|p| p.title.as_str()).filter(|t| *t != title).unwrap_or_default();
        c.child(card(stage, under(&url, name, &x.phase, x.size, l), wide, l))
    } else {
        // on a call it has a phone's shape on a phone: a desk's would be too small to read
        let asked = !s(b, "device").is_empty() || !s(b, "size").is_empty();
        let sz = if l.most.is_some() && l.phone && !asked { PHONE } else { size(b) };
        let whole = [wide, room(sz, wide, most).0[1] + foot(l)];
        let look = app.covers.look(&url);
        // its title is over it already: here it's what the page calls itself
        let name = look.map(|p| p.title.as_str()).filter(|t| !t.is_empty() && *t != title).unwrap_or_default().to_owned();
        let says = if app.covers.dead(&url) { format!("Nothing answers at {} now", short(&url)) } else { short(&url).to_owned() };
        let (task, to) = (id.to_owned(), url.clone());
        let (want, task2, at2) = (url.clone(), id.to_owned(), at.clone());
        let of = if title.is_empty() { &url } else { title };
        // a browser opens it in a tab of its own
        let press = if crate::web::CAN { format!("Show {of} here") } else { format!("Open {of} in a new tab") };
        c.child(
            shut(blurred(app, on.with, &url, whole, l), whole, &name, &says, &press, l)
                .on_visible(move |s: &mut App, seen: bool, _: &mut rune::Tx| {
                    if seen {
                        s.want_cover(&task2, &want);
                        if opens && s.call_opens() && crate::door::own_page(&want).is_some() {
                            s.show_live(&task2, &at2, &want, sz);
                        }
                    }
                })
                .on_press(move |s: &mut App| s.show_live(&task, &at, &to, sz)),
        )
    };
    let caption = s(b, "caption");
    if caption.is_empty() { c } else { c.child(super::reads("caption", caption, theme::small(), l.t.mut_)) }
}

/// A small app its agent made: it runs where it stands, from where you left it.
pub fn small_app(app: &App, id: &str, turn: &Turn, b: &Value, i: usize, l: &Look) -> El {
    let name = if s(b, "title").is_empty() { "A small app" } else { s(b, "title") };
    let wide = blocks::wide(l);
    let c = col().key(format!("block-{i}")).w_full().mt(16.0).gap(8.0);
    let c = if s(b, "title").is_empty() { c } else { c.child(super::reads("title", name, theme::row_b(), l.t.ink)) };
    let key = format!("app:{i}");
    let asked = b.get("height").and_then(Value::as_f64).unwrap_or(320.0).clamp(160.0, 700.0);
    #[allow(clippy::cast_possible_truncation)] // held above
    let asked = asked as f32;
    if let Some(m) = app.mini.as_ref().filter(|m| m.here && m.turn == turn.id && m.key == key) {
        // as tall as its cover was, or more when it needs it
        let h = m.tall.clamp(asked, 700.0);
        let stage = el().key("live").size(wide, h).clip_corners(TOP).fill(l.t.bg);
        let stage = match &m.web {
            Some(w) => stage.child(host(el().key("mini-here").size(wide, h), &w.slot).on_layout(|s: &mut App, _: [f32; 4]| {
                if let Some(w) = &s.waker {
                    w();
                }
            })),
            None => stage.center().px(24.0).child(text(m.wrong.clone()).font(theme::row()).color(l.t.mut_).wrap()),
        };
        let feet = bar(l)
            .child(text("It can't reach the network or your files").font(theme::small()).color(l.t.mut_).truncate().grow(1.0).min_w(0.0));
        let feet = feet
            .child(tool("mini-again", &icons::AGAIN, "Start over", l).on_press(App::restart_mini))
            .child(tool("mini-grow", &icons::GROW, "Give it more room", l).on_press(App::mini_larger))
            .child(apart(l))
            .child(tool("live-shut", &icons::X, "Put it away", l).on_press(App::end_mini));
        let offers = (!m.offer.is_empty()).then(|| super::rich::offer(m, l));
        return c.child(card(stage, col().w_full().children(offers).child(feet), wide, l));
    }
    let look = format!("{}:{key}", turn.id);
    let (task, of, own) = (id.to_owned(), turn.id.clone(), b.clone());
    let (want, html) = (look.clone(), s(b, "html").to_owned());
    let size = [wide, asked + foot(l)];
    let says = if crate::web::APPS { "Made for this answer" } else { "Opens in your browser" };
    c.child(
        shut(blurred(app, &turn.blocks, &look, size, l), size, "", says, &format!("Show {name} here"), l)
            .on_visible(move |s: &mut App, seen: bool, _: &mut rune::Tx| {
                if seen {
                    s.want_app_cover(&want, &html);
                }
            })
            .on_press(move |s: &mut App| s.run_mini(&task, &of, i, &own)),
    )
}

/// The page's place: under the app's own drawing where the system can, so what opens over the conversation stays over it.
fn host(place: El, slot: &NativeView) -> El {
    if NativeView::under_supported() { place.native_view_under(slot) } else { place.native_view(slot) }
}

fn centre(x: El) -> El {
    el().absolute(0.0, 0.0).w_full().h_full().center().child(x)
}

fn tool(key: &str, i: &'static rune::Icon, says: &str, l: &Look) -> El {
    icon_button(key, i, says, l).size(l.tall(28.0), l.tall(28.0)).help(says.to_owned())
}

/// A live page and its bar, held together.
fn card(stage: El, bar: El, wide: f32, l: &Look) -> El {
    col().key("live-card").w(wide).radius(ROUND).clip_rounded(ROUND).fill(l.t.up).child(stage).child(bar).child(edge(l))
}

/// A thin line around it all, over what's in it: a white page on a white one still has an end.
fn edge(l: &Look) -> El {
    el().absolute(0.0, 0.0).w_full().h_full().radius(ROUND).border(1.0, l.t.line).inert()
}

fn bar(l: &Look) -> El {
    row().key("live-foot").w_full().h(foot(l)).pl(12.0).pr(4.0).gap(2.0).center_y().fill(l.t.up)
}

/// Between what changes the page and what puts it away.
fn apart(l: &Look) -> El {
    el().size(1.0, 16.0).mx(4.0).fill(l.t.line).shrink_by(0.0)
}

/// A live page's bar.
fn under(url: &str, name: &str, phase: &Phase, size: (u16, u16), l: &Look) -> El {
    let (to, beside) = (url.to_owned(), url.to_owned());
    let up = matches!(phase, Phase::Up | Phase::Opening);
    let next = match size {
        PHONE => "See it on a desk",
        s if s.1 > s.0 => "See it on a phone",
        _ => "See it on a tablet",
    };
    // beside five buttons under a finger there's room for one of the two
    let named = !name.is_empty() && !l.phone;
    bar(l)
        .children(named.then(|| text(name.to_owned()).font(theme::row_b()).color(l.t.ink).mr(6.0).truncate().shrink().min_w(0.0)))
        .child(text(short(url).to_owned()).font(theme::small()).color(l.t.mut_).truncate().grow(1.0).min_w(0.0))
        .children(up.then(|| tool("live-size", if size == DESK { &icons::PC } else { &icons::PHONE }, next, l).on_press(App::live_size)))
        .children(up.then(|| tool("live-again", &icons::AGAIN, "Load it again", l).on_press(App::live_again)))
        .children((up && crate::preview::address_in(url).is_some()).then(|| {
            tool("live-beside", &icons::SIDE, "Open it beside the task", l).on_press(move |s: &mut App| {
                s.covers.end();
                s.show_page(&beside);
            })
        }))
        .child(tool("live-out", &icons::OPEN, "Open it in your browser", l).on_press(move |s: &mut App| {
            let id = s.draft_key().to_owned();
            s.go_out(&id, &to);
        }))
        .child(apart(l))
        .child(tool("live-shut", &icons::X, "Put it away", l).on_press(|s: &mut App| {
            s.covers.end();
            // on a call it stays away
            s.call_opens();
        }))
}

/// Nothing came: why, and another try.
fn gone(why: &str, id: &str, at: &str, url: &str, size: (u16, u16), l: &Look) -> El {
    let (id, at, url) = (id.to_owned(), at.to_owned(), url.to_owned());
    centre(
        col()
            .items_center()
            .gap(12.0)
            .px(20.0)
            .py(16.0)
            .radius(ROUND)
            .fill(l.t.bg)
            .child(text(why.to_owned()).font(theme::row()).color(l.t.ink).wrap())
            .child(super::button("live-retry", "Try again", false, l).on_press(move |s: &mut App| s.show_live(&id, &at, &url, size))),
    )
}

/// The cover itself: its look, a sign that it opens, and what it is.
fn shut(look: El, [w, h]: [f32; 2], name: &str, says: &str, press: &str, l: &Look) -> El {
    let sign = el().size(56.0, 56.0).radius(28.0).center().fill(Color::BLACK.alpha(0.6)).group_scale(1.08).child(ic(
        &icons::POINTER,
        24.0,
        Color::WHITE,
    ));
    // a plate under the words: they stay readable on a page of any colour
    let mut words = row().absolute(0.0, h - foot(l)).w(w).h(foot(l)).px(12.0).gap(8.0).center_y().fill(l.t.up);
    if !name.is_empty() {
        words = words.child(text(name.to_owned()).font(theme::row_b()).color(l.t.ink).shrink().min_w(0.0).truncate());
    }
    words = words.child(text(says.to_owned()).font(theme::small()).color(l.t.mut_).shrink().min_w(0.0).truncate());
    el().key("cover")
        .role("button")
        .label(format!("{name} {says}. {press}").trim_start().to_owned())
        .focusable(true)
        .size(w, h)
        .radius(ROUND)
        .clip_rounded(ROUND)
        .fill(l.t.up)
        .hover_group()
        .press_scale(0.99)
        .child(look)
        .child(el().absolute(0.0, 0.0).size(w, h - foot(l)).center().child(sign))
        .child(words)
        .child(edge(l))
}

fn on(c: Rgb) -> Color {
    Color::srgb_u8(c[0], c[1], c[2])
}

/// A soft look at the page: the answer's own picture of it when there is one, else its colours and its shape.
fn blurred(app: &App, with: &[Value], key: &str, [w, h]: [f32; 2], l: &Look) -> El {
    // over the edges, so they don't fade
    let (x, y) = (w + 4.0 * SOFT, h + 4.0 * SOFT);
    let base = el().absolute(-2.0 * SOFT, -2.0 * SOFT).size(x, y).blur(SOFT).a11y_hidden();
    let shot = with.iter().find(|b| s(b, "type") == "image" && !key.contains(":app:"));
    if let Some(Pic::Here(p)) = shot.and_then(|b| app.pics.get(&crate::pics::file_of(app.draft_key(), s(b, "path"))))
        && p.error().is_none()
    {
        return base.child(el().size(x, y).pixels_fit(p.pixels(), SurfaceFit::Fill));
    }
    let plain;
    let p = if let Some(p) = app.covers.look(key) {
        p
    } else {
        plain = Portrait::plain();
        &plain
    };
    base.fill(p.bg.map_or(l.t.up, on)).child(shape(p, x, y, l))
}

/// Its big things where they'd be: soft enough that nobody reads more into it.
fn shape(p: &Portrait, w: f32, h: f32, l: &Look) -> El {
    let ink = p.ink.map_or(l.t.ink, on);
    let hot = p.hot.map_or(l.t.run, on);
    let bar = |w: f32, h: f32, c: Color| el().w(w).h(h).radius(h.min(16.0) / 2.0).fill(c);
    let inner = (w - 96.0).max(60.0);
    let mut page = col().absolute(0.0, 0.0).size(w, h).clip_rounded(0.0).px(48.0).pt(32.0).gap(16.0);
    let mut line = row().gap(12.0);
    let mut in_line = 0;
    for part in &p.parts {
        let small = match part {
            Part::Button => Some(bar(104.0, 34.0, hot)),
            Part::Field => Some(bar((inner * 0.4).min(260.0), 34.0, ink.alpha(0.13))),
            _ => None,
        };
        if let Some(x) = small {
            if in_line < 4 {
                line = line.child(x);
                in_line += 1;
            }
            continue;
        }
        if in_line > 0 {
            page = page.child(std::mem::replace(&mut line, row().gap(12.0)));
            in_line = 0;
        }
        let wide = |n: u16, each: f32| (f32::from(n) * each).clamp(40.0, inner);
        page = match part {
            Part::Bar => page.child(
                row()
                    .w(inner)
                    .h(24.0)
                    .gap(16.0)
                    .center_y()
                    .child(bar(110.0, 18.0, ink.alpha(0.75)))
                    .child(el().grow(1.0))
                    .children((0..3).map(|_| bar(54.0, 10.0, ink.alpha(0.35)))),
            ),
            Part::Head(n) => page.child(bar(wide(*n, 17.0), 30.0, ink.alpha(0.85))),
            Part::Words(n) if *n > 100 => page.child(
                col().gap(8.0).child(bar(inner, 10.0, ink.alpha(0.3))).child(bar(inner * 0.94, 10.0, ink.alpha(0.3))).child(bar(
                    inner * 0.55,
                    10.0,
                    ink.alpha(0.3),
                )),
            ),
            Part::Words(n) => page.child(bar(wide(*n, 7.0), 10.0, ink.alpha(0.32))),
            Part::Picture => page.child(bar(inner, (h * 0.34).min(170.0), hot.alpha(0.42))),
            Part::Button | Part::Field => page,
        };
    }
    if in_line > 0 { page.child(line) } else { page }
}

#[cfg(test)]
mod tests {
    use super::{DESK, PHONE, room};

    #[test]
    fn a_page_fits_its_place_and_keeps_its_shape() {
        let (whole, own) = room(DESK, 640.0, None);
        assert_eq!((whole, own), ([640.0, 400.0], [640.0, 400.0]));
        let (whole, own) = room(PHONE, 640.0, None);
        assert_eq!((whole, own), ([640.0, 600.0], [277.0, 600.0]));
        assert_eq!(room(PHONE, 320.0, None).1, [277.0, 600.0]);
    }
}
