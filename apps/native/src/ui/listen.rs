//! Notes that are spoken, on the Pad (ADR-0299): the way to begin one, the row while it listens, the note with what's to
//! do from it, and its own page with what was said.

use std::rc::Rc;

use rune::{El, col, el, row, text};
use wisp_pad_api::{Heard, Hears, Line, Question, Said, Stage, Todo};
use wisp_pad_core::{heard, outline, stand};

use super::pad::{body, rich, writes};
use super::{Look, button, ic, icon_button, icons};
use crate::listen::{Listen, Phase};
use crate::pad::STEP_W;
use crate::state::App;
use crate::theme;

/// What a row keeps free at its sides, and before its words: a line's own.
const SIDE: f32 = 12.0;
const MARK: f32 = 28.0;

fn quiet(words: impl Into<String>, l: &Look) -> El {
    text(words.into()).font(theme::small()).color(l.t.mut_)
}

pub fn sign(h: Hears) -> &'static rune::Icon {
    if h == Hears::Voice { &icons::MIC } else { &icons::CALL }
}

/// Listen, beside how the Pad is shown. None while something listens: its row is there.
pub fn begin(app: &App, l: &Look) -> Option<El> {
    (app.listen_on() && app.listen.is_none()).then(|| {
        super::pressable("pad-listen", "Listen", false, l)
            .shrink_by(0.0)
            .child(ic(&icons::MIC, 16.0, l.t.ink))
            .child(text("Listen").font(theme::row_b()).color(l.t.ink).nowrap())
            .on_press(|s: &mut App, tx: &mut rune::Tx| s.listen_menu("pad-listen", tx))
    })
}

/// A phone's, beside where the next line is written.
pub fn begin_small(app: &App, l: &Look) -> Option<El> {
    (app.listen_on() && app.listen.is_none()).then(|| {
        row()
            .key("pad-listen")
            .role("button")
            .label("Listen")
            .focusable(true)
            .size(44.0, 44.0)
            .center()
            .shrink_by(0.0)
            .radius(theme::round(12.0))
            .fill(l.t.up)
            .child(ic(&icons::MIC, 18.0, l.t.ink))
            .on_press(|s: &mut App, tx: &mut rune::Tx| s.listen_menu("pad-listen", tx))
    })
}

fn state(x: &Listen) -> String {
    match &x.phase {
        Phase::Coming(p) => format!("Getting the voice, {}%", (p * 100.0).round()),
        Phase::Paused => "Paused".to_owned(),
        Phase::Ending => "Writing down the last words".to_owned(),
        Phase::On if x.hears == Hears::Meeting => "Listening to the call".to_owned(),
        Phase::On => "Listening".to_owned(),
    }
}

/// What was said last, its end where there isn't room for all; or what's wrong.
fn last(x: &Listen, most: usize) -> (String, bool) {
    if !x.bad.is_empty() {
        return (x.bad.clone(), true);
    }
    let Some((who, words)) = &x.last else {
        return (
            if x.hears == Hears::Meeting { "Tell the others that you take a note" } else { "Say what's on your mind" }.to_owned(),
            false,
        );
    };
    let n = words.chars().count();
    let end: String = words.chars().skip(n.saturating_sub(most)).collect();
    let end = if n > most { format!("\u{2026}{}", end.split_once(' ').map_or(end.as_str(), |x| x.1)) } else { end };
    (if x.hears == Hears::Meeting { format!("{}: {end}", heard::who(*who)) } else { end }, false)
}

fn pause(x: &Listen, l: &Look) -> El {
    let on = x.phase == Phase::Paused;
    let (icon, name) = if on { (&icons::MIC, "Go on listening") } else { (&icons::PAUSE, "Pause") };
    icon_button("listen-pause", icon, name, l).shrink_by(0.0).on_press(App::listen_pause)
}

fn stop(l: &Look) -> El {
    super::pressable("listen-stop", "Stop", true, l)
        .shrink_by(0.0)
        .child(ic(&icons::STOP, 14.0, l.t.on_main))
        .child(text("Stop").font(theme::row_b()).color(l.t.on_main).nowrap())
        .on_press(App::listen_stop)
}

/// The row over the lines while it listens.
pub fn live(app: &App, l: &Look) -> Option<El> {
    let x = app.listen_here().filter(|_| !l.phone)?;
    let ends = x.phase == Phase::Ending;
    let (says, bad) = last(x, 90);
    let words = text(says).key("listen-last").font(theme::small()).color(if bad { l.t.ask } else { l.t.mut_ });
    // what's wrong is said in full
    let words = if bad { words.wrap_anywhere().w_full() } else { words.truncate().w_full() };
    let waves = super::dictate::bars(&x.loud, x.phase == Phase::On, 48.0, l).w(48.0).shrink_by(0.0);
    let r =
        row().key("listening").role("status").w_full().px(SIDE).py(8.0).mb(8.0).gap(16.0).center_y().radius(theme::round(8.0)).fill(l.t.up);
    let r = r
        .child(if ends { row().w(48.0).center().shrink_by(0.0).child(super::at_work(14.0, l)) } else { waves })
        .child(col().grow(1.0).min_w(0.0).child(text(state(x)).font(body()).color(l.t.ink).truncate().w_full()).child(words))
        .child(quiet(heard::clock(x.ms()), l).nowrap().shrink_by(0.0));
    Some(if ends { r } else { r.child(row().gap(4.0).center_y().shrink_by(0.0).child(pause(x, l)).child(stop(l))) })
}

/// The same at a phone's bottom, where the thumb is.
pub fn live_small(app: &App, l: &Look) -> Option<El> {
    let x = app.listen_here()?;
    let ends = x.phase == Phase::Ending;
    let (says, bad) = last(x, 140);
    let words =
        text(says).key("listen-last").font(theme::body()).color(if bad { l.t.ask } else { l.t.ink }).wrap_anywhere().w_full().max_lines(4);
    let act = |key: &'static str, name: &'static str, main: bool| {
        let ink = if main { l.t.on_main } else { l.t.ink };
        row()
            .key(key)
            .role("button")
            .label(name)
            .focusable(true)
            .h(44.0)
            .px(16.0)
            .gap(8.0)
            .center()
            .shrink_by(0.0)
            .radius(20.0)
            .fill(if main { l.t.main } else { l.t.hov })
            .children(main.then(|| ic(&icons::STOP, 14.0, ink)))
            .child(text(name).font(theme::row_b()).color(ink).nowrap())
    };
    let mut foot = row().w_full().gap(8.0).center_y();
    foot = foot.child(if ends {
        super::at_work(14.0, l)
    } else {
        super::dictate::bars(&x.loud, x.phase == Phase::On, 40.0, l).w(40.0).shrink_by(0.0)
    });
    let told = if matches!(x.phase, Phase::On) { heard::clock(x.ms()) } else { state(x) };
    foot = foot.child(quiet(told, l).truncate().grow(1.0).min_w(0.0));
    if !ends {
        foot = foot
            .child(pause(x, l))
            .child(act("listen-cancel", "Cancel", false).on_press(App::listen_cancel))
            .child(act("listen-stop", "Stop", true).on_press(App::listen_stop));
    }
    let c = col().key("listening").role("status").w_full().px(16.0).py(12.0).gap(12.0).radius(theme::round(20.0)).fill(l.t.up);
    Some(row().w_full().px(12.0).pt(8.0).pb(l.bottom.max(12.0)).shrink_by(0.0).child(c.child(words).child(foot)))
}

/// Where a note is on its way to be one, or why it isn't.
fn stage(x: &Line, h: &Heard, l: &Look) -> Option<El> {
    match h.stage {
        Stage::Ready => None,
        Stage::Listening => Some(quiet("Listening on another device", l)),
        Stage::Reading => Some(super::shine("Reading what was said", theme::small(), l)),
        Stage::Unread => {
            let id = x.id.clone();
            let why = text(format!("It couldn't be read. {}", h.why)).font(theme::small()).color(l.t.mut_).wrap_anywhere();
            let again = button(&format!("again-{id}"), "Read it again", false, l).on_press(move |s: &mut App| s.note_reread(&id));
            Some(col().w_full().gap(8.0).child(why.w_full()).child(row().child(again)))
        }
    }
}

/// A note among the lines: its name opens its page, and what's to do from it is right under it.
pub fn note(app: &App, x: &Line, h: &Heard, l: &Look) -> El {
    if let Some((_, e)) = app.pad.edit.as_ref().filter(|e| e.0 == x.id) {
        return writes(app, e, outlined(), l);
    }
    let id = x.id.clone();
    let name = rich(wisp_pad_core::words::bare(&x.text), body(), l.t.ink, l).wrap_anywhere().w_full();
    let mut head = col()
        .key(format!("note-{id}"))
        .role("button")
        .label(format!("Open {}. {}", wisp_pad_core::words::title(&x.text), heard::says(h)))
        .focusable(true)
        .w_full()
        .child(row().w_full().min_h(24.0).child(name));
    // beside the name there's room for it only on a wide page
    if l.phone && h.stage != Stage::Listening {
        head = head.child(quiet(heard::says(h), l).truncate().w_full());
    }
    if !h.about.is_empty() {
        head = head.child(text(h.about.clone()).font(theme::row()).color(l.t.mut_).wrap_anywhere().w_full());
    }
    let head = head.cursor(rune::Cursor::Pointer).on_press(move |s: &mut App| s.note_open(&id));
    col().w_full().gap(4.0).child(head).children(stage(x, h, l))
}

fn outlined() -> wisp_pad_core::words::Kind {
    wisp_pad_core::words::Kind::Heard
}

/// What's to do from it and isn't a line yet.
pub fn todo(x: &Line, h: &Heard, l: &Look) -> Option<El> {
    todos(x, h, f32::from(x.depth) * if l.phone { 20.0 } else { STEP_W } + STEP_W, l)
}

fn todos(x: &Line, h: &Heard, deep: f32, l: &Look) -> Option<El> {
    let all: Vec<(usize, &Todo)> = heard::open(h).collect();
    if all.is_empty() || h.stage != Stage::Ready {
        return None;
    }
    let act = |key: &str, name: &str, main: bool, runs: bool| {
        let id = x.id.clone();
        button(&format!("{key}-{id}"), name, main, l).on_press(move |s: &mut App, tx: &mut rune::Tx| s.note_take(&id, None, runs, tx))
    };
    let says = if all.len() == 1 { "1 thing to do".to_owned() } else { format!("{} things to do", all.len()) };
    let head = row()
        .w_full()
        .pl(SIDE + deep)
        .pr(SIDE)
        .py(4.0)
        .gap(8.0)
        .center_y()
        .child(quiet(says, l).truncate().grow(1.0).min_w(0.0))
        .children((all.len() > 1).then(|| act("keep-all", "Keep all", false, false)))
        .children((all.len() > 1).then(|| act("run-all", "Run all", true, true)));
    Some(col().key(format!("todos-{}", x.id)).w_full().child(head).children(all.into_iter().map(|(i, t)| one(x, h, i, t, deep, l))))
}

fn one(x: &Line, h: &Heard, i: usize, t: &Todo, deep: f32, l: &Look) -> El {
    let (keep, run, drop) = (x.id.clone(), x.id.clone(), x.id.clone());
    let said = if h.hears == Hears::Voice { heard::clock(t.at) } else { format!("{}, {}", heard::who(t.who), heard::clock(t.at)) };
    let plus = row()
        .key(format!("todo-keep-{i}-{keep}"))
        .role("button")
        .label(format!("Keep as a line: {}", t.text))
        .focusable(true)
        .size(16.0, 24.0)
        .center()
        .shrink_by(0.0)
        .child(ic(&icons::PLUS, 16.0, l.t.mut_))
        .on_press(move |s: &mut App, tx: &mut rune::Tx| s.note_take(&keep, Some(i), false, tx));
    let go = row()
        .key(format!("todo-run-{i}-{run}"))
        .role("button")
        .label(format!("Run it: {}", t.text))
        .focusable(true)
        .h(l.tall(24.0))
        .center_y()
        .child(
            row()
                .h(if l.finger { 32.0 } else { 24.0 })
                .px(if l.finger { 12.0 } else { 8.0 })
                .center()
                .radius(theme::round(6.0))
                .fill(if l.finger { l.t.up } else { l.t.main })
                .child(text("Run").font(theme::small_b()).color(if l.finger { l.t.ink } else { l.t.on_main })),
        )
        .on_press(move |s: &mut App, tx: &mut rune::Tx| s.note_take(&run, Some(i), true, tx));
    let no = icon_button(&format!("todo-no-{i}-{drop}"), &icons::X, &format!("Not this: {}", t.text), l)
        .on_press(move |s: &mut App| s.note_drop(&drop, i));
    let words = rich(&t.text, body(), l.t.ink, l).wrap_anywhere().w_full();
    let r = row()
        .key(format!("todo-{i}-{}", x.id))
        .w_full()
        .pl(SIDE + deep)
        .pr(SIDE)
        .py(if l.phone { 8.0 } else { 6.0 })
        .gap(MARK - 16.0)
        .items_start()
        .radius(theme::round(8.0))
        .hover_group()
        .hover_fill(l.t.up)
        .child(plus);
    if l.finger {
        // under the words, which keep the width: every one of them can be pressed, so none is loud
        let acts = row().w_full().center_y().child(quiet(said, l).truncate().grow(1.0).min_w(0.0)).child(go).child(no);
        return r.child(col().grow(1.0).min_w(0.0).child(words).child(acts));
    }
    let acts = row().pin_frac(None, Some(0.0), Some(0.0), None).h(24.0).gap(4.0).center_y().child(no).child(go).group_opacity(0.0, 1.0);
    let end = row().h(24.0).min_w(88.0).center_y().justify_end().shrink_by(0.0);
    r.child(row().grow(1.0).min_w(0.0).child(words)).child(end.child(quiet(said, l).nowrap().group_opacity(1.0, 0.0)).child(acts))
}

fn section(name: &str, l: &Look) -> El {
    row().w_full().px(SIDE).pt(24.0).pb(4.0).gap(8.0).center_y().child(quiet(name, l).grow(1.0).min_w(0.0))
}

/// Its own page: what it came to, what's to do, what was decided, and every word.
pub fn page(app: &App, lines: &Rc<Vec<Line>>, i: usize, h: &Heard, l: &Look) -> El {
    let x = &lines[i];
    let id = x.id.clone();
    let back = row()
        .key("note-back")
        .role("button")
        .label("Back to the lines")
        .focusable(true)
        .h(l.tall(32.0))
        .px(8.0)
        .gap(6.0)
        .center_y()
        .shrink_by(0.0)
        .radius(theme::round(8.0))
        .hover_fill(l.t.hov)
        .child(ic(&icons::CHEV, 14.0, l.t.mut_).rotate(std::f32::consts::PI))
        .child(text("Pad").font(theme::row()).color(l.t.mut_).nowrap())
        .on_press(|s: &mut App| s.pad.reading = None);
    let (ask, more) = (id.clone(), id.clone());
    let name = match app.pad.edit.as_ref().filter(|e| e.0 == x.id) {
        Some((_, e)) => writes(app, e, outlined(), l),
        None => super::words(
            "note-name",
            wisp_pad_core::words::bare(&x.text).to_owned(),
            if l.phone { theme::strong() } else { theme::title() },
            l.t.ink,
        ),
    };
    let acts = row()
        .gap(4.0)
        .center_y()
        .shrink_by(0.0)
        .child(button("note-ask", "Ask", false, l).on_press(move |s: &mut App, tx: &mut rune::Tx| s.note_ask(&ask, Question::Ask, tx)))
        .child(
            icon_button("note-more", &icons::MORE, "What else it can do", l)
                .on_press(move |s: &mut App, tx: &mut rune::Tx| s.pad_menu(&more, "note-more", tx)),
        );
    let began = crate::clock::began(x.at, crate::state::now_ms());
    let at = if began == crate::clock::clock(x.at) { "at " } else { "" };
    let when = format!("{}, {at}{began}", heard::says(h));
    // the card of a question about it hangs under this
    let head = col()
        .key(format!("pad-{id}"))
        .w_full()
        .px(SIDE)
        .child(row().w_full().gap(16.0).items_start().child(row().grow(1.0).min_w(0.0).child(name)).child(acts))
        .child(quiet(when, l).truncate().w_full().mt(4.0));
    let mut c = col().key("note-page").w_full().child(row().w_full().pb(8.0).px(if l.phone { 0.0 } else { 4.0 }).child(back)).child(head);
    if !h.about.is_empty() {
        c = c.child(super::words("note-about", h.about.clone(), body(), l.t.ink).px(SIDE).pt(16.0));
    }
    c = c.children(stage(x, h, l).map(|s| row().w_full().px(SIDE).pt(16.0).child(s)));
    let under = outline::block(lines, i).skip(1).map(|k| super::pad::under(app, lines, k, l)).collect::<Vec<_>>();
    let open = todos(x, h, 0.0, l);
    if !under.is_empty() {
        c = c.child(section("To do", l)).children(under);
    }
    if let Some(open) = open {
        c = c.child(open.pt(16.0));
    }
    if !h.decided.is_empty() {
        let one = |d: &String| super::words("decided", d.clone(), body(), l.t.ink);
        c = c.child(section("Decided", l)).child(col().w_full().px(SIDE).gap(4.0).children(h.decided.iter().map(one)));
    }
    c.child(section("What was said", l)).child(said(app, x, h, l))
}

fn said(app: &App, x: &Line, h: &Heard, l: &Look) -> El {
    let c = col().key("note-said").w_full().px(SIDE).gap(8.0).selection_group(true);
    match app.pad.said.as_ref().filter(|s| s.0 == x.id).map(|s| &s.1) {
        None => c.child(super::shine("Getting what was said", theme::row(), l)),
        Some(Err(e)) => c.child(super::wrong("note-bad", e.clone(), l)),
        Some(Ok(all)) => c.children(all.iter().enumerate().map(|(i, s)| turn(i, s, h, l))),
    }
}

fn turn(i: usize, s: &Said, h: &Heard, l: &Look) -> El {
    let words = text(s.text.clone()).key(format!("said-{i}")).font(theme::row()).color(l.t.ink).selectable(true).wrap_anywhere().w_full();
    let by = if h.hears == Hears::Voice { String::new() } else { heard::who(s.who).to_owned() };
    if l.phone {
        let head = if by.is_empty() { heard::clock(s.at) } else { format!("{by}, {}", heard::clock(s.at)) };
        return col().w_full().child(quiet(head, l)).child(words);
    }
    let side = |w: f32, x: String| row().w(w).h(20.0).center_y().shrink_by(0.0).child(quiet(x, l).nowrap());
    let who = (!by.is_empty()).then(|| side(44.0, by));
    row().w_full().gap(8.0).items_start().child(side(56.0, heard::clock(s.at))).children(who).child(el().grow(1.0).min_w(0.0).child(words))
}

/// What a note says at its right end: what it is, or how the lines that came of it are.
pub fn end_words(app: &App, lines: &[Line], i: usize, h: &Heard) -> String {
    if h.stage == Stage::Listening {
        return String::new();
    }
    stand::parts_done(lines, i, |t| app.task(t)).map_or_else(|| heard::says(h), |(n, m)| format!("{n} of {m} done"))
}

#[cfg(test)]
mod tests {
    use rune::{Env, Runtime};
    use serde_json::{Value, json};
    use wisp_protocol::Row;

    use crate::link::{Link, News};
    use crate::listen::Listen;
    use crate::state::{App, Page};

    fn open(size: (f32, f32), heard: &Value) -> Runtime<App> {
        let mut a = App::with(Link::offline());
        a.loaded = true;
        for k in ["pad.show", "pad.listen"] {
            a.conf.insert(k.to_owned(), json!(true));
        }
        a.pad.project = Some("/p".to_owned());
        let mut rt = Runtime::new(a, crate::ui::view, size, Env::new(false, 1.0));
        let row = |id: &str, ord: f64, text: &str, more: Value| {
            let mut body = json!({ "id": id, "project": "/p", "ord": ord, "text": text });
            more.as_object().unwrap().iter().for_each(|(k, v)| body[k] = v.clone());
            Row { e: wisp_pad_api::KIND.to_owned(), id: id.to_owned(), v: json!({ "id": id, "project": "/p", "body": body }) }
        };
        let rows = vec![row("m", 1.0, "Checkout sync", json!({ "heard": heard })), row("a", 2.0, "After it", json!({}))];
        rt.update(|s, _| {
            s.go(Page::Pad);
            s.hear(vec![News::Snapshot(wisp_pad_api::TOPIC.to_owned(), rows)]);
        });
        rest(&mut rt);
        rt
    }

    fn ready() -> Value {
        json!({ "hears": "meeting", "stage": "ready", "ms": 1_920_000, "about": "Ships Thursday.", "decided": ["No PayPal"],
            "todo": [{ "text": "Retry the webhook", "who": "you", "at": 761_000 }, { "text": "Show the tax", "who": "them", "at": 1_085_000 }] })
    }

    fn rest(rt: &mut Runtime<App>) {
        for _ in 0..8 {
            rt.frame(0.05);
        }
    }

    fn press(rt: &mut Runtime<App>, k: &str) {
        let (x, y) = rt.find(k).unwrap_or_else(|| panic!("{k} isn't there"));
        rt.pointer_move(x, y);
        rest(rt);
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rest(rt);
    }

    fn shape(rt: &Runtime<App>) -> Vec<(String, u8, bool)> {
        rt.state.pad_lines().into_iter().map(|l| (l.text, l.depth, l.task.is_some())).collect()
    }

    #[test]
    fn whats_to_do_from_a_note_is_kept_run_or_dropped() {
        for size in [(1280.0, 800.0), (390.0, 844.0), (320.0, 640.0)] {
            let mut rt = open(size, &ready());
            press(&mut rt, "todo-keep-0-m");
            assert_eq!(shape(&rt)[1], ("Retry the webhook".to_owned(), 1, false), "{size:?}");
            assert!(rt.find("todo-0-m").is_none() && rt.find("todo-1-m").is_some());
            rt.update(|s, _| assert!(s.pad_undo()));
            rest(&mut rt);
            assert!(rt.find("todo-0-m").is_some() && shape(&rt).len() == 2, "one step back is both");
            press(&mut rt, "todo-no-1-m");
            assert!(rt.find("todo-1-m").is_none() && shape(&rt).len() == 2);
            press(&mut rt, "todo-run-0-m");
            assert_eq!(shape(&rt)[1], ("Retry the webhook".to_owned(), 1, true));
        }
    }

    #[test]
    fn all_of_it_runs_at_once_under_the_note() {
        let mut rt = open((1280.0, 800.0), &ready());
        press(&mut rt, "run-all-m");
        let all = shape(&rt);
        assert_eq!(all.iter().map(|x| (x.1, x.2)).collect::<Vec<_>>(), [(0, false), (1, true), (1, true), (0, false)]);
    }

    #[test]
    fn its_page_has_what_was_said_and_escape_goes_back() {
        for size in [(1280.0, 800.0), (320.0, 640.0)] {
            let mut rt = open(size, &ready());
            press(&mut rt, "note-m");
            assert!(rt.find("note-page").is_some() && rt.find("lines").is_none(), "{size:?}");
            let said = vec![wisp_pad_api::Said { at: 5_000, to: 6_000, who: wisp_pad_api::Who::Them, text: "it fails".into() }];
            rt.update(|s, _| s.pad.said = Some(("m".to_owned(), Ok(said))));
            rest(&mut rt);
            assert!(rt.find("said-0").is_some());
            rt.update(|s, _| assert!(s.pad_escape()));
            rest(&mut rt);
            assert!(rt.find("note-page").is_none() && rt.find("note-m").is_some());
        }
    }

    #[test]
    fn while_it_listens_its_row_is_the_only_one_of_it() {
        for (size, small) in [((1280.0, 800.0), false), ((320.0, 640.0), true)] {
            let mut rt = open(size, &json!({ "hears": "meeting", "stage": "listening", "ms": 0 }));
            assert!(rt.find("pad-listen").is_some() && rt.find("note-m").is_some(), "another device listens");
            rt.update(|s, _| s.listen = Some(Listen::test("m", "/p", wisp_pad_api::Hears::Meeting)));
            rest(&mut rt);
            assert!(rt.find("listening").is_some() && rt.find("pad-m").is_none() && rt.find("pad-listen").is_none(), "{size:?}");
            assert_eq!(rt.find("listen-cancel").is_some(), small);
            press(&mut rt, "listen-pause");
            assert_eq!(rt.state.listen.as_ref().unwrap().phase, crate::listen::Phase::Paused);
            press(&mut rt, "listen-stop");
            assert!(rt.find("listen-stop").is_none(), "once is enough");
        }
    }
}
