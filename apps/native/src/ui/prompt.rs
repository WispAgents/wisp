//! The one prompt box, in the same place on every page: what to do, and under it which agent, project and mode.

use rune::{El, Icon, col, el, row, text, text_input};
use wisp_view::model::s;

use super::{Look, dictate, ic, icon_button};
use crate::box_shape::Hint;
use crate::compose::Place;
use crate::icons;
use crate::scene::On;
use crate::state::{App, Page, Pop};
use crate::theme;

pub const MODES: [(&str, &str, &str); 3] = [
    ("plan", "Plan", "Reads and plans, changes nothing"),
    ("edits", "Edits", "Edits files, asks before commands"),
    ("auto", "Full auto", "Works without asking"),
];

#[must_use]
pub fn mode_name(m: &str) -> &'static str {
    MODES.iter().find(|x| x.0 == m).map_or("Full auto", |x| x.1)
}

/// The box; `id` is the open task's, None for a new one.
pub fn view(app: &App, id: Option<&str>, over: Vec<El>, l: &Look) -> El {
    // a new task's box is as wide as the page around it, whatever width answers have
    let l = &if id.is_none() { Look { col: super::COLUMN, ..*l } } else { *l };
    let l = &Look { col: app.shape.prompt.col(l.col, l.width - l.side), ..*l };
    let t = &l.t;
    let task = id.and_then(|id| app.task(id));
    let run = id.map_or_else(|| app.pick.clone(), |id| app.run_of(id));
    let agent_id = run.agent.clone();
    let (agent, model) = app.named(&agent_id, &run.model);
    let working = app.open.as_ref().and_then(wisp_view::model::Transcript::running).is_some_and(|t| s(&t, "status") != "held");
    let asked = app.open.as_ref().is_some_and(|o| o.ask().is_some());
    // no name is cut: with less room it's said in fewer words, then by its mark
    let has = box_room(app, id, l);
    let hint = match (id, asked, working) {
        (None, ..) => match &app.page {
            Page::Crew => "Give the crew a job. @ picks who".to_owned(),
            Page::Member(m) => return for_member(app, m, over, l),
            Page::New if app.change.asking => "Say what wisp should look like or do".to_owned(),
            Page::New => app.shape.prompt.hint(Hint::New, has).unwrap_or_else(|| "Say it in your own words".to_owned()),
            _ => "What should get done?".to_owned(),
        },
        (Some(id), ..) => follow_hint(app, asked, working, app.queues(id), has),
    };
    let empty = empty(app);
    let mut above: Vec<El> = super::call::line(app, l).into_iter().chain(over).chain(on_way(app, l)).collect();
    if id.is_none() {
        above.extend(app.sent.as_ref().map(|x| super::share::sent(app, x, l)));
    }
    if let Some(id) = id.filter(|_| !l.tight()) {
        above.extend(super::ways::next(app, id, l));
        above.extend(super::ways::cold(app, id, l));
    }
    above.extend(super::ways::held(app, l));
    above.extend(app.out_before(id).filter(|_| !l.tight()).map(|a| signed_out(app, a, l)));
    let field = field(app, &hint, !above.is_empty(), l);
    let agent = if agent.is_empty() { "Agent".to_owned() } else { agent };
    let place = match (id, &app.place) {
        (Some(id), _) => app.where_is(id),
        (_, Place::Here) => app.home_name(),
        (_, Place::Far(m)) => app.place_name(m),
        (_, Place::Sandbox(to)) if to.is_empty() => "A new sandbox".to_owned(),
        (_, Place::Sandbox(to)) => format!("Sandbox on {to}"),
    };
    let brief = if model.is_empty() || model == "Default" { agent.clone() } else { model.clone() };
    let named = if brief == agent { agent } else { format!("{agent}, {model}") };
    let whole = if run.effort.is_empty() { named.clone() } else { format!("{named}, {}", effort_name(&run.effort).to_lowercase()) };
    // a very long name gives way before the other three do
    let cut =
        |p: &str| if p.chars().count() > 30 { format!("{}…", p.chars().take(28).collect::<String>().trim_end()) } else { p.to_owned() };
    let project = if id.is_some() { String::new() } else { cut(&app.pick.project) };
    let mode = task.map_or_else(|| app.pick.mode.clone(), |t| s(t, "mode").to_owned());
    let others = [mode_name(&mode)];
    let goals = !super::goal::stands(app) && goal_fits(has);
    let full = has;
    // the goal keeps its mark's place before the others get their names
    let has = if goals { has - MARK } else { has };
    let shown = if l.phone { brief } else { [whole, named].into_iter().find(|x| bar_needs(x, &others) <= has).unwrap_or(brief) };
    let mode_named = bar_needs(&shown, &others) <= has;
    let room = mode_named || bar_needs(&shown, &[]) + MARK <= has;
    let taken = [if room { bar_needs(&shown, &[]) } else { 120.0 + MARK }, if mode_named { letters_of(others[0]) } else { MARK }];
    let left = has - taken.iter().sum::<f32>();
    // the agent's name comes before the goal's, and the call's button takes its room too
    let said = goals && left >= letters_of("Goal") - MARK + 40.0;
    let theirs = super::in_box::buttons(app, if said { left + MARK - letters_of("Goal") } else { left }, false, l);
    let has = full;
    let bar = row()
        .key("bar")
        .w_full()
        .h(32.0)
        .gap(4.0)
        .center_y()
        .child(plus(l))
        .child(picker("pick-agent", crate::logos::of(&agent_id, t).unwrap_or((&icons::CREW, t.mut_)), shown, room, Pop::Agent, l))
        .child(picker("pick-mode", (&icons::SHIELD, t.mut_), mode_name(&mode).to_owned(), mode_named, Pop::Mode, l))
        .children(goals.then(|| super::goal::button(app, said, l)))
        .children(theirs)
        .child(el().grow(1.0));
    // where it's done stands over the box: a task's own page names its project, and its computer when that's another one
    let at = row().key("where").w_full().px(8.0).pb(4.0).gap(4.0).center_y();
    let at = match id {
        // a change to wisp has no project and no computer to pick: one press and it's a plain task again
        None if app.change.asking => Some(at.child(changing(l))),
        None => {
            let p = if app.pick.project.is_empty() { "No project".to_owned() } else { project };
            let i = if app.place == Place::Here { &icons::PC } else { &icons::CLOUD };
            let room = line_room(app, None, l) - letters(&p) - 44.0;
            let place = place_said(app, place, room);
            // the project keeps its name: the computer's is cut first, and with no room for a word of it, it's its mark
            let named = room >= PLACE.min(letters(&place) + 44.0);
            let place = low(picker("pick-place", (i, t.mut_), place, named, Pop::Place, l), l);
            let place = if named { place.shrink_by(1000.0) } else { place.shrink_by(0.0) };
            Some(at.child(low(picker("pick-project", (&icons::FOLDER, t.mut_), p, true, Pop::Project, l), l)).child(place))
        }
        Some(id) => {
            let to = app.goes_on(id);
            let i = if to == Place::Here { &icons::PC } else { &icons::CLOUD };
            let name = if app.crosses(id) { format!("Continues on {}", said_inside(&app.name_of(&to))) } else { place };
            // "This computer" is the usual one: with little room its mark says it
            let steering = working && !asked && !app.crosses(id);
            let long = letters(&name) + 44.0;
            let place = |named: bool| low(picker("pick-place", (i, t.mut_), name.clone(), named, Pop::Place, l), l).shrink_by(0.0);
            let c = beside_it(app, id, Some((&place, long)), if steering { 150.0 } else { 0.0 }, l).child(el().grow(1.0));
            // while it works: into what it's doing now, or after it
            Some(if steering { c.child(steers(app, id, l)) } else { c })
        }
    };
    let bar = bar.children(dictate::mic(app, l)).children(super::call::press(app, l)).child(send_or_stop(app, id, empty, working, l));
    let at = dictate::took(app, app.draft_key(), l).or(at.filter(|_| !l.tight()));
    let dock = dock(l).children(stood(app, above, l)).children(at);
    row().key("dock").w_full().justify_center().child(dock.child(inside(app, field, bar, has, l)).children(super::bits::foot(app, has, l)))
}

/// The line over a task's box: where it's done, its pull request and its helpers, each in a word.
///
/// `place` is the computer, with its name or as its mark, and what it takes with one; `kept` is for what follows the line.
pub fn beside_it(app: &App, id: &str, place: Option<(&dyn Fn(bool) -> El, f32)>, kept: f32, l: &Look) -> El {
    let r = row().key("where").w_full().min_w(0.0).pb(4.0).px(if place.is_none() { 0.0 } else { 8.0 }).gap(4.0).center_y();
    let t = app.task(id);
    let need = super::work::Room::of(app, id, t, l);
    let fold = need.fold(line_room(app, Some(id), l) + 12.0 - kept, place.map_or(0.0, |p| p.1));
    // the numbers and names come first: what's left is for how it stands, whole or not at all
    let left = fold.left;
    let ship = t.map_or_default(|t| super::work::ship_chip(app, id, t, left, fold.act, l));
    let goal = t.and_then(|t| super::work::goal_chip(app, t, fold.goal, left > 40.0, l));
    r.children(place.map(|p| (p.0)(fold.place))).children(goal).children(ship).children(super::work::helpers_chip(
        app,
        id,
        fold.helpers,
        left > 160.0,
        l,
    ))
}

/// About what these letters take, as the line's own font has them.
#[allow(clippy::cast_precision_loss)] // a line of words
pub fn letters(x: &str) -> f32 {
    x.chars().count() as f32 * 7.6
}

/// What you sent, while the wisp takes its time to answer.
fn on_way(app: &App, l: &Look) -> Vec<El> {
    let late = |x: &&crate::launch::OnWay| x.key == app.draft_key() && crate::state::now_ms() - x.at >= crate::launch::MOMENT;
    let sends = app.past.on_way.iter().filter(late).map(|x| ("Sending", &x.words));
    let steers = app.past.steered.iter().filter(|x| x.0 == app.draft_key()).map(|x| ("Not read yet", &x.1));
    sends.chain(steers).enumerate().map(|(i, (how, words))| going(i, how, words, l)).collect()
}

fn going(i: usize, how: &'static str, said: &str, l: &Look) -> El {
    let line = row().key(format!("on-way-{i}")).w_full().h(40.0).px(16.0).gap(8.0).center_y();
    line.child(text(how).font(theme::row_b()).color(l.t.ink).shrink_by(0.0))
        .child(text(said.to_owned()).font(theme::row()).color(l.t.mut_).grow(1.0).min_w(0.0).truncate())
}

/// The agent it would go to is signed out: the way in, before the words are sent.
fn signed_out(app: &App, agent: String, l: &Look) -> El {
    let says = format!("{} is signed out", app.named(&agent, "").0);
    let line = row().key("box-out").w_full().min_h(l.tall(48.0)).px(16.0).gap(8.0).center_y().child(ic(&icons::LOCK, 14.0, l.t.mut_));
    line.child(text(says).font(theme::row()).color(l.t.ink).grow(1.0).min_w(0.0).truncate())
        .child(super::button("box-in", "Sign in", false, l).shrink_by(0.0).on_press(move |s: &mut App| s.sign_in(&agent, "")))
}

/// A mark with no name beside it.
pub const MARK: f32 = 48.0;

/// The width the line under the words has, in a box with the room around it that the look gives it.
fn box_room(app: &App, id: Option<&str>, l: &Look) -> f32 {
    line_room(app, id, l) - app.shape.prompt.more()
}

/// The same over the box.
fn line_room(app: &App, id: Option<&str>, l: &Look) -> f32 {
    let page = l.width - l.side;
    let taken = if id.is_some() { super::panel::taken(app, page, l) } else { 0.0 };
    (page - taken).min(l.col + 48.0) - 48.0 - 28.0
}

/// The computer a new task runs on, and whether in a worktree there. With little room the mark says it's this computer.
fn place_said(app: &App, place: String, room: f32) -> String {
    if !app.picks_tree() {
        return place;
    }
    let tree = if app.own_tree(&app.pick.project) { super::picker::OWN_TREE } else { super::picker::IN_PROJECT };
    let whole = format!("{place}, {}", crate::compose::lower(tree));
    match app.place {
        _ if room >= letters(&whole) + 44.0 => whole,
        Place::Here => tree.to_owned(),
        _ => place,
    }
}

/// The least a computer's name is worth showing in, its mark and its edges included.
const PLACE: f32 = 100.0;

/// What the line needs with these names in it: each its mark and its letters, then the plus, the microphone and Send.
#[allow(clippy::cast_precision_loss)] // a line of words
fn letters_of(x: &str) -> f32 {
    if x.is_empty() { 0.0 } else { x.chars().count() as f32 * 7.2 + 42.0 }
}

fn bar_needs(agent: &str, others: &[&str]) -> f32 {
    std::iter::once(&agent).chain(others).map(|x| letters_of(x)).sum::<f32>() + 120.0
}

/// Whether the bar has room for the goal's mark beside the other two.
fn goal_fits(has: f32) -> bool {
    120.0 + 3.0 * MARK <= has
}

/// The box is too narrow for the goal's button: the + has it.
pub fn goal_in_plus(app: &App, id: Option<&str>, l: &Look) -> bool {
    let col = if id.is_none() { super::COLUMN } else { l.col };
    let l = &Look { col: app.shape.prompt.col(col, l.width - l.side), ..*l };
    !super::goal::stands(app) && !goal_fits(box_room(app, id, l))
}

fn empty(app: &App) -> bool {
    let k = app.draft_key();
    app.drafts.get(k).is_none_or(|d| d.text.trim().is_empty())
        && app.files.get(k).is_none_or(Vec::is_empty)
        && (app.starts() || app.notes().is_empty())
        && !app.commented()
        && (app.starts() || app.extra.goal.as_ref().is_none_or(|g| g.text.trim().is_empty()))
}

/// What the key after offered words takes of the line, the gap before it too.
const TAB_KEY: f32 = 42.0;

/// Tab, drawn as the key it is, so it doesn't read as the last of the words it follows.
fn tab_key(l: &Look) -> El {
    let cap = row().h(20.0).w_full().center().radius(theme::round(5.0)).border(1.0, l.t.line).fill(l.t.hov);
    row().key("offer-key").w(TAB_KEY).h(24.0).pl(8.0).center_y().shrink_by(0.0).child(cap.child(super::key_hint("Tab", l).nowrap()))
}

fn field(app: &App, hint: &str, crowded: bool, l: &Look) -> Option<El> {
    let offer = app.offered_words();
    let font = app.shape.prompt.typed();
    let most = most(app, crowded, l);
    app.drafts.get(app.draft_key()).map(|d| {
        // an empty box says it whole; past the caret goes what's left of it. Its key follows, where there is a keyboard
        let empty = d.text.is_empty();
        let hint = offer.clone().filter(|_| empty).unwrap_or_else(|| hint.to_owned());
        let rest = offer.as_ref().filter(|_| empty || d.focus == d.text.len()).map(|o| {
            let left: String = o.chars().skip(d.text.chars().count()).collect();
            let over = row().key("offer").absolute(0.0, 0.0).w_full().inert();
            let over = if empty {
                // the box writes these words itself: here they only hold the key's place after them
                over.child(text(left).font(font).color(l.t.ink.alpha(0.0)).a11y_hidden().shrink().min_w(0.0))
            } else {
                over.child(text(d.text.clone()).font(font).color(l.t.ink.alpha(0.0)).nowrap())
                    .child(text(left).font(font).color(l.t.mut_).nowrap().truncate().shrink())
            };
            over.children((!l.finger).then(|| tab_key(l)))
        });
        let room = if empty && rest.is_some() && !l.finger { TAB_KEY } else { 0.0 };
        super::tall(
            "prompt-box",
            most,
            el().w_full().children(rest).child(
                dictate::heard(text_input(d, font), app, app.draft_key(), l)
                    .key("prompt")
                    .spellcheck(app.spells)
                    .label(hint.clone())
                    .placeholder(hint, l.t.mut_)
                    .color(l.t.ink)
                    .w_full()
                    .pr(room)
                    .wrap()
                    .min_h(app.shape.prompt.least().min(most))
                    .on_edit_opt(|s: &mut App| s.draft())
                    .on_input_change(|s: &mut App, _: &mut rune::Tx| s.suggest())
                    .on_input_paste(|s: &mut App, c: &rune::ClipboardContent, _: &mut rune::Tx| s.pasted(c))
                    .on_input_key(|s: &mut App, e: &rune::KeyEvent, tx: &mut rune::Tx| match &e.key {
                        _ if e.is_command('z') && !e.mods.shift => s.untake_here(),
                        _ if s.suggest.is_some() || (e.mods.cmd && e.key != rune::Key::Enter) || e.mods.alt || e.mods.ctrl => false,
                        rune::Key::Enter => s.enter(e.mods.cmd, e.mods.shift, tx),
                        rune::Key::Up if !e.mods.shift => s.recall(true),
                        rune::Key::Down if !e.mods.shift => s.recall(false),
                        rune::Key::Tab if !e.mods.shift => match s.offered_words() {
                            Some(all) => {
                                s.write(&all);
                                true
                            }
                            None => false,
                        },
                        _ => false,
                    })
                    .on_submit(|s: &mut App, tx: &mut rune::Tx| s.send(tx)),
            ),
        )
    })
}

/// A computer's name inside a sentence.
fn said_inside(name: &str) -> String {
    if name == "This computer" { "this computer".to_owned() } else { name.to_owned() }
}

/// What a message does to a task that's working: two words, the one that holds is the darker.
fn steers(app: &App, id: &str, l: &Look) -> El {
    let queue = app.queues(id);
    let one = |key: &'static str, name: &'static str, help: &'static str, q: bool| {
        let (on, id) = (queue == q, id.to_owned());
        row()
            .key(key)
            .role("radio")
            .label(name)
            .help(help)
            .checked(on)
            .focusable(true)
            .h(l.tall(28.0))
            .px(8.0)
            .center_y()
            .radius(theme::round(8.0))
            .fill(if on { l.t.hov } else { rune::Color::TRANSPARENT })
            .hover_fill(l.t.hov)
            .child(text(name).font(if on { theme::row_b() } else { theme::row() }).color(if on { l.t.ink } else { l.t.mut_ }).nowrap())
            .on_press(move |s: &mut App, tx: &mut rune::Tx| {
                s.queued.insert(id.clone(), q);
                tx.focus("prompt", false);
            })
    };
    row()
        .key("steers")
        .role("radiogroup")
        .label("What your message does while it works")
        .shrink_by(0.0)
        .gap(2.0)
        .child(one("steer", "Steer", "It takes this in now, and goes on from there", false))
        .child(one("queue", "Queue", "It reads this once it has finished what it's doing", true))
}

/// With nothing written the button stops the run: Stop is nowhere else on the page.
fn send_or_stop(app: &App, id: Option<&str>, empty: bool, working: bool, l: &Look) -> El {
    // the list knows a task runs before its conversation is here
    let runs = |id: &str| app.wants.contains_key(id) || app.task(id).is_some_and(|t| s(t, "state") == "running");
    let stop = empty && (working || id.is_some_and(runs));
    let go = send_button(app, stop, empty, l);
    match (stop, id) {
        (true, Some(id)) => {
            if app.is_stopping(id) {
                return go.opacity(0.5);
            }
            let id = id.to_owned();
            go.on_press(move |s: &mut App| s.ask_stop(&id))
        }
        _ => go.on_press(|s: &mut App, tx: &mut rune::Tx| s.send(tx)),
    }
}

fn send_button(app: &App, stop: bool, empty: bool, l: &Look) -> El {
    let t = &l.t;
    let own = t.send.unwrap_or((t.main, t.on_main));
    let under = if empty && !stop { None } else { app.scenes.under(On::Send, t.dark, theme::round(16.0)) };
    let look = el()
        .size(32.0, 32.0)
        .radius(theme::round(16.0))
        .center()
        .fill(if empty && !stop { t.line } else { own.0 })
        .children(under)
        .child(ic(if stop { &icons::STOP } else { &icons::UP }, 16.0, if empty && !stop { t.mut_ } else { own.1 }));
    // a finger gets more to press than it sees
    let side = l.tall(32.0);
    let out = (32.0 - side) / 2.0;
    el().key("send")
        .role("button")
        .label(if stop { "Stop" } else { "Send" })
        .help(if stop { "Stop" } else { "Send" })
        .focusable(true)
        .size(side, side)
        .mx(out)
        .my(out)
        .radius(side / 2.0)
        .center()
        .child(look)
}

/// How tall your words get before they scroll: on a phone held sideways, what the keyboard and the bars leave.
fn most(app: &App, crowded: bool, l: &Look) -> f32 {
    let more = app.shape.prompt.more();
    // something stands over the box, a card or what waits its turn: it needs room as well
    if crowded && l.finger {
        return (l.free() - 350.0 - more).clamp(if l.tight() { 46.0 } else { 92.0 }, 200.0).min(most(app, false, l));
    }
    let under = if l.phone { l.bottom } else { 0.0 };
    (l.height - l.top - under - more - if l.tight() { 74.0 } else { 160.0 }).clamp(46.0, 200.0)
}

/// What stands over the box. On a phone it gets what the page's bar and the box leave, and scrolls in that: Send stays
/// in sight whatever comes, and however long your words are.
fn stood(app: &App, above: Vec<El>, l: &Look) -> Option<El> {
    if above.is_empty() {
        return None;
    }
    let c = col().key("above").w_full().pb(4.0).children(above);
    if !l.finger {
        return Some(c);
    }
    // the bar, the line over the box, and the box around its words
    let kept = if l.tight() { 0.0 } else { super::BAR + 44.0 } + 80.0 + app.shape.prompt.more();
    let room = (l.free() - kept - most(app, true, l)).max(0.0);
    Some(c.max_h(room).scroll(rune::ScrollSpec::default()))
}

pub fn dock(l: &Look) -> El {
    col().w_full().max_w(l.col + 48.0).px(if l.phone { 12.0 } else { 24.0 }).pb(if l.phone { 8.0 + l.bottom } else { 16.0 })
}

/// The box asks for a change to wisp: said over it, and one press away from a plain task.
fn changing(l: &Look) -> El {
    let t = &l.t;
    row()
        .key("changing")
        .role("button")
        .label("Change wisp. Start a plain task instead")
        .help("Start a plain task instead")
        .focusable(true)
        .h(l.tall(28.0))
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .hover_fill(l.t.hov)
        .child(ic(&icons::SPARK, 14.0, t.mut_))
        .child(text("Change wisp").font(theme::small()).color(t.mut_).nowrap())
        .child(ic(&icons::X, 12.0, t.mut_))
        .on_press(App::ask_task)
}

/// What every box you write in looks like, as the look that's worn has it.
fn shell(app: &App, key: &'static str, l: &Look) -> El {
    let (t, b) = (&l.t, &app.shape.prompt);
    let (round, (thick, line)) = (b.round(), b.line(t));
    let c = col().key(key).w_full().pt(b.pad + 4.0).pb(b.pad).px(b.pad).gap(4.0).radius(round).fill(t.up);
    let c = if thick > 0.0 { c.border(thick, line) } else { c };
    let c = match b.shadow() {
        Some((down, out)) => c.shadow(down, out, t.shade),
        None => c,
    };
    c.children(app.scenes.under(On::Box, t.dark, round))
}

/// The box itself: what you type, what goes with it, and the bar.
/// `has`: the width its bar has.
fn inside(app: &App, field: Option<El>, bar: El, has: f32, l: &Look) -> El {
    let bar = dictate::bar(app, app.draft_key(), has, false, l).unwrap_or(bar);
    shell(app, "box", l)
        .children(field.map(|f| row().w_full().px(8.0).child(f)))
        .children(super::goal::line(app, has, l).map(|x| row().w_full().px(8.0).child(x)))
        .children(with_it(app, l).into_iter().map(|x| row().w_full().px(8.0).child(x)))
        .child(bar)
        // a button with no card runs its code in here, where there's nothing to see
        .children(app.pieces.iter().filter(|p| p.silent()).map(super::piece::hidden))
}

/// The box of the Side tab: a task beside another, or one not started yet (`id` is where its words are kept). What's
/// picked in it is for that task.
pub fn small(app: &App, id: &str, l: &Look) -> El {
    let Some(d) = app.drafts.get(id) else { return el() };
    let new = crate::beside::about(id).is_some();
    let (of, me, into) = (id.to_owned(), id.to_owned(), id.to_owned());
    let t = &l.t;
    let empty = d.text.trim().is_empty() && app.files.get(id).is_none_or(Vec::is_empty);
    let o = app.open_of(id);
    let (working, asked) = (o.is_some_and(|o| o.running().is_some()), o.is_some_and(|o| o.ask().is_some()));
    // the panel is as wide as you pull it: with less room each is said by its mark
    let has = l.width - l.side - 48.0 - app.shape.prompt.more();
    let hint = if new { "Ask on the side".to_owned() } else { follow_hint(app, asked, working, app.queues(id), has) };
    let words = dictate::heard(text_input(d, app.shape.prompt.typed()), app, id, l)
        .key(app.field_of(id))
        .spellcheck(app.spells)
        .label(hint.clone())
        .placeholder(hint, t.mut_)
        .color(t.ink)
        .grow(1.0)
        .min_w(0.0)
        .wrap()
        .min_h(app.shape.prompt.least().min(160.0))
        .on_edit_opt(move |s: &mut App| s.drafts.get_mut(&of))
        .on_input_paste(move |s: &mut App, c: &rune::ClipboardContent, _: &mut rune::Tx| {
            (!c.files().is_empty() || c.image().is_some()) && s.pasted_in(&into, c)
        })
        .on_submit(move |s: &mut App, _: &mut rune::Tx| if new { s.send_side() } else { s.send_beside() });
    let run = app.run_of(id);
    let (agent, model) = app.named(&run.agent, &run.model);
    let mode_now = app.mode_of(id);
    let mode = mode_name(&mode_now);
    let named = if model.is_empty() { agent } else { model };
    let (model_named, mode_named) = (bar_needs(&named, &[]) + MARK <= has, bar_needs(&named, &[mode]) <= has);
    let taken = [if model_named { bar_needs(&named, &[]) } else { 120.0 + MARK }, if mode_named { letters_of(mode) } else { MARK }];
    let theirs = super::in_box::buttons(app, has - taken.iter().sum::<f32>(), true, l);
    let logo = crate::logos::of(&run.agent, t).unwrap_or((&icons::CREW, t.mut_));
    let open = |pop: Pop| move |s: &mut App, tx: &mut rune::Tx| s.open_for(crate::goes::Goes::Side, pop, tx);
    let talk = id.to_owned();
    let mic = app
        .mic
        .then(|| icon_button("side-mic", &icons::MIC, "Dictate", l).shrink_by(0.0).on_press(move |s: &mut App| s.dictate_for(&talk)));
    let bar = row()
        .key("side-bar")
        .w_full()
        .h(32.0)
        .gap(4.0)
        .center_y()
        .child(icon_button("side-plus", &icons::PLUS, "Add files and more", l).on_press(open(Pop::Plus)))
        .child(picker("side-agent", logo, named, model_named, Pop::Agent, l).on_press(open(Pop::Agent)))
        .child(picker("side-mode", (&icons::SHIELD, t.mut_), mode.to_owned(), mode_named, Pop::Mode, l).on_press(open(Pop::Mode)))
        .children(theirs)
        .child(el().grow(1.0))
        .children(mic)
        .child(send_button(app, working && empty, empty, l).key("side-send").on_press(move |s: &mut App| match (new, working && empty) {
            (true, _) => s.send_side(),
            (_, true) => s.ask_stop(&me),
            _ => s.send_beside(),
        }));
    let bar = dictate::bar(app, id, has, false, l).unwrap_or(bar);
    let field = super::tall("side-in", 160.0, words).w_full();
    let how = (working && !asked).then(|| row().w_full().justify_end().pb(4.0).child(steers(app, id, l)));
    let place = side_place(app, id, new, l);
    let files = files(app, id, l).map(|f| row().w_full().px(8.0).child(f));
    let b = shell(app, "side-box", l).child(row().w_full().px(8.0).child(field)).children(files).child(bar);
    col().w_full().children(place).children(how).children(dictate::took(app, id, l)).child(side_drops(b))
}

/// Over the box: the computer a new one runs on, to pick; for one that's there, only when it isn't its task's.
fn side_place(app: &App, id: &str, new: bool, l: &Look) -> Option<El> {
    let to = app.goes_on(id);
    let lead = app.task(id).map(|t| s(t, "parentId"));
    if !new && lead.is_none_or(|p| app.place_of(p) == to) {
        return None;
    }
    let name = if to == Place::Here { app.home_name() } else { app.name_of(&to) };
    let i = (if to == Place::Here { &icons::PC } else { &icons::CLOUD }, l.t.mut_);
    let line = row().key("side-where").w_full().px(8.0).pb(4.0).center_y();
    if new {
        let open = |s: &mut App, tx: &mut rune::Tx| s.open_for(crate::goes::Goes::Side, Pop::Place, tx);
        return Some(line.child(low(picker("side-place", i, name, true, Pop::Place, l), l).on_press(open)));
    }
    let said = text(format!("On {}", said_inside(&name))).font(theme::small()).color(l.t.mut_).truncate();
    Some(line.px(16.0).gap(8.0).child(ic(i.0, 14.0, i.1)).child(said))
}

/// What's let go over the Side tab's box goes with it, not with the page's.
fn side_drops(b: El) -> El {
    #[cfg(any(target_arch = "wasm32", target_os = "ios"))]
    return b.on_drop_file_handles(|s: &mut App, l: &[rune::FileHandle], _: &mut rune::Tx| {
        s.dropping = 0;
        s.attach_beside(l.to_vec());
    });
    #[cfg(not(any(target_arch = "wasm32", target_os = "ios")))]
    b.on_drop_files(|s: &mut App, paths: &[std::path::PathBuf], _: &mut rune::Tx| {
        s.dropping = 0;
        s.attach_beside(paths.iter().map(|p| rune::FileHandle::from_path(p.clone())).collect());
    })
}

/// What a box says before you write in it, on a task that's there already. An agent that asks something is answered: no
/// look has other words for that.
fn follow_hint(app: &App, asked: bool, working: bool, queues: bool, room: f32) -> String {
    let at = match (working, queues) {
        (true, true) => Hint::Queue,
        (true, false) => Hint::Working,
        _ => Hint::Follow,
    };
    if let Some(own) = app.shape.prompt.hint(at, room).filter(|_| !asked) {
        return own;
    }
    let own = match (asked, working) {
        (true, _) => "Answer in your own words",
        (_, true) if queues => "Add something for when it finishes this",
        (_, true) => "Say something, it reads it now",
        _ => "Follow up",
    };
    own.to_owned()
}

fn plus(l: &Look) -> El {
    icon_button("plus", &icons::PLUS, "Add files, helpers and more", l).on_press(|s: &mut App, tx: &mut rune::Tx| s.open_pop(Pop::Plus, tx))
}

/// A member's box: the job is theirs, on the agent and in the project they always work with.
fn for_member(app: &App, id: &str, over: Vec<El>, l: &Look) -> El {
    let Some(m) = app.member(id) else { return el() };
    let hint = format!("Give {} a job", s(m, "name"));
    let over: Vec<El> = super::call::line(app, l).into_iter().chain(over).collect();
    let Some(field) = field(app, &hint, !over.is_empty(), l) else { return el() };
    let (agent, model) = app.named(s(m, "agent"), s(m, "model"));
    let fixed = |i: (&'static Icon, rune::Color), w: String| {
        row().h(32.0).px(8.0).gap(8.0).center_y().child(ic(i.0, 16.0, i.1)).child(text(w).font(theme::row()).color(l.t.mut_).truncate())
    };
    let logo = crate::logos::of(s(m, "agent"), &l.t).unwrap_or((&icons::CREW, l.t.mut_));
    let (whom, mode) = (if model.is_empty() { agent } else { format!("{agent}, {model}") }, mode_name(s(m, "mode")));
    let theirs = super::in_box::buttons(app, box_room(app, None, l) - bar_needs(&whom, &[mode]), false, l);
    // with no room for a plugin's button the + that has it stands where the paper clip does, and has the files too
    let attach = if super::in_box::more(app, false) {
        icon_button("plus", &icons::PLUS, "Add files, and more", l).on_press(|s: &mut App, tx: &mut rune::Tx| s.open_pop(Pop::Plus, tx))
    } else {
        icon_button("attach", &icons::CLIP, "Attach files", l).on_press(|_: &mut App, tx: &mut rune::Tx| pick_files(tx))
    };
    let bar = row()
        .key("bar")
        .w_full()
        .h(32.0)
        .gap(4.0)
        .center_y()
        .child(attach)
        // a long name gives way before what can be pressed does
        .child(fixed(logo, whom).shrink().min_w(0.0))
        .child(fixed((&icons::SHIELD, l.t.mut_), mode.to_owned()))
        .children(theirs)
        .child(el().grow(1.0))
        .children(dictate::mic(app, l))
        .children(super::call::press(app, l))
        .child(send_button(app, false, empty(app), l).on_press(|s: &mut App, tx: &mut rune::Tx| s.send(tx)));
    let over = dock(l).children(stood(app, over, l)).children(on_way(app, l)).children(dictate::took(app, app.draft_key(), l));
    row().key("dock").w_full().justify_center().child(over.child(inside(app, Some(field), bar, box_room(app, None, l), l)))
}

/// One thing that goes with the prompt, and its way out.
fn part(key: &str, i: &'static Icon, name: &str, what: El, off: impl Fn(&mut App) + 'static, l: &Look) -> El {
    row()
        .key(format!("part-{key}"))
        .w_full()
        .min_h(28.0)
        .gap(8.0)
        .center_y()
        .child(ic(i, 16.0, l.t.mut_))
        .child(
            text(name.to_owned()).font(theme::row_b()).color(l.t.ink).shrink_by(0.0).max_w(if l.phone { 120.0 } else { 260.0 }).truncate(),
        )
        .child(what.grow(1.0).min_w(0.0))
        .child(
            icon_button(&format!("off-{key}"), &icons::X, &format!("Remove: {name}"), l)
                .size(l.tall(28.0), l.tall(28.0))
                .on_press(move |s: &mut App| off(s)),
        )
}

/// The files that go with it, each with its way out.
fn files(app: &App, key: &str, l: &Look) -> Option<El> {
    let t = &l.t;
    let files = app.files.get(key).filter(|f| !f.is_empty())?;
    let mut r = row().key("files").w_full().gap(6.0).flex_wrap();
    for f in files {
        let (n, of) = (f.n, key.to_owned());
        let mark = if f.sent.is_some() { ic(&icons::CLIP, 14.0, t.mut_) } else { super::at_work(12.0, l) };
        r = r.child(
            row()
                .key(format!("file-{n}"))
                .h(28.0)
                .pl(12.0)
                .pr(4.0)
                .gap(8.0)
                .center_y()
                .radius(theme::round(8.0))
                .fill(t.hov)
                .child(mark)
                .child(text(f.name.clone()).font(theme::small()).color(t.ink).max_w(220.0).truncate())
                .child(
                    el().key("off")
                        .role("button")
                        .label(format!("Remove {}", f.name))
                        .focusable(true)
                        .size(24.0, 24.0)
                        .center()
                        .child(ic(&icons::X, 12.0, t.mut_))
                        .on_press(move |s: &mut App| s.detach_in(&of, n)),
                ),
        );
    }
    Some(r)
}

pub fn with_it(app: &App, l: &Look) -> Vec<El> {
    let t = &l.t;
    let mut v = Vec::new();
    v.extend(files(app, app.draft_key(), l));
    if app.commented() {
        for (i, c) in app.comments.get(app.draft_key()).into_iter().flatten().enumerate() {
            let c2 = c.clone();
            let what = text(super::home::first_line(&c.note))
                .key("say")
                .role("button")
                .focusable(true)
                .help("Change it")
                .font(theme::row())
                .color(t.ink)
                .truncate()
                .on_press(move |s: &mut App, tx: &mut rune::Tx| s.back_to_comment(&c2, tx));
            v.push(part(&format!("said-{i}"), &icons::PEN, &c.name(), what, move |s| s.drop_comment(i), l));
        }
    }
    let team = if app.starts() || app.extra.team.is_some() { app.team() } else { Vec::new() };
    if !team.is_empty() {
        let mut r = row().key("team-edit").role("button").label("Change who helps").focusable(true).gap(12.0).center_y();
        for h in &team {
            let name = super::team::title(app, h);
            let name = if h.count > 1 { format!("{name} ×{}", h.count) } else { name };
            let name = text(name).font(theme::row()).color(t.mut_).truncate();
            r = r.child(row().gap(6.0).center_y().child(super::team::mark(app, h, l)).child(name));
        }
        let r = r.on_press(|s: &mut App, tx: &mut rune::Tx| s.open_pop(Pop::Team, tx));
        v.push(part("team", &icons::HAND, "Can hand work to", r, |s| s.extra.team = Some(Vec::new()), l));
    }
    if !app.extra.also.is_empty() && app.starts() {
        v.push(part("also", &icons::WIDE, "Also asks", faces(app, &app.extra.also, l), |s| s.extra.also.clear(), l));
    }
    if app.extra.way.differs() && app.starts() {
        let what = text(app.extra.way.said()).font(theme::row()).color(t.mut_).truncate();
        v.push(part("way", &icons::AGAIN, "Runs twice, the second", what, |s| s.extra.way = crate::launch::Way::default(), l));
    }
    if !app.extra.dirs.is_empty() && app.starts() {
        let names: Vec<&str> = app.extra.dirs.iter().map(|p| p.rsplit('/').next().unwrap_or(p)).collect();
        let what = text(names.join(", ")).font(theme::row()).color(t.mut_).truncate();
        v.push(part("dirs", &icons::FOLDER, "Works in these too", what, |s| s.extra.dirs.clear(), l));
    }
    if let Some(at) = app.extra.when.and_then(|b| crate::clock::back_at(b, crate::state::now_ms())) {
        let said = crate::clock::said(at, crate::state::now_ms());
        v.push(part(
            "when",
            &icons::CLOCK,
            "Sends",
            text(crate::compose::lower(&said)).font(theme::row()).color(t.mut_),
            |s| s.extra.when = None,
            l,
        ));
    }
    if let Some(f) = app.extra.file.as_ref().filter(|_| app.starts()) {
        let what = text("goes with it").font(theme::row()).color(l.t.mut_);
        v.push(part("formula", &icons::FILE, &f.name, what, |s| s.extra.file = None, l));
    }
    v
}

/// Agents by their marks and names, in one line.
fn faces(app: &App, l: &[(String, String)], look: &Look) -> El {
    let t = &look.t;
    let mut r = row().gap(12.0).center_y();
    for (a, m) in l {
        let (agent, model) = app.named(a, m);
        let logo = crate::logos::of(a, t).unwrap_or((&icons::CREW, t.mut_));
        let name = if model.is_empty() || model == "Default" { agent } else { model };
        r = r
            .child(row().gap(6.0).center_y().child(ic(logo.0, 16.0, logo.1)).child(text(name).font(theme::row()).color(t.mut_).truncate()));
    }
    r
}

pub fn pick_files(tx: &mut rune::Tx) {
    let files = |tx: &mut rune::Tx| crate::pick::files(tx, rune::FileDialogOptions::default(), |s, l, _| s.attach_picked(l));
    if !crate::native::here() {
        return files(tx);
    }
    let menu = rune::PopupMenu::new()
        .item(rune::PopupItem::new("photos", "Photos"))
        .item(rune::PopupItem::new("camera", "Take a picture"))
        .item(rune::PopupItem::new("files", "Files"));
    tx.popup_menu(menu, "attach", move |a: &mut App, picked, tx| match picked {
        Some("photos") => crate::pick::photos(tx, App::attach_picked),
        Some("camera") => a.take_picture(App::attach_picked),
        Some("files") => files(tx),
        _ => {}
    });
}

fn picker(key: &'static str, i: (&'static Icon, rune::Color), label: String, named: bool, pop: Pop, l: &Look) -> El {
    let r = row()
        .key(key)
        .role("button")
        .label(label.clone())
        .focusable(true)
        .h(l.tall(32.0))
        .px(8.0)
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .shrink()
        .min_w(0.0)
        .hover_fill(l.t.hov)
        .child(el().size(16.0, 16.0).center().shrink_by(0.0).child(ic(i.0, 16.0, i.1)))
        .on_press(move |s: &mut App, tx: &mut rune::Tx| s.open_pop(pop, tx));
    if named { r.child(text(label).font(theme::row()).color(l.t.mut_).truncate()) } else { r.w(44.0).justify_center() }
}

/// As it stands in the line over the box: that line is the lower one.
fn low(e: El, l: &Look) -> El {
    if l.finger { e } else { e.h(28.0) }
}

/// The levels as people say them.
pub fn effort_name(e: &str) -> String {
    match e {
        "" => "Default".to_owned(),
        "xhigh" => "Very high".to_owned(),
        "max" => "Highest".to_owned(),
        x => x.chars().next().into_iter().flat_map(char::to_uppercase).chain(x.chars().skip(1)).collect(),
    }
}

#[must_use]
pub fn option(key: &str, name: &str, says: Option<&str>, picked: bool, l: &Look) -> El {
    let mut w = col().grow(1.0).min_w(0.0).child(text(name.to_owned()).font(theme::row()).color(l.t.ink).truncate());
    if let Some(x) = says {
        w = w.child(text(x.to_owned()).font(theme::small()).color(l.t.mut_).truncate());
    }
    let mut r = row()
        .key(key.to_owned())
        .role("menuitem")
        .label(says.map_or_else(|| name.to_owned(), |x| format!("{name}. {x}")))
        .focusable(true)
        .w_full()
        .px(12.0)
        .py(if l.phone { 12.0 } else { 8.0 })
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .my(1.0)
        .hover_fill(l.t.hov)
        .child(w);
    if picked {
        r = r.child(ic(&icons::CHECK, 16.0, l.t.fin));
    }
    r
}

/// The page header's way out of a task.
#[must_use]
pub fn back(l: &Look) -> El {
    icon_button("back", &icons::BACK, "Back", l).on_press(|s: &mut App| s.go(Page::New))
}

#[cfg(test)]
mod tests {
    use rune::{Env, Runtime};
    use serde_json::json;
    use wisp_protocol::Row;

    use crate::link::{Link, News};
    use crate::state::{App, Page};

    /// Where Tab's key stands once an answer suggested `words` and you typed `typed`, and the box it stands in.
    fn key(words: &str, typed: &str) -> (Option<[f32; 4]>, [f32; 4]) {
        let mut rt = Runtime::new(App::with(Link::offline()), crate::ui::view, (1200.0, 800.0), Env::default());
        rt.frame(0.02);
        let row = |e: &str, id: &str, v| Row { e: e.to_owned(), id: id.to_owned(), v };
        let t = row(
            "session",
            "t",
            json!({ "id": "t", "state": "review", "title": "T", "cwd": "/code/web", "created_at": 1, "updated_at": 2 }),
        );
        let turn = json!({ "id": "u", "idx": 0, "session_id": "t", "status": "done", "prompt": "Go", "answer": "Done.", "started_at": 1,
            "ended_at": 2, "body": { "agent": "claude" }, "presentation": { "blocks": [{ "type": "next", "items": [words] }] } });
        let turn = row("turn", "u", turn);
        rt.update(move |s, _| {
            s.hear(vec![News::Snapshot("list".to_owned(), vec![t.clone()])]);
            s.go(Page::Task("t".to_owned()));
            s.hear(vec![News::Snapshot("session:t".to_owned(), vec![t, turn])]);
        });
        rt.frame(0.02);
        let typed = typed.to_owned();
        rt.update(move |s, _| {
            if !typed.is_empty() {
                s.write(&typed);
            }
        });
        for _ in 0..40 {
            rt.frame(0.02);
        }
        let all = rt.elements();
        let at = |k: &str| all.iter().find(|e| e.key.as_deref() == Some(k) && !e.exiting).map(|e| e.rect);
        (at("offer-key"), at("prompt-box").expect("the box"))
    }

    #[test]
    fn tab_is_a_key_after_the_words_it_would_write() {
        let long = "Then read every page again and write down what a new person would trip over ".repeat(4);
        for (words, typed) in [("Ship it", ""), ("Ship it", "Sh"), (long.trim(), ""), (long.trim(), "Then")] {
            let (k, b) = key(words, typed);
            let k = k.unwrap_or_else(|| panic!("no key after {typed:?}"));
            assert!(k[0] > b[0] + 30.0 && k[0] + k[2] <= b[0] + b[2] + 0.5, "{typed:?}: {k:?} in {b:?}");
            assert!((k[1] - b[1]).abs() < 2.0, "on the first line: {k:?} in {b:?}");
        }
        // short words: right after them, not at the far side
        let (k, b) = key("Ship it", "");
        assert!(k.expect("a key")[0] < b[0] + 90.0);
        // all of it typed, or something else
        assert!(key("Ship it", "Ship it").0.is_none() && key("Ship it", "no").0.is_none());
    }
}
