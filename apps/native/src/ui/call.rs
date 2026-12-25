//! A call (ADR-0242): the whole page, or one line over the box. What it says is what you read; one line moves with
//! whoever speaks.

use rune::{El, canvas_live, col, el, row, text};
use serde_json::Value;
use wisp_call_api::{Helper, HelperState};

use super::{Look, button, ic, icon_button};
use crate::call::Call;
use crate::icons;
use crate::state::{App, Turn};
use crate::theme;

/// The button beside Dictate, once calls are on.
pub fn press(app: &App, l: &Look) -> Option<El> {
    let on = app.calls() && app.call.is_none();
    on.then(|| icon_button("call", &icons::CALL, "Call", l).on_press(App::ring))
}

/// End, red: the one thing here that can't be taken back.
fn end(key: &str, h: f32, l: &Look) -> El {
    let r = row().key(key.to_owned()).role("button").label("End the call").focusable(true).h(h).px(h * 0.45).center_y().justify_center();
    r.radius(h / 2.0).shrink_by(0.0).fill(l.t.bad).child(text("End").font(theme::row_b()).color(l.t.bg).nowrap()).on_press(App::hang_up)
}

fn mute(c: &Call, size: f32, l: &Look) -> El {
    let (i, name) = if c.muted { (&icons::MIC_OFF, "Unmute") } else { (&icons::MIC, "Mute") };
    let (fill, ink) = if c.muted { (l.t.ink, l.t.bg) } else { (l.t.up, l.t.mut_) };
    let b = row().key("mute").role("button").label(name).help(name).focusable(true).size(size, size).radius(size / 2.0);
    b.shrink_by(0.0).center_y().justify_center().fill(fill).child(ic(i, 18.0, ink)).on_press(App::mute_call)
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

/// The calls made after this turn and before the next, when and how long each was.
fn between<'a>(app: &'a App, id: &str, turn: &Turn) -> Vec<(i64, &'a String, u64)> {
    let turns = app.turns_of(id);
    let next = turns.iter().find(|t| t.idx > turn.idx).map_or(i64::MAX, |t| t.by.at);
    // one that began the task was made before its first turn, and has only that turn to stand under
    let from = if turn.idx == 0 { 0 } else { turn.by.at };
    let one = |k: &'a String| {
        let t = app.task(k)?;
        let at = wisp_view::model::created(t);
        (at >= from && at < next).then_some((at, k, was(t)??))
    };
    let mut all: Vec<_> = app.sides.get(id).into_iter().flatten().filter_map(one).collect();
    all.sort_unstable();
    all
}

/// Those calls, each on one line in the conversation. Pressed, it opens what was said.
pub fn after(app: &App, id: &str, turn: &Turn, l: &Look) -> Vec<El> {
    let line = |(at, k, secs): (i64, &String, u64)| {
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
            .on_press(move |s: &mut App| s.open_beside(&of))
    };
    between(app, id, turn).into_iter().map(line).collect()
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
    let words = text(q.question.clone()).font(theme::body()).color(l.t.ink).max_lines(4);
    Some(col().key("asks").w_full().gap(8.0).child(words).child(r))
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
    let who = app.member(&c.member).map(|m| wisp_view::model::s(m, "name"));
    let title = who.or_else(|| app.task(&c.key).map(|t| wisp_view::model::s(t, "title"))).unwrap_or("Call").to_owned();
    let back = match who {
        Some(n) => format!("Back to {n}"),
        None if c.key.is_empty() => "Back".to_owned(),
        None => "Back to the task".to_owned(),
    };
    let fold = row()
        .key("fold-call")
        .role("button")
        .label(back.clone())
        .focusable(true)
        .h(l.tall(32.0))
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .hover_fill(l.t.hov)
        .child(ic(&icons::SHRINK, 16.0, l.t.mut_))
        .child(text(back).font(theme::row()).color(l.t.mut_).nowrap())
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
    let size = if l.phone { 25.0 } else { 28.0 };
    let large = rune::TextStyle { size, ..theme::title() }.lh(size * 1.32);
    let shown = col()
        .key("said")
        .w_full()
        .gap(16.0)
        // the words stand on the line: it stays where it is as they come and go
        .justify_end()
        .shrink()
        .min_h(0.0)
        .clip_rounded(0.0)
        .children((!over.is_empty()).then(|| text(over).font(theme::body()).color(l.t.mut_).max_lines(2)))
        .child(super::words("saying", big, large, ink));
    let jobs = col().w_full().gap(if l.phone { 0.0 } else { 2.0 }).children(c.helpers.iter().map(|h| job(app, h, l)));
    let short = l.free() < 520.0;
    let stage = col()
        .grow(1.0)
        .w_full()
        .min_h(0.0)
        .max_w(780.0)
        .px(if l.phone { 20.0 } else { 32.0 })
        .child(col().w_full().flex_basis(0.0).grow(1.0).min_h(0.0).justify_end().child(shown))
        .child(el().w_full().py(if short { 8.0 } else { 20.0 }).child(wave(c, 40.0, l).w_full()))
        .child(
            col()
                .w_full()
                .flex_basis(0.0)
                .grow(1.0)
                .min_h(0.0)
                .gap(16.0)
                .scroll(rune::ScrollSpec::default())
                .children(c.needs().and_then(|h| asks(h, l)))
                .child(jobs),
        );
    let foot = row()
        .key("call-bar")
        .w_full()
        .justify_center()
        .center_y()
        .gap(16.0)
        .pt(8.0)
        .pb(if short { 12.0 } else { 32.0 } + if l.phone { l.bottom } else { 0.0 })
        .child(stands(c, l))
        .child(time(c, l))
        .child(mute(c, 48.0, l))
        .child(end("end-call", 48.0, l));
    col()
        .key("on-call")
        .role("group")
        .label("Call")
        .w_full()
        .h_full()
        .child(head)
        .child(col().grow(1.0).w_full().min_h(0.0).items_center().child(stage))
        .child(foot)
}

/// The call on one line, over the box of whatever page you're on.
pub fn line(app: &App, l: &Look) -> Vec<El> {
    let Some(c) = &app.call else { return Vec::new() };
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
    v.push(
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
            .child(end("end-line", 32.0, l)),
    );
    v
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

    /// A call stands where it was made; one from New task stands in the task it began; one still going isn't there yet.
    #[test]
    fn a_call_is_kept_where_it_was_made() {
        let mut a = App::with(Link::offline());
        let side = |id: &str, at: i64, call: Value| {
            row(
                "session",
                json!({ "id": id, "state": "done", "title": "Call", "createdAt": at, "updatedAt": at, "call": call, "parentId": "t", "sideOf": { "id": "t", "title": "T" } }),
            )
        };
        let began = json!({ "id": "new", "state": "done", "title": "Call", "createdAt": 5, "call": { "seconds": 9, "task": "t" } });
        let t = json!({ "id": "t", "state": "review", "title": "T", "createdAt": 10, "updatedAt": 90 });
        let rows = vec![
            row("session", t),
            side("late", 60, json!({ "seconds": 70 })),
            side("early", 30, json!({ "seconds": 24 })),
            side("going", 70, json!({})),
            side("talk", 40, Value::Null),
            row("session", began),
        ];
        a.hear(vec![News::Snapshot("list".to_owned(), rows)]);
        a.go(Page::Task("t".to_owned()));
        let turn = |id: &str, idx: i64, at: i64| {
            row("turn", json!({ "id": id, "idx": idx, "status": "done", "prompt": id, "answer": "x", "started_at": at }))
        };
        a.hear(vec![News::Snapshot("session:t".to_owned(), vec![turn("a", 0, 10), turn("b", 1, 50)])]);
        let of = |i: usize| between(&a, "t", &a.turns[i]).into_iter().map(|x| x.1.as_str()).collect::<Vec<_>>();
        assert_eq!((of(0), of(1)), (vec!["new", "early"], vec!["late"]));
        assert_eq!([lasted(24), lasted(70), lasted(3_720)], ["24 s", "1 min", "1 h 2 min"]);
    }
}
