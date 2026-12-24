//! My Stuff: what's kept, as pictures of itself; what an app shows, in the window; a doc to read; an app to make.

use rune::{El, SurfaceFit, col, el, row, text, text_input};
use serde_json::Value;
use wisp_view::model::s;

use super::{Look, button, header, ic, icon_button, words};
use crate::apps::Pane;
use crate::icons;
use crate::pics::Pic;
use crate::state::{App, Page};
use crate::stuff::{KINDS, bare, behind, cover_of, ending, facts, file_of, has, texty};
use crate::theme;

/// How wide a picture likes to be, and the room between two.
const TILE: f32 = 236.0;
const GAP: f32 = 20.0;
/// The widest the page gets.
const WIDE: f32 = 1100.0;
/// How many are drawn before you ask for the rest.
const FIRST: usize = 90;

pub fn view(app: &App, l: &Look) -> El {
    let pad = if l.phone { 16.0 } else { 24.0 };
    let w = (l.width - l.side - pad * 2.0).min(WIDE);
    let all = app.kept_things().count();
    let mut c = col().w_full().child(top(app, all, l));
    if let Some(say) = app.unread("stuff") {
        c = c.child(super::desk::quiet(&say, l));
    } else if all == 0 {
        c = c.child(empty(l));
    } else {
        c = c.child(sieve(app, w, l)).children(groups(app, w, l));
    }
    let page = c.max_w(w).pt(if l.phone { 8.0 } else { 24.0 }).pb(60.0);
    col().w_full().h_full().child(header(None, None, Vec::new(), l)).child(
        col()
            .key("stuff")
            .grow(1.0)
            .min_h(0.0)
            .w_full()
            .scroll(rune::ScrollSpec::default())
            .child(row().w_full().justify_center().px(pad).child(page)),
    )
}

fn top(app: &App, all: usize, l: &Look) -> El {
    let bytes: u64 = app.kept_things().filter_map(|x| x.get("size").and_then(Value::as_u64)).sum();
    let sub = match all {
        0 => "What you and your agents keep".to_owned(),
        1 => format!("One thing, {}", crate::stuff::size(bytes)),
        n => format!("{n} things, {}", crate::stuff::size(bytes)),
    };
    let sub = match app.stuff.coming {
        0 => sub,
        1 => format!("{sub}. One more on its way"),
        n => format!("{sub}. {n} more on their way"),
    };
    row()
        .w_full()
        .gap(12.0)
        .mb(16.0)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(words("line", "My Stuff", theme::title(), l.t.ink))
                .child(words("sub", sub, theme::body(), l.t.mut_).mt(4.0)),
        )
        .child(button("stuff-add", "Add", true, l).on_press(|s: &mut App, tx: &mut rune::Tx| s.add_stuff(tx)))
}

/// The kinds there are, the words looked for, and how it's laid out.
fn sieve(app: &App, w: f32, l: &Look) -> El {
    let f = &app.stuff;
    let one = |id: &str, name: &str| {
        let (on, id) = (f.kind == id, id.to_owned());
        text(name.to_owned())
            .key(format!("kind-{id}"))
            .role("tab")
            .checked(on)
            .focusable(true)
            .px(4.0)
            .mx(-4.0)
            .py(if l.finger { 12.0 } else { 8.0 })
            .font(if on { theme::row_b() } else { theme::row() })
            .color(if on { l.t.ink } else { l.t.mut_ })
            .nowrap()
            .on_press(move |s: &mut App| s.stuff.kind.clone_from(&id))
    };
    let mut tabs = row().key("kinds").role("tablist").gap(16.0).center_y().child(one("", "All"));
    let there = app.kind_counts();
    if there.len() > 1 || !f.kind.is_empty() {
        for (id, many, _) in there {
            tabs = tabs.child(one(id, many));
        }
    }
    let q = row()
        .h(l.tall(32.0))
        .px(12.0)
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .fill(l.t.up)
        .child(ic(&icons::SEARCH, 16.0, l.t.mut_))
        .child(
            text_input(&f.q, theme::row())
                .single_line()
                .key("stuff-q")
                .py(2.0)
                .label("Search My Stuff")
                .placeholder("Search", l.t.mut_)
                .color(l.t.ink)
                .grow(1.0)
                .min_w(0.0)
                .on_edit(|s: &mut App| &mut s.stuff.q),
        );
    let more = icon_button("stuff-look", &icons::MORE, "How it's shown", l).on_press(|s: &mut App, tx: &mut rune::Tx| looks(s, tx));
    // the kinds give way first: they scroll under the search
    if w < 720.0 {
        return col()
            .w_full()
            .gap(6.0)
            .mb(6.0)
            .child(row().w_full().gap(6.0).center_y().child(q.grow(1.0)).child(more))
            .child(tabs.w_full().scroll_x());
    }
    row().w_full().gap(8.0).center_y().mb(6.0).child(tabs.grow(1.0).min_w(0.0)).child(q.w(220.0)).child(more)
}

fn looks(app: &App, tx: &mut rune::Tx) {
    use rune::{PopupItem, PopupMenu};
    let f = &app.stuff;
    let m = PopupMenu::new()
        .item(PopupItem::new("grid", "Pictures").checked(!f.lines))
        .item(PopupItem::new("lines", "Lines").checked(f.lines))
        .separator()
        .item(PopupItem::new("time", "By when it was kept").checked(!f.by_task))
        .item(PopupItem::new("task", "By the task it came from").checked(f.by_task))
        .separator()
        .item(PopupItem::new("star", "Only starred").checked(f.starred));
    tx.popup_menu(m, "stuff-look", |s: &mut App, picked, _| {
        let f = &mut s.stuff;
        match picked {
            Some("grid") => f.lines = false,
            Some("lines") => f.lines = true,
            Some("time") => f.by_task = false,
            Some("task") => f.by_task = true,
            Some("star") => f.starred = !f.starred,
            _ => {}
        }
        s.keep();
    });
}

#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a handful of columns
fn groups(app: &App, w: f32, l: &Look) -> Vec<El> {
    let groups = app.stuff_groups();
    if groups.is_empty() {
        return vec![
            super::desk::quiet("Nothing matches", l),
            button("stuff-all", "Show everything", false, l).self_start().on_press(|s: &mut App| {
                s.stuff.q = rune::TextEdit::new("");
                s.stuff.kind.clear();
                s.stuff.starred = false;
            }),
        ];
    }
    let cols = (((w + GAP) / (TILE + GAP)).floor() as usize).max(if l.phone || l.finger { 2 } else { 1 });
    let wide = ((w - GAP * (cols - 1) as f32) / cols as f32).floor();
    let mut left = if app.whole { usize::MAX } else { FIRST };
    let total: usize = groups.iter().map(|g| g.1.len()).sum();
    let mut out = Vec::new();
    for (name, items) in groups {
        if left == 0 {
            break;
        }
        let shown = &items[..items.len().min(left)];
        left -= shown.len();
        out.push(text(name.clone()).key(format!("g-{name}")).font(theme::small_b()).color(l.t.mut_).truncate().mt(20.0).mb(8.0));
        if app.stuff.lines {
            out.extend(shown.iter().map(|it| line(app, it, l)));
            continue;
        }
        for (i, r) in shown.chunks(cols).enumerate() {
            out.push(row().key(format!("r-{name}-{i}")).gap(GAP).mb(20.0).children(r.iter().map(|it| tile(app, it, wide, l))));
        }
    }
    if !app.whole && total > FIRST {
        let more = format!("Show the other {}", total - FIRST);
        out.push(button("stuff-more", &more, false, l).self_start().on_press(|s: &mut App| s.whole = true));
    }
    out
}

fn with_menu(e: El, id: &str) -> El {
    let id = id.to_owned();
    e.on_secondary_press(move |s: &mut App, at: rune::PointerPress, tx: &mut rune::Tx| open_menu(s, &id, at, tx))
}

fn open_menu(app: &App, id: &str, at: impl Into<rune::PopupAnchor>, tx: &mut rune::Tx) {
    let Some(m) = app.thing_menu(id) else { return };
    let id = id.to_owned();
    tx.popup_menu(m, at, move |s: &mut App, picked, tx| {
        if let Some(what) = picked {
            s.thing_does(&id, what, tx);
        }
    });
}

/// Its name, what it is, and what you'd want to know before opening it.
fn under(app: &App, it: &Value) -> String {
    let mut says = facts(it);
    if has(it, "published") {
        says = format!("{says}, {}", if behind(it) { "public, an older version" } else { "public" });
    }
    if !app.stuff.by_task
        && let Some(t) = it.pointer("/from/title").and_then(Value::as_str).filter(|t| !t.is_empty())
    {
        return format!("{says}. From {t}");
    }
    says
}

fn tile(app: &App, it: &Value, w: f32, l: &Look) -> El {
    let id = s(it, "id").to_owned();
    let (go, own) = (id.clone(), id.clone());
    let menu = format!("thing-m-{id}");
    let at = menu.clone();
    let title = s(it, "title");
    let h = (w * 0.64).round();
    let face = el().w(w).h(h).radius(theme::round(8.0)).clip_rounded(8.0).fill(l.t.up).child(picture(app, it, w, h, l)).a11y_hidden();
    let side = if l.finger { 44.0 } else { 34.0 };
    // on a phone it's always there, so it stands beside the name and not over the picture
    let at_y = if l.phone { h + 1.0 } else { 6.0 };
    let over = if l.phone { rune::Color::TRANSPARENT } else { l.t.bg };
    let more = el()
        .absolute(if l.phone { w - side + 8.0 } else { w - side - 6.0 }, at_y)
        .group_opacity(if l.finger { 1.0 } else { 0.0 }, 1.0)
        .child(
            icon_button(&menu, &icons::MORE, &format!("More for {title}"), l)
                .fill(over)
                .on_press(move |s: &mut App, tx: &mut rune::Tx| open_menu(s, &own, at.as_str(), tx)),
        );
    let name = row()
        .w_full()
        .pr(if l.phone { side - 8.0 } else { 0.0 })
        .gap(8.0)
        .center_y()
        .mt(8.0)
        .children(has(it, "running").then(|| super::mark(l.t.fin)))
        .child(text(title.to_owned()).font(theme::row_b()).color(l.t.ink).shrink().truncate())
        .children(has(it, "starred").then(|| ic(&icons::STAR, 14.0, l.t.mut_)));
    let open = col()
        .key(format!("thing-{id}"))
        .role("button")
        .label(format!("{title}, {}", under(app, it)))
        .focusable(true)
        .w(w)
        .child(face)
        .child(name)
        .child(text(under(app, it)).font(theme::small()).color(l.t.mut_).truncate().w_full())
        .on_press(move |s: &mut App| s.open_thing(&go));
    with_menu(el().hover_group(), &id).key(format!("tile-{id}")).w(w).child(open).child(more)
}

/// What it looks like: itself where it can be shown, else what it's called by.
/// A video as a picture from it, its length, and the sign that it plays.
fn still(app: &App, it: &Value, w: f32, h: f32) -> El {
    let url = app.link.address(&file_of(it));
    let p = app.films.get(&url).filter(|p| !crate::films::wrong(p));
    let sign =
        el().size(44.0, 44.0).radius(22.0).center().fill(rune::Color::BLACK.alpha(0.6)).child(ic(&icons::PLAY, 20.0, rune::Color::WHITE));
    let long = p.and_then(rune::Player::duration).map(|d| {
        let say = text(crate::films::time(d)).font(theme::small().features("'tnum' 1")).color(rune::Color::WHITE);
        row()
            .absolute(0.0, h - 32.0)
            .w(w)
            .px(8.0)
            .justify_end()
            .child(row().h(24.0).px(6.0).center_y().radius(theme::round(6.0)).fill(rune::Color::BLACK.alpha(0.6)).child(say))
    });
    let mut face = el().key("still").size(w, h).center();
    if let Some(p) = p {
        face = face.video(p, SurfaceFit::Fill);
    }
    face.child(sign).children(long).on_visible(move |s: &mut App, on, _: &mut rune::Tx| s.still_film(&url, on))
}

fn picture(app: &App, it: &Value, w: f32, h: f32, l: &Look) -> El {
    let kind = s(it, "kind");
    let shot = match kind {
        "image" => Some(file_of(it)),
        "app" if has(it, "cover") => Some(cover_of(it)),
        _ => None,
    };
    if kind == "video" {
        return still(app, it, w, h);
    }
    if let Some(key) = shot {
        match app.pics.get(&key) {
            Some(Pic::Here(i)) if i.error().is_none() => {
                return el().size(w, h).child(el().size(w, h).pixels_fit(i.pixels(), SurfaceFit::Fill)).child(
                    // a white picture has an edge on a white page
                    el().absolute(0.0, 0.0).size(w, h).radius(theme::round(8.0)).border(1.0, l.t.line),
                );
            }
            Some(Pic::Here(_) | Pic::Gone(_)) => {}
            _ => {
                return el().key("pic").size(w, h).on_visible(move |s: &mut App, on, _: &mut rune::Tx| {
                    if on {
                        s.want_pic(&key);
                    }
                });
            }
        }
    }
    if texty(it) && kind != "app" {
        let open: String = s(it, "excerpt").lines().take(14).collect::<Vec<_>>().join("\n");
        let t = if kind == "code" {
            super::review::code(s(it, "name"), &open, l).font(theme::CODE)
        } else {
            text(plain(&open)).font(theme::small()).color(l.t.mut_).wrap_anywhere().w(w - 24.0)
        };
        return el().size(w, h).px(12.0).pt(12.0).child(t);
    }
    let mid = |x: El| el().size(w, h).center().px(16.0).child(x);
    match kind {
        "app" => mid(ic(&icons::APP, 34.0, l.t.mut_)),
        "link" => {
            mid(text(bare(s(it, "url")).to_owned()).font(theme::row()).color(l.t.mut_).wrap().max_lines(3).align(rune::Align::Center))
        }
        _ => {
            let e = ending(s(it, "name"));
            mid(text(if e.is_empty() { "File".to_owned() } else { e }).font(theme::head()).color(l.t.mut_))
        }
    }
}

/// A doc's opening without its marks.
fn plain(t: &str) -> String {
    let line = |x: &str| x.trim_start_matches(['#', '>', ' ']).replace("**", "").replace('`', "");
    t.lines().map(line).filter(|x| !x.trim().is_empty() && !x.starts_with("---")).collect::<Vec<_>>().join("\n")
}

fn icon_of(kind: &str) -> &'static rune::Icon {
    match kind {
        "app" => &icons::APP,
        "image" => &icons::PICTURE,
        "video" => &icons::PLAY,
        "code" => &icons::SHELL,
        "link" => &icons::GLOBE,
        _ => &icons::FILE,
    }
}

fn line(app: &App, it: &Value, l: &Look) -> El {
    let id = s(it, "id").to_owned();
    let (go, own, menu) = (id.clone(), id.clone(), format!("thing-m-{id}"));
    let at = menu.clone();
    let title = s(it, "title").to_owned();
    let when = super::ago(it.get("at").and_then(Value::as_i64).unwrap_or(0));
    with_menu(row().hover_group(), &id)
        .key(format!("tile-{id}"))
        .w_full()
        .px(12.0)
        .mx(-12.0)
        .py(8.0)
        .gap(12.0)
        .center_y()
        .radius(theme::round(8.0))
        .hover_fill(l.t.up)
        .child(ic(icon_of(s(it, "kind")), 17.0, l.t.mut_))
        .child(
            col()
                .key(format!("thing-{id}"))
                .role("button")
                .label(format!("{title}, {}", under(app, it)))
                .focusable(true)
                .grow(1.0)
                .min_w(0.0)
                .child(
                    row()
                        .gap(8.0)
                        .center_y()
                        .child(text(title.clone()).font(theme::row_b()).color(l.t.ink).shrink().truncate())
                        .children(has(it, "starred").then(|| ic(&icons::STAR, 14.0, l.t.mut_))),
                )
                .child(text(under(app, it)).font(theme::row()).color(l.t.mut_).truncate())
                .on_press(move |s: &mut App| s.open_thing(&go)),
        )
        .child(text(when).font(theme::small()).color(l.t.mut_))
        .child(
            el().group_opacity(if l.finger { 1.0 } else { 0.0 }, 1.0).child(
                icon_button(&menu, &icons::MORE, &format!("More for {title}"), l)
                    .on_press(move |s: &mut App, tx: &mut rune::Tx| open_menu(s, &own, at.as_str(), tx)),
            ),
        )
}

fn empty(l: &Look) -> El {
    col()
        .key("stuff-none")
        .w_full()
        .max_w(520.0)
        .gap(12.0)
        .pt(12.0)
        .child(words("a", "Keep what your agents make.", theme::strong(), l.t.ink))
        .child(words(
            "b",
            "Tell an agent \u{201c}save that to my stuff\u{201d} and the picture, doc or code from its answer stays here. Agents can build you small apps too, that open right in this window.",
            theme::body(),
            l.t.mut_,
        ))
        .child(words("c", "Drop files on this page to keep them, and type @ in any prompt to hand one to an agent.", theme::body(), l.t.mut_))
        .child(row().mt(6.0).child(button("stuff-make", "Make an app", true, l).on_press(|s: &mut App, tx: &mut rune::Tx| s.make_app(tx))))
}

/// An app with the window to itself.
pub fn app(app: &App, id: &str, l: &Look) -> El {
    let it = app.thing(id);
    let title = it.map_or("", |x| s(x, "title"));
    let own = id.to_owned();
    let mut tools: Vec<El> = Vec::new();
    if let Some(it) = it.filter(|x| waits(x)) {
        let it = it.clone();
        tools.push(button("app-allow", "Allow\u{2026}", false, l).on_press(move |s: &mut App| s.ask_allow(&it, false)));
    }
    tools.push(icon_button("app-reload", &icons::AGAIN, "Load it again", l).help("Load it again").on_press(App::reload_app));
    tools.push(
        icon_button("app-more", &icons::MORE, "More", l).on_press(move |s: &mut App, tx: &mut rune::Tx| open_menu(s, &own, "app-more", tx)),
    );
    tools.push(icon_button("app-close", &icons::X, "Close", l).on_press(|s: &mut App| s.go(Page::Stuff)));
    let body = match app.pane.as_ref().filter(|p| p.id == id) {
        Some(p) => run(p, l),
        None => el(),
    };
    col().w_full().h_full().child(header(Some(title), None, tools, l)).child(body)
}

/// It asks for more than you allowed, or changed since.
#[must_use]
pub fn waits(it: &Value) -> bool {
    let n = |k: &str| it.get(k).and_then(Value::as_array).map_or(0, Vec::len);
    has(it, "changed") || n("uses") > n("allowed")
}

/// The app itself, or what stands in its way.
pub fn run(p: &Pane, l: &Look) -> El {
    let say = |t: &str| {
        col().key("app-say").grow(1.0).w_full().center().px(32.0).child(text(t.to_owned()).font(theme::body()).color(l.t.mut_).wrap())
    };
    if !p.wrong.is_empty() {
        return say(&p.wrong).child(button("app-again", "Try again", false, l).mt(12.0).on_press(App::reload_app));
    }
    match &p.web {
        Some(w) => el().key("app-page").grow(1.0).min_h(0.0).w_full().native_view(&w.slot).on_layout(|s: &mut App, _: [f32; 4]| {
            if let Some(w) = &s.waker {
                w();
            }
        }),
        None if p.url.is_empty() => say("Starting it"),
        None => say("It opens in your browser.").child(button("app-tab", "Open it", true, l).mt(12.0).on_press(App::app_tab)),
    }
}

/// A doc or some code, whole.
pub fn reader(app: &App, l: &Look) -> El {
    let close = |s: &mut App| (s.card, s.stuff.reading) = (None, None);
    let Some((id, got)) = &app.stuff.reading else { return el() };
    let Some(it) = app.thing(id) else {
        return super::desk::card("It's gone", 560.0, super::desk::quiet("It isn't in My Stuff any more.", l), close, l);
    };
    let body = match got {
        None => super::desk::quiet("One moment", l),
        Some(Err(e)) => super::desk::quiet(e, l),
        Some(Ok(t)) if s(it, "kind") == "code" || !matches!(ending(s(it, "name")).as_str(), "MD" | "MARKDOWN" | "") => {
            super::review::code(s(it, "name"), t, l).selectable(true).wrap().w_full()
        }
        Some(Ok(t)) => super::task::prose("reader", t, false, l).mt(0.0),
    };
    let does = |key: &'static str, name: &str, what: &'static str| {
        let id = id.clone();
        super::desk::act(key, name, l).on_press(move |s: &mut App, tx: &mut rune::Tx| {
            if what != "copy" {
                (s.card, s.stuff.reading) = (None, None);
            }
            s.thing_does(&id, what, tx);
        })
    };
    let foot = row()
        .w_full()
        .gap(4.0)
        .mt(16.0)
        .ml(-8.0)
        .child(does("read-copy", "Copy its text", "copy"))
        .child(does("read-use", "Use in a new task", "use"))
        .child(does("read-edit", "Edit details", "edit"));
    let body = super::tall("reader-tall", (l.height - 260.0).max(160.0), body);
    super::desk::card(s(it, "title"), 780.0, col().w_full().child(body).child(foot), close, l)
}

/// Say what an app should do, or take one that's ready.
pub fn make(app: &App, l: &Look) -> El {
    let field = text_input(&app.stuff_ask, theme::body())
        .key("make-words")
        .label("What should it do?")
        .placeholder("My open pull requests by project, oldest first", l.t.mut_)
        .color(l.t.ink)
        .w_full()
        .min_h(66.0)
        .on_edit(|s: &mut App| &mut s.stuff_ask);
    let mut c = col()
        .w_full()
        .gap(12.0)
        .child(words(
            "make-note",
            "Say what it should show or do. An agent writes it, and it opens here. It sees nothing of your wisp until you allow it.",
            theme::row(),
            l.t.mut_,
        ))
        .child(el().w_full().px(12.0).py(12.0).radius(theme::round(8.0)).fill(l.t.up).child(super::tall("make-tall", 200.0, field)))
        .child(row().w_full().justify_end().child(button("make-go", "Make it", true, l).on_press(App::make_it)));
    let list = app.got("starters").get("starters").and_then(Value::as_array);
    if let Some(all) = list.filter(|a| !a.is_empty()) {
        c = c.child(text("Or start from one of these").font(theme::small_b()).color(l.t.mut_).mt(6.0));
        for x in all {
            let (id, there) = (s(x, "id").to_owned(), has(x, "added"));
            let b = button(&format!("starter-{id}"), if there { "Open" } else { "Add" }, false, l)
                .on_press(move |s: &mut App| s.add_starter(&id));
            c = c.child(
                super::desk::line(s(x, "id"), Some(ic(&icons::APP, 20.0, l.t.mut_)), s(x, "name"), s(x, "description"), vec![b], l)
                    .mx(0.0)
                    .px(0.0),
            );
        }
    }
    super::desk::card("Make an app", 560.0, c, |s: &mut App| s.card = None, l)
}

/// The kinds' own words, for who looks one up.
#[must_use]
pub fn kind_name(id: &str) -> &'static str {
    KINDS.iter().find(|k| k.0 == id).map_or("File", |k| k.2)
}
