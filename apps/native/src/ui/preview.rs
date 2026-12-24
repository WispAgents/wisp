//! The Preview tab: the address, the size, Point, and the task's app under them.

use rune::{El, Icon, PopupItem, PopupMenu, Tx, col, el, row, text, text_input};
use serde_json::json;
use wisp_view::model::s;

use super::{Look, button, icon_button};
use crate::desk::{Kind, Sheet, field};
use crate::icons;
use crate::link::For;
use crate::preview::{Looks, PHONE, Tool};
use crate::state::App;
use crate::theme;

/// The screens a page is looked at on, by name.
const SIZES: [(&str, (u64, u64)); 5] = [
    ("As wide as the panel", (0, 0)),
    ("Desktop, 1440 × 900", (1440, 900)),
    ("Laptop, 1280 × 800", (1280, 800)),
    ("Tablet, 768 × 1024", (768, 1024)),
    ("Phone, 390 × 844", PHONE),
];

pub fn view(app: &App, l: &Look) -> El {
    let p = &app.preview;
    let body = col().key("preview").grow(1.0).min_h(0.0).w_full().px(20.0).pb(16.0).gap(8.0);
    if app.device_on() {
        return body.child(super::device::bar(app, l)).child(super::device::screen(app, l));
    }
    if p.port.is_none() {
        let target = app.can_devices(&p.task).then(|| row().w_full().h(32.0).center_y().child(super::device::target(app, l)));
        return body.children(target).child(before(app, l));
    }
    let page = match (p.look, &app.web) {
        (Looks::Words, _) => output(app, l),
        (Looks::Log, _) => log(app, l),
        (Looks::Page, Some(w)) => {
            el().key("page").grow(1.0).min_h(0.0).w_full().native_view(&w.slot).on_layout(|s: &mut App, _: [f32; 4]| {
                if let Some(w) = &s.waker {
                    w();
                }
            })
        }
        (Looks::Page, None) => nowhere(app, l),
    };
    body.child(bar(app, l)).child(page)
}

fn bar(app: &App, l: &Look) -> El {
    let p = &app.preview;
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
        .on_submit(|s: &mut App, _: &mut Tx| s.go_to());
    let mut r = row().key("page-bar").w_full().h(32.0).gap(4.0).center_y();
    if app.can_devices(&p.task) {
        r = r.child(super::device::target(app, l).mr(6.0));
    }
    // a phone has no room for it beside the buttons
    let (over, mut r) = if l.phone {
        (Some(r.child(address)), row().key("page-does").w_full().h(l.tall(32.0)).gap(4.0).center_y().justify_end())
    } else {
        (None, r.child(address))
    };
    let both = |r: El| match over {
        Some(top) => col().w_full().gap(4.0).child(top).child(r),
        None => r,
    };
    let bad = p.log.iter().filter(|x| x.bad()).count();
    if bad > 0 && p.look != Looks::Log {
        let says = crate::member::count(bad, "error");
        r = r.child(
            super::pressable("errors", &says, false, l)
                .px(8.0)
                .shrink_by(0.0)
                .child(text(says.clone()).font(theme::small_b()).color(l.t.bad).nowrap())
                .help("What the page logged")
                .on_press(|s: &mut App| (s.preview.look, s.preview.errors) = (Looks::Log, true)),
        );
    }
    if p.look != Looks::Page {
        return both(
            r.child(button("the-page", "Back to the page", false, l).shrink_by(0.0).on_press(|s: &mut App| s.preview.look = Looks::Page)),
        );
    }
    let r = r
        .child(icon_button("reload", &icons::AGAIN, "Load it again", l).help("Load it again").on_press(|s: &mut App| s.reload_page()))
        .child(sizes(app, l))
        .child(
            icon_button("page-more", &icons::MORE, "More", l)
                .help("Back, its console, the browser")
                .on_press(|s: &mut App, tx: &mut Tx| page_menu(s, tx)),
        )
        .child(tools(app, l));
    both(r)
}

/// The screen's size: what it is now, and a list of the rest.
fn sizes(app: &App, l: &Look) -> El {
    let now = app.preview.size;
    let icon = if now == (0, 0) || now.0 > now.1 { &icons::WIDE } else { &icons::PHONE };
    let b = icon_button("page-size", icon, "Size", l).help(size_name(now)).on_press(move |_: &mut App, tx: &mut Tx| {
        let mut m = PopupMenu::new();
        for (i, (name, to)) in SIZES.iter().enumerate() {
            m = m.item(PopupItem::new(i.to_string(), *name).checked(*to == now));
        }
        let own = !SIZES.iter().any(|x| x.1 == now);
        let custom = if own { format!("{} × {}…", now.0, now.1) } else { "Another size…".to_owned() };
        m = m.separator().item(PopupItem::new("own", custom).checked(own));
        m = m.item(PopupItem::new("turn", "Turn it").enabled(now != (0, 0)));
        tx.popup_menu(m, "page-size", move |s: &mut App, picked, tx| match picked {
            Some("turn") => resize(s, (now.1, now.0)),
            Some("own") => s.open_sheet(own_size(now), tx),
            Some(i) => {
                if let Some(x) = i.parse::<usize>().ok().and_then(|i| SIZES.get(i)) {
                    resize(s, x.1);
                }
            }
            None => {}
        });
    });
    if now == (0, 0) { b } else { b.fill(l.t.up) }
}

fn size_name(now: (u64, u64)) -> String {
    let own = || format!("{} × {}", now.0, now.1);
    SIZES.iter().find(|x| x.1 == now).map_or_else(own, |x| x.0.to_owned())
}

fn resize(s: &mut App, to: (u64, u64)) {
    s.preview.size = to;
    s.aim();
}

/// `390x844`, each side 200 to 4000.
fn size_of(v: &str) -> Option<(u64, u64)> {
    let (w, h) = v.split_once(['x', '×', '*', 'X'])?;
    let side = |t: &str| t.trim().parse::<u64>().ok().filter(|n| (200..=4000).contains(n));
    Some((side(w)?, side(h)?))
}

fn own_size(now: (u64, u64)) -> Sheet {
    let now = if now == (0, 0) { "1024 × 768".to_owned() } else { format!("{} × {}", now.0, now.1) };
    Sheet::new("Another size", "Use it", |s: &mut App, v| {
        if let Some(to) = size_of(wisp_view::model::s(&v, "size")) {
            s.sheet = None;
            resize(s, to);
        } else if let Some(sh) = &mut s.sheet {
            "Say a size like 390 × 844, each side 200 to 4000.".clone_into(&mut sh.bad);
        }
    })
    .with(field("size", "Width × height", Kind::Line).hint("390 × 844").is(&now).must())
}

fn page_menu(s: &App, tx: &mut Tx) {
    let running = s.run.as_ref().is_some_and(|t| !t.ended);
    let done = s.notes_done(&s.preview.task);
    let mut m = PopupMenu::new()
        .item(PopupItem::new("back", "Back"))
        .item(PopupItem::new("on", "Forward"))
        .separator()
        .item(PopupItem::new("log", "Console"));
    if running {
        m = m.item(PopupItem::new("words", "What the app says"));
    }
    m = m
        .item(PopupItem::new("window", "Open in its own window"))
        .item(PopupItem::new("browser", "Open in the browser"))
        .item(PopupItem::new("other", "Show another server…"));
    if done > 0 {
        m = m.separator().item(PopupItem::new(
            "clear",
            format!("Clear {} that {} answered", crate::member::count(done, "note"), if done == 1 { "was" } else { "were" }),
        ));
    }
    m = m
        .separator()
        .item(PopupItem::new("again", "Restart the app").enabled(running))
        .item(PopupItem::new("stop", if running { "Stop the app" } else { "Stop showing it" }));
    tx.popup_menu(m, "page-more", |s: &mut App, picked, tx| match picked {
        Some("back") => s.page_back(false),
        Some("on") => s.page_back(true),
        Some("log") => (s.preview.look, s.preview.errors) = (Looks::Log, false),
        Some("words") => s.preview.look = Looks::Words,
        Some("window") => s.preview_window(),
        Some("browser") => browser(s, tx),
        Some("other") => other_server(s, tx),
        Some("clear") => s.clear_done(),
        Some("again") => s.run_app(true),
        Some("stop") => s.stop_app(),
        _ => {}
    });
}

fn browser(s: &mut App, tx: &mut Tx) {
    if tx.open_url(&s.page_url()).is_err() {
        s.say("The browser didn't open".to_owned());
    }
}

/// A server that already runs on the task's computer, by its port.
fn other_server(s: &mut App, tx: &mut Tx) {
    let id = s.preview.task.clone();
    let sh = Sheet::new("Show a server that's running", "Show it", move |s: &mut App, v| {
        let port = wisp_view::model::s(&v, "port")
            .trim()
            .trim_start_matches("http://")
            .trim_start_matches("localhost:")
            .trim_end_matches('/')
            .to_owned();
        let Some(port) = port.parse::<u16>().ok().filter(|p| *p > 0) else {
            if let Some(sh) = &mut s.sheet {
                "A port is a number from 1 to 65535.".clone_into(&mut sh.bad);
            }
            return;
        };
        s.sheet = None;
        s.on(&id).cmd("terminal.preview.attach", json!({ "id": id, "port": port, "path": "/" }), For::Other);
    })
    .with(field("port", "Port", Kind::Line).hint("5173").must());
    s.open_sheet(sh, tx);
}

/// Point, and while pointing what a press marks: a thing, an area, a drawing, all of it.
pub fn tools(app: &App, l: &Look) -> El {
    let p = &app.preview;
    // one switch, on the same spot: off, the page is yours to use
    let point = super::pressable("point", "Point", p.pointing, l)
        .shrink_by(0.0)
        .ml(4.0)
        .expanded(p.pointing)
        .child(super::ic(&icons::POINTER, 16.0, if p.pointing { l.t.on_main } else { l.t.ink }))
        .child(text("Point").font(theme::row_b()).color(if p.pointing { l.t.on_main } else { l.t.ink }).nowrap())
        .help(if p.pointing { "Stop pointing and use the page" } else { "Point at something and say what should change" })
        .on_press(|s: &mut App| s.point());
    if !p.pointing {
        return point;
    }
    let one = |key: &'static str, i: &'static Icon, name: &'static str, t: Tool| {
        let b = icon_button(key, i, name, l).help(name).on_press(move |s: &mut App| {
            s.preview.tool = t;
            s.aim();
        });
        if p.tool == t { b.fill(l.t.up) } else { b }
    };
    let phone = app.device_on();
    let mut r = row().key("tools").gap(2.0).ml(4.0).center_y().shrink_by(0.0);
    r = r.child(one("tool-point", &icons::PLACE, "Mark a thing", Tool::Point)).child(one(
        "tool-area",
        &icons::AREA,
        "Mark an area",
        Tool::Area,
    ));
    if !phone {
        r = r.child(one("tool-draw", &icons::DRAW, "Draw on it", Tool::Draw));
    }
    r = r.child(
        icon_button("tool-shot", &icons::SHOT, "All of it as it is now", l)
            .help("All of it as it is now")
            .on_press(|s: &mut App| s.whole_page()),
    );
    row().gap(2.0).center_y().shrink_by(0.0).child(point).child(r)
}

/// What the page logged, the newest at the foot.
fn log(app: &App, l: &Look) -> El {
    let p = &app.preview;
    let lines: Vec<&crate::preview::Line> = p.log.iter().filter(|x| !p.errors || x.bad()).collect();
    let pick = [("all".to_owned(), "Everything".to_owned()), ("bad".to_owned(), "Errors only".to_owned())];
    let top = row()
        .w_full()
        .h(32.0)
        .gap(8.0)
        .center_y()
        .child(super::settings::segments("log", &pick, if p.errors { "bad" } else { "all" }, l, |s: &mut App, v| {
            s.preview.errors = v == "bad";
        }))
        .child(el().grow(1.0))
        .children((!p.log.is_empty()).then(|| super::desk::act("log-clear", "Clear", l).on_press(|s: &mut App| s.preview.log.clear())));
    if lines.is_empty() {
        let says = if p.errors { "Nothing went wrong on this page." } else { "The page hasn't logged anything." };
        return col().key("log").grow(1.0).w_full().gap(8.0).child(top).child(super::words("log-none", says, theme::row(), l.t.mut_));
    }
    let rows = lines.into_iter().enumerate().map(|(i, x)| {
        let ink = match x.level.as_str() {
            "error" | "net" => l.t.bad,
            "warn" => l.t.ask,
            "page" => l.t.mut_,
            _ => l.t.ink,
        };
        text(x.text.clone()).key(format!("log-{i}")).font(theme::CODE).color(ink).wrap().w_full().py(4.0).selectable(true)
    });
    col().key("log").grow(1.0).min_h(0.0).w_full().gap(8.0).child(top).child(
        el().key("log-lines")
            .grow(1.0)
            .min_h(0.0)
            .w_full()
            .scroll(rune::ScrollSpec::stick_bottom())
            .child(col().w_full().selection_group(true).children(rows)),
    )
}

/// No page yet: how to run the app, what it says while it starts, or why it can't.
fn before(app: &App, l: &Look) -> El {
    let p = &app.preview;
    let Some(info) = &p.info else { return super::words("looking", "Looking for the app", theme::row(), l.t.mut_) };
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
                    .h(32.0)
                    .gap(8.0)
                    .center_y()
                    .child(super::ring(12.0, l))
                    .child(
                        text("Starting. The page shows once the app says where it is")
                            .font(theme::row())
                            .color(l.t.mut_)
                            .truncate()
                            .grow(1.0),
                    )
                    .child(button("again-app", "Restart", false, l).on_press(|s: &mut App| s.run_app(true)))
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
    c = c.child(super::words("what", "Run the app to see it here, and point at what should change.", theme::row(), l.t.mut_)).child(
        row()
            .w_full()
            .min_h(44.0)
            .pl(12.0)
            .pr(4.0)
            .gap(8.0)
            .center_y()
            .radius(theme::round(12.0))
            .fill(l.t.up)
            .child(input)
            .child(button("run-app", "Run", true, l).on_press(|s: &mut App| s.run_app(false))),
    );
    if !dir.is_empty() {
        c = c.child(text(format!("in {dir}")).key("dir").font(theme::small()).color(l.t.mut_).truncate());
    }
    c = c.child(row().child(super::desk::act("other-server", "Show one that's already running", l).ml(-8.0).on_press(other_server)));
    if !p.wrong.is_empty() {
        c = c.child(super::words("wrong", p.wrong.clone(), theme::row(), l.t.bad));
    }
    if app.run.as_ref().is_some_and(|t| t.ended) {
        let why = app.run.as_ref().map_or("", |t| t.wrong.as_str());
        c = c
            .child(super::words("ended", if why.is_empty() { "The app stopped." } else { why }, theme::row(), l.t.mut_))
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
    col()
        .key("nowhere")
        .gap(12.0)
        .child(super::words("wrong", said.to_owned(), theme::row(), l.t.mut_))
        .child(row().child(button("in-browser", "Open in the browser", false, l).on_press(browser)))
}

fn output(app: &App, l: &Look) -> El {
    let Some(t) = &app.run else { return el() };
    el().key("app-says")
        .role("textbox")
        .label("What the app says")
        // some ask something (another port?): what you type goes to it
        .focusable(true)
        .focus_ring(0.0, 0.0, l.t.bg)
        .on_press(|_: &mut App, tx: &mut Tx| tx.focus("app-says", false))
        .on_key(|s: &mut App, e: &rune::KeyEvent, _: &mut Tx| {
            let Some(t) = s.run.as_ref().filter(|_| !e.is_command('c') && !e.is_command('v')) else { return false };
            let Some((key, b)) = crate::term::key_bytes(e, t.screen().application_cursor()).map(|b| (t.key, b)) else { return false };
            s.type_in(key, &b);
            true
        })
        .on_paste(|s: &mut App, t: &str, _: &mut Tx| {
            if let Some((key, b)) = s.run.as_ref().map(|r| (r.key, r.screen().bracketed_paste())) {
                s.type_in(key, &crate::term::pasted(t, b));
            }
        })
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
                .h(28.0)
                .pl(12.0)
                .pr(4.0)
                .gap(8.0)
                .center_y()
                .child(number(n))
                .child(text(p.name()).font(theme::row_b()).color(l.t.ink).max_w(180.0).truncate())
                .child(text(p.words.clone()).font(theme::row()).color(l.t.mut_).truncate().grow(1.0).min_w(0.0))
                .child(
                    icon_button(&format!("unpin-{n}"), &icons::X, &format!("Remove note {n}"), l)
                        .size(l.tall(28.0), l.tall(28.0))
                        .on_press(move |s: &mut App| s.unpin(n)),
                ),
        );
    }
    v
}

#[must_use]
pub fn number(n: u64) -> El {
    // the page is drawn as it is by day: so is what points at it
    let blue = theme::Theme::of(false).run;
    el().size(18.0, 18.0).radius(9.0).center().fill(blue).child(text(n.to_string()).font(theme::small_b()).color(rune::Color::WHITE))
}

/// Its agent asks you to look at the page it made.
pub fn asks(app: &App, id: &str, l: &Look) -> Option<El> {
    let says = app.page_ask(id)?;
    let (a, b) = (id.to_owned(), id.to_owned());
    let head = row()
        .gap(8.0)
        .center_y()
        .shrink_by(0.0)
        .child(super::ic(&icons::WIDE, 16.0, l.t.mut_))
        .child(text("Look at the page").font(theme::row_b()).color(l.t.ink).nowrap());
    let says = text(says).font(theme::row()).color(l.t.mut_).wrap_anywhere().max_lines(if l.free() < 420.0 { 2 } else { 4 });
    let no = button("page-no", "Not now", false, l).on_press(move |s: &mut App| s.answer_page(&a, false));
    let yes = button("page-yes", "Open", true, l).on_press(move |s: &mut App| s.answer_page(&b, true));
    Some(super::share::asking("page-ask".to_owned(), head, says, vec![no, yes], l))
}

#[cfg(test)]
mod tests {
    use super::size_of;

    #[test]
    fn a_size_is_two_sides_that_make_sense() {
        assert_eq!(size_of("390x844"), Some((390, 844)));
        assert_eq!(size_of(" 1024 × 768 "), Some((1024, 768)));
        assert_eq!([size_of("100x900"), size_of("5000x900"), size_of("wide")], [None; 3]);
    }
}
