//! Home says in a sentence what needs you, lets you answer there, then what is working and what finished.

use rune::{El, col, el, row, text};
use serde_json::Value;
use wisp_view::model::s;
use wisp_view::sections::Section;

use super::{Look, button, column, dot, header, ic, plus_minus, prompt, when, words};
use crate::clock::said;
use crate::compose::lower;
use crate::icons;
use crate::panel::{Item, Stand, Tab, ship_items};
use crate::state::{App, Page, now_ms};
use crate::theme;

/// How many finished tasks Home lists: the newest. The sidebar has them all.
const FINISHED: usize = 12;

#[must_use]
pub fn number(n: usize) -> String {
    const W: [&str; 10] = ["No", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine"];
    W.get(n).map_or_else(|| n.to_string(), |w| (*w).to_owned())
}

/// The sentence at the top: who needs you, else what the page is for.
#[must_use]
pub fn sentence(asking: usize) -> String {
    match asking {
        0 => "What should get done?".to_owned(),
        1 => "One task needs you".to_owned(),
        n => format!("{} tasks need you", number(n)),
    }
}

/// The same as a look may say it: what needs you is said as it is.
fn titled(app: &App, asking: usize) -> String {
    if asking == 0 && !app.shape.title.is_empty() { app.shape.title.clone() } else { sentence(asking) }
}

/// Finished, with a pull request nothing stands in the way of: it waits for you, as a question does.
#[must_use]
pub fn to_merge(t: &Value) -> Option<Item> {
    if s(t, "state") != "review" {
        return None;
    }
    ship_items(t).into_iter().find(|i| i.stand == Stand::Ready && i.number > 0)
}

/// Everything that needs you.
pub fn needs(app: &App) -> Vec<(&String, &Value)> {
    app.need.iter().filter_map(|id| Some((id, app.task(id)?))).collect()
}

/// What asks or failed, and what is ready to merge: looked for when a task changes, not as it's drawn.
pub fn in_need(app: &App) -> Vec<String> {
    let of = |sec: Section| app.list(sec).iter().filter_map(|id| Some((id, app.task(id)?)));
    of(Section::NeedsYou)
        .filter(|(_, t)| !halted_by_you(t) || cut(t) || to_merge(t).is_some())
        .filter(|(_, t)| s(t, "state") != "review" || stuck(t) || to_merge(t).is_some())
        .chain(of(Section::Scheduled).filter(|(_, t)| to_merge(t).is_some()))
        .map(|x| x.0.clone())
        .collect()
}

/// It ended without doing what was asked: signed out, at a limit, turned down, blocked or failed.
#[must_use]
pub fn stuck(t: &Value) -> bool {
    !matches!(s(t, "state"), "running" | "done") && (matches!(s(t, "status"), "blocked" | "failed" | "held") || cut(t))
}

/// Cut off with its wisp, not by you: it only needs a word to go on.
#[must_use]
pub fn cut(t: &Value) -> bool {
    wisp_view::sections::truthy(t, "stopped") && s(t, "preview").starts_with("wisp restarted")
}

/// The finished ones you stopped yourself.
#[must_use]
pub fn halted_by_you(t: &Value) -> bool {
    wisp_view::sections::truthy(t, "stopped") || (s(t, "state") == "error" && last_run(t).is_some_and(|r| s(r, "state") == "stopped"))
}

/// The workflow's run this task stands for, the last one.
fn last_run(t: &Value) -> Option<&Value> {
    t.get("workflowRuns")?.as_array()?.last()
}

fn of(app: &App, sec: Section) -> Vec<(&String, &Value)> {
    app.list(sec).iter().filter_map(|id| Some((id, app.task(id)?))).collect()
}

/// What's at work. Pinned tasks are in the list whatever their state; here each stands with its like.
#[must_use]
pub fn working(app: &App) -> Vec<(&String, &Value)> {
    let busy = of(app, Section::Pinned).into_iter().filter(|(_, t)| s(t, "state") == "running");
    of(app, Section::Working).into_iter().chain(busy).collect()
}

/// What ended and asks nothing, the newest first: finished, or stopped by you.
fn ended(app: &App) -> Vec<(&String, &Value)> {
    let still = of(app, Section::Pinned).into_iter().filter(|(_, t)| s(t, "state") != "running" && !stuck(t));
    let mut all: Vec<_> = of(app, Section::NeedsYou)
        .into_iter()
        .filter(|(_, t)| s(t, "state") == "review" && !stuck(t) && to_merge(t).is_none())
        .chain(still)
        .collect();
    all.sort_by_key(|(_, t)| std::cmp::Reverse(wisp_view::model::updated(t)));
    all
}

/// What finished, the newest first.
#[must_use]
pub fn finished(app: &App) -> Vec<(&String, &Value)> {
    ended(app).into_iter().filter(|(_, t)| !halted_by_you(t)).collect()
}

pub fn view(app: &App, l: &Look) -> El {
    if app.change.asking {
        let c = col().w_full().child(words("line", "What should change?", theme::title(), l.t.ink)).child(super::change::ideas(l));
        return col().w_full().h_full().child(header(None, None, Vec::new(), l)).child(column("new", c, l)).child(prompt::view(
            app,
            None,
            Vec::new(),
            l,
        ));
    }
    let (ask, work) = (needs(app), working(app));
    let (stop, done): (Vec<_>, Vec<_>) = ended(app).into_iter().partition(|(_, t)| halted_by_you(t));
    let wait: Vec<_> = of(app, Section::Scheduled).into_iter().filter(|(_, t)| to_merge(t).is_none()).collect();
    let bare = app.loaded && ask.is_empty() && work.is_empty() && wait.is_empty() && done.is_empty() && stop.is_empty();
    let mut c = col().w_full();
    if app.loaded && app.tasks.rows.is_empty() {
        c = c.child(first(app, l));
    } else if app.loaded {
        c = c.child(words("line", titled(app, ask.len()), theme::title(), l.t.ink));
        let sub: Vec<String> = [(work.len(), "working"), (wait.len(), "waiting"), (done.len(), "finished"), (stop.len(), "stopped")]
            .iter()
            .filter(|x| x.0 > 0)
            .map(|(n, w)| format!("{n} {w}"))
            .collect();
        if !sub.is_empty() {
            c = c.child(words("sub", sub.join(", "), theme::body(), l.t.mut_).mt(4.0));
        }
    }
    if app.newer().is_some() {
        c = c.child(newer(l).mt(16.0));
    }
    if let Some(o) = app.outage() {
        c = c.children(outage(app, o, l));
    }
    c = c.children(super::auto::asking(app, l));
    let spare = app.spare();
    if !spare.is_empty() {
        c = c.child(col().key("spare").w_full().mt(16.0).children(spare.iter().map(|x| spares(app, x, l))));
    }
    c = c.children(super::change::sections(app, false, l));
    if !ask.is_empty() {
        // the ones stuck on an agent that isn't answering are in its card
        let mut held: Vec<String> = app.outage().map(|o| app.stuck_on(o)).into_iter().flatten().map(|x| x.0).collect();
        // and the ones a restart cut off in the corner's, until it's answered
        held.extend(app.cut_card().into_iter().flat_map(|x| x.0));
        let ask: Vec<_> = ask.into_iter().filter(|x| !held.contains(x.0)).collect();
        c = c.child(col().key("asks").w_full().mt(24.0).gap(12.0).children(cards(app, &ask, l)));
    }
    if !work.is_empty() {
        c = c.child(section("Working", work.iter().map(|(id, t)| line(app, id, t, s(t, "title"), &doing(app, id, t), l)).collect(), l));
    }
    if !wait.is_empty() {
        c = c.child(section("Waiting", wait.iter().map(|(id, t)| line(app, id, t, s(t, "title"), &waits(t), l)).collect(), l));
    }
    if !done.is_empty() {
        c = c.child(over(app, "Finished", &done, l));
    }
    if !stop.is_empty() {
        c = c.child(over(app, "Stopped", &stop, l));
    }
    if bare {
        c = c.children(super::tips::view(app, l));
    }
    c = c.children(super::change::sections(app, true, l));
    let mut page = column("new", c, l);
    // a wheel over a plugin's own page moves this one from where it is
    if app.pieces.iter().any(|p| p.html.is_some()) {
        page = page.on_scroll_offset_state(|s: &mut App, at, _| s.change.down = at.offset[1]);
    }
    col().w_full().h_full().child(header(None, None, Vec::new(), l)).child(page).child(prompt::view(app, None, Vec::new(), l))
}

/// Before the first task: what this is, and a few to begin with.
fn first(app: &App, l: &Look) -> El {
    let named = !app.pick.project.is_empty();
    let starts: [(&str, &str); 3] = if named {
        [
            ("Explain this project", "Explain what this project does, how it's laid out and how to run it."),
            ("Fix one bug", "Find one real bug in this project, fix it, and show me how you know it's fixed."),
            ("Test what isn't", "Find the most important code here that has no test, and test it."),
        ]
    } else {
        [
            ("Make a small page", "Make a one-page website with a clock on it, and show it to me."),
            ("Look something up", "Compare three ways to back up my photos, and say which you'd pick."),
            ("Set up a project", "Start a new project for a small command-line tool, and ask me what it should do."),
        ]
    };
    col()
        .key("first")
        .w_full()
        .child(words("line", titled(app, 0), theme::title(), l.t.ink))
        .child(
            words("sub", "Write it below. An agent works on it, and this page says when it needs you.", theme::body(), l.t.mut_)
                .mt(4.0)
                .mb(16.0),
        )
        .children(starts.into_iter().enumerate().map(|(i, (name, words))| {
            row()
                .key(format!("start-{i}"))
                .role("button")
                .label(name)
                .focusable(true)
                .px(12.0)
                .mx(-12.0)
                .py(8.0)
                .radius(theme::round(8.0))
                .my(1.0)
                .hover_fill(l.t.up)
                .child(
                    col()
                        .grow(1.0)
                        .min_w(0.0)
                        .gap(2.0)
                        .child(text(name).font(theme::row_b()).color(l.t.ink))
                        .child(text(words).font(theme::row()).color(l.t.mut_).wrap().w_full()),
                )
                .on_press(move |s: &mut App, tx: &mut rune::Tx| {
                    s.write(words);
                    tx.focus("prompt", false);
                })
        }))
}

/// What's over, the newest first, with a way to put all of it away.
fn over(app: &App, name: &'static str, list: &[(&String, &Value)], l: &Look) -> El {
    let most = if app.opened.contains(&(name.to_owned(), 0)) { usize::MAX } else { FINISHED };
    let rows = list
        .iter()
        .take(most)
        .map(|(id, t)| line(app, id, t, s(t, "title"), &if name == "Stopped" { String::new() } else { first_line(s(t, "preview")) }, l))
        .collect();
    let ids: Vec<String> = list.iter().map(|(id, _)| (*id).clone()).collect();
    let more = list.len().saturating_sub(most);
    let mut sec = section(name, rows, l);
    if more > 0 {
        let fold = (name.to_owned(), 0);
        sec = sec.child(
            quiet(&format!("more-{name}"), &format!("{more} more"), l)
                .self_start()
                .mt(6.0)
                .on_press(move |s: &mut App| s.toggle_open(&fold)),
        );
    }
    let all = quiet(&format!("settle-all-{name}"), "Settle all", l).on_press(move |s: &mut App| s.settle_all(&ids));
    sec.child(row().key("all").absolute(0.0, 0.0).w_full().h(32.0).center_y().justify_end().child(all))
}

fn quiet(key: &str, name: &str, l: &Look) -> El {
    text(name.to_owned())
        .key(key.to_owned())
        .role("button")
        .focusable(true)
        .min_h(l.tall(28.0))
        .py(if l.finger { 12.0 } else { 4.0 })
        .my(if l.finger { -12.0 } else { -4.0 })
        .font(theme::small_b())
        .color(l.t.mut_)
        .hover_group()
        .group_color(l.t.ink)
}

/// A plan that resets soon with much of it left: a line, a way to use it, a way to put it away.
fn spares(app: &App, x: &crate::spare::Spare, l: &Look) -> El {
    let name = app.named(&x.agent, "").0;
    let whose = if x.account.is_empty() { name.clone() } else { format!("{name} ({})", x.account) };
    let when = super::spend::at(x.resets);
    let says = format!("{:.0}% of {whose}'s {} limit is unused, and it resets {when}", x.left * 100.0, x.label);
    let logo = crate::logos::of(&x.agent, &l.t).unwrap_or((&icons::CREW, l.t.mut_));
    let (go, no) = (x.clone(), x.clone());
    row()
        .key(format!("spare-{}", x.key))
        .w_full()
        .min_h(32.0)
        .gap(8.0)
        .center_y()
        .child(ic(logo.0, 16.0, logo.1))
        .child(text(says).font(theme::row()).color(l.t.mut_).wrap().grow(1.0).min_w(0.0))
        .child(super::desk::act("use", &format!("Use {name}"), l).on_press(move |s: &mut App| s.use_spare(&go)))
        .child(
            super::icon_button("hide", &icons::X, "Hide until it resets", l)
                .size(l.tall(28.0), l.tall(28.0))
                .on_press(move |s: &mut App| s.hide_spare(&no)),
        )
}

/// The app on this phone has a newer build.
fn newer(l: &Look) -> El {
    row()
        .key("newer")
        .w_full()
        .min_h(32.0)
        .gap(8.0)
        .center_y()
        .child(text("Update available").font(theme::row()).color(l.t.mut_).wrap().grow(1.0).min_w(0.0))
        .child(super::desk::act("newer-get", &format!("Open {}", crate::newer::STORE), l).on_press(App::get_newer))
        .child(
            super::icon_button("newer-hide", &icons::X, "Hide until the next one", l)
                .size(l.tall(28.0), l.tall(28.0))
                .on_press(App::put_off_newer),
        )
}

/// An agent whose maker isn't answering, and the tasks stuck on it: they go on elsewhere together, or stay.
fn outage(app: &App, o: &Value, l: &Look) -> Option<El> {
    let tasks = app.stuck_on(o);
    if tasks.is_empty() {
        return None;
    }
    let from = s(o, "agent").to_owned();
    let name = app.named(&from, "").0;
    let mins = ((now_ms() - o.get("since").and_then(Value::as_i64).unwrap_or(0)) / 60_000).max(1);
    let why = match s(o, "class") {
        "capacity" => format!("Its model has had no room for {mins} min. That's {name}'s side, not your plan."),
        "auth" => format!("The account has been turned away for {mins} min: signed out, or suspended."),
        _ => format!("Its servers have been failing for {mins} min. That's {name}'s side, not your plan."),
    };
    let go: Vec<String> = tasks.iter().filter(|t| !app.down.stay.contains(&t.0)).map(|t| t.0.clone()).collect();
    let rows = tasks.iter().map(|(id, title)| {
        let (on, id) = (!app.down.stay.contains(id), id.clone());
        let mark = if on { ic(&icons::CHECK, 14.0, l.t.ink) } else { el().size(14.0, 14.0) };
        row()
            .key(format!("stay-{id}"))
            .role("checkbox")
            .checked(on)
            .focusable(true)
            .w_full()
            .h(l.tall(28.0))
            .gap(8.0)
            .center_y()
            .child(mark)
            .child(text(title.clone()).font(theme::row()).color(if on { l.t.ink } else { l.t.mut_ }).truncate().grow(1.0).min_w(0.0))
            .on_press(move |s: &mut App| {
                if !s.down.stay.remove(&id) {
                    s.down.stay.insert(id.clone());
                }
            })
    });
    let mut c = col().key("outage").w_full().mt(24.0).px(16.0).py(16.0).gap(12.0).radius(theme::round(12.0)).fill(l.t.up).child(
        col()
            .w_full()
            .gap(4.0)
            .child(words(
                "title",
                format!("{name} isn't answering on {}", crate::member::count(tasks.len(), "task")),
                theme::strong(),
                l.t.ink,
            ))
            .child(words("why", why, theme::row(), l.t.mut_)),
    );
    c = c.child(col().w_full().children(rows));
    let mut acts = row().w_full().gap(8.0).flex_wrap();
    if let Some(to) = app.way_out(&from) {
        let (a, b, target, n) = (from.clone(), from.clone(), app.named(&to, "").0, go.len());
        let say = if n == 1 { format!("Move it to {target}") } else { format!("Move {n} to {target}") };
        let go_on = button("move-stuck", &say, true, l).opacity(if n == 0 || app.down.busy { 0.5 } else { 1.0 });
        acts = acts
            .child(go_on.on_press(move |s: &mut App| {
                if !go.is_empty() && !s.down.busy {
                    s.move_stuck(&a, &to, &go, false);
                }
            }))
            .child(
                button("move-else", "Another agent", false, l)
                    .fill(l.t.hov)
                    .on_press(move |s: &mut App, tx: &mut rune::Tx| s.way_out_menu(&b, "move-else", tx)),
            );
    } else {
        c = c.child(words("none", "No other agent is set up here. Add one in Settings, under Agents.", theme::row(), l.t.ink));
    }
    Some(c.child(acts.child(button("move-not", "Not now", false, l).fill(l.t.hov).on_press(move |s: &mut App| s.put_outage(&from)))))
}

/// What a waiting task waits for: its pull request or run, or the time its agent carries on.
#[must_use]
pub fn waits(t: &Value) -> String {
    if let Some(i) = ship_items(t).first() {
        return if i.number > 0 { format!("#{}: {}", i.number, i.words) } else { i.words.clone() };
    }
    let next = wisp_view::sections::later(t).iter().filter_map(|x| x.get("at").and_then(Value::as_i64)).min();
    match next {
        None => first_line(s(t, "preview")),
        Some(at) if at <= now_ms() => "Carries on in a moment".to_owned(),
        Some(at) => format!("Carries on {}", lower(&said(at, now_ms()))),
    }
}

#[must_use]
pub fn section(title: &str, rows: Vec<El>, l: &Look) -> El {
    super::desk::part(title, Vec::new(), rows, l)
}

/// What a working task is doing now, whose job it is, and how many help it.
fn doing(app: &App, id: &str, t: &Value) -> String {
    let live = first_line(s(t, "live"));
    let idle = match app.call_with(id) {
        Some(c) if c.held => "On hold",
        Some(_) => "On a call with you",
        None => "Starting",
    };
    let mut say = if live.is_empty() { idle.to_owned() } else { live };
    if let Some(m) = app.member(crate::crew::of(t)) {
        say = format!("{}: {say}", s(m, "name"));
    }
    match app.kids.get(id).map_or(0, Vec::len) {
        0 => {}
        1 => say.push_str(", one helper"),
        n => say = format!("{say}, {} helpers", number(n).to_lowercase()),
    }
    // the wisp says so only of one that's heavy on this computer
    if let Some(n) = t.pointer("/res/rss").and_then(Value::as_u64).filter(|n| *n > 0) {
        say = format!("{say}, using {} of memory", crate::stuff::size(n));
    }
    say
}

#[must_use]
pub fn first_line(x: &str) -> String {
    let x = crate::plain::plain(x);
    unmarked(x.lines().map(|l| l.trim_start_matches(['#', '>', '*', '-', ' ']).trim()).find(|l| !l.is_empty()).unwrap_or_default())
}

/// Words without the marks of bold and code, where they're drawn as they are.
pub fn unmarked(x: &str) -> String {
    x.replace("**", "").replace('`', "")
}

/// One task as a line: what it is, and one line under it. Under the pointer, what puts it away.
pub fn line(app: &App, id: &str, t: &Value, title: &str, under: &str, l: &Look) -> El {
    let go = id.to_owned();
    let mut words = col().grow(1.0).min_w(0.0).child(text(title.to_owned()).font(theme::row_b()).color(l.t.ink).truncate());
    if !under.is_empty() {
        words = words.child(text(under.to_owned()).font(theme::row()).color(l.t.mut_).truncate());
    }
    let lines = super::lines_said(t).filter(|_| !l.phone).unwrap_or_default();
    let whose = app.doer(t).map_or(String::new(), |m| s(m, "name").to_owned());
    let heard = [super::aloud(t, title), whose, under.to_owned(), lines];
    let heard = heard.into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(". ");
    let mut r = row()
        .key(format!("line-{id}"))
        .role("button")
        .label(heard)
        .focusable(true)
        .hover_group()
        .px(12.0)
        .py(8.0)
        .mx(-12.0)
        .gap(12.0)
        .center_y()
        .radius(theme::round(8.0))
        .my(1.0)
        .hover_fill(l.t.up)
        .child(super::dot_of(app, id, t, l).help(by(app, id, t)))
        .child(words);
    if !l.phone {
        r = r.children(plus_minus(t, l));
    }
    // the same columns on every line, whatever it can do: the agent's mark, then the time
    let time = row().min_w(30.0).justify_end().shrink_by(0.0).child(when(t, l));
    let end = if l.phone {
        // the face alone: a name would take the title's room
        row().gap(8.0).center_y().children(app.doer(t).map(|m| super::crew::face(m, 18.0))).child(time)
    } else {
        let seen = row().h(28.0).center_y().gap(12.0).child(who(app, id, t, l)).child(time);
        if s(t, "state") == "running" {
            seen
        } else if l.finger {
            // nothing hovers under a finger: the two stand beside the time, each with room for one
            row().shrink_by(0.0).gap(12.0).center_y().child(seen).child(quick(id, l))
        } else {
            el().shrink_by(0.0).min_w(QUICK).child(seen.w_full().justify_end().group_opacity(1.0, 0.0)).child(quick(id, l))
        }
    };
    let r = super::with_menu(r, id).child(end).on_press(move |s: &mut App| s.go(Page::Task(go.clone())));
    super::slide::swiped(app, id, super::slide::acts(app, id), r, 0.0, l)
}

/// Which agent does it, on which model and computer.
pub fn by(app: &App, id: &str, t: &Value) -> String {
    let (agent, model) = app.named(s(t, "agent"), s(t, "model"));
    let mut all = vec![agent, model, app.where_is(id)];
    all.retain(|x| !x.is_empty());
    all.join(", ")
}

/// Who did it: the crew member, or the agent's mark; and the computer when it isn't this one.
fn who(app: &App, id: &str, t: &Value, l: &Look) -> El {
    let logo = crate::logos::of(s(t, "agent"), &l.t).unwrap_or((&icons::CREW, l.t.mut_));
    let mut r = row().gap(8.0).center_y().help(by(app, id, t));
    if app.machine_of(id).is_some() {
        r = r.child(ic(&icons::CLOUD, 16.0, l.t.mut_)).child(text(app.where_is(id)).font(theme::small()).color(l.t.mut_));
    }
    r.child(app.doer(t).map_or_else(|| ic(logo.0, 16.0, logo.1), |m| super::crew::did(m, l)))
}

/// Two buttons side by side.
const QUICK: f32 = 60.0;

/// For later and Settle, where the agent and the time were.
fn quick(id: &str, l: &Look) -> El {
    let (a, b) = (id.to_owned(), id.to_owned());
    let one = |k: String, i: &'static rune::Icon, name: &str| {
        el().key(k)
            .role("button")
            .label(name.to_owned())
            .help(name.to_owned())
            .size(l.tall(28.0), l.tall(28.0))
            .center()
            .radius(theme::round(8.0))
            .hover_fill(l.t.hov)
            .child(ic(i, 16.0, l.t.mut_))
    };
    let place = row().key("quick").gap(2.0);
    let place = if l.finger { place } else { place.absolute(0.0, 0.0).w_full().justify_end().group_opacity(0.0, 1.0) };
    place
        .child(one(format!("later-{id}"), &icons::LATER, "For later").on_press(move |s: &mut App| s.back = Some(a.clone())))
        .child(one(format!("settle-{id}"), &icons::SETTLED, "Settle").on_press(move |s: &mut App| s.settle(&b)))
}

/// What a stopped task asks, in a line: its question, or why it failed.
pub fn asks(t: &Value) -> String {
    let q = t.pointer("/ext/wisp.runtime/ask/question").and_then(Value::as_str).unwrap_or_else(|| s(t, "question"));
    if !q.is_empty() {
        return unmarked(crate::plain::plain(q).trim_end());
    }
    let why = first_line(s(t, "preview"));
    if let Some(r) = last_run(t).filter(|r| why.is_empty() && s(r, "state") == "failed") {
        let bad = r.get("steps").and_then(Value::as_array).into_iter().flatten().filter(|x| s(x, "state") == "failed");
        let bad: Vec<String> = bad.map(super::runs::step_name).collect();
        return match &bad[..] {
            [] => format!("{} failed.", super::runs::run_name(r)),
            [one] => format!("{one} failed."),
            more => format!("{} steps failed, {} first.", more.len(), more[0]),
        };
    }
    if why.is_empty() && s(t, "state") == "error" { "It stopped with an error.".to_owned() } else { why }
}

/// What stopped it, when that's its agent's doing and not a question.
pub fn halted(app: &App, t: &Value) -> Option<String> {
    let name = app.named(s(t, "agent"), "").0;
    if s(t, "status") == "held" {
        return crate::ends::held(t.get("held")?, &name).map(|h| h.title);
    }
    match s(t, "stuck") {
        "capacity" => return Some(format!("{name}'s model has no room right now")),
        "server" => return Some(format!("{name}'s servers didn't answer")),
        "auth" => return Some(format!("{name} turned your account away")),
        _ => {}
    }
    if cut(t) {
        return Some("It was cut off when wisp restarted".to_owned());
    }
    Some(match s(t, "halt") {
        "signedOut" => format!("{name} is signed out"),
        "limit" => format!("{name} is at its usage limit"),
        "refused" => format!("{name} turned this down"),
        _ => return None,
    })
}

/// The same, or what went wrong in its own words.
pub fn failure(app: &App, t: &Value) -> Option<String> {
    let own = || matches!(s(t, "state"), "error" | "failed").then(|| first_line(s(t, "preview")).trim_end_matches('.').to_owned());
    halted(app, t).or_else(|| step_failed(t)).or_else(own).filter(|x| !x.is_empty())
}

/// A failed workflow's reason is its step's, without what the step printed.
fn step_failed(t: &Value) -> Option<String> {
    let run = last_run(t).filter(|r| s(r, "state") == "failed")?;
    let x = run.get("steps")?.as_array()?.iter().find(|x| s(x, "state") == "failed")?;
    let why = ["error", "why"].into_iter().map(|k| s(x, k)).find(|w| !w.is_empty()).unwrap_or_default();
    let why = why.split(" (it gave").next().unwrap_or_default();
    Some([s(x, "title"), why].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(": "))
}

/// A task that needs you, big enough to read, with what you can say right there.
pub fn card(app: &App, id: &str, t: &Value, l: &Look) -> El {
    let ready = to_merge(t);
    let said = ready.as_ref().map_or_else(
        || app.as_there(id, halted(app, t).unwrap_or_else(|| app.plainly(&asks(t)))),
        |i| format!("#{} is ready to merge", i.number),
    );
    let secret = app.wants.get(id).filter(|_| ready.is_none());
    let said = secret.map_or(said, |r| format!("{} asks for {}", app.named(s(t, "agent"), "").0, s(r, "name")));
    let go = id.to_owned();
    let mark = if ready.is_some() { super::asks(l) } else { dot(t, l) };
    let who = app.doer(t).map_or(String::new(), |m| format!(" {}.", s(m, "name")));
    let heard = format!("{said}{who} {}", super::aloud(t, s(t, "title")));
    let head = col()
        .key("open")
        .role("button")
        .label(heard)
        .focusable(true)
        .w_full()
        .gap(4.0)
        .child(text(said).font(theme::strong()).color(l.t.ink).wrap().max_lines(4).w_full())
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(mark)
                .child(text(s(t, "title").to_owned()).font(theme::row()).color(l.t.ink).grow(1.0).truncate())
                .children(app.doer(t).map(|m| super::crew::did(m, l)))
                .child(when(t, l)),
        )
        .on_press(move |s: &mut App| s.go(Page::Task(go.clone())));
    let mut card = col().key(format!("ask-{id}")).w_full().px(16.0).py(16.0).gap(12.0).radius(theme::round(12.0)).fill(l.t.up).child(head);
    let ask = t.pointer("/ext/wisp.runtime/ask").filter(|a| !a.is_null());
    if let Some(r) = secret {
        let (yes, no, ask, r) = (id.to_owned(), id.to_owned(), s(r, "id").to_owned(), r.clone());
        let why = s(&r, "reason").to_owned();
        card = card.children((!why.is_empty()).then(|| words("why", why, theme::row(), l.t.mut_).max_lines(3))).child(
            row()
                .gap(8.0)
                .child(
                    button(&format!("give-{id}"), "Answer", true, l)
                        .on_press(move |s: &mut App, tx: &mut rune::Tx| s.answer_secret(&yes, &r, tx)),
                )
                .child(button("refuse", "Don't", false, l).fill(l.t.line).on_press(move |s: &mut App| {
                    s.refuse_secret(&no, &ask);
                    s.wants(&no, None);
                })),
        );
    } else if let Some(a) = ask {
        let options: Vec<String> = super::task::options_of(a);
        if app.is_trying(id) {
            card = card.child(row().key("said").child(super::shine("Telling it", theme::row(), l)));
        } else if !options.is_empty() {
            card = card.child(super::task::answers(id, Some(s(a, "id")), &options, l.t.line, l));
        }
    } else if ready.is_some() {
        let (a, b) = (id.to_owned(), id.to_owned());
        card = card.child(
            row().gap(8.0).child(button(&format!("merge-{id}"), "Merge", true, l).on_press(move |s: &mut App| s.merge(&a))).child(
                button("look", "Look first", false, l).fill(l.t.line).on_press(move |s: &mut App| {
                    s.go(Page::Task(b.clone()));
                    s.show(Some(Tab::Review));
                }),
            ),
        );
    }
    card.children(way_on(app, id, t, l))
}

/// What gets a task going again that asks nothing: the goal's check once more, or its last message.
pub fn way_on(app: &App, id: &str, t: &Value, l: &Look) -> Option<El> {
    let b = |key: &str, name: &str, main: bool| {
        let b = button(&format!("{key}-{id}"), name, main, l);
        if main { b } else { b.fill(l.t.line) }
    };
    let me = id.to_owned();
    let to = me.clone();
    let acts = if unchecked(t) {
        let g = t.get("goal").cloned().unwrap_or_default();
        vec![
            b("recheck", "Check it again", true).on_press(move |s: &mut App| s.recheck(&me)),
            b("judges", "Change who checks", false).on_press(move |s: &mut App, tx: &mut rune::Tx| {
                s.go(Page::Task(to.clone()));
                s.edit_goal(&g, tx);
                s.open_pop(crate::state::Pop::Goal, tx);
            }),
        ]
    } else if let Some(r) = last_run(t).filter(|r| s(r, "state") == "failed") {
        let run = s(r, "id").to_owned();
        vec![b("see", "See how it went", true).on_press(move |s: &mut App| s.go(Page::Trace(me.clone(), run.clone())))]
    } else if let Some(h) =
        t.get("held").and_then(|h| crate::ends::held(h, "")).filter(|h| s(t, "status") == "held" && h.items.is_empty() && !h.busy)
    {
        vec![
            b("held-go", h.start, true).on_press(move |s: &mut App| s.release(&me, "start")),
            b("held-skip", "Skip this run", false).on_press(move |s: &mut App| s.release(&to, "skip")),
        ]
    } else if !stuck(t) || s(t, "status") == "held" || !s(t, "question").is_empty() {
        return None;
    } else if cut(t) {
        vec![b("on", "Carry on", true).on_press(move |s: &mut App| s.carry_on(&me))]
    } else if s(t, "halt") == "signedOut" {
        let agent = s(t, "agent").to_owned();
        vec![b("in", "Sign in", true).on_press(move |s: &mut App| s.sign_in_again(&me, &agent))]
    } else if matches!(s(t, "halt"), "limit" | "refused") {
        return None;
    } else {
        vec![b("again", "Try again", true).on_press(move |s: &mut App| s.try_again(std::slice::from_ref(&me)))]
    };
    (!app.is_trying(id)).then(|| row().gap(8.0).flex_wrap().children(acts))
}

/// Its goal's check came to nothing, which is the check's fault and not the work's.
#[must_use]
pub fn unchecked(t: &Value) -> bool {
    s(t, "question").starts_with("The goal can't be judged") && t.pointer("/goal/status").and_then(Value::as_str) == Some("out")
}

/// The ones an agent's same trouble stopped, as one card: its title is the trouble.
fn alike(app: &App, why: &str, list: &[(&String, &Value)], l: &Look) -> El {
    let rows = list.iter().map(|(id, t)| {
        let go = (*id).clone();
        let r = row()
            .key(format!("like-{id}"))
            .role("button")
            .label(super::aloud(t, s(t, "title")))
            .focusable(true)
            .h(if l.finger { 44.0 } else { 32.0 })
            .px(12.0)
            .mx(-12.0)
            .gap(8.0)
            .center_y()
            .radius(theme::round(8.0))
            .my(1.0)
            .hover_fill(l.t.line)
            .child(dot(t, l))
            .child(text(s(t, "title").to_owned()).font(theme::row()).color(l.t.ink).grow(1.0).min_w(0.0).truncate())
            .child(when(t, l))
            .on_press(move |s: &mut App| s.go(Page::Task(go.clone())));
        super::slide::swiped(app, id, super::slide::acts(app, id), super::with_menu(r, id), 0.0, l)
    });
    let ids: Vec<String> = list.iter().map(|x| x.0.clone()).filter(|id| !app.is_trying(id)).collect();
    let mut c = col().key(format!("alike-{why}")).w_full().px(16.0).py(16.0).gap(12.0).radius(theme::round(12.0)).fill(l.t.up);
    let n = crate::member::count(list.len(), "task");
    let title =
        if list.first().is_some_and(|x| cut(x.1)) { format!("{n} were cut off when wisp restarted") } else { format!("{why} on {n}") };
    // the rows bring their own air: the title sits as near them as a lone task's does
    c = c.child(col().w_full().gap(4.0).child(words("title", title, theme::strong(), l.t.ink)).child(col().w_full().children(rows)));
    if ids.is_empty() {
        return c;
    }
    let cut = list.iter().all(|x| cut(x.1));
    c.child(row().child(button("all-again", if cut { "Carry on with them" } else { "Try them again" }, true, l).on_press(
        move |s: &mut App| {
            if cut {
                for id in &ids {
                    s.carry_on(id);
                }
            } else {
                s.try_again(&ids);
            }
        },
    )))
}

/// The cards, in order, with those one trouble stopped together where the first of them stood.
fn cards(app: &App, ask: &[(&String, &Value)], l: &Look) -> Vec<El> {
    let why = |t: &Value| if s(t, "question").is_empty() && to_merge(t).is_none() { halted(app, t) } else { None };
    let mut out = Vec::new();
    let mut told: Vec<String> = Vec::new();
    for (id, t) in ask {
        let Some(w) = why(t) else {
            out.push(card(app, id, t, l));
            continue;
        };
        if told.contains(&w) {
            continue;
        }
        let same: Vec<(&String, &Value)> = ask.iter().filter(|x| why(x.1).as_ref() == Some(&w)).copied().collect();
        out.push(if same.len() > 1 { alike(app, &w, &same, l) } else { card(app, id, t, l) });
        told.push(w);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::{first_line, sentence, stuck, to_merge, waits};

    #[test]
    fn the_first_page_says_who_needs_you_in_a_sentence() {
        assert_eq!(sentence(3), "Three tasks need you");
        assert_eq!(sentence(1), "One task needs you");
        assert_eq!(sentence(0), "What should get done?");
        assert_eq!(sentence(14), "14 tasks need you");
    }

    #[test]
    fn a_pull_request_with_nothing_in_its_way_needs_you_and_one_still_checked_waits() {
        let t = |state: &str, checks: serde_json::Value| serde_json::json!({ "state": state, "pr": { "number": 7, "state": "OPEN", "checks": checks } });
        let ok = serde_json::json!({ "pass": 3, "fail": 0, "pending": 0 });
        assert_eq!(to_merge(&t("review", ok.clone())).map(|i| i.number), Some(7));
        assert!(to_merge(&t("running", ok)).is_none(), "its agent is still at it");
        let busy = t("review", serde_json::json!({ "pass": 1, "fail": 0, "pending": 2 }));
        assert!(to_merge(&busy).is_none());
        assert!(waits(&busy).starts_with("#7: "), "{}", waits(&busy));
    }

    #[test]
    fn a_task_that_stopped_short_needs_you_until_it_goes_on() {
        let t = |state: &str, status: &str| serde_json::json!({ "state": state, "status": status });
        assert!(stuck(&t("review", "blocked")) && stuck(&t("review", "failed")));
        assert!(!stuck(&t("review", "done")) && !stuck(&t("running", "blocked")) && !stuck(&t("done", "failed")));
    }

    #[test]
    fn a_preview_line_is_words_not_markdown() {
        assert_eq!(first_line("\n## **Fixed** the `retry`\nmore"), "Fixed the retry");
        assert_eq!(super::asks(&serde_json::json!({ "question": "**Run** `aws login`?\n" })), "Run aws login?");
    }
}
