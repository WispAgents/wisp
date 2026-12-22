//! The one prompt box, in the same place on every page: what to do, and under it which agent, project and mode.

use rune::{El, Icon, col, el, row, text, text_input};
use serde_json::json;
use wisp_view::model::s;

use super::{COLUMN, Look, ic, icon_button};
use crate::compose::Place;
use crate::icons;
use crate::link::For;
use crate::state::{App, Page, Pop};
use crate::theme;

const MODES: [(&str, &str, &str); 3] = [
    ("plan", "Plan", "Reads and plans, changes nothing"),
    ("edits", "Edits", "Edits files, asks before commands"),
    ("auto", "Full auto", "Works without asking"),
];

pub fn mode_name(m: &str) -> &'static str {
    MODES.iter().find(|x| x.0 == m).map_or("Full auto", |x| x.1)
}

/// The box; `id` is the open task's, None for a new one.
pub fn view(app: &App, id: Option<&str>, over: Vec<El>, l: &Look) -> El {
    let t = &l.t;
    let task = id.and_then(|id| app.task(id));
    let run = id.map_or_else(|| app.pick.clone(), |id| app.run_of(id));
    let agent_id = run.agent.clone();
    let (agent, model) = app.named(&agent_id, &run.model);
    let working = app.open.as_ref().is_some_and(|o| o.running().is_some());
    let asked = app.open.as_ref().is_some_and(|o| o.ask().is_some());
    let hint = match (id, asked, working) {
        (None, ..) => match &app.page {
            Page::Crew => "Give the crew a job. @ picks who",
            Page::Member(m) => return for_member(app, m, over, l),
            _ => "What should get done?",
        },
        (_, true, _) => "Answer in your own words",
        (_, _, true) => "Add something for when it finishes this",
        _ => "Follow up",
    };
    let empty = empty(app);
    let field = field(app, hint, l);
    let agent = if agent.is_empty() { "Agent".to_owned() } else { agent };
    let shown = if model.is_empty() || model == "Default" {
        agent
    } else if l.phone {
        model
    } else {
        format!("{agent}, {model}")
    };
    let shown = if run.effort.is_empty() || l.phone { shown } else { format!("{shown}, {}", effort_name(&run.effort).to_lowercase()) };
    // three names don't fit a phone: the project keeps its own, the agent is its mark and the mode its shield
    // beside a wide panel the same: marks, not cut words
    let beside = id.is_some() && super::task::tight(app, l);
    let room = (!l.phone || id.is_some()) && !beside;
    let mut bar = row().key("bar").w_full().h(36.0).gap(4.0).center_y().child(plus(l)).child(picker(
        "pick-agent",
        crate::logos::of(&agent_id, t).unwrap_or((&icons::CREW, t.mut_)),
        shown,
        room,
        Pop::Agent,
        l,
    ));
    if id.is_none() {
        let p = if app.pick.project.is_empty() { "No project".to_owned() } else { app.pick.project.clone() };
        bar = bar.child(picker("pick-project", (&icons::FOLDER, t.mut_), p, true, Pop::Project, l));
        let (i, name) = match &app.place {
            Place::Here => (&icons::PC, "This computer".to_owned()),
            Place::Far(m) => (&icons::CLOUD, app.place_name(m)),
            Place::Sandbox => (&icons::CLOUD, "A new sandbox".to_owned()),
        };
        bar = bar.child(picker("pick-place", (i, t.mut_), name, room, Pop::Place, l));
    } else if let Some(id) = id.filter(|_| !l.phone) {
        // a task stays on the computer it started on: said, not picked
        let i = if app.machine_of(id).is_some() { &icons::CLOUD } else { &icons::PC };
        bar = bar.child(
            row()
                .h(32.0)
                .px(8.0)
                .gap(7.0)
                .center_y()
                .label(app.where_is(id))
                .child(ic(i, if room { 16.0 } else { 19.0 }, t.mut_))
                .children(room.then(|| text(app.where_is(id)).font(theme::ROW).color(t.mut_).nowrap())),
        );
    }
    let mode = task.map_or_else(|| app.pick.mode.clone(), |t| s(t, "mode").to_owned());
    bar = bar.child(picker("pick-mode", (&icons::SHIELD, t.mut_), mode_name(&mode).to_owned(), room, Pop::Mode, l)).child(el().grow(1.0));
    // on a desktop Stop is in the header: once is enough
    let stop = working && empty && l.phone;
    let go = send_button(stop, empty, l);
    bar = bar.child(match (stop, id) {
        (true, Some(id)) => {
            let id = id.to_owned();
            go.on_press(move |s: &mut App| s.stop(&id))
        }
        _ => go.on_press(|s: &mut App, tx: &mut rune::Tx| s.send(tx)),
    });
    let mut dock = dock(l).children(over);
    if let Some(x) = &app.suggest {
        dock = dock.child(offered(x, l));
    }
    if let Some(p) = app.pop {
        dock = dock.child(list(app, id, p, l));
    }
    if let Some(o) = app.open.as_ref().filter(|_| id.is_some()) {
        for (item, words, _) in o.queue() {
            dock = dock.child(waiting(&item, &words, id.unwrap_or_default(), l));
        }
    }
    row().key("dock").w_full().justify_center().child(dock.child(inside(app, field, bar, l)))
}

fn empty(app: &App) -> bool {
    let k = app.draft_key();
    app.drafts.get(k).is_none_or(|d| d.text.trim().is_empty())
        && app.files.get(k).is_none_or(Vec::is_empty)
        && (app.starts() || app.notes().is_empty())
        && (app.starts() || app.extra.goal.as_ref().is_none_or(|g| g.text.trim().is_empty()))
}

fn field(app: &App, hint: &str, l: &Look) -> Option<El> {
    app.drafts.get(app.draft_key()).map(|d| {
        text_input(d, theme::BODY)
            .key("prompt")
            .label(hint.to_owned())
            .placeholder(hint.to_owned(), l.t.mut_)
            .color(l.t.ink)
            .w_full()
            .wrap()
            .min_h(24.0)
            .max_h(200.0)
            .on_edit_opt(|s: &mut App| s.draft())
            .on_input_change(|s: &mut App, _: &mut rune::Tx| s.suggest())
            .on_input_paste(|s: &mut App, c: &rune::ClipboardContent, _: &mut rune::Tx| s.pasted(c))
            .on_submit(|s: &mut App, tx: &mut rune::Tx| s.send(tx))
    })
}

fn send_button(stop: bool, empty: bool, l: &Look) -> El {
    let t = &l.t;
    el().key("send")
        .role("button")
        .label(if stop { "Stop" } else { "Send" })
        .focusable(true)
        .size(34.0, 34.0)
        .radius(17.0)
        .center()
        .fill(if empty && !stop { t.line } else { t.ink })
        .child(ic(if stop { &icons::STOP } else { &icons::UP }, 17.0, if empty && !stop { t.mut_ } else { t.bg }))
}

fn dock(l: &Look) -> El {
    col().w_full().max_w(COLUMN + 48.0).px(if l.phone { 12.0 } else { 24.0 }).pb(if l.phone { 10.0 + l.bottom } else { 20.0 })
}

/// The box itself: what you type, what goes with it, and the bar.
fn inside(app: &App, field: Option<El>, bar: El, l: &Look) -> El {
    let t = &l.t;
    col()
        .key("box")
        .w_full()
        .pt(12.0)
        .pb(8.0)
        .pl(16.0)
        .pr(10.0)
        .gap(8.0)
        .radius(16.0)
        .fill(t.up)
        .border(1.0, t.line)
        .shadow(6.0, 24.0, t.shade)
        .children(field)
        .children(with_it(app, l))
        .child(bar)
}

fn plus(l: &Look) -> El {
    icon_button("plus", &icons::PLUS, "Add files, a goal, helpers", l)
        .ml(-7.0)
        .on_press(|s: &mut App| s.pop = if s.pop == Some(Pop::Plus) { None } else { Some(Pop::Plus) })
}

/// A member's box: the job is theirs, on the agent and in the project they always work with.
fn for_member(app: &App, id: &str, over: Vec<El>, l: &Look) -> El {
    let Some(m) = app.member(id) else { return el() };
    let hint = format!("Give {} a job", s(m, "name"));
    let Some(field) = field(app, &hint, l) else { return el() };
    let (agent, model) = app.named(s(m, "agent"), s(m, "model"));
    let fixed = |i: (&'static Icon, rune::Color), w: String| {
        row().h(32.0).px(8.0).gap(7.0).center_y().child(ic(i.0, 16.0, i.1)).child(text(w).font(theme::ROW).color(l.t.mut_).truncate())
    };
    let logo = crate::logos::of(s(m, "agent"), &l.t).unwrap_or((&icons::CREW, l.t.mut_));
    let bar = row()
        .key("bar")
        .w_full()
        .h(36.0)
        .gap(4.0)
        .center_y()
        .child(icon_button("attach", &icons::CLIP, "Attach files", l).ml(-7.0).on_press(|_: &mut App, tx: &mut rune::Tx| pick_files(tx)))
        .child(fixed(logo, if model.is_empty() { agent } else { format!("{agent}, {model}") }))
        .child(fixed((&icons::SHIELD, l.t.mut_), mode_name(s(m, "mode")).to_owned()))
        .child(el().grow(1.0))
        .child(send_button(false, empty(app), l).on_press(|s: &mut App, tx: &mut rune::Tx| s.send(tx)));
    row().key("dock").w_full().justify_center().child(dock(l).children(over).child(inside(app, Some(field), bar, l)))
}

/// One thing that goes with the prompt, and its way out.
fn part(key: &str, i: &'static Icon, name: &str, what: El, off: impl Fn(&mut App) + 'static, l: &Look) -> El {
    row()
        .key(format!("part-{key}"))
        .w_full()
        .min_h(28.0)
        .gap(9.0)
        .center_y()
        .child(ic(i, 16.0, l.t.mut_))
        .child(text(name.to_owned()).font(theme::ROW_B).color(l.t.ink).shrink_by(0.0))
        .child(what.grow(1.0).min_w(0.0))
        .child(
            icon_button(&format!("off-{key}"), &icons::X, &format!("Remove: {name}"), l)
                .size(28.0, 28.0)
                .on_press(move |s: &mut App| off(s)),
        )
}

fn with_it(app: &App, l: &Look) -> Vec<El> {
    let t = &l.t;
    let mut v = Vec::new();
    if let Some(files) = app.files.get(app.draft_key()).filter(|f| !f.is_empty()) {
        let mut r = row().key("files").w_full().gap(6.0).flex_wrap();
        for f in files {
            let n = f.n;
            let mark = if f.sent.is_some() { ic(&icons::CLIP, 14.0, t.mut_) } else { super::ring(12.0, l) };
            r = r.child(
                row()
                    .key(format!("file-{n}"))
                    .h(30.0)
                    .pl(10.0)
                    .pr(4.0)
                    .gap(7.0)
                    .center_y()
                    .radius(8.0)
                    .fill(t.hov)
                    .child(mark)
                    .child(text(f.name.clone()).font(theme::SMALL).color(t.ink).max_w(220.0).truncate())
                    .child(
                        el().key("off")
                            .role("button")
                            .label(format!("Remove {}", f.name))
                            .focusable(true)
                            .size(22.0, 22.0)
                            .center()
                            .child(ic(&icons::X, 12.0, t.mut_))
                            .on_press(move |s: &mut App| s.detach(n)),
                    ),
            );
        }
        v.push(r);
    }
    if let Some(g) = &app.extra.goal {
        let input = text_input(g, theme::ROW)
            .key("goal-in")
            .label("The goal")
            .placeholder("all tests pass and it works on a phone", t.mut_)
            .color(t.ink)
            .on_edit_opt(|s: &mut App| s.extra.goal.as_mut())
            .on_submit(|s: &mut App, tx: &mut rune::Tx| s.send(tx));
        v.push(part("goal", &icons::GOAL, "Until", input, |s| s.extra.goal = None, l));
    }
    if !app.extra.team.is_empty() {
        let mut r = row().gap(12.0).center_y();
        for (a, m) in &app.extra.team {
            let (agent, model) = app.named(a, m);
            let logo = crate::logos::of(a, t).unwrap_or((&icons::CREW, t.mut_));
            let name = if model.is_empty() || model == "Default" { agent } else { model };
            r = r.child(
                row().gap(6.0).center_y().child(ic(logo.0, 15.0, logo.1)).child(text(name).font(theme::ROW).color(t.mut_).truncate()),
            );
        }
        v.push(part("team", &icons::HAND, "Can hand work to", r, |s| s.extra.team.clear(), l));
    }
    if let Some(at) = app.extra.when.and_then(|b| crate::clock::back_at(b, crate::state::now_ms())) {
        let said = crate::clock::said(at, crate::state::now_ms());
        v.push(part(
            "when",
            &icons::CLOCK,
            "Sends",
            text(crate::compose::lower(&said)).font(theme::ROW).color(t.mut_),
            |s| s.extra.when = None,
            l,
        ));
    }
    if app.extra.in_place && app.starts() {
        v.push(part("tree", &icons::FOLDER, "In the project's own folder", el(), |s| s.extra.in_place = false, l));
    }
    v
}

pub fn pick_files(tx: &mut rune::Tx) {
    tx.open_files(rune::FileDialogOptions::default(), |s: &mut App, r, _: &mut rune::Tx| {
        if let Ok(Some(paths)) = r {
            s.attach_paths(&paths);
        }
    });
}

/// A message sent while the agent works: it goes next, or now.
fn waiting(item: &str, words: &str, id: &str, l: &Look) -> El {
    let (args, task) = (json!({ "id": id, "itemId": item }), id.to_owned());
    row()
        .key(format!("next-{item}"))
        .w_full()
        .h(38.0)
        .px(12.0)
        .gap(10.0)
        .center_y()
        .child(text("Next").font(theme::SMALL_B).color(l.t.mut_))
        .child({
            let (gone, task, words) = (args.clone(), id.to_owned(), words.to_owned());
            text(super::home::first_line(&words))
                .key("change")
                .role("button")
                .help("Change it")
                .font(theme::ROW)
                .color(l.t.ink)
                .grow(1.0)
                .truncate()
                // back in the box, to change and send again
                .on_press(move |s: &mut App, tx: &mut rune::Tx| {
                    s.on(&task).cmd("runtime.queue.cancel", gone.clone(), For::Other);
                    s.write(&crate::suggest::decoded(&words));
                    tx.focus("prompt", false);
                })
        })
        .child({
            let (gone, task) = (args.clone(), id.to_owned());
            icon_button("drop", &icons::X, "Don't send it", l)
                .on_press(move |s: &mut App| s.on(&task).cmd("runtime.queue.cancel", gone.clone(), For::Other))
        })
        .child(
            text("Send now")
                .key("now")
                .role("button")
                .focusable(true)
                .font(theme::SMALL_B)
                .color(l.t.ink)
                .on_press(move |s: &mut App| s.on(&task).cmd("runtime.queue.sendNow", args.clone(), For::Other)),
        )
}

fn picker(key: &'static str, i: (&'static Icon, rune::Color), label: String, named: bool, pop: Pop, l: &Look) -> El {
    let r = row()
        .key(key)
        .role("button")
        .label(label.clone())
        .focusable(true)
        .h(if l.phone { 40.0 } else { 32.0 })
        .px(8.0)
        .gap(7.0)
        .center_y()
        .radius(8.0)
        .shrink()
        .min_w(0.0)
        .hover_fill(l.t.hov)
        .child(ic(i.0, if named { 16.0 } else { 19.0 }, i.1))
        .on_press(move |s: &mut App| s.pop = if s.pop == Some(pop) { None } else { Some(pop) });
    if named { r.child(text(label).font(theme::ROW).color(l.t.mut_).truncate()) } else { r.w(44.0).justify_center() }
}

/// The levels as people say them.
fn effort_name(e: &str) -> String {
    match e {
        "" => "Default".to_owned(),
        "xhigh" => "Very high".to_owned(),
        "max" => "Highest".to_owned(),
        x => x.chars().next().into_iter().flat_map(char::to_uppercase).chain(x.chars().skip(1)).collect(),
    }
}

/// How hard the picked agent thinks, where it can be told. Picking a level leaves the list open.
fn thinking(app: &App, id: Option<&str>, now: &crate::state::Pick, l: &Look) -> Option<El> {
    let a = app.agents.iter().find(|a| a.id == now.agent).filter(|a| !a.efforts.is_empty())?;
    let levels = std::iter::once(String::new()).chain(a.efforts.iter().cloned()).map(|e| {
        let on = now.effort == e;
        let (id, now, k) = (id.map(str::to_owned), now.clone(), e.clone());
        let mut b = el()
            .key(format!("think-{e}"))
            .role("button")
            .focusable(true)
            .px(9.0)
            .py(5.0)
            .radius(7.0)
            .hover_fill(l.t.hov)
            .child(text(effort_name(&e)).font(theme::SMALL_B).color(if on { l.t.ink } else { l.t.mut_ }).nowrap());
        if on {
            b = b.fill(l.t.up);
        }
        b.on_press(move |s: &mut App| s.run_on(id.as_deref(), &now.agent, &now.model, &k))
    });
    Some(
        col()
            .key("thinking")
            .w_full()
            .child(text("Thinking").font(theme::SMALL_B).color(l.t.mut_).px(10.0).py(6.0))
            .child(row().w_full().flex_wrap().px(3.0).pb(6.0).children(levels)),
    )
}

/// What `@` and `/` offer, the picked one marked.
fn offered(x: &crate::suggest::Suggest, l: &Look) -> El {
    let mut c = col()
        .key("offered")
        .role("menu")
        .w_full()
        .max_w(460.0)
        .mb(8.0)
        .padding(6.0)
        .radius(12.0)
        .fill(l.t.bg)
        .border(1.0, l.t.line)
        .shadow(12.0, 36.0, l.t.shade);
    for (i, it) in x.items.iter().enumerate() {
        let mut r = row()
            .key(format!("offer-{i}"))
            .role("menuitem")
            .label(it.label.clone())
            .w_full()
            .h(32.0)
            .px(10.0)
            .gap(10.0)
            .center_y()
            .radius(7.0)
            .hover_fill(l.t.hov)
            .child(text(it.label.clone()).font(theme::ROW).color(l.t.ink).shrink().truncate())
            .child(text(it.detail.clone()).font(theme::SMALL).color(l.t.mut_).grow(1.0).min_w(40.0).truncate());
        if i == x.at {
            r = r.fill(l.t.hov);
        }
        c = c.child(r.on_press(move |s: &mut App, tx: &mut rune::Tx| s.pick_suggest(i, tx)));
    }
    c
}

/// The open list over the box: one tap picks and closes.
fn list(app: &App, id: Option<&str>, pop: Pop, l: &Look) -> El {
    let mut c = col()
        .key("pop")
        .role("menu")
        .w_full()
        .max_w(440.0)
        .max_h(340.0)
        .mb(8.0)
        .padding(6.0)
        .radius(12.0)
        .fill(l.t.bg)
        .border(1.0, l.t.line)
        .shadow(12.0, 36.0, l.t.shade)
        .scroll(rune::ScrollSpec::default());
    // an open task keeps its agent for what it has done; what you pick here is what its next message runs on
    let on = id.map(str::to_owned);
    match pop {
        Pop::Agent => {
            let now = id.map_or_else(|| app.pick.clone(), |id| app.run_of(id));
            c = c.children(thinking(app, id, &now, l));
            for a in &app.agents {
                c = c.child(text(a.name.clone()).font(theme::SMALL_B).color(l.t.mut_).px(10.0).py(6.0));
                for (m, name) in &a.models {
                    let (agent, model, on) = (a.id.clone(), m.clone(), on.clone());
                    let picked = now.agent == a.id && now.model == *m;
                    c = c.child(option(&format!("{}:{m}", a.id), name, None, picked, l).on_press(move |s: &mut App| {
                        s.pop = None;
                        let effort = on.as_deref().map_or_else(|| s.pick.effort.clone(), |id| s.run_of(id).effort);
                        s.run_on(on.as_deref(), &agent, &model, &effort);
                    }));
                }
            }
        }
        Pop::Mode => {
            for (m, name, says) in MODES {
                let on = on.clone();
                let now = id.and_then(|id| app.task(id)).map_or(app.pick.mode.as_str(), |t| s(t, "mode"));
                c = c.child(option(m, name, Some(says), now == m, l).on_press(move |s: &mut App| {
                    s.pop = None;
                    if let Some(id) = &on {
                        s.on(id).cmd("runtime.setMode", json!({ "id": id, "mode": m }), For::Other);
                    } else {
                        m.clone_into(&mut s.pick.mode);
                    }
                }));
            }
        }
        Pop::Project => {
            for p in &app.projects().list {
                let name = p.id.clone();
                c = c.child(option(&p.id, &p.id, None, app.pick.project == p.id, l).on_press(move |s: &mut App| {
                    s.pop = None;
                    s.pick.project.clone_from(&name);
                }));
            }
            c = c.child(option("no-project", "No project", Some("In a folder of its own"), app.pick.project.is_empty(), l).on_press(
                |s: &mut App| {
                    s.pop = None;
                    s.pick.project.clear();
                },
            ));
        }
        Pop::Place => c = places(app, c, l),
        Pop::Plus => c = pluses(app, id, c, l),
        Pop::Team => c = who_helps(app, c, l),
        Pop::When => c = whens(app, c, l),
        Pop::Issue => c = issues(app, c, l),
    }
    c
}

/// The agents a task may hand work to.
fn who_helps(app: &App, mut c: El, l: &Look) -> El {
    c = c.child(text("Who can help").font(theme::SMALL_B).color(l.t.mut_).px(10.0).py(6.0));
    for a in &app.agents {
        for (m, name) in &a.models {
            let who = (a.id.clone(), m.clone());
            let on = app.extra.team.contains(&who);
            c = c.child(
                option(&format!("team-{}:{m}", a.id), &format!("{}, {name}", a.name), None, on, l)
                    .on_press(move |s: &mut App| if on { s.extra.team.retain(|x| *x != who) } else { s.extra.team.push(who.clone()) }),
            );
        }
    }
    c
}

/// When it goes.
fn whens(app: &App, mut c: El, l: &Look) -> El {
    c = c.child(text("Send it").font(theme::SMALL_B).color(l.t.mut_).px(10.0).py(6.0));
    for (i, (b, name)) in crate::clock::BACKS.iter().take(3).enumerate() {
        let b = *b;
        let says = crate::clock::back_at(b, crate::state::now_ms()).map(|at| crate::clock::said(at, crate::state::now_ms()));
        c = c.child(option(&format!("when-{i}"), name, says.as_deref(), app.extra.when == Some(b), l).on_press(move |s: &mut App| {
            s.pop = None;
            s.extra.when = Some(b);
        }));
    }
    c
}

/// The project's open issues.
fn issues(app: &App, mut c: El, l: &Look) -> El {
    if app.issues.is_empty() {
        c = c.child(text(app.issues_say.clone()).font(theme::ROW).color(l.t.mut_).wrap().w_full().px(10.0).py(8.0));
    }
    for (i, x) in app.issues.iter().enumerate().take(60) {
        c = c.child(
            option(&format!("issue-{i}"), s(x, "title"), Some(s(x, "reference")), false, l)
                .on_press(move |s: &mut App, tx: &mut rune::Tx| s.from_issue(i, tx)),
        );
    }
    c
}

/// Where a new task runs: here, one of your computers, or a sandbox.
fn places(app: &App, c: El, l: &Look) -> El {
    let busy = app.list(wisp_view::sections::Section::Working).len();
    let says = match busy {
        0 => "Free".to_owned(),
        1 => "1 task working".to_owned(),
        n => format!("{n} tasks working"),
    };
    let mut c = c.child(text("Where it runs").font(theme::SMALL_B).color(l.t.mut_).px(10.0).py(6.0)).child(
        option("place-here", "This computer", Some(&says), app.place == Place::Here, l).on_press(|s: &mut App| s.pick_place(Place::Here)),
    );
    for m in &app.machines {
        // a sandbox belongs to the task it was made for
        if s(m, "kind") == "sandbox" {
            continue;
        }
        let id = s(m, "id").to_owned();
        let says = match s(m, "state") {
            "online" => match m.get("working").and_then(serde_json::Value::as_i64).unwrap_or(0) {
                0 => "Free".to_owned(),
                1 => "1 task working".to_owned(),
                n => format!("{n} tasks working"),
            },
            "asleep" => "Asleep, picking it wakes it".to_owned(),
            "connecting" | "reconnecting" => "Connecting".to_owned(),
            _ => "Not connected".to_owned(),
        };
        let place = Place::Far(id.clone());
        c = c.child(
            option(&format!("place-{id}"), s(m, "name"), Some(&says), app.place == place, l)
                .on_press(move |s: &mut App| s.pick_place(place.clone())),
        );
    }
    c.child(
        option("place-sandbox", "A new sandbox", Some("Nothing it does touches your computers"), app.place == Place::Sandbox, l)
            .on_press(|s: &mut App| s.pick_place(Place::Sandbox)),
    )
}

/// What can go with a prompt.
fn pluses(app: &App, id: Option<&str>, c: El, l: &Look) -> El {
    let x = &app.extra;
    let mut c = c
        .child(with_icon(&icons::CLIP, option("add-files", "Attach files", Some("Or drop them on the window"), false, l), l).on_press(
            |s: &mut App, tx: &mut rune::Tx| {
                s.pop = None;
                pick_files(tx);
            },
        ))
        .child(
            with_icon(&icons::GOAL, option("add-goal", "Set a goal", Some("Keeps going until it holds"), x.goal.is_some(), l), l).on_press(
                |s: &mut App, tx: &mut rune::Tx| {
                    s.pop = None;
                    s.extra.goal = if s.extra.goal.is_some() { None } else { Some(rune::TextEdit::new("")) };
                    tx.focus_when_shown("goal-in", false);
                },
            ),
        )
        .child(
            with_icon(&icons::HAND, option("add-team", "Delegate", Some("Let it hand parts to other agents"), !x.team.is_empty(), l), l)
                .on_press(|s: &mut App| s.pop = Some(Pop::Team)),
        );
    if id.is_none() {
        c = c.child(
            with_icon(&icons::BRANCH, option("add-tree", "Own worktree", Some("Your files stay as they are"), !x.in_place, l), l)
                .on_press(|s: &mut App| s.extra.in_place = !s.extra.in_place),
        );
    }
    c = c.child(
        with_icon(&icons::CLOCK, option("add-when", "Send it later", Some("Pick a time"), x.when.is_some(), l), l)
            .on_press(|s: &mut App| s.pop = Some(Pop::When)),
    );
    if id.is_none() {
        c = c.child(
            with_icon(&icons::LATER, option("add-issue", "From an issue", Some("One of this project's on GitHub"), false, l), l).on_press(
                |s: &mut App| {
                    s.pop = Some(Pop::Issue);
                    s.read_issues();
                },
            ),
        );
    }
    c
}

/// An option with its mark in front.
fn with_icon(i: &'static Icon, r: El, l: &Look) -> El {
    r.pl(38.0).child(ic(i, 16.0, l.t.mut_).absolute(12.0, 14.0))
}

pub fn option(key: &str, name: &str, says: Option<&str>, picked: bool, l: &Look) -> El {
    let mut w = col().grow(1.0).min_w(0.0).child(text(name.to_owned()).font(theme::ROW).color(l.t.ink).truncate());
    if let Some(x) = says {
        w = w.child(text(x.to_owned()).font(theme::SMALL).color(l.t.mut_).truncate());
    }
    let mut r = row()
        .key(key.to_owned())
        .role("menuitem")
        .label(name.to_owned())
        .focusable(true)
        .w_full()
        .px(10.0)
        .py(if l.phone { 12.0 } else { 7.0 })
        .gap(10.0)
        .center_y()
        .radius(7.0)
        .hover_fill(l.t.hov)
        .child(w);
    if picked {
        r = r.child(ic(&icons::CHECK, 15.0, l.t.fin));
    }
    r
}

/// The page header's way out of a task.
pub fn back(l: &Look) -> El {
    icon_button("back", &icons::BACK, "Back to Home", l).on_press(|s: &mut App| s.go(Page::Home))
}
