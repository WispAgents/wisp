//! A call (ADR-0242): the whole page, or one line over the box. What it says is what you read; one line moves with
//! whoever speaks.

use rune::{El, canvas_live, col, el, row, text};
use serde_json::Value;
use wisp_call_api::{Given, Helper, HelperState};

use super::{Look, button, ic, icon_button};
use crate::call::{Call, ON_CALL, Place};
use crate::icons;
use crate::state::{App, Turn};
use crate::theme;

/// The button beside Dictate, once calls are on. A call going on elsewhere goes on hold.
pub fn press(app: &App, l: &Look) -> Option<El> {
    let on = app.calls() && app.on_call().is_none();
    on.then(|| icon_button("call", &icons::CALL, "Call", l).on_press(App::ring))
}

/// Too narrow for all of a call's line as it is (a small phone, or large text): it stands closer.
fn tight(l: &Look) -> bool {
    l.width - l.side < 400.0
}

/// Hang up, red: the one thing here that can't be taken back.
fn end_it(c: &Call, key: &str, h: f32, l: &Look) -> El {
    let n = c.n;
    let r = row().key(key.to_owned()).role("button").label("Hang up").focusable(true).h(h).center_y().justify_center();
    let r = r.px(h * if tight(l) { 0.25 } else { 0.45 });
    r.radius(h / 2.0)
        .shrink_by(0.0)
        .fill(l.t.bad)
        .child(text("Hang up").font(theme::row_b()).color(l.t.bg).nowrap())
        .on_press(move |s: &mut App| s.hang_up_on(n))
}

/// What marks a call on hold; in the asking colour when it waits for your answer.
pub fn waits(c: &Call, l: &Look) -> El {
    ic(&icons::PAUSE, 14.0, if c.needs().is_some() { l.t.ask } else { l.t.mut_ })
}

/// Mute, or on hold what takes the call up again.
fn mute_or_resume(c: &Call, size: f32, l: &Look) -> El {
    if !c.held {
        return mute(c, size, l);
    }
    let n = c.n;
    let r = row().key("resume").role("button").label("Resume the call").focusable(true).h(size).radius(size / 2.0).shrink_by(0.0);
    let r = r.center().fill(l.t.ink).on_press(move |s: &mut App| s.pick_call(n));
    // large text on a phone leaves room for the mark alone
    if l.width - l.side < 250.0 {
        return r.w(size).child(ic(&icons::CALL, 16.0, l.t.bg));
    }
    r.px(12.0).child(text("Resume").font(theme::row_b()).color(l.t.bg).nowrap())
}

/// In a small window: how many are on hold, and a press goes to the next.
fn hop(app: &App, size: f32, l: &Look) -> Option<El> {
    let to = app.next_call()?;
    let (n, asks) = (to.n, to.needs().is_some());
    let says = format!("Switch to {}{}", name(app, to), if asks { ", which needs your answer" } else { "" });
    let r = row().key("next-call").role("button").label(says.clone()).help(says).focusable(true).h(size).px(8.0).gap(4.0).center_y();
    let r = r.shrink_by(0.0).radius(theme::round(8.0)).hover_fill(l.t.hov).child(waits(to, l));
    let ink = if asks { l.t.ask } else { l.t.mut_ };
    Some(r.child(text(app.on_hold.len().to_string()).font(theme::row()).color(ink).nowrap()).on_press(move |s: &mut App| s.pick_call(n)))
}

/// One of the calls, by its name: the one you're on, or one a press takes up.
fn tab(app: &App, c: &Call, l: &Look) -> El {
    let (n, title, asks) = (c.n, name(app, c), c.needs().is_some());
    // beside whom to call next, the one you're on is a press away too
    let on = !c.held && !app.picks_call();
    let (says, ink) = match () {
        () if asks && !on => ("Needs you".to_owned(), l.t.ask),
        () if !c.held => (c.time(), l.t.mut_),
        () => ("On hold".to_owned(), l.t.mut_),
    };
    let aloud = if on { format!("You're on {title}") } else { format!("Switch to {title}. {says}") };
    let r = row().key(format!("tab-{n}")).role("tab").label(aloud).checked(on).focusable(true).h(l.tall(32.0)).px(8.0).gap(8.0);
    let r = r.center_y().shrink().min_w(0.0).max_w(280.0).radius(theme::round(8.0));
    let mark = if c.held { waits(c, l) } else { ic(&icons::CALL, 14.0, l.t.run) };
    let (r, font) = if on {
        (r.fill(l.t.up), theme::row_b())
    } else {
        (r.hover_fill(l.t.hov).on_press(move |s: &mut App| s.switch_call(n)), theme::row())
    };
    r.child(mark)
        .child(text(title).font(font).color(l.t.ink).truncate().shrink().min_w(0.0))
        // on a phone the name needs the room, and the time is by Hang up
        .children((!on || !l.phone).then(|| text(says).font(theme::row()).color(ink).nowrap().shrink_by(0.0)))
}

/// The calls there are, in the order they began; those there's no room for are behind the last. Then one more: a press picks
/// whom to call, and it's a tab while you do.
pub fn tabs(app: &App, l: &Look) -> El {
    let (all, picks) = (app.calls_in_turn(), app.picks_call());
    let room = l.width - l.side - if l.phone { 204.0 } else { 414.0 } - if picks { 60.0 } else { 0.0 };
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a handful at most
    let fit = ((room / 170.0) as usize).max(1);
    let (mut held, over) = (0, all.len() > fit);
    let (shown, rest): (Vec<&Call>, Vec<&Call>) = all.into_iter().partition(|c| {
        held += usize::from(c.held);
        // a phone has room for whom to call and one press to the rest
        let behind = c.held && over && held >= fit;
        !(behind || picks && l.phone)
    });
    let more = (!rest.is_empty()).then(|| {
        let asks = rest.iter().any(|c| c.needs().is_some());
        let one = if let [one] = &rest[..] { Some(one.n) } else { None };
        let live = rest.iter().any(|c| !c.held);
        let says = if l.phone { rest.len().to_string() } else { format!("{} held", rest.len()) };
        let label = match &rest[..] {
            [one] => format!("Switch to {}", name(app, one)),
            all if live => format!("Your {} calls{}", all.len(), if asks { ", one needs your answer" } else { "" }),
            all => format!("{} more calls on hold{}", all.len(), if asks { ", one needs your answer" } else { "" }),
        };
        let (n, ink) = (rest.iter().map(|c| c.n).collect::<Vec<_>>(), if asks { l.t.ask } else { l.t.mut_ });
        let r = row().key("held-calls").role("button").label(label).focusable(true).h(l.tall(32.0)).px(8.0).gap(4.0).center_y();
        r.shrink_by(0.0)
            .radius(theme::round(8.0))
            .hover_fill(l.t.hov)
            .child(if live { ic(&icons::CALL, 14.0, if asks { ink } else { l.t.run }) } else { ic(&icons::PAUSE, 14.0, ink) })
            .child(text(says).font(theme::row()).color(ink).nowrap())
            .on_press(move |s: &mut App, tx: &mut rune::Tx| match one {
                Some(n) => s.switch_call(n),
                None => held_menu(s, &n, tx),
            })
    });
    // large text on a phone leaves room for your call's name or for this: Calls in the sidebar has it too
    let last = if picks { Some(picking(app, l)) } else { (l.width - l.side >= 300.0).then(|| plus(l)) };
    let r = row().key("call-tabs").role("tablist").label("Your calls").gap(4.0).center_y().shrink().min_w(0.0);
    r.children(shown.into_iter().map(|c| tab(app, c, l))).children(more).children(last)
}

fn plus(l: &Look) -> El {
    icon_button("call-new", &icons::PLUS, "New call", l).help("New call").shrink_by(0.0).on_press(App::new_call)
}

/// The tab of whom to call: put away, you're back on your call.
fn picking(app: &App, l: &Look) -> El {
    let r = row().key("call-new").role("tab").label("New call").checked(true).h(l.tall(32.0)).pl(8.0).gap(8.0).center_y().shrink_by(0.0);
    let live = app.call.as_ref().is_some_and(|c| !c.held);
    let shut = live.then(|| {
        let b = icon_button("shut-new", &icons::X, "Back to your call", l).size(l.tall(28.0), l.tall(28.0));
        b.on_press(App::open_calls)
    });
    let r = r.pr(if live { 2.0 } else { 12.0 }).radius(theme::round(8.0)).fill(l.t.up).child(ic(&icons::PLUS, 14.0, l.t.mut_));
    r.child(text("New call").font(theme::row_b()).color(l.t.ink).nowrap()).children(shut)
}

fn held_menu(app: &App, which: &[u64], tx: &mut rune::Tx) {
    let item = |c: &Call| {
        let stands = if c.needs().is_some() { "  (needs you)" } else { "" };
        rune::PopupItem::new(c.n.to_string(), format!("{}{stands}", crate::pins::cut(&name(app, c), 52)))
    };
    let all = app.calls_in_turn().into_iter().filter(|c| which.contains(&c.n));
    tx.popup_menu(all.fold(rune::PopupMenu::new(), |m, c| m.item(item(c))), "held-calls", |s: &mut App, picked, _| {
        if let Some(n) = picked.and_then(|x| x.parse().ok()) {
            s.switch_call(n);
        }
    });
}

fn mute(c: &Call, size: f32, l: &Look) -> El {
    let (i, name) = if c.muted { (&icons::MIC_OFF, "Unmute") } else { (&icons::MIC, "Mute") };
    let (fill, ink) = if c.muted { (l.t.ink, l.t.bg) } else { (l.t.up, l.t.mut_) };
    let b = row().key("mute").role("button").label(name).help(name).focusable(true).size(size, size).radius(size / 2.0);
    b.shrink_by(0.0).center_y().justify_center().fill(fill).child(ic(i, 18.0, ink)).on_press(App::mute_call)
}

/// Puts it on hold, and no other call in its place. Nothing where there's no room beside Mute: its page has it.
fn pause(c: &Call, size: f32, fits: bool, l: &Look) -> Option<El> {
    let says = "Put the call on hold";
    let b = row().key("hold").role("button").label(says).help(says).focusable(true).size(size, size).radius(size / 2.0);
    let b = b.shrink_by(0.0).center().fill(l.t.up).child(ic(&icons::PAUSE, 18.0, l.t.mut_)).on_press(App::hold_call);
    (fits && !c.held).then_some(b)
}

/// What its agent speaks with, and the others: one picked is heard, and speaks from the next sentence on.
fn voice(c: &Call, l: &Look) -> El {
    let now = wisp_call_api::voice_of(&c.voice);
    let says = format!("Voice: {}", crate::voices::name(now));
    let b = row().key("call-voice").role("button").label(says.clone()).help(says).focusable(true).h(l.tall(32.0)).min_w(l.tall(32.0));
    b.px(8.0)
        .gap(8.0)
        .center_y()
        .justify_center()
        .radius(theme::round(8.0))
        .hover_fill(l.t.hov)
        .child(ic(&icons::VOICE, 16.0, l.t.mut_))
        .children((!l.phone).then(|| text(now.name).font(theme::row()).color(l.t.mut_).nowrap()))
        .on_press(move |_: &mut App, tx: &mut rune::Tx| {
            let list = |m: rune::PopupMenu, (id, name): (String, String)| {
                let on = id == now.id;
                m.item(rune::PopupItem::new(id, name).checked(on))
            };
            let m = crate::voices::all().into_iter().fold(rune::PopupMenu::new(), list);
            tx.popup_menu(m, "call-voice", |s: &mut App, picked, _| {
                if let Some(v) = picked {
                    s.pick_call_voice(v);
                }
            });
        })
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
pub fn name(app: &App, c: &Call) -> String {
    let who = app.member(&c.member).map(|m| wisp_view::model::s(m, "name"));
    let title = who.or_else(|| app.task(&c.key).map(|t| wisp_view::model::s(t, "title"))).unwrap_or("Call");
    // the list says so of a call's own task; here everything does
    title.strip_prefix("Call: ").unwrap_or(title).to_owned()
}

/// Those at work for the call that aren't on its screen already, for where there's no list of them to open.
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
/// `small`: in the call's own little window, where a page would be too small to be one.
fn put(app: &App, c: &Call, (i, b): (usize, &Value), small: bool, l: &Look) -> El {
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
        "preview" if small => {
            let site = crate::cover::short(word("url"));
            let name = if word("title").is_empty() { site } else { word("title") };
            line(ic(&icons::GLOBE, 14.0, l.t.mut_), name, if name == site { "" } else { site }).on_press(App::back_to_call)
        }
        "preview" => {
            let at = super::cover::At { task: &c.task, key: format!("{ON_CALL}{}:{}:{i}", c.n, c.nth), with: &c.screen, opens: true };
            super::cover::page(app, &at, b, i, l).mt(0.0)
        }
        "question" => {
            let labels: Vec<String> =
                b["options"].as_array().into_iter().flatten().map(|o| wisp_view::model::s(o, "label").to_owned()).collect();
            let pick = move |s: &mut App, i: usize, _: &mut rune::Tx| {
                if let Some(x) = labels.get(i) {
                    s.pick_on_call(x);
                }
            };
            let q = super::reads("q", word("question"), theme::strong(), l.t.ink);
            let ways = super::shown::ways(app, &c.task, b, c.picked.as_deref(), l, pick);
            let hint = c.picked.is_none().then(|| text("Say it or press it").font(theme::small()).color(l.t.mut_));
            col().key(format!("block-{i}")).w_full().gap(12.0).child(q).child(ways).children(hint)
        }
        _ => super::blocks::view(app, &c.task, b, i, false, l).mt(0.0),
    }
}

/// What's on the call that isn't before you, by its name.
fn unseen(c: &Call) -> Option<String> {
    let b = c.screen.first().filter(|_| !c.seen)?;
    let named = ["title", "question", "caption", "note"].into_iter().map(|k| wisp_view::model::s(b, k)).find(|x| !x.is_empty());
    let said = named.unwrap_or("Something to look at");
    let more = c.screen.len() - 1;
    Some(if more > 0 { format!("{said} and {more} more") } else { said.to_owned() })
}

/// The mark of one at work, or done.
fn sign(h: &Helper, l: &Look) -> El {
    let m = match h.state {
        HelperState::Working => super::at_work(12.0, l),
        HelperState::Needs => super::mark(l.t.ask),
        HelperState::Done => ic(&icons::CHECK, 14.0, l.t.fin),
        HelperState::Stopped => ic(&icons::STOP, 14.0, l.t.mut_),
        HelperState::Failed => ic(&icons::X, 14.0, l.t.bad),
    };
    el().w(16.0).shrink_by(0.0).child(m)
}

/// What it does right now, asks, or came to.
fn does(app: &App, h: &Helper) -> String {
    let line = |k: &str| app.task(&h.id).map(|t| super::home::first_line(wisp_view::model::s(t, k))).filter(|x| !x.is_empty());
    let (is, else_) = match h.state {
        HelperState::Needs => (h.ask.as_ref().map(|q| super::home::first_line(&q.question)).filter(|x| !x.is_empty()), "Waits for you"),
        HelperState::Working if h.theirs => (line("live"), "Got a message from this call"),
        HelperState::Working => (line("live"), "Working"),
        HelperState::Done => (line("preview"), "Done"),
        HelperState::Stopped => (None, "Stopped"),
        HelperState::Failed => (None, "Didn't finish"),
    };
    is.map_or_else(|| else_.to_owned(), |x| app.plainly(&x))
}

/// One at work, or done.
fn job(app: &App, h: &Helper, l: &Look) -> El {
    let (says, name, id) = (does(app, h), crate::settings::capital(&h.name), h.id.clone());
    let r = row().key(format!("job-{id}")).role("button").label(format!("{name}, {says}. Open it")).focusable(true).w_full();
    r.h(l.tall(32.0))
        .gap(8.0)
        .center_y()
        .child(sign(h, l))
        .child(text(name).font(theme::row_b()).color(l.t.ink).nowrap().shrink_by(0.0).max_w(260.0).truncate())
        .child(text(says).font(theme::row()).color(l.t.mut_).truncate().shrink().min_w(0.0))
        .on_press(move |s: &mut App| s.open_job(&id))
}

/// Those that wait for you first, then those at work, then what's over; each as it came.
fn in_turn(c: &Call) -> Vec<&Helper> {
    let mut all: Vec<&Helper> = c.helpers.iter().collect();
    all.sort_by_key(|h| match h.state {
        HelperState::Needs => 0,
        HelperState::Working => 1,
        HelperState::Done | HelperState::Stopped | HelperState::Failed => 2,
    });
    all
}

/// What opens the list of who the call has at work, and says of them what matters most. Nobody yet: nothing.
fn lists(c: &Call, l: &Look) -> Option<El> {
    let first = in_turn(c).first()?.state;
    let (n, needs) = (c.helpers.len(), c.helpers.iter().filter(|h| h.state == HelperState::Needs).count());
    let tasks = if n == 1 { "1 task".to_owned() } else { format!("{n} tasks") };
    let ask = if needs == 1 { "1 needs you".to_owned() } else { format!("{needs} need you") };
    let aloud = match (needs, c.working()) {
        (0, 0) => tasks.clone(),
        (0, w) => format!("{tasks}, {w} at work"),
        _ => format!("{tasks}, {ask}"),
    };
    let says = match () {
        // a phone's line has room for the number
        () if l.phone => if needs > 0 { needs } else { n }.to_string(),
        () if needs > 0 => ask,
        () => tasks,
    };
    // over, however each ended: the rows say how
    let mark = match first {
        HelperState::Needs => super::mark(l.t.ask),
        HelperState::Working => super::at_work(12.0, l),
        _ => ic(&icons::CHECK, 14.0, l.t.mut_),
    };
    let ink = match () {
        () if needs > 0 => l.t.ask,
        () if c.jobs => l.t.ink,
        () => l.t.mut_,
    };
    let does = if c.jobs { "Hide" } else { "Show" };
    let r = row().key("call-jobs").role("button").label(format!("{does} who is at work: {aloud}")).focusable(true).h(l.tall(32.0)).px(8.0);
    let r = r.gap(8.0).center_y().shrink_by(0.0).radius(theme::round(8.0)).hover_fill(l.t.hov);
    let r = if c.jobs { r.fill(l.t.hov) } else { r };
    Some(r.child(mark).child(text(says).key("call-jobs-says").font(theme::row()).color(ink).nowrap()).on_press(App::list_jobs))
}

/// One in the list: its name and since when, and under them what it does, asks or came to.
fn listed(app: &App, h: &Helper, l: &Look) -> El {
    let (says, name, id) = (does(app, h), crate::settings::capital(&h.name), h.id.clone());
    let ink = if h.state == HelperState::Needs { l.t.ask } else { l.t.mut_ };
    let top = row().w_full().gap(8.0).center_y();
    let top = top.child(text(name.clone()).font(theme::row_b()).color(l.t.ink).truncate().grow(1.0).min_w(0.0));
    let top = top.children(app.task(&h.id).map(|t| super::when(t, l).shrink_by(0.0)));
    let words = col().grow(1.0).min_w(0.0).child(top).child(text(says.clone()).font(theme::row()).color(ink).truncate().w_full());
    let r = row().key(format!("listed-{id}")).role("button").label(format!("{name}, {says}. Open it")).focusable(true).w_full();
    r.px(12.0)
        .py(6.0)
        .gap(8.0)
        .center_y()
        .shrink_by(0.0)
        .radius(theme::round(8.0))
        .hover_fill(l.t.hov)
        .child(sign(h, l))
        .child(words)
        .on_press(move |s: &mut App| s.open_job(&id))
}

/// How wide the list is beside what's there.
const LIST: f32 = 320.0;

/// Where the list of who is at work is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum At {
    Shut,
    /// beside the rest of the call: both have room
    Beside,
    Over,
}

fn list_at(c: &Call, l: &Look) -> At {
    match () {
        () if !c.jobs || c.helpers.is_empty() => At::Shut,
        () if !l.phone && l.width - l.side >= 900.0 => At::Beside,
        () => At::Over,
    }
}

fn list(app: &App, c: &Call, l: &Look) -> El {
    let rows = in_turn(c).into_iter().map(|h| listed(app, h, l));
    col().key("call-list").role("group").label("At work for this call").scroll(rune::ScrollSpec::default()).children(rows)
}

/// `under`, with the list over its upper end when that's where it is. `wide`: how wide `under` is.
/// What you hear and what you answer are over it, and stay in sight.
fn under_list(app: &App, c: &Call, at: At, under: El, wide: f32, l: &Look) -> El {
    let room = col().key("call-room").w_full().flex_basis(0.0).grow(1.0).min_h(0.0).child(under.key("call-under"));
    if at != At::Over {
        return room;
    }
    // on a phone it's nearly as wide as the page, whatever stands in from its edges
    let (w, x) = if l.phone { (l.width - 16.0, (wide - l.width) / 2.0 + 8.0) } else { (wide.min(420.0), wide - wide.min(420.0)) };
    let on = list(app, c, l).w(w).max_h_full().px(4.0).py(4.0).radius(theme::round(12.0)).fill(l.t.bg).border(1.0, l.t.line);
    room.child(on.shadow(12.0, 36.0, l.t.shade).hit().absolute(x, 0.0))
}

/// The whole page: its words, large, in the middle; or once something is on the screen, over it at the top.
pub fn view(app: &App, c: &Call, l: &Look) -> El {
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
        // on a phone the call's name needs the room
        .children((!l.phone).then(|| text("Minimize").font(theme::row()).color(l.t.mut_).nowrap()))
        .on_press(App::fold_call);
    // on a narrow line the names of your calls need the voice's room
    let speaks = (app.on_hold.is_empty() || l.width - l.side >= 375.0).then(|| voice(c, l));
    let acts = lists(c, l).into_iter().chain(speaks).chain([fold]).collect();
    let head = super::header_by(None, Some(tabs(app, l)), Vec::new(), acts, l);
    let at = list_at(c, l);
    // what stands beside the list is made for the room that's left
    let own = if at == At::Beside { Look { width: l.width - LIST, ..*l } } else { *l };
    let body = if c.screen.is_empty() { talk(app, c, at, &own) } else { show(app, c, at, &own) };
    let body = if at == At::Beside {
        let left = col().key("call-rest").w(own.width - own.side).h_full().min_h(0.0).child(body);
        row().w_full().flex_basis(0.0).grow(1.0).min_h(0.0).child(left).child(list(app, c, l).w(LIST).h_full().pt(8.0).pr(16.0))
    } else {
        body
    };
    col().key("on-call").role("group").label("Call").w_full().h_full().child(head).child(body).child(foot(c, l))
}

/// Too low a window for everything to have its room.
fn short(l: &Look) -> bool {
    l.free() < 520.0
}

/// What it says to your words, large, and yours over it. Your words are the big ones while you say them.
fn said(c: &Call, l: &Look) -> El {
    let (yours, mine) = (c.yours.0.trim(), c.yours.1);
    let says = c.says();
    let (over, big, ink) = match () {
        () if mine && !yours.is_empty() => (String::new(), yours.to_owned(), l.t.mut_),
        () if !says.is_empty() => (yours.to_owned(), says, l.t.ink),
        () => (String::new(), yours.to_owned(), l.t.mut_),
    };
    let size = if l.phone { 25.0 } else { 28.0 };
    let large = rune::TextStyle { size, ..theme::title() }.lh(size * 1.32);
    // the words stand on the line: it stays where it is as they come and go
    let all = col().key("said").w_full().gap(16.0).justify_end().shrink().min_h(0.0).clip_rounded(0.0);
    let over = (!over.is_empty()).then(|| text(over).font(theme::body()).color(l.t.mut_).max_lines(2).w_full());
    all.children(over).child(super::words("saying", big, large, ink))
}

/// The same in a strip over what's shown: the line that moves, short, and beside it the one sentence that's heard now, or
/// yours while you say it. It's as tall whatever is said, so nothing under it moves.
fn heard(c: &Call, l: &Look) -> El {
    let (yours, mine) = (c.yours.0.trim(), c.yours.1);
    let now = c.saying().filter(|_| !mine || yours.is_empty());
    let (words, ink) = now.map_or((yours, l.t.mut_), |x| (x, l.t.ink));
    let font = rune::TextStyle { size: if l.phone { 15.0 } else { 16.0 }, ..theme::row_b() }.lh(STRIP / 2.0);
    row()
        .key("call-strip")
        .w_full()
        .h(STRIP)
        .shrink_by(0.0)
        .gap(if l.phone { 12.0 } else { 16.0 })
        .center_y()
        .child(el().w(if l.phone { 56.0 } else { 96.0 }).shrink_by(0.0).child(wave(c, 24.0, l).w_full()))
        .child(text(words.to_owned()).key("saying").font(font).color(ink).wrap_anywhere().max_lines(2).grow(1.0).min_w(0.0))
}

/// How tall the strip is: two lines.
const STRIP: f32 = 42.0;

fn beside(l: &Look) -> f32 {
    if l.phone { 20.0 } else { 32.0 }
}

/// Nothing to look at: the words have the page, and under them what you put on the call and those at work, unless they're in the
/// list you opened.
fn talk(app: &App, c: &Call, at: At, l: &Look) -> El {
    let asked = c.needs().and_then(|h| asks(h, l)).map(|a| a.shrink_by(0.0).pb(16.0));
    let words = col().w_full().flex_basis(0.0).grow(1.0).min_h(0.0).justify_end().child(said(c, l));
    let line = el().w_full().py(if short(l) { 8.0 } else { 20.0 }).child(wave(c, 40.0, l).w_full());
    let alone = (!c.jobs).then(|| jobs(app, c, l)).into_iter().flatten();
    let gap = if l.phone { 4.0 } else { 8.0 };
    let on = col().key("screen").w_full().shrink_by(0.0).gap(gap).children(yours(app, c, l)).children(alone);
    let under = col().w_full().flex_basis(0.0).grow(1.0).min_h(0.0).scroll(rune::ScrollSpec::default()).child(on);
    let wide = (l.width - l.side).min(780.0) - 2.0 * beside(l);
    let all = col().grow(1.0).w_full().min_h(0.0).max_w(780.0).px(beside(l));
    let all = all.child(words).child(line).children(asked).child(under_list(app, c, at, under, wide, l));
    col().grow(1.0).w_full().min_h(0.0).items_center().child(all)
}

/// Something to look at: the words and the line that moves are a strip at the top, and what's shown has the page's whole
/// width and all that's left of its height (ADR-0272). Who is at work is in the list the button opens.
fn show(app: &App, c: &Call, at: At, l: &Look) -> El {
    let (side, page) = (beside(l), l.width - l.side);
    let asked = c.needs().and_then(|h| asks(h, l)).map(|a| a.pt(8.0).max_w(780.0));
    let wide = (page.min(1240.0 + 2.0 * side) - 2.0 * side).max(200.0);
    let gap = if l.phone { 12.0 } else { 16.0 };
    let mine = yours(app, c, l);
    let taken = if asked.is_some() { 96.0 } else { 0.0 } + if mine.is_some() { 40.0 + gap } else { 0.0 };
    let rest = l.free() - super::BAR - STRIP - foot_h(c, l) - 16.0 - taken;
    // of several, the next one shows that it's there
    let most = (if c.screen.len() > 1 { rest * 0.78 } else { rest } - 32.0).max(180.0);
    let own = Look { col: wide, most: Some(most), ..*l };
    let on = c.screen.iter().enumerate().map(|x| {
        let looks = matches!(
            wisp_view::model::s(x.1, "type"),
            "preview" | "image" | "video" | "compare" | "walk" | "question" | "code" | "terminal" | "diff" | "map" | "app"
        );
        // words and rows are read at the width they always are
        let l = if looks { own } else { Look { col: wide.min(780.0), ..own } };
        let e = put(app, c, x, false, &l);
        if looks { e } else { e.max_w(780.0) }
    });
    let shown = col().key("screen").w_full().shrink_by(0.0).gap(gap).pb(16.0).children(mine).children(on);
    let room = col().key(format!("shown-{}", c.nth)).w_full().flex_basis(0.0).grow(1.0).min_h(0.0).pt(12.0).px(side);
    let room = room.items_center().scroll(rune::ScrollSpec::default()).child(shown.max_w(wide));
    let room = col().w_full().flex_basis(0.0).grow(1.0).min_h(0.0).child(room);
    let top = col().w_full().px(side).items_center().child(col().w_full().max_w(wide).child(heard(c, l)).children(asked));
    let edge = if l.phone { page } else { page - side };
    col().grow(1.0).w_full().min_h(0.0).child(top).child(under_list(app, c, at, room, edge, l))
}

/// What's free under the buttons: less once there is something to look at.
fn low(c: &Call, l: &Look) -> f32 {
    if short(l) || !c.screen.is_empty() { 12.0 } else { 32.0 }
}

fn two_lines(l: &Look) -> bool {
    l.width - l.side < 480.0
}

/// How tall the foot is.
fn foot_h(c: &Call, l: &Look) -> f32 {
    8.0 + 48.0 + low(c, l) + if two_lines(l) { 28.0 } else { 0.0 }
}

/// Where it stands, and what ends it.
fn foot(c: &Call, l: &Look) -> El {
    let gap = match () {
        () if tight(l) => 8.0,
        () if l.phone => 12.0,
        () => 16.0,
    };
    let line = || row().w_full().shrink_by(0.0).justify_center().center_y().gap(gap).px(8.0);
    let says = [stands(c, l).truncate().shrink().min_w(0.0), time(c, l)];
    let press = [Some(add(48.0, l)), Some(mute(c, 48.0, l)), pause(c, 48.0, true, l), Some(end_it(c, "end-call", 48.0, l))];
    let press = press.into_iter().flatten();
    // a phone has no room for both in one line
    let bar = if two_lines(l) {
        col().w_full().shrink_by(0.0).gap(8.0).child(line().children(says)).child(line().children(press))
    } else {
        line().children(says).children(press)
    };
    bar.key("call-bar").pt(8.0).pb(low(c, l) + if l.phone { l.bottom } else { 0.0 })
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
    if c.held {
        let state = stands(c, l).truncate().shrink().min_w(0.0);
        let r = row().key("call-line").role("group").label("Call on hold").w_full().h(l.tall(40.0)).px(8.0).gap(8.0).center_y();
        // large text on a phone: the words say it alone
        let mark = (room >= 300.0).then(|| row().w(16.0).shrink_by(0.0).child(waits(c, l)));
        let r = r.children(mark).child(state).child(el().grow(1.0));
        v.push(r.child(mute_or_resume(c, 32.0, l)).child(end_it(c, "end-line", 32.0, l)));
        return v;
    }
    let near = tight(l);
    // the others are a press away, in place of the time as in its window
    let on = (room >= 300.0).then(|| hop(app, l.tall(32.0), l)).flatten();
    let state = if near { stands(c, l).truncate().shrink().min_w(0.0) } else { stands(c, l) };
    let words = row().center_y().shrink_by(if near { 1.0 } else { 0.0 }).min_w(0.0).child(state).children(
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
            .gap(if near { 4.0 } else { 8.0 })
            .center_y()
            .child(icon_button("unfold-call", &icons::GROW, "Expand the call", l).on_press(App::unfold_call))
            .child(words)
            .child(if near { el().grow(1.0) } else { wave(c, 28.0, l).grow(1.0).min_w(24.0) })
            .children(on.or_else(|| (room >= 300.0).then(|| time(c, l))))
            .child(mute(c, l.tall(32.0), l).fill(if c.muted { l.t.ink } else { rune::Color::TRANSPARENT }))
            .children(pause(c, l.tall(32.0), room >= 360.0, l).map(|b| b.fill(rune::Color::TRANSPARENT)))
            .child(end_it(c, "end-line", 32.0, l)),
    ));
    v
}

/// The call, when you're on a page that isn't its own and its window isn't on the desktop.
fn elsewhere(app: &App) -> Option<&Call> {
    app.call.as_ref().filter(|_| !app.sees_call() && !app.call_afloat())
}

/// What it says of itself there: something new to look at, else where it stands.
fn news(c: &Call, l: &Look) -> El {
    if let Some((x, _)) = c.put.as_ref().filter(|x| crate::state::now_ms() - x.1 < 4000) {
        return text(x.clone()).key("stands").font(theme::row()).color(l.t.ink).truncate();
    }
    match unseen(c) {
        Some(x) if c.needs().is_none() && !c.lost && !c.held => {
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
        // a press on it would reach nobody on hold
        .children(c.screen.iter().enumerate().filter(|_| !c.held).map(|x| put(app, c, x, true, l)))
        .children(jobs(app, c, l))
}

/// What the call is about and how long it's been.
fn head(app: &App, c: &Call, l: &Look) -> El {
    row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(if c.held { waits(c, l) } else { ic(&icons::CALL, 14.0, l.t.run) })
        .child(text(name(app, c)).font(theme::row_b()).color(l.t.ink).truncate().grow(1.0).min_w(0.0))
        // the names need the room once there are several
        .children(hop(app, 32.0, l).or_else(|| Some(time(c, l))))
}

/// Where it stands, with Mute, Hold and Hang up.
fn strip(c: &Call, l: &Look) -> El {
    row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(news(c, l).shrink().min_w(0.0))
        .child(if c.held { el().grow(1.0) } else { wave(c, 28.0, l).grow(1.0).min_w(24.0) })
        .child(mute_or_resume(c, 32.0, l))
        .children(pause(c, 32.0, true, l))
        .child(end_it(c, "end-window", 32.0, l))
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
        most: Some((h - 120.0).max(120.0)),
        side: 0.0,
        lead: 0.0,
        trail: 0.0,
        height: h,
        top: 0.0,
        clock: 0.0,
        bottom: 0.0,
    };
    let back = icon_button("back-to-call", &icons::GROW, "Back to the call", l).on_press(App::surface_call);
    let shut = icon_button(
        "sink-call",
        &icons::X,
        if app.has_call_key() { "Hide this (\u{2325}C). The call goes on" } else { "Hide this. The call goes on" },
        l,
    )
    .on_press(App::sink_call_now);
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
        .instant_changes()
        .window_drag();
    let all = if app.drops_on_call { all.fill(t.hov).border(1.0, t.line) } else { t.afloat(all) };
    let all = all.child(head(app, c, l).child(back).child(shut));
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

/// Said on the desktop for a moment once you hid that window.
pub fn hint(app: &App, cx: &mut rune::Cx<App>) -> El {
    hinted(app, app.has_call_key(), cx)
}

pub fn hinted(app: &App, held: bool, cx: &mut rune::Cx<App>) -> El {
    cx.zoom(app.drawn_at());
    let t = app.worn[usize::from(app.dark.unwrap_or_else(|| cx.system_dark()))];
    let says = |x: &str| text(x.to_owned()).font(theme::row()).color(t.ink).nowrap();
    let words = row().key("hint-words").center_y().gap(6.0);
    let words = if held {
        let key = says("\u{2325}C").px(6.0).py(2.0).radius(theme::round(6.0)).fill(t.up);
        words.child(says("Call hidden.")).child(key).child(says("brings it back"))
    } else {
        words.child(says("Call hidden. It goes on inside wisp"))
    };
    t.afloat(row().key("call-hint").w_full().h_full().center().radius(12.0)).child(words)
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
    // what's shown in it is no wider than it is
    let own = Look { col: at.w - 24.0, most: Some((h - 120.0).max(120.0)), ..*l };
    w = if at.h.is_some() { w.h(h).child(more(app, c, &own)) } else { w.children(c.needs().and_then(|h| asks(h, l))) };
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
        .child(row().gap(8.0).center_y().child(news(c, l).shrink().min_w(0.0)).children((!c.held).then(|| time(c, l))))
        .on_press(App::back_to_call);
    let near = tight(l);
    let line = row().w_full().gap(if near { 8.0 } else { 12.0 }).center_y();
    let line = line.children((!near).then(|| if c.held { waits(c, l) } else { ic(&icons::CALL, 18.0, l.t.run) })).child(words);
    let line = line.children((l.width - l.side >= 300.0).then(|| hop(app, 40.0, l)).flatten());
    let press = mute_or_resume(c, 40.0, l);
    let press = if c.muted || c.held { press } else { press.fill(l.t.bg) };
    // its name needs the room more, with others to switch to
    let fits = l.width - l.side >= if app.on_hold.is_empty() { 340.0 } else { 390.0 };
    let line = line.child(press).children(pause(c, 40.0, fits, l).map(|b| b.fill(l.t.bg))).child(end_it(c, "end-window", 40.0, l));
    let b = col().key("call-window").role("group").label("Call").w_full().px(16.0).py(8.0).gap(8.0).fill(l.t.up);
    Some(b.child(line).children(c.needs().and_then(|h| asks(h, l))))
}

/// On its task's row in the list: how long it's been or that it's on hold, and Hang up.
pub fn on_row(app: &App, id: &str, l: &Look) -> Option<El> {
    let c = app.calls_on().find(|c| c.key == id)?;
    let n = c.n;
    let says = match () {
        () if !c.held => time(c, l).color(l.t.run),
        () if c.needs().is_some() => text("Needs you").font(theme::small()).color(l.t.ask).nowrap().shrink_by(0.0),
        () => text("On hold").font(theme::small()).color(l.t.mut_).nowrap().shrink_by(0.0),
    };
    Some(row().gap(4.0).center_y().shrink_by(0.0).child(says).child(
        icon_button("end-row", &icons::X, "Hang up", l).size(l.tall(24.0), l.tall(24.0)).on_press(move |s: &mut App| s.hang_up_on(n)),
    ))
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

    /// A call about task `c`, on its page, with these at work for it.
    fn with_helpers(size: (f32, f32), helpers: Value) -> rune::Runtime<App> {
        let mut rt = rune::Runtime::new(App::with(Link::offline()), crate::ui::view, size, rune::Env::new(true, 2.0));
        rt.update(move |a, _| {
            let t = |id: &str, more: Value| {
                let mut v = json!({ "id": id, "state": "running", "title": id, "createdAt": 1, "updatedAt": 2 });
                for (k, x) in more.as_object().unwrap() {
                    v[k] = x.clone();
                }
                row("session", v)
            };
            let done = t("logos", json!({ "state": "review", "preview": "**12 logos** resized" }));
            let rows = vec![t("c", json!({})), t("form", json!({ "live": "Running npm test" })), t("pay", json!({})), done];
            a.hear(vec![News::Snapshot("list".to_owned(), rows)]);
            a.go(Page::Task("c".to_owned()));
            a.pretend_call(1, "c");
            let d = json!({ "type": "helpers", "helpers": helpers });
            a.called(1, crate::call::Said::Down(serde_json::from_value(d).unwrap()));
        });
        settle(&mut rt);
        rt
    }

    fn settle(rt: &mut rune::Runtime<App>) {
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
    }

    fn at(rt: &rune::Runtime<App>, key: &str) -> Option<[f32; 4]> {
        rt.elements().iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting).map(|e| e.rect)
    }

    /// Everyone the call gave work to is one press away, whoever waits for you first: beside what's there in a wide window,
    /// over it in a narrow one, and never past an edge.
    #[test]
    fn who_is_at_work_opens_from_the_top() {
        let all = json!([
            { "id": "logos", "name": "logos", "state": "done" },
            { "id": "form", "name": "sign-up form", "state": "working" },
            { "id": "pay", "name": "Payments", "state": "working", "theirs": true },
            { "id": "mail", "name": "emails", "state": "needs", "ask": { "id": "q", "question": "Which address?", "options": ["a", "b"] } },
        ]);
        for size in [(1440.0, 900.0), (1000.0, 700.0), (390.0, 844.0), (320.0, 640.0)] {
            assert!(at(&with_helpers(size, json!([])), "call-jobs").is_none(), "nobody at work: nothing to open");
            let mut rt = with_helpers(size, all.clone());
            let (press, fold) = (at(&rt, "call-jobs").unwrap(), at(&rt, "fold-call").unwrap());
            assert!(press[0] >= 0.0 && press[0] + press[2] <= fold[0] + 0.5 && fold[0] + fold[2] <= size.0, "{press:?} {fold:?} {size:?}");
            assert!(at(&rt, "call-list").is_none() && at(&rt, "job-form").is_some(), "shut, they're under the words at {size:?}");
            rt.update(|a, _| a.list_jobs());
            settle(&mut rt);
            let list = at(&rt, "call-list").unwrap();
            assert!(list[0] >= 0.0 && list[0] + list[2] <= size.0 + 0.5, "{list:?} at {size:?}");
            assert!(list[1] + list[3] <= at(&rt, "call-bar").unwrap()[1] + 0.5, "Mute and End stay in reach at {size:?}");
            let y = ["mail", "form", "pay", "logos"].map(|k| at(&rt, &format!("listed-{k}")).unwrap()[1]);
            assert!(y.is_sorted(), "{y:?} at {size:?}");
            assert!(at(&rt, "job-form").is_none(), "nobody is there twice");
            // your answer is said on the call and pressed under the words: the list never lies on either
            for k in ["said", "asks", "say-0", "say-1"] {
                let e = at(&rt, k).unwrap();
                let apart = e[0] + e[2] <= list[0] + 0.5 || e[1] + e[3] <= list[1] + 0.5;
                assert!(apart, "{k} {e:?} is under the list {list:?} at {size:?}");
            }
            rt.update(|a, _| a.open_job("form"));
            settle(&mut rt);
            assert!(rt.state.page == Page::Task("form".to_owned()) && rt.state.call.is_some(), "its task, and the call goes on");
        }
    }

    /// What each row and the button say, and a wisp from before it could say whose task it is.
    #[test]
    fn the_list_says_what_each_does() {
        let says = |helpers: Value| {
            let mut rt = with_helpers((1440.0, 900.0), helpers);
            rt.update(|a, _| a.list_jobs());
            settle(&mut rt);
            let of = |e: &rune::ElementInfo| e.key.as_deref().is_some_and(|k| k.starts_with("listed-") || k == "call-jobs");
            rt.elements().iter().filter(|e| of(e)).filter_map(|e| e.label.clone()).collect::<Vec<_>>()
        };
        let one = |id: &str, state: &str, theirs: bool| json!({ "id": id, "name": id, "state": state, "theirs": theirs });
        assert_eq!(
            says(json!([one("form", "working", false)])),
            ["Hide who is at work: 1 task, 1 at work", "Form, Running npm test. Open it"]
        );
        assert_eq!(
            says(json!([one("logos", "done", false), one("pay", "working", true)])),
            ["Hide who is at work: 2 tasks, 1 at work", "Pay, Got a message from this call. Open it", "Logos, 12 logos resized. Open it"]
        );
        let old: Helper = serde_json::from_value(json!({ "id": "a", "name": "a", "state": "failed" })).unwrap();
        assert!(!old.theirs);
        assert_eq!(says(json!([old])), ["Hide who is at work: 1 task", "A, Didn't finish. Open it"]);
    }
}
