//! One task: what you asked, the steps while it works (folded once it ends), and the answer in prose.

use std::collections::BTreeSet;

use rune::{El, col, el, row, text};
use rune_kit::markdown::Markdown;
use serde_json::{Value, json};
use wisp_runtime_api::feed::{Density, Item, ItemKind, ItemStatus, Prefs, Row, RowKind};
use wisp_runtime_api::feed_project::project;
use wisp_runtime_api::feed_reduce::Reducer;
use wisp_runtime_api::feed_words::{Mark, duration, opens, relative, said};
use wisp_view::model::s;
use wisp_view::sections::Section;

use super::{COLUMN, Look, blocks, button, ends, header, ic, icon_button, prompt, work};
use crate::icons;
use crate::panel::can_ship;
use crate::state::{App, Page, Turn};
use crate::theme;

pub fn view(app: &App, id: &str, l: &Look) -> El {
    let Some(t) = app.task(id) else {
        let c = col().w_full().child(super::words(
            "gone",
            if app.loaded { "This task isn't here any more." } else { "Opening" },
            theme::body(),
            l.t.mut_,
        ));
        return col().w_full().h_full().child(header(None, None, Vec::new(), l)).child(super::column("task", c, l));
    };
    let room = l.width - l.side;
    let mid = middle(app, id, t, super::panel::taken(app, room, l), Stands::Page, l);
    let panel = app.panel.tab.is_some();
    if l.phone && !panel && app.panel.activity {
        return super::activity::page(app, id, l);
    }
    let panel = panel.then(|| super::panel::view(app, id, room, l));
    if l.phone || panel.is_none() {
        return super::slide::beside(app, mid.w_full(), panel, l);
    }
    row().w_full().h_full().children((!super::panel::wide(app, room)).then_some(mid)).children(panel)
}

/// How a task stands on the page.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Stands {
    /// the page is its own, with its panel
    Page,
    /// alone where there may be several
    Alone,
    /// one of several, and the one you're in
    One,
}

/// The conversation with its bar and its prompt box. `taken`: what stands beside it in the room `l` says.
pub fn middle(app: &App, id: &str, t: &Value, taken: f32, how: Stands, l: &Look) -> El {
    // a call's agent is done after every answer, and the call isn't
    let gone = put_away(t) && !app.calling(id);
    let acts = acts(app, id, t, gone, l);
    let lead = s(t, "parentId").to_owned();
    let under = if let Some(p) = app.task(&lead) {
        let u = format!("{} {}", if wisp_view::model::is_side(t) { "beside" } else { "helping" }, s(p, "title"));
        vec![(u.chars().count(), text(u).font(theme::small()).color(l.t.mut_).truncate())]
    } else {
        whereabouts(app, id, t, l)
    };
    // what the panel takes isn't there for a picture or your words
    let look = Look { width: l.width - taken, ..*l };
    let feed = feed(app, id, &look);
    let tight = tight(app, l);
    let led =
        Look { trail: if app.panel.tab.is_some() { 0.0 } else { l.trail }, ..if lead.is_empty() && !app.pad.back { *l } else { l.led() } };
    let mut head = if how == Stands::One {
        super::tiles::bar(app, id, t, true, under, acts, &led)
    } else {
        super::header_by(
            Some(s(t, "title")),
            app.doer(t).map(|m| super::crew::doer(m, l)),
            // beside the panel there's room for the title only
            if !tight && (app.panel.tab.is_none() || !lead.is_empty()) { under } else { Vec::new() },
            acts,
            &led,
        )
    };
    head = super::pad::led(app, super::with_menu(head, id), &lead, l);
    if !lead.is_empty() && l.phone {
        let to = lead.clone();
        let whose = app.task(&lead).map_or("another task", |p| s(p, "title")).to_owned();
        head = col().w_full().child(head).child(
            row()
                .key("to-lead")
                .role("button")
                .label("Back to the lead")
                .focusable(true)
                .w_full()
                .h(40.0)
                .px(12.0)
                .gap(8.0)
                .center_y()
                .child(super::ic(&icons::BACK, 16.0, l.t.mut_))
                .child(text(format!("Helping {whose}")).font(theme::row()).color(l.t.mut_).truncate().shrink().min_w(0.0))
                .on_press(move |s: &mut App| s.go(Page::Task(to.clone()))),
        );
    } else if !lead.is_empty() {
        head = row()
            .w_full()
            .pl(12.0 + l.inset())
            .center_y()
            .child(icon_button("to-lead", &icons::BACK, "Back to the lead", l).on_press(move |s: &mut App| s.go(Page::Task(lead.clone()))))
            .child(head.shrink());
    }
    // the feed says it handed work over; how those stand is over the box, in sight wherever you've scrolled to
    let told = || {
        work::helpers(app, id, l)
            .into_iter()
            .chain(super::ways::same_job(app, t, l))
            .chain(super::ways::overlaps(app, t, l))
            .chain(super::used::nearly(app, id, t, l))
            .chain(super::preview::asks(app, id, l))
            .chain(super::share::asks(app, id, l))
    };
    // while you type on a phone they'd push the box and its Send under the keyboard: they're back when it goes
    let over: Vec<El> = (!l.cramped())
        .then(told)
        .into_iter()
        .flatten()
        .chain(super::preview::notes(app, l))
        .chain(super::vault::asks(app, id, l))
        .collect();
    // a run's own task has no agent to write to: the wisp would refuse it
    // nor does a call while it goes on, or one that is a part of another task: you talk to its agent by calling
    let talks = super::call::was(t).is_some_and(|over| over.is_none() || !s(t, "parentId").is_empty());
    let foot = if super::runs::only(t) || talks {
        row()
            .key("dock")
            .w_full()
            .justify_center()
            .child(prompt::dock(l).children(super::call::line(app, l)).children(over).child(prompt::beside_it(app, id, None, 0.0, l)))
    } else {
        prompt::view(app, Some(id), over, l)
    };
    let talk = col().grow(1.0).min_w(0.0).h_full();
    let talk = if crate::term::in_terminal(t) {
        talk.child(super::shell::view(app, id, 0, &crate::term::Place::Half(false), l))
    } else {
        talk.children(super::seek::view(app, l)).child(feed).children(latest(app, id, l)).child(foot)
    };
    let room = l.width - l.side;
    // one of several has its own room, with no panel in it
    let panel = if how == Stands::Page && app.panel.tab.is_some() { super::panel::width(app, room) } else { 0.0 };
    let talk = super::activity::beside(app, id, talk, room - panel, l);
    col().grow(1.0).min_w(0.0).h_full().child(head).child(talk).children(super::change::opened(app, l))
}

/// Where a task works: its project's folder, its branch, and its own worktree when it has one.
fn whereabouts(app: &App, id: &str, t: &Value, l: &Look) -> Vec<(usize, El)> {
    let one = |key: &'static str, i: &'static rune::Icon, name: &str, says: String| {
        let e = row()
            .key(key)
            .role("button")
            .label(says.clone())
            .help(says)
            .focusable(true)
            .h(l.tall(28.0))
            .gap(6.0)
            .center_y()
            .child(ic(i, 14.0, l.t.mut_))
            .child(text(name.to_owned()).font(theme::small()).color(l.t.mut_).truncate().shrink().min_w(0.0));
        (name.chars().count() + 3, e)
    };
    let here = app.is_here(id);
    let opens = |(n, e): (usize, El), path: &str| {
        let path = path.to_owned();
        let e = e.on_press(
            move |s: &mut App, tx: &mut rune::Tx| {
                if here { s.reveal(&path, tx) } else { s.copied(path.clone(), "its path", tx) }
            },
        );
        (n, e)
    };
    let does = if here { "Show the folder" } else { "Copy the path" };
    let (cwd, project) = (s(t, "cwd").trim_end_matches('/'), app.project(t));
    let tree = tree_of(cwd);
    let root = app.tasks.projects.list.iter().find(|p| p.id == project).map(|p| p.path.clone()).filter(|p| !p.is_empty());
    let root = root.unwrap_or_else(|| if tree.is_none() { cwd.to_owned() } else { String::new() });
    let mut all = vec![if root.is_empty() {
        one("at-project", &icons::FOLDER, &project, project.clone())
    } else {
        opens(one("at-project", &icons::FOLDER, &project, format!("{does}: {root}")), &root)
    }];
    let branch = s(t, "branch").to_owned();
    // a worktree named after its branch says it already
    if !branch.is_empty() && !tree.is_some_and(|x| x.ends_with(branch.trim_start_matches("wisp/"))) {
        let (n, e) = one("at-branch", &icons::BRANCH, &branch, format!("Copy the branch: {branch}"));
        all.push((n, e.on_press(move |s: &mut App, tx: &mut rune::Tx| s.copied(branch.clone(), "its branch", tx))));
    }
    if let Some(x) = tree {
        let (n, e) = opens(one("at-tree", &icons::TREE, x, format!("Its own worktree. {does}: {cwd}")), cwd);
        all.push((n.min(26), e.max_w(180.0)));
    }
    all
}

/// The name of the worktree a folder is in, when it is one made for a task.
fn tree_of(cwd: &str) -> Option<&str> {
    let (_, x) = cwd.split_once("/worktrees/")?;
    x.split('/').next().filter(|x| !x.is_empty())
}

/// The way back to the end, over the prompt box while you're far from it.
fn latest(app: &App, id: &str, l: &Look) -> Option<El> {
    let id = app.spot.away.then(|| id.to_owned())?;
    let b = icon_button("latest", &icons::DOWN, "To the latest", l)
        .help("To the latest")
        .fill(l.t.up)
        .border(1.0, l.t.line)
        .radius(20.0)
        .on_press(move |s: &mut App, tx: &mut rune::Tx| s.latest(&id, tx));
    Some(el().key("latest-at").w_full().h(0.0).shrink_by(0.0).child(if l.phone {
        // out of the way of the words
        row().absolute(0.0, -52.0).w_full().px(12.0).justify_end().child(b)
    } else {
        row().absolute(0.0, -46.0).w_full().justify_center().child(row().w_full().max_w(l.col).justify_end().child(b))
    }))
}

/// How far over the prompt box the conversation starts to fade.
const FADE: f32 = 48.0;

/// The task's turns, one a row, built only while it's on screen; what follows the last turn is the last row.
pub fn feed(app: &App, id: &str, l: &Look) -> El {
    let pad = if l.phone { 16.0 } else { 24.0 };
    let (look, of) = (*l, id.to_owned());
    let place = move |x: El| row().w_full().justify_center().child(x.w_full().max_w(look.col + pad * 2.0).px(pad));
    let whose = id.to_owned();
    let turns = col().key("turns").w_full().growth(rune::GrowthSpec::default()).virtual_rows(
        app.turns_of(id).len() + 1,
        TURN_H,
        move |s: &App, i| s.turns_of(&whose).get(i).map_or("tail".into(), |t| t.id.as_str().into()),
        move |s: &App, i| {
            let turns = s.turns_of(&of);
            match turns.get(i) {
                Some(turn) => place(turn_view(s, &of, turn, i + 1 == turns.len() && s.just_said(&of).is_none(), &look)),
                None => place(tail(s, &of, &look)).pb(24.0),
            }
        },
    );
    let here = matches!(&app.page, Page::Task(p) if p == id);
    let beside = !here && app.tile(id);
    let follow = rune::ScrollSpec { stick_bottom: !(here && app.spot.still || beside && app.spot.stays(id)) };
    // what goes on below fades out before what stands over the box; at the end nothing does, and the last line is whole
    let fade = rune::ScrollFade::feather(FADE).end_only();
    let all = col().key(crate::spot::feed(id)).grow(1.0).min_h(0.0).w_full().scroll(follow);
    // faded, it's drawn as one layer, and a page that runs in it would be a blank
    let mut all = if app.runs_in(id) { all } else { all.scroll_fade(fade) };
    if here {
        let of = id.to_owned();
        all = all.on_scroll_offset_state(move |s: &mut App, at, tx| s.scrolled(&of, at, tx));
    } else if beside {
        let of = id.to_owned();
        all = all.on_scroll_offset_state(move |s: &mut App, at, tx| s.scrolled_by(&of, at, tx));
    }
    all.child(turns)
}

/// A side discussion in the panel: its turns, and a box to answer in.
pub fn beside(app: &App, l: &Look) -> El {
    let Some(b) = &app.beside else { return el() };
    let id = b.t.task.as_str();
    if app.task(id).is_none() {
        return super::words("opening", "Opening", theme::row(), l.t.mut_).px(20.0);
    }
    let w = super::panel::width(app, l.width - l.side);
    // inside the panel the room is the panel's
    let look = Look { width: w + l.side, trail: 0.0, col: COLUMN, ..*l };
    let now =
        b.turns.last().filter(|_| b.t.running().is_some()).map(|_| row().px(4.0).child(super::shine("Working on it", theme::row(), l)));
    col().key("beside").grow(1.0).min_h(0.0).w_full().child(feed(app, id, &look)).children(
        // a call that's over has nobody to write to
        app.task(id)
            .is_none_or(|t| super::call::was(t).is_none())
            .then(|| col().w_full().px(16.0).pb(16.0).gap(8.0).children(now).child(prompt::small(app, id, &look))),
    )
}

/// Out of the way, whatever still waits in it: settled with a time to come back at counts too.
fn put_away(t: &Value) -> bool {
    matches!(Section::of(t), Section::Done | Section::Archived | Section::Later) || s(t, "state") == "done"
}

/// Beside a wide panel there's room for the title only, and for marks instead of names.
pub fn tight(app: &App, l: &Look) -> bool {
    let room = l.width - l.side;
    !l.phone && app.panel.tab.is_some() && room - super::panel::width(app, room) < 480.0
}

/// What you can do with the task, at the end of its header.
fn acts(app: &App, id: &str, t: &Value, gone: bool, l: &Look) -> Vec<El> {
    // one that waits for a secret runs all the same. Its Stop is the prompt box's button
    let working = s(t, "state") == "running" || app.wants.contains_key(id) || app.just_said(id).is_some();
    let idv = id.to_owned();
    let mut acts: Vec<El> = Vec::new();
    let news = app.panel.tab.is_none() && app.side_news(id);
    // at the corner of the button's 16 px mark, whatever the button's size
    let mid = l.tall(32.0) / 2.0;
    let dot = |b: El| b.child(el().key("news").absolute(mid + 6.0, mid - 12.0).size(6.0, 6.0).radius(3.0).fill(l.t.fin));
    if !l.phone {
        let listed = app.panel.activity;
        let list =
            icon_button("activity-open", &icons::LIST, "Activity", l).help("Activity").expanded(listed).on_press(App::toggle_activity);
        // a narrow one of several keeps the room for its title: the menu has Activity too
        if listed || !app.tiled() || l.width - l.side >= 480.0 {
            acts.push(if listed { list.fill(l.t.up) } else { list });
        }
        let side = icon_button("panel-open", &icons::SIDE, "Side panel", l).help("Side panel").on_press(App::toggle_panel);
        acts.push(if app.panel.tab.is_some() {
            side.fill(l.t.up)
        } else if news {
            dot(side.label("Side panel, a side discussion has news").on_press(App::open_sides))
        } else {
            side
        });
    }
    acts.splice(0..0, super::share::watched(app, id, l));
    acts.splice(0..0, super::change::buttons(app, id, l));
    let of = idv.clone();
    let more = icon_button("more", &icons::MORE, "More", l)
        .help("What this task can do")
        .on_press(move |s: &mut App, tx: &mut rune::Tx| s.open_task_menu(&of, "more", tx));
    // a phone has no panel button: its sides are in this menu, under Show
    acts.push(if l.phone && news { dot(more.label("More, a side discussion has news")) } else { more });
    if gone {
        // beside it on the smallest phones its name has no room; the menu has it too
        if l.width >= 350.0 {
            acts.push(button("bring", "Bring back", false, l).on_press(move |s: &mut App| s.bring_back(&idv)));
        }
    } else if l.phone && (working || !s(t, "parentId").is_empty()) {
        // once its answer is in, they stand under it by name
        let other = idv.clone();
        // on a small phone or with large words its name needs the room; the menu has it too
        if l.width >= 350.0 {
            acts.push(
                icon_button(&format!("later-{id}"), &icons::LATER, "For later", l)
                    .on_press(move |s: &mut App| s.back = Some(other.clone())),
            );
        }
        acts.push(icon_button("settle", &icons::SETTLED, "Settle", l).on_press(move |s: &mut App| s.settle(&idv)));
    } else if let Some(name) = can_ship(t).filter(|_| !working && (!app.tiled() || l.width - l.side >= 520.0)) {
        // Review has a next step of its own at its foot
        acts.push(button("ship-it", &name, !app.in_sight(crate::panel::Tab::Review), l).on_press(App::ship_sheet));
    }
    acts
}

/// What follows the last turn: who helps, what it asks, and what to do with it once it's done.
fn tail(app: &App, id: &str, l: &Look) -> El {
    let mut c = col().w_full();
    let runs = app.task(id).map_or_default(|t| super::runs::view(app, id, t, l));
    let first = app.first_words(id).filter(|_| runs.is_empty() && app.away(id).is_none());
    if let Some(turn) = &first {
        // where its turn draws them, so nothing moves when it's there
        c = c.child(col().w_full().mt(12.0).child(super::sender::view(app, id, turn, l).unwrap_or_else(|| asked(app, id, turn, l))));
    } else if app.turns_of(id).is_empty() && runs.is_empty() {
        c = c.child(match app.away(id) {
            Some((name, true)) => {
                let say = text(format!("Waking {name}")).font(theme::body()).color(l.t.mut_);
                row().key("waking").gap(8.0).center_y().child(say)
            }
            Some((name, false)) => {
                super::words("away", format!("{name} can't be reached. This task shows once it can."), theme::body(), l.t.mut_)
            }
            None => super::words("opening", "Opening", theme::body(), l.t.mut_),
        });
    }
    c = c.children(super::rewind::gone(app, id, l));
    let soon = app.just_said(id);
    if let Some(turn) = soon {
        let ask = app.open_of(id).and_then(wisp_view::model::Transcript::ask).filter(|a| app.just_answered(id) && !a.is_approval());
        let said = match ask {
            Some(a) => answered("ask", &app.plainly(&a.question), &turn.prompt, l),
            None => asked(app, id, turn, l),
        };
        c = c.child(col().w_full().mt(12.0).child(said)).child(work::doing_line("Thinking", String::new(), l));
    }
    // a task beside this one has its own last turn, and says so over its own box
    if matches!(&app.page, Page::Task(p) if p == id) && soon.is_none() && (!steps_say(app) || app.is_stopping(id)) {
        c = c.children(app.task(id).and_then(|t| {
            let ready = first.is_some().then(|| ("Preparing".to_owned(), String::new()));
            let ready = if app.is_stopping(id) { Some(("Stopping".to_owned(), String::new())) } else { ready };
            work::now(t, ready.or_else(|| doing(app)), l)
        }));
    }
    c = c.children(super::saved::offer(app, id, l)).children(runs).children(proposals(app, id, l));
    c = c.children(
        app.open_of(id)
            .into_iter()
            .flat_map(wisp_view::model::Transcript::btw)
            .filter(|x| !app.is_going("runtime.btw.drop", &json!({ "id": id, "btwId": s(x, "id") })))
            .map(|x| aside(id, &x, l)),
    );
    if soon.is_some() {
        return c;
    }
    // an answered question can outlive its answer until the next one
    let working = app.task(id).is_some_and(|t| s(t, "state") == "running");
    // nor is a task you settled waiting for you
    let gone = app.task(id).is_some_and(put_away);
    if let Some(a) = app.open_of(id).and_then(wisp_view::model::Transcript::ask).filter(|_| !working && !gone) {
        c = c.child(
            asking("ask", l)
                .mt(20.0)
                .child(question(&app.plainly(&a.question), l))
                .children((!a.options.is_empty()).then(|| answers(id, Some(&a.id), &a.options, l.t.up, l)))
                .children(app.task(id).and_then(|t| super::home::way_on(app, id, t, l))),
        );
    }
    let ended = app.open_of(id).is_some_and(|o| o.running().is_none()) && !working;
    let asks = app.open_of(id).and_then(wisp_view::model::Transcript::ask).is_some();
    if ended
        && !asks
        && !app.is_trying(id)
        && app.task(id).is_some_and(|t| {
            wisp_view::sections::truthy(t, "stopped") && !wisp_view::sections::truthy(t, "queueHeld") && s(t, "state") == "review"
        })
    {
        let me = id.to_owned();
        c = c
            .child(row().key("go-on").mt(16.0).child(button("carry-on", "Carry on", true, l).on_press(move |s: &mut App| s.carry_on(&me))));
    }
    let settles = !app.calling(id) && app.task(id).is_some_and(|t| !put_away(t) && s(t, "parentId").is_empty());
    if let Some(at) = app.task(id).filter(|t| put_away(t)).and_then(super::lists::back) {
        let when = crate::compose::lower(&crate::clock::said(at, crate::state::now_ms()));
        c = c.child(super::words("comes-back", format!("Back {when}"), theme::row(), l.t.mut_).mt(24.0));
    }
    if ended && settles {
        c = c.child(work::away(app, id, l));
    }
    c
}

/// Changes a side discussion wants made here: this task had the file open, so they wait for you.
fn proposals(app: &App, id: &str, l: &Look) -> Vec<El> {
    let list = app.task(id).and_then(|t| t.pointer("/ext/wisp.runtime/proposals")).and_then(Value::as_array).into_iter().flatten();
    list.enumerate()
        .map(|(n, p)| {
            let b = json!({ "type": "diff", "file": s(p, "path"), "before": s(p, "before"), "after": s(p, "after") });
            let (side, me) = (s(p, "side").to_owned(), s(p, "id").to_owned());
            let rule = |b: El, cmd: &'static str| super::parts::runs(app, b, id, cmd, json!({ "id": id, "proposal": me }), "");
            col()
                .key(format!("wants-{me}"))
                .w_full()
                .mt(20.0)
                .child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .center_y()
                        .child(text("A side discussion wants to change this").font(theme::strong()).color(l.t.ink).grow(1.0).truncate())
                        .child(super::desk::act("from", s(p, "sideTitle"), l).on_press(move |s: &mut App| s.go(Page::Task(side.clone())))),
                )
                .child(blocks::view(app, id, &b, n, false, l).mt(4.0))
                .child(
                    row()
                        .gap(8.0)
                        .mt(8.0)
                        .child(rule(button("take", "Change it", true, l), "runtime.proposal.apply"))
                        .child(rule(button("leave", "Don't", false, l), "runtime.proposal.discard")),
                )
        })
        .collect()
}

/// A question's card while it waits for you: what it asks and its answers go in it.
pub(super) fn asking(key: &str, l: &Look) -> El {
    let dot = el().size(8.0, 8.0).radius(4.0).fill(l.t.ask);
    let waits = text("Needs your answer").font(theme::small_b()).color(l.t.ask);
    outlined(key, l).py(16.0).gap(12.0).child(row().gap(8.0).center_y().child(dot).child(waits))
}

/// A question's card once it has its answer. `picked` is empty when the answer is in your own words, under it.
pub(super) fn answered(key: &str, question: &str, picked: &str, l: &Look) -> El {
    let (first, rest) = lead(question);
    let asks = super::home::unmarked(if first.is_empty() { rest } else { first });
    let words = |k: &str, words: String, font, ink| text(words).key(k.to_owned()).font(font).color(ink).wrap_anywhere().selectable(true);
    let picked = (!picked.is_empty()).then(|| {
        let mark = el().mt(4.0).shrink_by(0.0).child(ic(&icons::CHECK, 14.0, l.t.fin));
        let picked = words("picked", picked.to_owned(), theme::row_b(), l.t.ink).grow(1.0).min_w(0.0);
        row().w_full().gap(8.0).items_start().child(mark).child(picked)
    });
    outlined(key, l).py(12.0).gap(4.0).child(words("q", asks, theme::row(), l.t.mut_).w_full()).children(picked)
}

pub(super) fn outlined(key: &str, l: &Look) -> El {
    col().key(key.to_owned()).w_full().px(16.0).radius(theme::round(12.0)).border(1.0, l.t.line)
}

/// What it asks stands out, what it says about it reads as an answer does.
fn question(words: &str, l: &Look) -> El {
    let (asked, about) = lead(words);
    let part = |key: &str, words: &str, font| {
        (!words.is_empty()).then(|| {
            let style = crate::reading(&l.t).body_font(font);
            marked(key, words, false, l).style(style).build(&crate::kit(&l.t)).w_full()
        })
    };
    let asked = part("ask-q", asked, theme::strong());
    col().w_full().gap(8.0).children(asked).children(part("ask-about", about, theme::body()))
}

/// A question's first paragraph, and what follows it. One that begins with a list, a heading or code has none.
fn lead(words: &str) -> (&str, &str) {
    let words = words.trim();
    let block = |line: &str| {
        let line = line.trim_start();
        let after = line.trim_start_matches(|c: char| c.is_ascii_digit());
        ["- ", "* ", "+ ", "#", ">", "```", "|"].iter().any(|m| line.starts_with(m))
            || after.len() < line.len() && (after.starts_with(". ") || after.starts_with(") "))
    };
    let mut at = 0;
    for line in words.split_inclusive('\n') {
        if line.trim().is_empty() || block(line) {
            break;
        }
        at += line.len();
    }
    (words[..at].trim_end(), words[at..].trim_start_matches(['\r', '\n']))
}

/// A question asked on the side, and what came back.
fn aside(id: &str, x: &Value, l: &Look) -> El {
    let (task, me) = (id.to_owned(), s(x, "id").to_owned());
    let said = match (s(x, "answer"), s(x, "error")) {
        ("", "") => row().gap(8.0).center_y().mt(8.0).child(text("Asking on the side").font(theme::row()).color(l.t.mut_)),
        ("", e) => super::wrong("aside-failed", e, l).mt(6.0),
        // the wisp marks a report's state with a sign and a word: here it's only the answer
        (a, _) => prose(&format!("aside-{me}"), &a.replace("✅ **Done** — ", ""), false, l),
    };
    col()
        .key(format!("btw-{me}"))
        .w_full()
        .mt(20.0)
        .px(16.0)
        .py(12.0)
        .radius(theme::round(12.0))
        .border(1.0, l.t.line)
        .child(
            row()
                .w_full()
                .center_y()
                .gap(8.0)
                .child(text(s(x, "question").to_owned()).font(theme::strong()).color(l.t.ink).grow(1.0).min_w(0.0).wrap())
                .child(icon_button("aside-drop", &icons::X, "Take it away", l).on_press(move |s: &mut App| {
                    s.press(&task, "runtime.btw.drop", json!({ "id": task, "btwId": me }), "");
                    if let Some(o) = &mut s.open {
                        o.asked.retain(|x| wisp_view::model::s(x, "id") != me);
                    }
                })),
        )
        .child(said)
}

/// A turn's height until it has been laid out once.
const TURN_H: f32 = 260.0;

pub(super) fn turn_view(app: &App, id: &str, turn: &Turn, last: bool, l: &Look) -> El {
    if let Some(line) = super::sender::folded(app, id, turn, l) {
        return line;
    }
    let (of, task) = (turn.id.clone(), id.to_owned());
    let mut c = col()
        .key(format!("turn-{}", turn.id))
        .w_full()
        .mt(12.0)
        // one drag takes words from anywhere in it
        .selection_group(true)
        .on_secondary_press(move |s: &mut App, at: rune::PointerPress, tx: &mut rune::Tx| s.turn_menu(&task, &of, None, at, tx))
        .child(super::sender::view(app, id, turn, l).unwrap_or_else(|| asked(app, id, turn, l)));
    // words of the page's own task can be spoken about; the one beside has no place for comments to wait
    if app.draft_key() == id && !matches!(turn.status.as_str(), "running" | "queued") {
        let me = turn.id.clone();
        c = c
            .on_pointer_move_local(|s: &mut App, p: rune::PointerEvent, tx: &mut rune::Tx| {
                s.at.set([p.window_x, p.window_y]);
                tx.live_only();
            })
            .on_selection_change(move |s: &mut App, x: &rune::SelectionChange, tx: &mut rune::Tx| s.picking(&me, "Answer", x, tx));
    }
    let Some(o) = app.open_of(id) else { return el() };
    c = c.children(ends::went_on(app, turn, l));
    let rows = &turn.feed(o, &app.feed_prefs()).1;
    let live = !matches!(turn.status.as_str(), "done" | "error" | "stopped" | "");
    // the feed carries the answer too, unless this turn came as a stub (its words only)
    let prose_in_rows = rows.iter().any(|r| matches!(r.kind, RowKind::Answer | RowKind::Prose));
    // the wisp gives a finished answer as blocks, its words among them as markdown and in their place: then the feed's
    // own copy of those words isn't drawn too
    let halt = ends::halt(app, id, turn, last, l);
    // its card says why it stopped: the same words as an answer would say it twice
    let short = halt.is_some();
    // a failure's blocks say why, once: neither the words before them nor what it printed are the same again
    let why = turn.blocks.iter().find(|b| turn.status == "error" && s(b, "type") == "hero").map_or("", |b| s(b, "summary").trim());
    let says_why = !why.is_empty() && why == turn.answer.trim();
    let whole = short || says_why || turn.blocks.iter().any(|b| s(b, "type") == "markdown");
    let told = turn.blocks.iter().any(|b| matches!(b.get("type").and_then(serde_json::Value::as_str), Some("files" | "tree" | "diff")));
    let lists = !told && !live && !turn.changes.is_empty();
    c = c.children(steps(app, o, turn, &Shown { last, whole, lists }, l));
    c = c.children(super::vault::answered(app, id, turn, l));
    // a program you stopped has only its own end to tell, and that's said under it
    let only_ended = turn.status == "stopped" && crate::plain::plain(&turn.answer) == crate::plain::STOPPED;
    if !live && !whole && !prose_in_rows && !turn.answer.is_empty() && !only_ended {
        c = c.child(passage(&format!("answer-{}", turn.id), &turn.answer, false, l));
    }
    if let Some(x) = app.open_of(id).and_then(|o| o.live.as_ref()).filter(|x| live && last && !x.thinking && !x.ended) {
        let words = crate::state::without_blocks(&x.text);
        c = c.child(passage("live", &if of_call(app, turn) { crate::state::unmarked(&words) } else { words }, true, l));
    }
    c = c.children(super::notes::after(o, &turn.id, l));
    c = c.children(ends::since(app, id, turn, l)).children(ends::holding(app, id, turn, l));
    if turn.status == "error" && !short && why.is_empty() {
        c = c.child(super::wrong("failed", "It stopped before it finished.", l).mt(8.0));
    }
    let again = |b: &Value| !why.is_empty() && s(b, "type") == "terminal" && s(b, "output").trim() == why;
    for (i, b) in turn.blocks.iter().enumerate().filter(|(_, b)| !short && !again(b)) {
        let drawn = match s(b, "type") {
            "app" => super::cover::small_app(app, id, turn, b, i, l),
            "preview" => {
                let at = super::cover::At { task: id, key: format!("{}:{i}", turn.id), with: &turn.blocks, opens: false };
                super::cover::page(app, &at, b, i, l)
            }
            // you steered it: that it left off what it was doing is what you asked for
            "hero" if turn.status == "stopped" && steered(b) => continue,
            "hero" if turn.status == "error" => stopped(app, id, b, last, l),
            "blocked" => {
                let own: Vec<Value> = b.get("items").and_then(Value::as_array).cloned().unwrap_or_default();
                super::rich::refused(id, turn, if own.is_empty() { &turn.ends.blocked } else { &own }, last, l)
            }
            _ if b.get("masked").and_then(Value::as_bool) == Some(true) => secret(app, id, turn, (i, b), last, l),
            "question" => blocks::question(app, id, b, i, app.picked(id, turn, b), l),
            _ => blocks::view(app, id, b, i, last, l),
        };
        c = c.child(match app.part_of(id, &turn.id, b, [0.0, 0.0]) {
            Some(part) => super::pics::held(app, id, &turn.id, drawn, part, l),
            None => drawn,
        });
    }
    if !turn.ends.blocked.is_empty() && !short && !turn.blocks.iter().any(|b| s(b, "type") == "blocked") {
        c = c.child(super::rich::refused(id, turn, &turn.ends.blocked, last, l));
    }
    if lists {
        c = c.child(blocks::changed(app, turn, l));
    }
    c = c.children(halt);
    if matches!(turn.status.as_str(), "done" | "error" | "stopped") {
        c = c.children(super::bits::under(app, id, last, l)).hover_group().child(ends::foot(app, id, turn, l));
    }
    c.children(super::answers::under(app, id, &turn.id, l)).children(super::call::after(app, id, turn, l))
}

/// Why a run failed: in words when it's known, then what the agent itself said.
fn stopped(app: &App, id: &str, b: &Value, last: bool, l: &Look) -> El {
    let known = app.task(id).filter(|_| last).and_then(|t| super::home::halted(app, t));
    let title = app.as_there(id, known.unwrap_or_else(|| s(b, "title").to_owned()));
    let said = app.as_there(id, app.plainly(s(b, "summary")));
    let raw = said.contains("{\"");
    let (font, ink) = if raw { (theme::CODE, l.t.mut_) } else { (theme::body(), l.t.ink) };
    let c = col().key("stopped").w_full().mt(16.0).gap(4.0).child(super::words("title", title, theme::head(), l.t.ink));
    if said.is_empty() { c } else { c.child(super::words("said", said, font, ink)) }
}

/// The words a wisp puts on a turn that ended because you wrote to it.
fn steered(b: &Value) -> bool {
    s(b, "title") == "Interrupted" && s(b, "summary").starts_with("You sent a follow-up")
}

/// What of a turn's steps is drawn: it's the last turn, its blocks have its words, its edits are listed under it.
struct Shown {
    last: bool,
    whole: bool,
    lists: bool,
}

/// What it did, a row each.
fn steps(app: &App, o: &wisp_view::model::Transcript, turn: &Turn, shown: &Shown, l: &Look) -> Vec<El> {
    let Shown { last, whole, lists } = *shown;
    let (reducer, rows) = turn.feed(o, &app.feed_prefs());
    let mut c = Vec::new();
    let mut asked = None;
    let mut told_in = None;
    let mut wrong: Vec<&Row> = Vec::new();
    for (n, r) in rows.iter().enumerate() {
        // its question's card has it
        if told_in == Some(r.id) {
            continue;
        }
        // what it's doing now has one place: the last line of the conversation
        if r.kind == RowKind::Now || lists && r.kind == RowKind::Edits {
            continue;
        }
        if whole && matches!(r.kind, RowKind::Answer | RowKind::Prose) && is_answer(turn, reducer, r) {
            continue;
        }
        // the same question again (a check that came to nothing, tried once more) is told once
        let words = said(reducer, r, turn.took).map(|w| w.text).filter(|w| w.starts_with("Asked you"));
        // and the one still open has its own place under the answer
        if words.is_some() && words == asked || words.as_deref().is_some_and(|w| last && still_asks(o, w)) {
            continue;
        }
        if let Some((q, (at, picked))) =
            words.as_deref().and_then(|w| w.strip_prefix("Asked you: ")).zip(answer_after(turn, reducer, &rows[n + 1..]))
        {
            told_in = Some(at);
            c.extend(fallen(app, turn, reducer, &mut wrong, l));
            c.push(answered(&format!("asked-{}", r.id), &app.plainly(q), &picked, l).mt(16.0).mb(8.0));
            asked = words;
            continue;
        }
        asked = words.or(asked);
        // an agent tries things that don't work all day: a run of those is one line, not a page of crosses
        if fell(r) {
            wrong.push(r);
            continue;
        }
        c.extend(fallen(app, turn, reducer, &mut wrong, l));
        c.push(row_view(app, turn, reducer, r, 0, l));
    }
    c.extend(fallen(app, turn, reducer, &mut wrong, l));
    c
}

/// The step that answers the question asked just before `rows`, and what you said.
fn answer_after(turn: &Turn, reducer: &Reducer, rows: &[Row]) -> Option<(u64, String)> {
    let asks = rows.iter().filter(|r| r.kind == RowKind::Ask);
    let (at, w) = asks.filter_map(|r| said(reducer, r, turn.took).map(|w| (r.id, w.text))).find(|(_, w)| !w.starts_with("You added: "))?;
    Some((at, w.strip_prefix("You answered: ")?.to_owned()))
}

/// Whether a step's "Asked you: …" is the question that's open now.
fn still_asks(o: &wisp_view::model::Transcript, words: &str) -> bool {
    let of = |x: &str| x.split_whitespace().collect::<Vec<_>>().join(" ");
    let Some(q) = words.strip_prefix("Asked you: ").map(|q| of(q.trim_end_matches('\u{2026}'))) else { return false };
    !q.is_empty() && o.ask().is_some_and(|a| of(&a.question).starts_with(&q))
}

fn is_answer(turn: &Turn, reducer: &Reducer, r: &Row) -> bool {
    said(reducer, r, turn.took).is_some_and(|w| {
        let words = crate::state::without_blocks(&w.text);
        // on a call the answer is kept without its marks
        words == turn.answer || words.contains("<say>") && crate::state::unmarked(&words) == turn.answer
    })
}

/// Your words, and what they ran on: that line is there only while the pointer (or a finger) is on them.
/// A note made on a page, in the message it went with.
fn note(i: usize, (on, words): &(String, String), l: &Look) -> El {
    let (n, name) = on.split_once(' ').unwrap_or(("1", on));
    row()
        .key(format!("note-{i}"))
        .gap(8.0)
        .center_y()
        .child(super::preview::number(n.parse().unwrap_or(1)))
        .child(text(name.to_owned()).font(theme::strong()).color(l.t.ink).max_w(200.0).truncate().shrink())
        .child(text(words.clone()).font(theme::body()).color(l.t.ink).truncate().shrink())
}

/// 940 tokens, 38k tokens, 1.2M tokens.
#[allow(clippy::cast_precision_loss)] // said to one place at most
pub fn tokens(n: i64) -> String {
    match n {
        0..1_000 => format!("{n} tokens"),
        1_000..1_000_000 => format!("{}k tokens", (n + 500) / 1_000),
        _ => format!("{:.1}M tokens", n as f64 / 1e6),
    }
}

/// About how many lines these words take in a box this wide.
#[allow(clippy::cast_precision_loss, clippy::cast_possible_truncation, clippy::cast_sign_loss)] // a guess at most
fn long(words: &str, w: f32) -> usize {
    let fits = (w / 7.4).max(10.0) as usize;
    words.lines().map(|x| x.chars().count().div_ceil(fits).max(1)).sum()
}

/// The widest your words get: most of the column, or of the room there is.
fn bubble(l: &Look) -> f32 {
    (l.col * 0.84).min((l.width - l.side - 48.0) * 0.9)
}

fn asked(app: &App, id: &str, turn: &Turn, l: &Look) -> El {
    let on = app.hover.as_deref() == Some(turn.id.as_str());
    let d = turn.id.clone();
    let (agent, model) = app.named(&turn.by.agent, &turn.by.model);
    let computer = app.where_is(id);
    let mut by = vec![agent];
    by.extend([model, computer].into_iter().filter(|x| !x.is_empty()));
    let time = if turn.by.at > 0 { crate::clock::said(turn.by.at, crate::state::now_ms()) } else { String::new() };
    if turn.idx == 0 {
        by.extend(app.task(id).and_then(super::autopick::picked));
    }
    if let crate::sender::Who::By(way) = &turn.who {
        by.push(way.clone());
    }
    by.push(time);
    by.retain(|x| !x.is_empty());
    let plain = crate::suggest::decoded(&turn.prompt);
    let (notes, words) = crate::review::comments_in(&plain).or_else(|| crate::pins::notes_in(&plain)).unwrap_or((Vec::new(), &plain));
    let from = crate::crossing::went_on_from(words);
    let words = from.map_or(words, |x| x.0);
    let from = from.map(|x| super::words("from", format!("Goes on from \"{}\", with what was said there", x.1), theme::small(), l.t.mut_));
    let said = text(words.to_owned()).font(theme::body()).color(l.t.ink).wrap_anywhere().selectable(true);
    let said = crate::seek::plain(words, l.t.dark).into_iter().fold(said, El::text_highlight);
    let most = bubble(l);
    // a very long one opens at a press, so what you asked never hides the answer
    let long = (long(words, most - 32.0) > 18).then(|| format!("asked:{}", turn.id));
    let whole = long.as_ref().is_none_or(|k| app.longer.contains(k));
    let said = if whole { said } else { said.max_lines(14) };
    let more = long.map(|k| {
        super::desk::act("whole", if whole { "Show less" } else { "Show all of it" }, l).ml(-8.0).self_start().on_press(
            move |s: &mut App| {
                if !s.longer.remove(&k) {
                    s.longer.insert(k.clone());
                }
            },
        )
    });
    // a finger never points: a tap on your words shows the line under them, and puts it away
    let tapped = move |s: &mut App| s.hover = if s.hover.as_deref() == Some(d.as_str()) { None } else { Some(d.clone()) };
    let own = col()
        .key("own")
        .max_w_full()
        .items_end()
        // your words and the line under them are one place: it's still there when the mouse gets to it
        .hover_group()
        .child({
            let b = el().key("words").max_w(most).px(16.0).py(8.0).radius(theme::round(16.0)).fill(l.t.up).child(
                col()
                    .min_w(0.0)
                    .shrink()
                    .gap(6.0)
                    .children(notes.into_iter().enumerate().map(|(i, x)| note(i, &x, l)))
                    .children((!words.is_empty()).then_some(said))
                    .children(more)
                    .children(from),
            );
            if l.finger { b.on_press(tapped) } else { b }
        })
        .children((!turn.sent.is_empty()).then(|| {
            row()
                .key("sent")
                .w_full()
                .justify_end()
                .gap(8.0)
                .mt(8.0)
                .flex_wrap()
                .children(turn.sent.iter().map(|x| super::pics::sent(app, x, turn.sent.len() > 1, l)))
        }))
        // its room is always there, so nothing moves when it shows
        .child(
            row()
                .h(24.0)
                .max_w_full()
                .justify_end()
                .center_y()
                .px(6.0)
                .group_opacity(if on { 1.0 } else { 0.0 }, 1.0)
                .child(text(by.join(", ")).font(theme::small()).color(l.t.mut_).shrink().min_w(0.0).truncate())
                .children(Some(super::context::line(&turn.context)).filter(|x| !x.is_empty() && (on || !l.finger)).map(|say| {
                    let of = turn.id.clone();
                    super::desk::act("started", &say, l).font(theme::small()).on_press(move |s: &mut App| {
                        s.started = Some(of.clone());
                        s.card = Some(super::Card::Started);
                    })
                })),
        );
    col().key("asked").w_full().items_end().child(own)
}

/// Words that stand by themselves.
pub fn prose(key: &str, words: &str, streaming: bool, l: &Look) -> El {
    el().key(key.to_owned()).w_full().mt(8.0).child(markdown(key, words, streaming, l))
}

/// A turn's: a drag goes on into what's around them.
fn passage(key: &str, words: &str, streaming: bool, l: &Look) -> El {
    el().key(key.to_owned()).w_full().mt(8.0).child(markdown(key, words, streaming, l).selection_group(false))
}

fn markdown(key: &str, words: &str, streaming: bool, l: &Look) -> El {
    marked(key, words, streaming, l).build(&crate::kit(&l.t)).w_full()
}

fn marked(key: &str, words: &str, streaming: bool, l: &Look) -> Markdown {
    super::diagram::among(Markdown::new(words.to_owned()), l)
        .key(format!("md-{key}"))
        .streaming(streaming)
        .selectable(true)
        .scroll_wide(true)
        .wrap_anywhere(true)
        .highlights(crate::seek::marks(words))
        .on_link_tx(|s: &mut App, url, tx| s.follow_url(url, tx))
}

/// The turn is one of a call on screen.
fn of_call(app: &App, turn: &Turn) -> bool {
    app.task(&app.owner_of(turn)).is_some_and(|t| super::call::was(t).is_some())
}

fn row_view(app: &App, turn: &Turn, reducer: &Reducer, r: &Row, depth: u8, l: &Look) -> El {
    let Some(w) = said(reducer, r, turn.took) else { return el().key(format!("none-{}", r.id)) };
    match w.mark {
        Mark::Prose if turn.status == "stopped" && crate::plain::plain(&w.text) == crate::plain::STOPPED => {
            return el().key(format!("p-{}", r.id));
        }
        Mark::Prose => {
            let said = crate::state::without_blocks(&w.text);
            let said = if of_call(app, turn) { crate::state::unmarked(&said) } else { said };
            // why it failed is wisp's own words, an agent's answer is left as it wrote it
            let said = if turn.status == "error" { app.as_there(app.draft_key(), said) } else { said };
            let key = |i: usize| if i == 0 { format!("p-{}-{}", turn.id, r.id) } else { format!("p-{}-{}-{i}", turn.id, r.id) };
            if !matches!(turn.status.as_str(), "done" | "error" | "stopped") {
                return passage(&key(0), &said, false, l);
            }
            return super::bits::prose(app, &app.owner_of(turn), &said, l, |i, t| passage(&key(i), t, false, l));
        }
        // a question the next one took the place of was answered by nobody
        Mark::Reply if w.text.starts_with("Replaced by a newer question") => return el().key(format!("r-{}", r.id)),
        Mark::Reply => {
            return el()
                .key(format!("r-{}", r.id))
                .self_end()
                .max_w(bubble(l))
                .mt(8.0)
                .mb(24.0)
                .px(16.0)
                .py(8.0)
                .radius(theme::round(16.0))
                .fill(l.t.up)
                .child(
                    // yours by where it stands: the words that say so are for those who only read
                    text(w.text.strip_prefix("You added: ").unwrap_or(&w.text).to_owned())
                        .font(theme::body())
                        .color(l.t.ink)
                        .wrap_anywhere()
                        .selectable(true)
                        .shrink()
                        .min_w(0.0),
                );
        }
        _ => {}
    }
    // a fold has its first step's number: its own mark, so opening one never opens the other
    let holds = holds(r);
    let me = if folds(r) { r.id | FOLD } else { r.id };
    let open = app.opened.contains(&(turn.id.clone(), me));
    let folded = r.kind == RowKind::Worked;
    let call = (r.kind == RowKind::Tool).then(|| reducer.get(r.id)).flatten().filter(|_| opens(reducer, r.id));
    let more = !r.children.is_empty() || w.body.is_some() || call.is_some() || holds;
    let mark = match w.mark {
        Mark::Running => super::at_work(12.0, l),
        Mark::Done => ic(&icons::CHECK, 14.0, l.t.mut_),
        Mark::Failed | Mark::Warn => ic(&icons::X, 14.0, l.t.bad),
        Mark::Interrupted => ic(&icons::STOP, 14.0, l.t.mut_),
        _ => el().size(4.0, 4.0).radius(2.0).fill(l.t.mut_),
    };
    // steps are quieter than what the agent says, the one it's on too: its ring says it runs
    let tone = l.t.mut_;
    let mut line = row().key("line").w_full().min_h(l.tall(28.0)).gap(8.0).center_y();
    if !folded {
        line = line.child(el().size(16.0, 16.0).center().child(mark));
    }
    // files as they're named from the task's folder
    let dir = app.work().map_or_else(String::new, |w| w.0);
    let said = if folded { worked(&w.text) } else { app.plainly(&relative(&w.text, &dir)) };
    line = line.child(text(said).font(theme::row()).color(tone).shrink().truncate());
    if let Some(n) = w.note.filter(|n| !n.is_empty()) {
        line = line.child(text(relative(&n, &dir)).font(theme::small()).color(l.t.mut_).shrink().truncate());
    }
    if more {
        let k = (turn.id.clone(), me);
        line = line
            .child(ic(&icons::CHEV, 14.0, l.t.mut_).rotate(if open { std::f32::consts::FRAC_PI_2 } else { 0.0 }))
            .role("button")
            .expanded(open)
            .focusable(true)
            .on_press(move |s: &mut App| {
                s.toggle_open(&k);
            });
    }
    let mut c = col().key(format!("row-{me}")).w_full().mt(if folded { 6.0 } else { 0.0 }).child(line);
    if open && depth < 4 {
        let mut inner = col().key("inner").w_full().pl(if folded { 0.0 } else { 24.0 });
        if holds {
            // every step by itself, as they came: reading them is why it was opened
            let mine: BTreeSet<u64> = r.items.iter().copied().collect();
            let every = Prefs { density: Density::Detailed, thinking: true, ..Prefs::default() };
            for x in project(reducer.items().filter(|i| mine.contains(&i.id)), false, &every) {
                inner = inner.child(row_view(app, turn, reducer, &x, depth + 1, l));
            }
        }
        inner = inner.children(call.map(|i| super::bits::step(app, &app.owner_of(turn), i, l).unwrap_or_else(|| ran(app, turn, i, l))));
        for x in &r.children {
            inner = inner.child(row_view(app, turn, reducer, x, depth + 1, l));
        }
        if let Some(b) = w.body {
            inner = inner.child(text(b).font(theme::row()).color(l.t.mut_).wrap().w_full().selectable(true));
        }
        c = c.child(inner);
    }
    c
}

pub fn options_of(ask: &Value) -> Vec<String> {
    ask.get("options")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|o| o.as_str().map_or_else(|| s(o, "label").to_owned(), str::to_owned))
        .filter(|o| !o.is_empty())
        .collect()
}

/// Where a question's answers stand: side by side, on a phone one under the other.
pub(super) fn answers_in(key: &str, l: &Look) -> El {
    if l.phone { col() } else { row().flex_wrap() }.key(key.to_owned()).w_full().gap(8.0)
}

/// A question's answers: the first is the one filled in, the others are in `quiet`.
pub fn answers(id: &str, ask: Option<&str>, options: &[String], quiet: rune::Color, l: &Look) -> El {
    let mut r = answers_in("answers", l);
    for (i, o) in options.iter().enumerate() {
        let (id, ask, say) = (id.to_owned(), ask.map(str::to_owned), o.clone());
        let b = super::choice(&format!("answer-{i}"), o, i == 0, l);
        let b = if i == 0 { b } else { b.fill(quiet) };
        let b = if l.phone { b.w_full() } else { b };
        r = r.child(b.on_press(move |s: &mut App, tx: &mut rune::Tx| s.answer(&id, ask.as_deref(), &say, tx)));
    }
    r
}

/// A prompt as it's shown: without the notes that went with it.
pub fn asked_words(turn: &Turn) -> String {
    let plain = crate::suggest::decoded(&turn.prompt);
    let notes = crate::review::comments_in(&plain).or_else(|| crate::pins::notes_in(&plain));
    notes.map_or_else(|| plain.clone(), |n| n.1.to_owned())
}

/// The prose a turn shows from its steps, in order: its blocks carry the rest.
pub fn told(app: &App, turn: &Turn) -> Vec<String> {
    let Some(o) = &app.open else { return Vec::new() };
    let (reducer, rows) = turn.feed(o, &app.feed_prefs());
    let whole = turn.blocks.iter().any(|b| s(b, "type") == "markdown");
    let mut out = Vec::new();
    let mut any = false;
    for r in rows.iter().filter(|r| matches!(r.kind, RowKind::Answer | RowKind::Prose)) {
        any = true;
        if !(whole && is_answer(turn, reducer, r)) {
            out.extend(said(reducer, r, turn.took).map(|w| crate::state::without_blocks(&w.text)));
        }
    }
    if !any && !whole && !turn.answer.is_empty() {
        out.push(turn.answer.clone());
    }
    out
}

/// What has to be open for a step to be in sight.
pub fn way_to(r: &Row, step: u64) -> Vec<u64> {
    let inside: Vec<u64> = r.children.iter().flat_map(|x| way_to(x, step)).collect();
    if inside.is_empty() && !r.items.contains(&step) && r.id != step {
        return Vec::new();
    }
    let me = if folds(r) { r.id | FOLD } else { r.id };
    [me, step].into_iter().chain(inside).collect()
}

/// The end of what a call printed, which is where it says how it went.
pub fn end_of(out: &str) -> String {
    const LONG: usize = 4000;
    let o = out.trim_end();
    let from = o.char_indices().rev().nth(LONG).map_or(0, |x| x.0);
    if from > 0 { format!("…{}", &o[from..]) } else { o.to_owned() }
}

const FOLD: u64 = 1 << 63;
/// The fold of a run of failed steps, by its first one's number.
const WRONG: u64 = 1 << 62;
/// This many failed steps in a row are drawn as they are.
const FEW: usize = 2;

/// A step that failed or was cut short.
fn fell(r: &Row) -> bool {
    r.kind == RowKind::Tool && matches!(r.status, ItemStatus::Failed | ItemStatus::Interrupted)
}

/// "19 steps failed", or that some were cut short when the turn was.
fn fell_says(failed: usize, cut: usize) -> String {
    match (failed, cut) {
        (n, 0) => format!("{n} steps failed"),
        (0, n) => format!("{n} steps were cut short"),
        (n, m) => format!("{n} {} failed, {m} cut short", if n == 1 { "step" } else { "steps" }),
    }
}

/// The failed steps gathered so far: a few as they are, more as one line that opens to them.
fn fallen(app: &App, turn: &Turn, reducer: &Reducer, rows: &mut Vec<&Row>, l: &Look) -> Vec<El> {
    let rows = std::mem::take(rows);
    let each = |rows: &[&Row]| rows.iter().map(|r| row_view(app, turn, reducer, r, 0, l)).collect::<Vec<_>>();
    if rows.len() <= FEW {
        return each(&rows);
    }
    let failed = rows.iter().filter(|r| r.status == ItemStatus::Failed).count();
    let key = (turn.id.clone(), rows[0].id | WRONG);
    // a search looks in them too
    let open = app.opened.contains(&key) || app.seek.is_some();
    let say = fell_says(failed, rows.len() - failed);
    let head = row()
        .key("line")
        .role("button")
        .label(say.clone())
        .expanded(open)
        .focusable(true)
        .w_full()
        .min_h(l.tall(28.0))
        .gap(8.0)
        .center_y()
        .child(el().size(16.0, 16.0).center().child(ic(&icons::X, 14.0, l.t.mut_)))
        .child(text(say).font(theme::row()).color(l.t.mut_).shrink().truncate())
        .child(ic(&icons::CHEV, 14.0, l.t.mut_).rotate(if open { std::f32::consts::FRAC_PI_2 } else { 0.0 }))
        .on_press(move |s: &mut App| s.toggle_open(&key));
    let inside = open.then(|| col().key("inner").w_full().pl(24.0).children(each(&rows)));
    vec![col().key(format!("wrong-{}", rows[0].id)).w_full().child(head).children(inside)]
}

/// One line for several steps.
fn folds(r: &Row) -> bool {
    matches!(r.kind, RowKind::Worked | RowKind::Group | RowKind::Edits)
}

/// It opens to its steps: a line for one call opens to that call too.
fn holds(r: &Row) -> bool {
    folds(r) && !r.items.is_empty()
}

/// "Worked 8m · 4 actions" as the app says it: "Worked for 8m, 4 steps".
fn worked(feed: &str) -> String {
    let t = feed.replacen("Worked ", "Worked for ", 1).replace(" · ", ", ");
    let t = t.replace(" actions", " steps").replace(" action", " step");
    // to a person, less than a second is less than a second
    match t.strip_prefix("Worked for ").and_then(|x| x.split_once("ms")) {
        Some((n, rest)) if n.bytes().all(|b| b.is_ascii_digit()) => format!("Worked for under a second{rest}"),
        _ => t,
    }
}

/// A block about a .env file: its values stay hidden until you ask.
fn secret(app: &App, id: &str, turn: &Turn, (i, b): (usize, &Value), last: bool, l: &Look) -> El {
    let open = app.bared.get(&(turn.id.clone(), i));
    let (task, of) = (id.to_owned(), turn.id.clone());
    let say = if open.is_some() { "Hide its values" } else { "Show its values" };
    let bare = super::desk::act("bare", say, l).ml(-8.0).on_press(move |s: &mut App| s.bare_block(&task, &of, i));
    col().key(format!("env-{i}")).w_full().gap(4.0).child(blocks::view(app, id, open.unwrap_or(b), i, last, l)).child(row().child(bare))
}

/// What a call ran and what came back, the end of it when it's long.
fn ran(app: &App, turn: &Turn, i: &Item, l: &Look) -> El {
    let mut c = col().key("ran").w_full().gap(6.0).mt(2.0).mb(8.0).px(12.0).py(8.0).radius(theme::round(8.0)).fill(l.t.up);
    let mono = |t: String, tone| {
        let marks = crate::seek::plain(&t, l.t.dark);
        let e = text(t).font(theme::CODE).color(tone).wrap_anywhere().w_full().selectable(true);
        marks.into_iter().fold(e, El::text_highlight)
    };
    if let Some(d) = i.detail.as_ref().filter(|d| !d.is_empty()) {
        c = c.child(mono(d.clone(), l.t.ink));
    }
    let Some(out) = i.out.as_ref().filter(|o| !o.text.trim().is_empty()) else { return c };
    let key = (turn.id.clone(), out.seq);
    if let Some(all) = app.printed.get(&key) {
        let less = super::desk::act("less", "Show less", l).ml(-8.0).on_press(move |s: &mut App| {
            s.printed.remove(&key);
        });
        let all =
            col().key("all").w_full().max_h(440.0).scroll(rune::ScrollSpec::default()).child(mono(all.trim_end().to_owned(), l.t.mut_));
        return c.child(all).child(row().child(less));
    }
    let end = end_of(&out.text);
    let cut = end != out.text.trim_end();
    c = c.child(mono(end, l.t.mut_));
    let task = app.owner_of(turn);
    let mut acts = row().ml(-8.0);
    if out.env {
        let (task, key) = (task, key);
        acts = acts.child(super::desk::act("bare", "Show its values", l).on_press(move |s: &mut App| s.read_whole(&task, &key, true)));
    } else if let Some(n) = out.full.as_ref().map(|f| f.lines) {
        let (task, key) = (task, key);
        acts = acts.child(
            super::desk::act("whole", &format!("Show all {n} lines"), l).on_press(move |s: &mut App| s.read_whole(&task, &key, false)),
        );
    } else if cut {
        let all = out.text.clone();
        acts = acts.child(super::desk::act("whole", "Show it all", l).on_press(move |s: &mut App| {
            s.printed.insert(key.clone(), all.clone());
        }));
    } else {
        return c;
    }
    c.child(acts)
}

/// What the running turn does this moment and how many steps it took, for the line over the prompt box.
/// How long nothing came from it, once that's worth a word.
fn silent(turn: &Turn, reducer: &Reducer) -> Option<String> {
    // an agent inside it can work for as long as it likes: that isn't silence
    let busy = |i: &Item| i.kind == ItemKind::Subagent && matches!(i.status, ItemStatus::Running | ItemStatus::Streaming);
    let last = reducer.items().map(|i| i.t.max(i.end.unwrap_or(0))).max().unwrap_or(0).max(turn.by.at);
    crate::ends::quiet(last, crate::state::now_ms()).filter(|_| !reducer.items().any(busy))
}

/// The last step is still going and says so itself, right above: once is enough, until it goes quiet.
fn steps_say(app: &App) -> bool {
    let Some((turn, o)) = app.turns.last().zip(app.open.as_ref()) else { return false };
    let (reducer, rows) = turn.feed(o, &app.feed_prefs());
    let Some(r) = rows.iter().rfind(|r| r.kind != RowKind::Now) else { return false };
    matches!(r.kind, RowKind::Group | RowKind::Tool)
        && said(reducer, r, turn.took).is_some_and(|w| w.mark == Mark::Running)
        && turn.status != "held"
        && silent(turn, reducer).is_none()
}

fn doing(app: &App) -> Option<(String, String)> {
    let turn = app.turns.last()?;
    let (reducer, rows) = turn.feed(app.open.as_ref()?, &app.feed_prefs());
    let w = said(reducer, rows.iter().rfind(|r| r.kind == RowKind::Now)?, turn.took)?;
    let steps = w.note.unwrap_or_default().replace("action", "step");
    match silent(turn, reducer) {
        Some(q) => Some((w.text, if steps.is_empty() { q } else { format!("{steps}, {}", q.to_lowercase()) })),
        None => Some((w.text, steps)),
    }
}

/// "Worked for 8m", for a turn whose steps aren't here yet.
#[must_use]
pub fn took(ms: i64) -> String {
    worked(&format!("Worked {}", duration(ms)))
}

#[cfg(test)]
mod tests {
    use super::{fell_says, lead, tree_of, worked};

    #[test]
    fn a_question_is_its_first_paragraph() {
        assert_eq!(lead("Which branch?\n"), ("Which branch?", ""));
        assert_eq!(lead("May I?\n\nWhat this covers:\n\n- **One**\n"), ("May I?", "What this covers:\n\n- **One**"));
        assert_eq!(lead("May I\ndo it?\n- one\n- two"), ("May I\ndo it?", "- one\n- two"));
        assert_eq!(lead("Which?\r\n\r\n1. a\r\n2) b"), ("Which?", "1. a\r\n2) b"));
        assert_eq!(lead("**Ship** it?\n2026 is near"), ("**Ship** it?\n2026 is near", ""));
        assert_eq!(lead("- one\n- two"), ("", "- one\n- two"));
        assert_eq!(lead(""), ("", ""));
    }

    #[test]
    fn a_task_in_its_own_worktree_names_it() {
        assert_eq!(tree_of("/Users/a/.wisp/worktrees/web-check-in"), Some("web-check-in"));
        assert_eq!(tree_of("/Users/a/.wisp/worktrees/web-check-in/apps/site"), Some("web-check-in"));
        assert_eq!(tree_of("/Users/a/projects/web"), None);
    }

    #[test]
    fn many_failed_steps_are_one_line() {
        assert_eq!(
            [fell_says(19, 0), fell_says(0, 3), fell_says(1, 2)],
            ["19 steps failed", "3 steps were cut short", "1 step failed, 2 cut short"]
        );
    }

    #[test]
    fn a_folded_turn_says_how_long_and_how_many_steps() {
        assert_eq!(worked("Worked 19m 9s · 14 actions"), "Worked for 19m 9s, 14 steps");
        assert_eq!(worked("Worked 391ms · 1 action"), "Worked for under a second, 1 step");
        assert_eq!(worked("Stopped after 2m · 1 action · 1 failed"), "Stopped after 2m, 1 step, 1 failed");
    }
}
