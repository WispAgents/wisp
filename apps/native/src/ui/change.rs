//! The card of a change an agent made to wisp ([`crate::change`]): what it does in wisp's words, how the app would look
//! with it, and Try it and Keep it. And what plugins draw outside Settings: a page, and a task button's card.

use rune::{El, Icon, col, el, row, text};
use serde_json::Value;
use wisp_view::model::s;

use super::{Look, button, header, ic, icon_button, words};
use crate::icons;
use crate::scene::On;
use crate::state::App;
use crate::theme::{self, Theme};

fn mark(kind: &str) -> &'static Icon {
    match kind {
        "look" => &icons::SUN,
        "page" => &icons::APP,
        "button" => &icons::PLUS,
        "block" => &icons::STUFF,
        "reads" => &icons::SEARCH,
        "writes" => &icons::EDIT,
        "runs" => &icons::BOLT,
        _ => &icons::GEAR,
    }
}

pub fn card(app: &App, task: &str, b: &Value, c: El, l: &Look) -> El {
    let id = s(b, "plugin").to_owned();
    // its folder has one version, the newest: an earlier answer's card would say what a later one made
    let all = app.turns_of(task).iter().flat_map(|t| &t.blocks);
    if all.filter(|x| s(x, "type") == "change" && s(x, "plugin") == id).last().is_some_and(|x| !std::ptr::eq(x, b)) {
        return c.child(words("earlier", "Changed again below", theme::small(), l.t.mut_));
    }
    let (of, plugin) = (task.to_owned(), id.clone());
    let c = c.on_layout(move |a: &mut App, _: [f32; 4]| a.need_offer(&of, &plugin));
    let Some((_, Some(got))) = app.change.offers.get(&id) else {
        return c.child(words("wait", "Reading the change", theme::row(), l.t.mut_));
    };
    let tried = app.change.tried.as_ref().is_some_and(|t| s(t, "id") == id);
    let undo = |t: &str| {
        let t = t.to_owned();
        button("undo", "Undo", false, l).fill(l.t.hov).on_press(move |a: &mut App| a.try_change(&t, None))
    };
    let o = match got {
        Ok(o) => o,
        Err(e) => return broken(c, std::slice::from_ref(e), back(app, tried, app.wears(&id), task, &id, l), task, l),
    };
    let on = o.get("on").and_then(Value::as_bool) == Some(true);
    let list = |k: &str| o.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    let wrong: Vec<String> = list("problems").iter().filter_map(|p| p.as_str().map(str::to_owned)).collect();
    let does = list("does").into_iter().enumerate().map(|(n, d)| {
        row()
            .key(format!("does{n}"))
            .w_full()
            .gap(8.0)
            .items_start()
            .child(el().pt(2.0).shrink_by(0.0).child(ic(mark(s(&d, "kind")), 16.0, l.t.mut_)))
            .child(text(s(&d, "text").to_owned()).font(theme::row()).color(l.t.ink).wrap().grow(1.0).min_w(0.0))
    });
    let mut c = c
        .w_full()
        .padding(12.0)
        .gap(12.0)
        .radius(theme::round(12.0))
        .fill(l.t.up)
        .child(words("name", s(o, "name"), theme::head(), l.t.ink))
        .child(col().key("does").w_full().gap(8.0).children(does));
    if !wrong.is_empty() {
        let on = on || o.get("newer").and_then(Value::as_bool) == Some(true);
        return broken(c, &wrong, back(app, tried, on, task, &id, l), task, l);
    }
    // a page or a button is said better in words: only how it looks is worth a picture
    if list("does").iter().any(|d| s(d, "kind") == "look") {
        c = c.child(small(app, o, l));
    }
    let said = match (tried, on) {
        (true, _) => "Trying it, only here",
        (_, true) => "On, on all your devices",
        _ if o.get("newer").and_then(Value::as_bool) == Some(true) => "The one you kept is still on",
        _ => "",
    };
    let act = |key: &str, name: &str, main: bool| button(key, name, main, l);
    let (t1, p1, t2, p2, offer) = (task.to_owned(), id.clone(), task.to_owned(), id, o.clone());
    let t3 = task.to_owned();
    let keep = act("keep", "Keep it", true).on_press(move |a: &mut App| a.keep_change(&t1, &p1, true));
    let has = o.get("look").is_some_and(Value::is_object) || !list("ui").is_empty();
    let acts: Vec<El> = match (tried, on) {
        (true, _) => vec![undo(task), keep],
        (_, true) => vec![act("off", "Turn it off", false).fill(l.t.hov).on_press(move |a: &mut App| a.keep_change(&t2, &p2, false))],
        // what only shows in answers has nothing to try
        _ if !has => vec![keep],
        _ => vec![act("try", "Try it", false).fill(l.t.hov).on_press(move |a: &mut App| a.try_change(&t3, Some(offer.clone()))), keep],
    };
    let acts = acts.into_iter().map(|b| if app.change.busy { b.opacity(0.5) } else { b });
    let mut foot = row().key("foot").w_full().gap(8.0).center_y().wrap();
    foot = foot.child(text(said).font(theme::row()).color(l.t.ink).grow(1.0).min_w(0.0));
    c.child(foot.child(row().gap(8.0).shrink_by(0.0).children(acts)))
}

/// The app in small, with this change.
fn small(app: &App, o: &Value, l: &Look) -> El {
    let look = o.get("look").cloned().unwrap_or(Value::Null);
    // one that only has the other side is shown on it
    let has = |k: &str| look.get(k).is_some();
    let mut t = if has("dark") == has("light") { l.t } else { app.worn[usize::from(has("dark"))] };
    crate::worn::look(&mut t, &look);
    let shape = crate::worn::Shape::with(&app.shape, &look);
    let r = shape.corners / 8.0;
    let high = 14.0 + shape.rows * 0.4;
    let bar = |w: f32, c: rune::Color| el().w(w).h(4.0).radius(2.0).fill(c);
    let line = |w: f32, on: bool, t: &Theme| {
        let x = row().w_full().h(high).px(6.0).gap(6.0).center_y().radius(4.0 * r);
        let x = if on { x.fill(t.line) } else { x };
        x.child(el().size(6.0, 6.0).radius(3.0).fill(t.mut_)).child(bar(w, t.ink))
    };
    let places = 2 + crate::change::placed(&["crew", "automations", "stuff"], &shape.hide, &shape.order).len();
    let ui = |place: &str| o.get("ui").and_then(Value::as_array).into_iter().flatten().filter(|u| s(u, "place") == place).count();
    let list = (0..places + ui("shell.side")).map(|n| line([44.0, 36.0, 30.0, 52.0, 40.0][n % 5], false, &t));
    let tasks = (0..3).map(|n| line([56.0, 48.0, 60.0][n], n == 0, &t));
    // its gradients are there too, New task's under the page that stands for all of them
    let under = |on: &[On], round: f32| on.iter().find_map(|on| app.scenes.small(&look, *on, &t, round));
    let side = col()
        .w(112.0)
        .h_full()
        .px(6.0)
        .py(8.0)
        .fill(t.side)
        .children(under(&[On::Side], 0.0))
        .children(list)
        .child(el().h(8.0))
        .children(tasks);
    let mut top = row().w_full().h(16.0).center_y().child(bar(70.0, t.ink)).child(el().grow(1.0));
    for _ in 0..ui("shell.toolbar") {
        top = top.child(el().w(36.0).h(12.0).radius(4.0 * r).fill(t.up));
    }
    let bubble = row().h(20.0).px(8.0).center_y().radius(8.0 * r).fill(t.up).child(bar(90.0, t.ink));
    let send = el().size(12.0, 12.0).radius(6.0).fill(t.main);
    let b = &shape.prompt;
    let (thick, line_in) = b.line(&t);
    let (high, wide) = ((20.0 + b.pad * 0.5 + (b.least() - 24.0) * 0.3).min(60.0), b.width == crate::box_shape::Width::Narrow);
    let round = (b.round() * 0.5).min(12.0);
    let field = row().w_full().h(high).px(8.0).center_y().radius(round).fill(t.up).border(thick, line_in);
    let field = if wide { field.w_frac(0.7).self_center() } else { field };
    let dots = (0..ui("shell.box")).map(|_| el().ml(6.0).size(8.0, 8.0).radius(2.0).fill(t.mut_));
    let page = col()
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .px(12.0)
        .py(8.0)
        .gap(8.0)
        .children(under(&[On::Home, On::Page], 0.0))
        .child(top)
        .child(row().w_full().justify_end().child(bubble))
        .child(bar(130.0, t.ink))
        .child(bar(96.0, t.mut_))
        .child(el().grow(1.0))
        .child(field.children(under(&[On::Box], round)).child(bar(60.0, t.mut_)).children(dots).child(el().grow(1.0)).child(send));
    row()
        .key("small")
        .role("img")
        .label("How wisp looks with it")
        .w_full()
        .h(180.0)
        .radius(theme::round(8.0))
        .clip_rounded(theme::round(8.0))
        .fill(t.bg)
        .child(side)
        .child(page)
}

/// Said where a plugin's own code would run, where it can't: a phone or a Linux window that has no place for it.
pub fn elsewhere(l: &Look) -> El {
    words("no-code", ELSEWHERE, theme::body(), l.t.mut_)
}

pub const ELSEWHERE: &str = if cfg!(phone) {
    "This phone can't show it. It's on your computer, and in the browser."
} else {
    "This window can't show it. It's in the browser."
};

/// The sections plugins put on New task, over its lists or under them.
pub fn sections(app: &App, bottom: bool, l: &Look) -> Option<El> {
    if !crate::web::APPS {
        // once, by name, and out of the way
        let all: Vec<&str> = app.pieces_in("shell.home").map(|u| s(u, "title")).collect();
        let said = || words("no-code", format!("{}: {ELSEWHERE}", all.join(", ")), theme::small(), l.t.mut_).mt(24.0);
        return (bottom && !all.is_empty()).then(said);
    }
    let mut list = app.pieces.iter().filter(|p| p.place == "shell.home" && p.bottom == bottom).peekable();
    list.peek()?;
    let first = app.pieces.iter().find(|p| app.tried_piece(&p.id).is_some()).map(|p| p.id.as_str());
    let each = list.map(|p| {
        let c = col().key(format!("of-{}", p.id)).w_full().child(super::piece::view(app, p, l));
        c.children((first == Some(&p.id)).then(|| only_here(app, &p.id, l)).flatten())
    });
    Some(col().key(if bottom { "sections-under" } else { "sections-over" }).w_full().mt(16.0).gap(16.0).children(each))
}

/// A plugin's page.
pub fn page(app: &App, id: &str, l: &Look) -> El {
    let title = app.pieces_in("shell.side").find(|u| s(u, "id") == id).map(|u| s(u, "title").to_owned());
    let one = app.pieces.iter().find(|p| p.id == id).filter(|_| title.is_some());
    if let Some(p) = one.filter(|p| p.html.is_some()) {
        // its own from edge to edge
        let bar = only_here(app, id, l).map(|b| col().w_full().px(if l.phone { 16.0 } else { 24.0 }).pb(8.0).child(b));
        let c = col().w_full().h_full().child(header(None, None, Vec::new(), l)).children(bar);
        return c.child(super::piece::own(p, None, l)).pb(l.bottom);
    }
    let inner = match (&title, one) {
        (Some(_), Some(p)) => super::piece::view(app, p, l),
        (Some(_), None) if !crate::web::APPS => elsewhere(l),
        (Some(_), None) => super::desk::quiet("One moment", l),
        (None, _) => words("off", "The plugin that had this page is off", theme::body(), l.t.mut_),
    };
    let name = title.unwrap_or_else(|| "A page of a plugin".to_owned());
    let c = col().w_full().gap(12.0).child(words("line", name, theme::title(), l.t.ink)).children(only_here(app, id, l)).child(inner);
    col().w_full().h_full().child(header(None, None, Vec::new(), l)).child(super::column("piece", c, l))
}

/// Said on a page and a button's card that are only tried, with the way back.
fn only_here(app: &App, id: &str, l: &Look) -> Option<El> {
    let o = app.tried_piece(id)?;
    let (t1, t2, p) = (app.change.by.clone(), app.change.by.clone(), s(o, "id").to_owned());
    let undo = button("undo-here", "Undo", false, l).on_press(move |a: &mut App| a.try_change(&t1, None));
    let keep = button("keep-here", "Keep it", true, l).on_press(move |a: &mut App| a.keep_change(&t2, &p, true));
    let said = text("You're trying it, only here".to_owned()).font(theme::row()).color(l.t.mut_).grow(1.0).min_w(0.0);
    Some(
        row().key("only-here").w_full().gap(8.0).center_y().wrap().child(said).child(row().gap(8.0).shrink_by(0.0).child(undo).child(keep)),
    )
}

/// The way back from one that broke: undone here, or the one that's still on turned off.
fn back(app: &App, tried: bool, on: bool, task: &str, id: &str, l: &Look) -> Option<El> {
    let (of, plugin) = (task.to_owned(), id.to_owned());
    if tried {
        return Some(button("undo", "Undo", false, l).fill(l.t.hov).on_press(move |a: &mut App| a.try_change(&of, None)));
    }
    let off = || button("off", "Turn it off", false, l).fill(l.t.hov).on_press(move |a: &mut App| a.keep_change(&of, &plugin, false));
    on.then(off).map(|b| if app.change.busy { b.opacity(0.5) } else { b })
}

/// A change that can't be read or kept: its agent can be told, and one that's being tried is still undone here.
fn broken(c: El, wrong: &[String], undo: Option<El>, task: &str, l: &Look) -> El {
    let (of, list) = (task.to_owned(), wrong.to_vec());
    let fix = button("fix-change", "Ask for a fix", true, l).on_press(move |a: &mut App| a.fix_change(&of, &list));
    let acts = row().key("foot").w_full().gap(8.0).justify_end().wrap().children(undo).child(fix);
    c.w_full()
        .padding(12.0)
        .gap(12.0)
        .radius(theme::round(12.0))
        .fill(l.t.up)
        .child(words("wrong", "It isn't ready to keep yet", theme::body(), l.t.ink))
        .child(words("why", wrong.join("\n"), theme::small(), l.t.mut_).selectable(true))
        .child(acts)
}

/// The buttons plugins put on a task: by name where there's room, in its menu on a phone.
pub fn buttons(app: &App, task: &str, l: &Look) -> Vec<El> {
    // by name while the task's own title and controls keep their place; the others are in its menu
    #[allow(clippy::cast_precision_loss)] // letters on a button
    let wide = |u: &&Value| s(u, "title").chars().count() as f32 * 8.0 + 32.0;
    let mut left = if l.phone || app.panel.tab.is_some() { 0.0 } else { l.width - l.side - if l.finger { 360.0 } else { 260.0 } - 200.0 };
    let fits = app.pieces_in("shell.toolbar").take(3).take_while(|u| {
        left -= wide(u);
        left >= 0.0
    });
    let fits = fits.count();
    app.change.fits.set(fits);
    let one = |u: &Value| {
        let (id, of) = (s(u, "id").to_owned(), task.to_owned());
        let b = button(&format!("piece-{id}"), s(u, "title"), false, l).expanded(app.change.open.as_deref() == Some(&id));
        b.on_press(move |a: &mut App| a.press_piece(&id, &of))
    };
    app.pieces_in("shell.toolbar").take(fits).map(one).collect()
}

/// What the pressed button shows, under the task's header.
pub fn opened(app: &App, l: &Look) -> Option<El> {
    let id = app.change.open.as_deref()?;
    let title = app.pieces_in("shell.toolbar").find(|u| s(u, "id") == id).map(|u| s(u, "title"))?;
    let inner = app.pieces.iter().find(|p| p.id == id).map_or_else(|| elsewhere(l), |p| super::piece::view(app, p, l));
    let shut = icon_button("shut-piece", &icons::X, "Close", l).on_press(|a: &mut App| {
        a.change.open = None;
        a.pieces.clear();
    });
    let head = row().w_full().center_y().child(text(title.to_owned()).font(theme::row_b()).color(l.t.ink).grow(1.0).truncate()).child(shut);
    let room = l.width - l.side - 24.0;
    let c = col()
        .key("piece-card")
        .w(room.min(360.0))
        .max_h((l.height - l.top - super::BAR - 40.0).max(160.0))
        .px(12.0)
        .py(8.0)
        .radius(theme::round(12.0))
        .fill(l.t.bg)
        .border(1.0, l.t.line)
        .shadow(6.0, 24.0, l.t.shade)
        .child(head)
        .child(col().w_full().min_h(0.0).scroll(rune::ScrollSpec::default()).child(inner));
    Some(row().absolute(0.0, super::BAR + if l.phone { l.top } else { 0.0 } + 4.0).w_full().px(12.0).justify_end().child(c))
}

/// What can be asked, under the box's title.
pub fn ideas(l: &Look) -> El {
    col().key("ideas").w_full().mt(12.0).children(crate::change::IDEAS.iter().enumerate().map(|(n, i)| {
        row()
            .key(format!("idea{n}"))
            .role("button")
            .label(*i)
            .focusable(true)
            .w_full()
            .min_h(l.tall(32.0))
            .px(12.0)
            .mx(-12.0)
            .py(4.0)
            .center_y()
            .radius(theme::round(8.0))
            .my(1.0)
            .hover_fill(l.t.up)
            .child(text(*i).font(theme::row()).color(l.t.mut_).wrap().grow(1.0).min_w(0.0))
            .on_press(move |a: &mut App, tx: &mut rune::Tx| {
                a.write(i);
                tx.focus("prompt", false);
            })
    }))
}
