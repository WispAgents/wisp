//! A call (ADR-0242): the whole page, or one line over the box. What it says is what you read; one line moves with
//! whoever speaks.

use rune::{El, canvas_live, col, el, row, text};
use serde_json::Value;
use wisp_call_api::{Given, Helper, HelperState, Layout};

use super::{Look, button, ic, icon_button};
use crate::call::{Call, Place};
use crate::icons;
use crate::state::{App, Turn};
use crate::theme;

/// The button beside Dictate, once calls are on. With a call going on elsewhere it asks which one you want.
pub fn press(app: &App, l: &Look) -> Option<El> {
    let on = app.calls() && app.on_call().is_none();
    on.then(|| icon_button("call", &icons::CALL, "Call", l).on_press(App::ring))
}

/// End, red: the one thing here that can't be taken back.
fn end_it(key: &str, h: f32, l: &Look) -> El {
    let r = row().key(key.to_owned()).role("button").label("End the call").focusable(true).h(h).px(h * 0.45).center_y().justify_center();
    r.radius(h / 2.0).shrink_by(0.0).fill(l.t.bad).child(text("End").font(theme::row_b()).color(l.t.bg).nowrap()).on_press(App::hang_up)
}

fn mute(c: &Call, size: f32, l: &Look) -> El {
    let (i, name) = if c.muted { (&icons::MIC_OFF, "Unmute") } else { (&icons::MIC, "Mute") };
    let (fill, ink) = if c.muted { (l.t.ink, l.t.bg) } else { (l.t.up, l.t.mut_) };
    let b = row().key("mute").role("button").label(name).help(name).focusable(true).size(size, size).radius(size / 2.0);
    b.shrink_by(0.0).center_y().justify_center().fill(fill).child(ic(i, 18.0, ink)).on_press(App::mute_call)
}

/// A file or a picture for the call, picked: what a hand on a phone has in place of dropping it.
fn add(size: f32, l: &Look) -> El {
    let help = if l.finger { "Add a file or a picture" } else { "Add files. You can drop or paste them too" };
    let b = row().key("call-add").role("button").label("Add files to the call").help(help).focusable(true).size(size, size);
    b.radius(size / 2.0)
        .shrink_by(0.0)
        .center_y()
        .justify_center()
        .fill(l.t.up)
        .child(ic(&icons::CLIP, 18.0, l.t.mut_))
        .on_press(|_: &mut App, tx: &mut rune::Tx| super::prompt::pick_files(tx))
}

/// What's let go over it goes on the call, whatever the page under it is about.
fn takes(e: El) -> El {
    e.on_drop_file_handles(|s: &mut App, l: &[rune::FileHandle], _: &mut rune::Tx| {
        (s.dropping, s.drops_on_call) = (0, false);
        s.give_picked(l.to_vec());
    })
    .on_drop_hover(|s: &mut App, over: bool, tx: &mut rune::Tx| {
        s.dropping = if over { tx.drag_paths().map_or(1, <[_]>::len) } else { 0 };
        s.drops_on_call = over;
    })
}

/// What you put on the call, by the name its agent knows it by, and what's still on its way.
fn yours(app: &App, c: &Call, l: &Look) -> Option<El> {
    if c.files.is_empty() && c.adding.is_empty() {
        return None;
    }
    let chip = |key: String, mark: El, name: &str| {
        let r = row().key(key).h(40.0).pl(4.0).pr(12.0).gap(8.0).center_y().radius(theme::round(8.0)).fill(l.t.hov).max_w_full();
        let name = text(name.to_owned()).font(theme::row()).color(l.t.ink).max_w(220.0).truncate();
        r.child(el().size(32.0, 32.0).center().shrink_by(0.0).child(mark)).child(name.shrink().min_w(0.0))
    };
    let one = |f: &Given| {
        let mark = if f.mime.starts_with("image/") {
            super::pics::mark(app, &format!("/api/uploads/{}", f.id), &f.name, 32.0, l)
        } else {
            ic(&icons::CLIP, 14.0, l.t.mut_)
        };
        chip(format!("given-{}", f.id), mark, &f.name)
    };
    let coming =
        c.adding.iter().map(|f| chip(format!("adding-{}", f.n), super::at_work(12.0, l), &f.name).label(format!("Adding {}", f.name)));
    let r = row().key("yours").role("group").label("What you put on the call").w_full().shrink_by(0.0).gap(8.0).flex_wrap();
    Some(r.children(c.files.iter().map(one)).children(coming))
}

/// The line that moves. It says nothing a reader can't see in words.
fn wave(c: &Call, h: f32, l: &Look) -> El {
    c.wave.wear([l.t.mut_.alpha(0.5), l.t.ink, l.t.run]);
    canvas_live(&c.wave.shape).key("wave").h(h)
}

fn stands(c: &Call, l: &Look) -> El {
    let ink = if c.needs().is_some() && !c.muted && !c.lost { l.t.ask } else { l.t.ink };
    text(c.stands()).key("stands").font(theme::row()).color(ink).nowrap()
}

fn time(c: &Call, l: &Look) -> El {
    text(c.time()).font(theme::small()).color(l.t.mut_).nowrap().shrink_by(0.0)
}

/// Who it's with, or the task it's in.
fn name(app: &App, c: &Call) -> String {
    let who = app.member(&c.member).map(|m| wisp_view::model::s(m, "name"));
    let title = who.or_else(|| app.task(&c.key).map(|t| wisp_view::model::s(t, "title"))).unwrap_or("Call");
    // the list says so of a call's own task; here everything does
    title.strip_prefix("Call: ").unwrap_or(title).to_owned()
}

/// Those at work for the call that aren't on its screen already.
fn jobs<'a>(app: &'a App, c: &'a Call, l: &'a Look) -> impl Iterator<Item = El> + 'a {
    let put = |id: &str| c.screen.iter().any(|b| wisp_view::model::s(b, "type") == "task" && wisp_view::model::s(b, "id") == id);
    c.helpers.iter().filter(move |h| !put(&h.id)).map(move |h| job(app, h, l))
}

/// What's kept of a call on its task's row, once it is one: how many seconds it was.
pub fn was(t: &Value) -> Option<Option<u64>> {
    t.get("call").filter(|c| c.is_object()).map(|c| c.get("seconds").and_then(Value::as_u64))
}

fn lasted(secs: u64) -> String {
    match secs {
        0..60 => format!("{secs} s"),
        60..3_600 => format!("{} min", (secs + 30) / 60),
        _ => format!("{} h {} min", secs / 3_600, secs / 60 % 60),
    }
}

/// What a call left in a conversation, by when.
enum Bit<'a> {
    /// a message of a call that's read here, and whether it's the last there is
    Said(&'a str, &'a Turn, bool),
    /// a call that isn't read here until you ask, and how long it was
    Call(&'a String, u64),
}

/// What was said on calls after this turn began and before the next, and the calls kept as one line.
fn between<'a>(app: &'a App, id: &str, turn: &Turn) -> Vec<(i64, Bit<'a>)> {
    let turns = app.turns_of(id);
    let next = turns.iter().find(|t| t.idx > turn.idx).map_or(i64::MAX, |t| t.by.at);
    // one that began the task was made before its first turn, and has only that turn to stand under
    let from = if turn.idx == 0 { 0 } else { turn.by.at };
    let mut all = Vec::new();
    for k in app.sides.get(id).into_iter().flatten() {
        let Some(t) = app.task(k).filter(|t| was(t).is_some()) else { continue };
        if let Some(b) = app.talks.get(k) {
            let last = b.turns.len().saturating_sub(1);
            all.extend(b.turns.iter().enumerate().map(|(i, x)| (x.by.at, Bit::Said(k, x, i == last))));
        } else if let Some(Some(secs)) = was(t) {
            all.push((wisp_view::model::created(t), Bit::Call(k, secs)));
        }
    }
    all.retain(|x| x.0 >= from && x.0 < next);
    all.sort_by_key(|x| x.0);
    all
}

/// The calls in this place of the conversation: what was said goes on in it, an old one is a line that opens.
pub fn after(app: &App, id: &str, turn: &Turn, l: &Look) -> Vec<El> {
    let one = |(at, bit): (i64, Bit)| match bit {
        Bit::Said(k, x, last) => {
            let c = col().key(format!("said-{}", x.id)).w_full().child(super::task::turn_view(app, k, x, last, l));
            // over: how long it was, once, under its last words
            let secs = app.task(k).filter(|_| last).and_then(was).flatten();
            c.children(secs.map(|n| {
                let r = row().key("over").mt(12.0).gap(8.0).center_y().child(ic(&icons::CALL, 14.0, l.t.mut_));
                r.child(text(format!("Call ended, {}", lasted(n))).font(theme::small()).color(l.t.mut_).nowrap())
            }))
        }
        Bit::Call(k, secs) => {
            let says = format!("Call, {}", lasted(secs));
            let when = crate::clock::said(at, crate::state::now_ms());
            let of = k.clone();
            row()
                .key(format!("call-{k}"))
                .role("button")
                .label(format!("{says}, {when}. Read it"))
                .focusable(true)
                .self_start()
                .h(l.tall(32.0))
                .mt(12.0)
                .ml(-8.0)
                .px(8.0)
                .gap(8.0)
                .center_y()
                .radius(theme::round(8.0))
                .hover_fill(l.t.hov)
                .child(ic(&icons::CALL, 14.0, l.t.mut_))
                .child(text(says).font(theme::row()).color(l.t.ink).nowrap())
                .child(text(when).font(theme::small()).color(l.t.mut_).nowrap())
                .on_press(move |s: &mut App| s.read_call(&of))
        }
    };
    between(app, id, turn).into_iter().map(one).collect()
}

/// What a helper asks, with its answers: said on the call, pressed here.
fn asks(h: &Helper, l: &Look) -> Option<El> {
    let q = h.ask.as_ref()?;
    let last = q.options.len().saturating_sub(1);
    let one = |(i, o): (usize, &String)| {
        let (id, o) = (h.id.clone(), o.clone());
        // Allow is the answer it waits for; a question's own are all alike
        let main = o.eq_ignore_ascii_case("allow");
        let b = button(&format!("say-{i}"), &o, main, l).on_press(move |s: &mut App| s.answer_helper(&id, &o));
        if l.phone && last > 0 { b.grow(1.0) } else { b }
    };
    let open = h.id.clone();
    let see = button("see", "Open its task", false, l).on_press(move |s: &mut App| s.go(crate::state::Page::Task(open.clone())));
    let r = row().w_full().gap(8.0).children(q.options.iter().enumerate().map(one)).children(q.options.is_empty().then_some(see));
    let words = text(super::home::unmarked(&q.question)).font(theme::body()).color(l.t.ink).max_lines(4);
    Some(col().key("asks").w_full().gap(8.0).child(words).child(r))
}

/// One of your tasks, as it stands this moment: its name and state, and under them what it does, asks or ended with.
fn task(app: &App, i: usize, id: &str, note: &str, l: &Look) -> El {
    let Some(t) = app.task(id) else { return super::words("gone", "This task isn't here any more", theme::row(), l.t.mut_) };
    let (is, title) = (super::stands(t), wisp_view::model::s(t, "title"));
    let ink = match is {
        "working" => l.t.run,
        "needs you" => l.t.ask,
        "failed" => l.t.bad,
        "finished" => l.t.fin,
        _ => l.t.mut_,
    };
    // while it works or asks, that is the news, whatever was worth saying when it was put here
    let live = super::home::first_line(wisp_view::model::s(t, "live"));
    let under = match is {
        "needs you" => super::home::asks(t),
        "working" if !live.is_empty() => live,
        _ if !note.is_empty() => note.to_owned(),
        _ => super::home::first_line(wisp_view::model::s(t, "preview")),
    };
    let under = app.plainly(&under);
    let of = id.to_owned();
    let top = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(text(title.to_owned()).font(theme::row_b()).color(l.t.ink).truncate().shrink().min_w(0.0))
        .child(text(crate::settings::capital(is)).font(theme::row()).color(ink).nowrap().shrink_by(0.0))
        .child(el().grow(1.0))
        .child(super::when(t, l).shrink_by(0.0));
    let words = col().grow(1.0).min_w(0.0).gap(2.0).child(top);
    let words = words.children((!under.is_empty()).then(|| text(under.clone()).font(theme::row()).color(l.t.mut_).max_lines(2)));
    row()
        .key(format!("put-{i}"))
        .role("button")
        .label(format!("Open {}. {under}", super::aloud(t, title)))
        .focusable(true)
        .w_full()
        .py(6.0)
        .gap(8.0)
        .items_start()
        .child(super::dot(t, l).mt(2.0))
        .child(words)
        .on_press(move |s: &mut App| s.go(crate::state::Page::Task(of.clone())))
}

/// What the agent put here, drawn as the helpers are: what opens is a line, the rest as an answer has it.
fn put(app: &App, c: &Call, i: usize, b: &Value, l: &Look) -> El {
    let word = |k: &str| wisp_view::model::s(b, k);
    let line = |mark: El, name: &str, under: &str| {
        let r = row().key(format!("put-{i}")).role("button").label(format!("Open {name}")).focusable(true).w_full().min_h(l.tall(32.0));
        r.gap(8.0)
            .center_y()
            .child(el().w(16.0).shrink_by(0.0).child(mark))
            .child(text(name.to_owned()).font(theme::row_b()).color(l.t.ink).truncate().shrink().min_w(0.0))
            .child(text(under.to_owned()).font(theme::row()).color(l.t.mut_).truncate().shrink_by(4.0).min_w(0.0))
    };
    match word("type") {
        "link" => {
            let url = word("url").to_owned();
            let site = url.split_once("://").map_or("", |x| x.1).split(['/', '?', '#']).next().unwrap_or_default();
            let under = if word("note").is_empty() { site.trim_start_matches("www.") } else { word("note") };
            line(ic(&icons::GLOBE, 14.0, l.t.mut_), word("title"), under)
                .on_press(move |s: &mut App, tx: &mut rune::Tx| s.follow_url(&url, tx))
        }
        "task" => task(app, i, word("id"), word("note"), l),
        _ => super::blocks::view(app, &c.task, b, i, false, l).mt(0.0),
    }
}

/// What's on the call that isn't before you, by its name.
fn unseen(c: &Call) -> Option<String> {
    let b = c.screen.first().filter(|_| !c.seen)?;
    let named = ["title", "caption", "note"].into_iter().map(|k| wisp_view::model::s(b, k)).find(|x| !x.is_empty());
    let said = named.unwrap_or("Something to look at");
    let more = c.screen.len() - 1;
    Some(if more > 0 { format!("{said} and {more} more") } else { said.to_owned() })
}

/// One at work, or done.
fn job(app: &App, h: &Helper, l: &Look) -> El {
    let mark = match h.state {
        HelperState::Working => super::at_work(12.0, l),
        HelperState::Needs => super::mark(l.t.ask),
        HelperState::Done => ic(&icons::CHECK, 14.0, l.t.fin),
        HelperState::Stopped => ic(&icons::STOP, 14.0, l.t.mut_),
        HelperState::Failed => ic(&icons::X, 14.0, l.t.bad),
    };
    let (says, id) = (
        match h.state {
            // what it does right now, as the list has it
            HelperState::Working => app.task(&h.id).and_then(super::lines_said).unwrap_or_else(|| "Working".to_owned()),
            HelperState::Needs => "Waits for you".to_owned(),
            HelperState::Done => "Done".to_owned(),
            HelperState::Stopped => "Stopped".to_owned(),
            HelperState::Failed => "Didn't finish".to_owned(),
        },
        h.id.clone(),
    );
    let mut name = h.name.clone();
    if let Some(c) = name.get(..1).map(str::to_uppercase) {
        name.replace_range(..1, &c);
    }
    let r = row().key(format!("job-{id}")).role("button").label(format!("{name}, {says}. Open it")).focusable(true).w_full();
    r.h(l.tall(32.0))
        .gap(8.0)
        .center_y()
        .child(el().w(16.0).shrink_by(0.0).child(mark))
        .child(text(name).font(theme::row_b()).color(l.t.ink).nowrap().shrink_by(0.0).max_w(260.0).truncate())
        .child(text(says).font(theme::row()).color(l.t.mut_).truncate().shrink().min_w(0.0))
        .on_press(
            move |s: &mut App| {
                if s.call.as_ref().is_some_and(|c| c.key == id) { s.fold_call() } else { s.go(crate::state::Page::Task(id.clone())) }
            },
        )
}

/// The whole page.
pub fn view(app: &App, c: &Call, l: &Look) -> El {
    let title = name(app, c);
    let fold = row()
        .key("fold-call")
        .role("button")
        .label("Minimize the call")
        .focusable(true)
        .h(l.tall(32.0))
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .hover_fill(l.t.hov)
        .child(ic(&icons::SHRINK, 16.0, l.t.mut_))
        .child(text("Minimize").font(theme::row()).color(l.t.mut_).nowrap())
        .on_press(App::fold_call);
    let head = super::header(Some(&title), None, vec![fold], l);
    let (yours, mine) = (c.yours.0.trim(), c.yours.1);
    let says = c.says();
    // your words are the big ones while you say them, then its answer is
    let (over, big, ink) = match () {
        () if mine && !yours.is_empty() => (String::new(), yours.to_owned(), l.t.mut_),
        () if !says.is_empty() => (yours.to_owned(), says, l.t.ink),
        () => (String::new(), yours.to_owned(), l.t.mut_),
    };
    let how = stand(c, l);
    let size = match how {
        Stand::Full => 18.0,
        Stand::Sheet => 22.0,
        _ if l.phone => 25.0,
        _ => 28.0,
    };
    let large = rune::TextStyle { size, ..theme::title() }.lh(size * 1.32);
    // under what has the page, they're its subtitles
    let at = if how == Stand::Full { rune::Align::Center } else { rune::Align::Start };
    let shown =
        col()
            .key("said")
            .w_full()
            .gap(if how == Stand::Full { 4.0 } else { 16.0 })
            // the words stand on the line: it stays where it is as they come and go
            .justify_end()
            .shrink()
            .min_h(0.0)
            .clip_rounded(0.0)
            .children((!over.is_empty()).then(|| {
                text(over).font(theme::body()).color(l.t.mut_).max_lines(if how == Stand::Full { 1 } else { 2 }).w_full().align(at)
            }))
            .child(super::words("saying", big, large, ink).align(at));
    let short = l.free() < 520.0;
    let foot = foot(c, short, l);
    let body = stage(app, c, how, shown, l);
    let page = col().key("on-call").role("group").label("Call").w_full().h_full().child(head);
    if how != Stand::Sheet {
        return page.child(body).child(foot);
    }
    // it goes on past the lower edge, so only its upper corners are round
    let round = 16.0;
    let sheet = col().w_full().flex_basis(0.0).grow(1.5).min_h(0.0).mb(-round).pb(round).radius(round).fill(l.t.up);
    let on = col().w_full().grow(1.0).min_h(0.0).px(20.0).pt(16.0).scroll(rune::ScrollSpec::default()).child(things(app, c, l));
    page.child(body).child(sheet.child(on).child(foot))
}

/// How the screen stands to the words, in the room there is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Stand {
    /// nothing is on it, or a line or two under the words
    Below,
    Side,
    /// as `Side`, where two don't fit beside each other
    Sheet,
    Full,
}

fn stand(c: &Call, l: &Look) -> Stand {
    match c.layout {
        _ if c.screen.is_empty() => Stand::Below,
        Layout::Below => Stand::Below,
        Layout::Full => Stand::Full,
        Layout::Side if !l.phone && l.width - l.side >= 720.0 => Stand::Side,
        Layout::Side => Stand::Sheet,
    }
}

/// What you put here and what the agent did, then who is at work for you. A thing that has the page stays first on it.
fn things(app: &App, c: &Call, l: &Look) -> El {
    let gap = if l.phone { 4.0 } else { 8.0 };
    let on = c.screen.iter().enumerate().map(|(i, b)| put(app, c, i, b, l));
    let (over, under) = if stand(c, l) == Stand::Full { (None, yours(app, c, l)) } else { (yours(app, c, l), None) };
    col().key("screen").w_full().shrink_by(0.0).gap(gap).children(over).children(on).children(under).children(jobs(app, c, l))
}

/// The words, the line that moves, and what's on the screen, as they stand to each other.
fn stage(app: &App, c: &Call, how: Stand, shown: El, l: &Look) -> El {
    let short = l.free() < 520.0;
    let side = if l.phone { 20.0 } else { 32.0 };
    let line = |y: f32| el().w_full().py(if short { 8.0 } else { y }).child(wave(c, 40.0, l).w_full());
    let asked = c.needs().and_then(|h| asks(h, l));
    let all = col().grow(1.0).w_full().min_h(0.0).items_center();
    let over = |grow: f32| col().w_full().flex_basis(0.0).grow(grow).min_h(0.0).scroll(rune::ScrollSpec::default());
    match how {
        Stand::Below => all.child(
            col()
                .grow(1.0)
                .w_full()
                .min_h(0.0)
                .max_w(780.0)
                .px(side)
                .child(col().w_full().flex_basis(0.0).grow(1.0).min_h(0.0).justify_end().child(shown))
                .child(line(20.0))
                // what's there to look at has the room, and the words keep theirs over the line
                .child(over(if c.screen.is_empty() { 1.0 } else { 1.8 }).gap(16.0).children(asked).child(things(app, c, l))),
        ),
        Stand::Sheet => all
            .flex_basis(0.0)
            .px(side)
            .child(col().w_full().grow(1.0).min_h(0.0).justify_end().child(shown).child(line(12.0)).children(asked.map(|a| a.pb(16.0)))),
        Stand::Full => {
            let wide = Look { col: 960.0, ..*l };
            all.child(
                col()
                    .grow(1.0)
                    .w_full()
                    .min_h(0.0)
                    .max_w(1024.0)
                    .px(side)
                    .child(over(1.0).child(el().grow(1.0)).child(things(app, c, &wide)).child(el().grow(1.0)))
                    .child(col().w_full().shrink_by(0.0).max_w(716.0).self_center().pt(12.0).child(shown).child(line(8.0)).children(asked)),
            )
        }
        Stand::Side => {
            // the panel's own room: a picture or a table in it is no wider
            let col_w = ((l.width - l.side).min(1240.0) - 2.0 * side - 32.0) * 0.54 - 40.0;
            let panel = col()
                .key("beside-words")
                .flex_basis(0.0)
                .grow(1.17)
                .min_w(0.0)
                .max_h_full()
                .px(20.0)
                .py(16.0)
                .radius(theme::round(12.0))
                .fill(l.t.up)
                .scroll(rune::ScrollSpec::default())
                .child(things(app, c, &Look { col: col_w.min(l.col), ..*l }));
            let words = col().flex_basis(0.0).grow(1.0).min_w(0.0).max_h_full().child(shown).child(line(20.0)).children(asked);
            all.child(row().grow(1.0).w_full().min_h(0.0).max_w(1240.0).px(side).pt(8.0).gap(32.0).center_y().child(words).child(panel))
        }
    }
}

/// Where it stands, and what ends it.
fn foot(c: &Call, short: bool, l: &Look) -> El {
    let on = stand(c, l) == Stand::Sheet;
    row()
        .key("call-bar")
        .w_full()
        .shrink_by(0.0)
        .justify_center()
        .center_y()
        .gap(if l.phone { 12.0 } else { 16.0 })
        .pt(8.0)
        .pb(if short { 12.0 } else { 32.0 } + if l.phone { l.bottom } else { 0.0 })
        .child(stands(c, l))
        .child(time(c, l))
        .child(if on { add(48.0, l).fill(l.t.bg) } else { add(48.0, l) })
        .child(if on && !c.muted { mute(c, 48.0, l).fill(l.t.bg) } else { mute(c, 48.0, l) })
        .child(end_it("end-call", 48.0, l))
}

/// The call on one line, over the box of the page it's in.
pub fn line(app: &App, l: &Look) -> Vec<El> {
    let Some(c) = app.on_call() else { return Vec::new() };
    let n = c.working();
    let room = l.width - l.side;
    let help = if n > 0 && room > 480.0 { format!(", {n} at work") } else { String::new() };
    let mut v = Vec::new();
    if let Some(a) = c.needs().and_then(|h| asks(h, l)) {
        v.push(a.px(8.0).pb(8.0));
    }
    let words = row().center_y().shrink_by(0.0).child(stands(c, l)).children(
        (!help.is_empty() && !c.muted && !c.lost && c.coming.is_none() && c.needs().is_none())
            .then(|| text(help).font(theme::row()).color(l.t.ink).nowrap()),
    );
    v.push(takes(
        row()
            .key("call-line")
            .role("group")
            .label("Call")
            .w_full()
            .h(l.tall(40.0))
            .px(4.0)
            .gap(8.0)
            .center_y()
            .child(icon_button("unfold-call", &icons::GROW, "Expand the call", l).on_press(App::unfold_call))
            .child(words)
            .child(wave(c, 28.0, l).grow(1.0).min_w(24.0))
            .child(time(c, l))
            .child(mute(c, l.tall(32.0), l).fill(if c.muted { l.t.ink } else { rune::Color::TRANSPARENT }))
            .child(end_it("end-line", 32.0, l)),
    ));
    v
}

/// The call, when you're on a page that isn't its own and its window isn't on the desktop.
fn elsewhere(app: &App) -> Option<&Call> {
    app.call.as_ref().filter(|_| app.on_call().is_none() && !app.call_afloat())
}

/// What it says of itself there: something new to look at, else where it stands.
fn news(c: &Call, l: &Look) -> El {
    if let Some((x, _)) = c.put.as_ref().filter(|x| crate::state::now_ms() - x.1 < 4000) {
        return text(x.clone()).key("stands").font(theme::row()).color(l.t.ink).truncate();
    }
    match unseen(c) {
        Some(x) if c.needs().is_none() && !c.lost => {
            text(format!("On your screen: {x}")).key("stands").font(theme::row()).color(l.t.ink).truncate()
        }
        _ => stands(c, l).truncate(),
    }
}

/// What a taller window has room for: what's said, large, then what's on the call.
fn more(app: &App, c: &Call, l: &Look) -> El {
    let says = c.says();
    let (big, ink) = if says.is_empty() { (c.yours.0.trim().to_owned(), l.t.mut_) } else { (says, l.t.ink) };
    let font = rune::TextStyle { size: 17.0, ..theme::title() }.lh(23.0);
    col()
        .key("call-more")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .gap(12.0)
        .py(4.0)
        .scroll(rune::ScrollSpec::default())
        .children((!big.is_empty()).then(|| super::words("saying", big, font, ink)))
        .children(c.needs().and_then(|h| asks(h, l)))
        .children(yours(app, c, l))
        .children(c.screen.iter().enumerate().map(|(i, b)| put(app, c, i, b, l)))
        .children(jobs(app, c, l))
}

/// What the call is about and how long it's been.
fn head(app: &App, c: &Call, l: &Look) -> El {
    row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(ic(&icons::CALL, 14.0, l.t.run))
        .child(text(name(app, c)).font(theme::row_b()).color(l.t.ink).truncate().grow(1.0).min_w(0.0))
        .child(time(c, l))
}

/// Where it stands, with Mute and End.
fn strip(c: &Call, l: &Look) -> El {
    row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(news(c, l).shrink().min_w(0.0))
        .child(wave(c, 28.0, l).grow(1.0).min_w(24.0))
        .child(mute(c, 32.0, l))
        .child(end_it("end-window", 32.0, l))
}

/// The same window on the desktop, over whatever app you're in: this fills one of the system's own (`afloat.rs`).
pub fn afloat(app: &App, cx: &mut rune::Cx<App>) -> El {
    cx.press_cursor(rune::Cursor::Pointer);
    // as large as in the app, unless this window has no room for that
    let (w, h) = cx.window_size();
    let k = app.drawn_at().min(w / Place::THIN).max(0.5);
    cx.zoom(k);
    let (w, h) = (w / k, h / k);
    app.afloat.size.set([w, h]);
    let t = app.worn[usize::from(app.dark.unwrap_or_else(|| cx.system_dark()))];
    let Some(c) = &app.call else { return el() };
    let l = &Look {
        t,
        phone: false,
        finger: crate::sys::finger(),
        rows: app.shape.rows,
        width: w,
        col: w - 24.0,
        side: 0.0,
        lead: 0.0,
        trail: 0.0,
        height: h,
        top: 0.0,
        clock: 0.0,
        bottom: 0.0,
    };
    let back = icon_button("back-to-call", &icons::GROW, "Back to the call", l).on_press(App::surface_call);
    let shut = icon_button("sink-call", &icons::X, "Hide this. The call goes on", l).on_press(App::sink_call_now);
    let edge = |key: &str, e: rune::ResizeEdge| el().key(key.to_owned()).window_resize(e);
    let all = col()
        .key("call-afloat")
        .role("group")
        .label(format!("On a call: {}", name(app, c)))
        .w_full()
        .h_full()
        .px(12.0)
        .py(8.0)
        .gap(4.0)
        .radius(12.0)
        .fill(if app.drops_on_call { t.hov } else { t.bg })
        .border(1.0, t.line)
        .instant_changes()
        .window_drag()
        .child(head(app, c, l).child(back).child(shut));
    // just tall enough for a helper's question, that's all it says: its answers have to be in sight
    let asked = c.needs().filter(|_| h <= crate::afloat::ASKS).and_then(|q| asks(q, l));
    let all = match asked {
        Some(q) => all.child(col().w_full().grow(1.0).min_h(0.0).py(4.0).scroll(rune::ScrollSpec::default()).child(q)),
        None if h > Place::LOW + 24.0 => all.child(more(app, c, l)),
        None => all.child(el().grow(1.0)),
    };
    takes(all.child(strip(c, l)))
        .child(edge("size-start", rune::ResizeEdge::West).absolute(0.0, 0.0).w(5.0).h_full())
        .child(edge("size-end", rune::ResizeEdge::East).absolute(w - 5.0, 0.0).w(5.0).h_full())
        .child(edge("size-low", rune::ResizeEdge::South).absolute(0.0, h - 5.0).w_full().h(5.0))
        .child(edge("size-low-start", rune::ResizeEdge::SouthWest).absolute(0.0, h - 12.0).size(12.0, 12.0))
        .child(edge("size-low-end", rune::ResizeEdge::SouthEast).absolute(w - 12.0, h - 12.0).size(12.0, 12.0))
}

/// Its own window over any other page, where you left it: what the call is about, and the way back to it. It's dragged by
/// any part of it, and grows from its sides and its lower corners.
pub fn window(app: &App, l: &Look) -> Option<El> {
    let c = elsewhere(app).filter(|_| !l.phone)?;
    let room = l.width - l.side;
    let (end, over) = (l.width - super::panel::taken(app, room, l) - 16.0, l.over() + super::BAR + 8.0);
    let at = app.call_at.within(end, over, [l.width, l.height]);
    let pull = move |held: [i8; 2]| {
        move |s: &mut App, d: &mut rune::Drag, _: &mut rune::Tx| {
            if d.phase == rune::Phase::Down {
                // from what you see, wherever it was dragged to past the edge; no height is told as none
                d.data_rect = [at.right, at.top, at.w, at.h.unwrap_or(0.0)];
            }
            let [right, top, w, h] = d.data_rect;
            let was = Place { right, top, w, h: (h > 0.0).then_some(h) };
            if d.dx.hypot(d.dy) >= 4.0 {
                s.call_at = Place::pulled(was, held, [d.dx, d.dy]);
            } else if d.phase == rune::Phase::Up && held == [0, 0] {
                s.back_to_call();
            }
        }
    };
    let out = app.can_lift().then(|| icon_button("lift-call", &icons::LIFT, "Keep it over your other apps", l).on_press(App::lift_call));
    let back = icon_button("back-to-call", &icons::GROW, "Back to the call", l).on_press(App::back_to_call);
    let (head, foot) = (head(app, c, l).children(out).child(back), strip(c, l));
    // a finger needs more to hold than a pointer
    let g = if l.finger { 20.0 } else { 9.0 };
    let side = |key: &str, held: [i8; 2], cursor: rune::Cursor| el().key(key.to_owned()).cursor(cursor).on_drag(pull(held));
    let h = at.h.unwrap_or(Place::LOW);
    let mut w = col()
        .key("call-window")
        .role("group")
        .label(format!("On a call: {}", name(app, c)))
        .w(at.w)
        .px(12.0)
        .py(8.0)
        .gap(4.0)
        .radius(theme::round(12.0))
        .fill(l.t.bg)
        .border(1.0, l.t.line)
        .shadow(12.0, 36.0, l.t.shade)
        .hit()
        .cursor(rune::Cursor::Default)
        .on_drag(pull([0, 0]))
        .child(head);
    w = if at.h.is_some() { w.h(h).child(more(app, c, l)) } else { w.children(c.needs().and_then(|h| asks(h, l))) };
    // what a helper asks makes the small one taller: these hang from its last line, wherever that is
    let (y, corner) = (8.0 - g / 2.0, g * 1.6);
    let low = row()
        .w_full()
        .h(0.0)
        .mt(-4.0)
        .child(side("pull-low", [0, 1], rune::Cursor::ResizeNs).absolute(-12.0, y).w(at.w).h(g))
        .child(side("pull-low-start", [-1, 1], rune::Cursor::ResizeNesw).absolute(-12.0 - g / 2.0, y + g - corner).size(corner, corner))
        .child(
            side("pull-low-end", [1, 1], rune::Cursor::ResizeNwse)
                .absolute(at.w - 12.0 + g / 2.0 - corner, y + g - corner)
                .size(corner, corner),
        );
    let w = w
        .child(foot)
        .child(side("pull-start", [-1, 0], rune::Cursor::ResizeEw).absolute(-g / 2.0, 0.0).w(g).h_full())
        .child(side("pull-end", [1, 0], rune::Cursor::ResizeEw).absolute(at.w - g / 2.0, 0.0).w(g).h_full())
        .child(low);
    Some(takes(w).absolute(end - at.right - at.w, over + at.top))
}

/// On a phone it's a bar over the page instead: it covers nothing.
pub fn bar(app: &App, l: &Look) -> Option<El> {
    let c = elsewhere(app).filter(|_| l.phone)?;
    let words = col()
        .key("back-to-call")
        .role("button")
        .label(format!("Back to the call: {}", name(app, c)))
        .focusable(true)
        .grow(1.0)
        .min_w(0.0)
        .child(text(name(app, c)).font(theme::row_b()).color(l.t.ink).truncate())
        .child(row().gap(8.0).center_y().child(news(c, l).shrink().min_w(0.0)).child(time(c, l)))
        .on_press(App::back_to_call);
    let line = row().w_full().gap(12.0).center_y().child(ic(&icons::CALL, 18.0, l.t.run)).child(words);
    let line = line.child(mute(c, 40.0, l).fill(if c.muted { l.t.ink } else { l.t.bg })).child(end_it("end-window", 40.0, l));
    let b = col().key("call-window").role("group").label("Call").w_full().px(16.0).py(8.0).gap(8.0).fill(l.t.up);
    Some(b.child(line).children(c.needs().and_then(|h| asks(h, l))))
}

/// A call while one goes on: the first ends only if you say so.
pub fn which(app: &App, card: El, l: &Look) -> El {
    let Some(c) = &app.call else { return card };
    let why = format!("“{}”, {}. Calling here ends it.", name(app, c), c.time());
    let all = [
        button("ask-no", "Cancel", false, l).on_press(|s: &mut App| s.ask = None),
        button("ask-back", "Back to that call", false, l).on_press(App::back_to_call),
        super::pressable("ask-yes", "End it and call here", true, l)
            .fill(l.t.bad)
            .child(text("End it and call here").font(theme::row_b()).color(l.t.bg).nowrap())
            .on_press(App::asked_yes),
    ];
    // under a thumb they stand one over the other, what you came for first
    let acts = if l.phone {
        col().w_full().gap(8.0).children(all.into_iter().rev().map(El::w_full))
    } else {
        row().w_full().justify_end().gap(8.0).children(all)
    };
    card.child(super::words("why", why, theme::row(), l.t.mut_)).child(acts)
}

/// On its task's row in the list: how long it's been, and End.
pub fn on_row(app: &App, id: &str, l: &Look) -> Option<El> {
    let c = app.call.as_ref().filter(|c| c.key == id)?;
    Some(
        row()
            .gap(4.0)
            .center_y()
            .shrink_by(0.0)
            .child(time(c, l).color(l.t.run))
            .child(icon_button("end-row", &icons::X, "End the call", l).size(l.tall(24.0), l.tall(24.0)).on_press(App::hang_up)),
    )
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::link::{Link, News};
    use crate::state::Page;

    fn row(e: &str, v: Value) -> wisp_protocol::Row {
        wisp_protocol::Row { e: e.to_owned(), id: v["id"].as_str().unwrap().to_owned(), v }
    }

    /// What was said on a call goes on in the conversation it was made from, by when; a call that was a task of its own is
    /// one line in the task it began.
    #[test]
    fn a_call_is_read_where_it_was_made() {
        let mut a = App::with(Link::offline());
        let side = json!({ "id": "c", "state": "done", "title": "Call", "createdAt": 30, "updatedAt": 30, "call": { "seconds": 70 },
            "parentId": "t", "sideOf": { "id": "t", "title": "T" } });
        let began = json!({ "id": "new", "state": "done", "title": "Call", "createdAt": 5, "call": { "seconds": 9, "task": "t" } });
        let t = json!({ "id": "t", "state": "review", "title": "T", "createdAt": 10, "updatedAt": 90 });
        a.hear(vec![News::Snapshot("list".to_owned(), [t, side, began].into_iter().map(|v| row("session", v)).collect())]);
        a.go(Page::Task("t".to_owned()));
        let turn = |id: &str, idx: i64, at: i64| {
            row("turn", json!({ "id": id, "idx": idx, "status": "done", "prompt": id, "answer": "x", "started_at": at }))
        };
        a.hear(vec![News::Snapshot("session:t".to_owned(), vec![turn("a", 0, 10), turn("b", 1, 50)])]);
        a.hear(vec![News::Snapshot("session:c".to_owned(), vec![turn("c0", 0, 30), turn("c1", 1, 60)])]);
        let one = |b: Bit| match b {
            Bit::Said(_, t, last) => format!("{} {last}", t.id),
            Bit::Call(k, n) => format!("{k} {n}"),
        };
        let of = |i: usize| between(&a, "t", &a.turns[i]).into_iter().map(|x| one(x.1)).collect::<Vec<_>>();
        assert_eq!((of(0), of(1)), (vec!["new 9".to_owned(), "c0 false".to_owned()], vec!["c1 true".to_owned()]));
        assert!(a.sides_of("t").is_empty(), "a call is no side discussion");
        assert_eq!([lasted(24), lasted(70), lasted(3_720)], ["24 s", "1 min", "1 h 2 min"]);
        a.go(Page::New);
        assert!(a.talks.is_empty());
    }
}
