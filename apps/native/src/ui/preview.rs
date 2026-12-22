//! The Preview tab: the address, the size, Point, and the task's app under them.

use rune::{El, Icon, col, el, row, text, text_input};
use serde_json::Value;
use wisp_view::model::s;

use super::{Look, button, icon_button};
use crate::icons;
use crate::preview::PHONE;
use crate::state::App;
use crate::theme;

pub fn view(app: &App, l: &Look) -> El {
    let p = &app.preview;
    let body = col().key("preview").grow(1.0).min_h(0.0).w_full().px(20.0).pb(16.0).gap(10.0);
    if p.port.is_none() {
        return body.child(before(app, l));
    }
    let page = if p.words {
        output(app, l)
    } else if let Some(w) = &app.web {
        el().key("page").grow(1.0).min_h(0.0).w_full().native_view(&w.slot).on_layout(|s: &mut App, _: [f32; 4]| {
            if let Some(w) = &s.waker {
                w();
            }
        })
    } else {
        nowhere(app, l)
    };
    body.child(bar(app, l)).child(page)
}

fn size(key: &'static str, i: &'static Icon, name: &str, on: bool, to: (u64, u64), l: &Look) -> El {
    let b = icon_button(key, i, name, l).on_press(move |s: &mut App| {
        s.preview.size = to;
        s.aim();
    });
    if on { b.fill(l.t.up) } else { b }
}

fn bar(app: &App, l: &Look) -> El {
    let p = &app.preview;
    let phone = p.size.0 > 0 && p.size.0 < 600;
    // one line whatever its length: it scrolls under the caret
    let address = text_input(&p.address, theme::CODE)
        .single_line()
        .select_all_on_focus(true)
        .key("address")
        .label("Address")
        .color(l.t.ink)
        .grow(1.0)
        .min_w(0.0)
        .on_edit(|s: &mut App| &mut s.preview.address)
        .on_submit(|s: &mut App, _: &mut rune::Tx| s.go_to());
    let word = if p.pointing { "Pointing" } else { "Point" };
    let ink = if p.pointing { l.t.bg } else { l.t.ink };
    let point = super::pressable("point", word, p.pointing, l)
        .shrink_by(0.0)
        .child(super::ic(&icons::PEN, 15.0, ink))
        .child(text(word).font(theme::ROW_B).color(ink).nowrap());
    let running = app.run.as_ref().is_some_and(|t| !t.ended);
    let mut r = row().key("page-bar").w_full().h(36.0).gap(4.0).center_y().child(address);
    r = r.child(icon_button("reload", &icons::AGAIN, "Load it again", l).on_press(|s: &mut App| s.reload_page()));
    if running {
        let b = icon_button("app-words", &icons::LINES, "What the app says", l).on_press(|s: &mut App| s.preview.words = !s.preview.words);
        r = r.child(if p.words { b.fill(l.t.up) } else { b });
    }
    r.child(size("wide", &icons::WIDE, "As wide as the panel", !phone, (0, 0), l))
        .child(size("phone", &icons::PHONE, "Phone size", phone, PHONE, l))
        .child(point.ml(4.0).help("Point at something and say what should change").on_press(|s: &mut App| s.point()))
}

/// No page yet: how to run the app, what it says while it starts, or why it can't.
fn before(app: &App, l: &Look) -> El {
    let p = &app.preview;
    let Some(info) = &p.info else { return super::words("looking", "Looking for the app", theme::ROW, l.t.mut_) };
    let live = app.run.as_ref().is_some_and(|t| !t.ended);
    if live {
        return col()
            .key("starting")
            .grow(1.0)
            .min_h(0.0)
            .w_full()
            .gap(12.0)
            .child(
                row()
                    .w_full()
                    .h(36.0)
                    .gap(10.0)
                    .center_y()
                    .child(super::ring(12.0, l))
                    .child(
                        text("Starting. The page shows once the app says where it is")
                            .font(theme::ROW)
                            .color(l.t.mut_)
                            .truncate()
                            .grow(1.0),
                    )
                    .child(button("stop-app", "Stop", false, l).on_press(|s: &mut App| s.stop_app())),
            )
            .child(output(app, l));
    }
    let input = text_input(&p.cmd, theme::CODE)
        .single_line()
        .key("run-cmd")
        .label("The command that runs the app")
        .placeholder("npm run dev", l.t.mut_)
        .color(l.t.ink)
        .grow(1.0)
        .min_w(0.0)
        .on_edit(|s: &mut App| &mut s.preview.cmd)
        .on_submit(|s: &mut App, _: &mut rune::Tx| s.run_app(false));
    let dir = s(info, "dir");
    let mut c = col().key("run").grow(1.0).min_h(0.0).w_full().gap(12.0).pt(4.0);
    c = c.child(super::words("what", "Run the app to see it here, and point at what should change.", theme::ROW, l.t.mut_)).child(
        row()
            .w_full()
            .min_h(44.0)
            .pl(14.0)
            .pr(5.0)
            .gap(8.0)
            .center_y()
            .radius(12.0)
            .fill(l.t.up)
            .child(input)
            .child(button("run-app", "Run", true, l).on_press(|s: &mut App| s.run_app(false))),
    );
    if !dir.is_empty() {
        c = c.child(text(format!("in {dir}")).key("dir").font(theme::SMALL).color(l.t.mut_).truncate());
    }
    if !p.wrong.is_empty() {
        c = c.child(super::words("wrong", p.wrong.clone(), theme::ROW, l.t.bad));
    }
    if app.run.as_ref().is_some_and(|t| t.ended) {
        let why = app.run.as_ref().map_or("", |t| t.wrong.as_str());
        c = c
            .child(super::words("ended", if why.is_empty() { "The app stopped." } else { why }, theme::ROW, l.t.mut_))
            .child(output(app, l));
    }
    c
}

/// A computer whose window can't hold a page: it opens in the browser.
fn nowhere(app: &App, l: &Look) -> El {
    let said = if app.preview.wrong.is_empty() {
        "The app is running. Its page opens in your browser on this computer."
    } else {
        &app.preview.wrong
    };
    col().key("nowhere").gap(12.0).child(super::words("wrong", said.to_owned(), theme::ROW, l.t.mut_)).child(row().child(
        button("in-browser", "Open in the browser", false, l).on_press(|s: &mut App, tx: &mut rune::Tx| {
            if tx.open_url(&s.page_url()).is_err() {
                s.say("The browser didn't open".to_owned());
            }
        }),
    ))
}

fn output(app: &App, l: &Look) -> El {
    let Some(t) = &app.run else { return el() };
    el().key("app-says")
        .grow(1.0)
        .min_h(0.0)
        .w_full()
        .scroll(rune::ScrollSpec::stick_bottom())
        .child(super::shell::lines(t, None, false, l))
}

/// The notes made on the page, over the prompt box: they go with the next message.
pub fn notes(app: &App, l: &Look) -> Vec<El> {
    let mut v = Vec::new();
    for p in app.notes() {
        let n = p.n;
        v.push(
            row()
                .key(format!("pin-{n}"))
                .w_full()
                .h(30.0)
                .pl(12.0)
                .pr(4.0)
                .gap(10.0)
                .center_y()
                .child(number(n, l))
                .child(text(p.name()).font(theme::ROW_B).color(l.t.ink).max_w(180.0).truncate())
                .child(text(p.words.clone()).font(theme::ROW).color(l.t.mut_).truncate().grow(1.0).min_w(0.0))
                .child(
                    icon_button(&format!("unpin-{n}"), &icons::X, &format!("Remove note {n}"), l)
                        .size(28.0, 28.0)
                        .on_press(move |s: &mut App| s.unpin(n)),
                ),
        );
    }
    v
}

pub fn number(n: u64, l: &Look) -> El {
    let blue = rune::hex("#2f5bea").unwrap_or(l.t.run);
    el().size(18.0, 18.0).radius(9.0).center().fill(blue).child(text(n.to_string()).font(theme::SMALL_B).color(rune::Color::WHITE))
}

/// The task has a page to look at.
pub fn has_page(t: &Value) -> bool {
    let row = crate::preview::row_of(t);
    row.pointer("/run/running").and_then(Value::as_bool) == Some(true) || row.pointer("/preview/attached").is_some_and(Value::is_u64)
}

/// Straight to pointing at the page, from the task's header.
pub fn design_button(l: &Look) -> El {
    icon_button("design", &icons::PEN, "Design: point at the page", l).on_press(|s: &mut App| {
        s.show(Some(crate::panel::Tab::Preview));
        if !s.preview.pointing {
            s.point();
        }
    })
}
