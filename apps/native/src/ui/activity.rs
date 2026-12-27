//! The Activity panel: a task at a glance, in a slim list beside its conversation. Where it works, who called
//! it, which agents had it, its goal, who helps, what comes next, what it made, its changes and what it left running. A part with nothing in it isn't there.

use rune::{El, SurfaceFit, col, el, row, text};
use serde_json::Value;
use wisp_runtime_api::feed_words::duration;
use wisp_view::model::s;

use super::desk::act;
use super::trees::size;
use super::{Look, ic, icon_button, work};
use crate::activity::{Kind, Made, Stint, called, made, stints};
use crate::icons;
use crate::panel::{Keep, Stand, Tab, live, ship_items};
use crate::pics::Pic;
use crate::state::{App, Page};
use crate::theme;

/// Slim: the conversation keeps its room. Yours once you've dragged its edge.
const WIDE: f32 = 320.0;
pub const LEAST: f32 = 240.0;
const MOST: f32 = 560.0;
/// The least the conversation is left with: with less, it stands over it instead of beside it.
const TALK: f32 = 340.0;

/// How wide it is when it and the conversation share `room`: it gives way first.
fn width(app: &App, room: f32) -> f32 {
    app.panel.list.unwrap_or(WIDE).clamp(LEAST, (room - TALK).clamp(LEAST, MOST))
}

/// What it takes of the conversation's part (`room`): nothing when it's away or stands over it.
pub fn takes(app: &App, room: f32) -> f32 {
    let w = width(app, room);
    if app.panel.activity && room - w >= TALK { w } else { 0.0 }
}

/// The conversation with Activity at its side, on the same page: no line, no bar of its own. `room` is all of the page's.
pub fn beside(app: &App, id: &str, talk: El, room: f32, l: &Look) -> El {
    let page = row().key("talk").w_full().grow(1.0).min_h(0.0).child(talk);
    if !app.panel.activity || l.phone {
        return page;
    }
    let room = room - if app.panel.tab.is_some() { super::panel::width(app, room) } else { 0.0 };
    let w = width(app, room);
    // nothing shows where its edge is but the pointer: it's part of the page
    let grip = el().key("list-grip").w(9.0).h_full().absolute(-4.0, 0.0).cursor(rune::Cursor::ResizeColumn).on_drag(
        move |s: &mut App, d: &mut rune::Drag, _: &mut rune::Tx| {
            if d.phase == rune::Phase::Down {
                d.data = w;
            }
            s.panel.list = Some((d.data - d.dx).clamp(LEAST, MOST));
            if d.phase == rune::Phase::Up {
                s.keep();
            }
        },
    );
    // beside several tasks it has no bar over it
    let top = if app.tiles_on() { super::BAR + l.over() } else { 0.0 };
    let list = col().key("activity-side").w(w).h_full().pt(top).shrink_by(0.0).child(view(app, id, w, l)).child(grip);
    if takes(app, room) > 0.0 {
        return page.child(list);
    }
    page.child(list.absolute(room - w, 0.0).fill(l.t.bg).shadow(8.0, 28.0, l.t.shade).hit())
}

/// On a phone it has the page, with its way back.
pub fn page(app: &App, id: &str, l: &Look) -> El {
    let top = l.over();
    let bar = row().w_full().h(52.0 + top).pt(top).pl(20.0).pr(4.0).center_y();
    let bar = bar.child(text("Activity").font(theme::row_b()).color(l.t.ink).grow(1.0));
    let bar = bar.child(icon_button("panel-close", &icons::X, "Close Activity", l).on_press(App::toggle_activity));
    col().key("panel").w_full().h_full().child(bar).child(view(app, id, l.width, l))
}
/// The rows of a part before you ask for all of them.
const FEW: usize = 5;
/// The pictures in its strip.
const SHOTS: usize = 6;

/// A part of the list: its name, something at its end, and its rows.
fn part(name: &str, right: Option<El>, rows: Vec<El>, l: &Look) -> Option<El> {
    (!rows.is_empty()).then(|| {
        let head = row()
            .w_full()
            .min_h(28.0)
            .center_y()
            .child(text(name.to_owned()).font(theme::small_b()).color(l.t.mut_).grow(1.0))
            .children(right);
        col().key(format!("act-{name}")).w_full().child(head).children(rows)
    })
}

/// One line: a mark, its name, and a word at its end.
fn line(key: &str, mark: El, name: &str, end: &str, l: &Look) -> El {
    row()
        .key(key.to_owned())
        .h(if l.finger { 44.0 } else { 32.0 })
        .px(8.0)
        .mx(-8.0)
        .gap(12.0)
        .center_y()
        .radius(theme::round(8.0))
        .my(1.0)
        .child(el().size(16.0, 16.0).center().shrink_by(0.0).child(mark))
        .child(text(name.to_owned()).font(theme::row()).color(l.t.ink).truncate().grow(1.0).min_w(0.0))
        .children((!end.is_empty()).then(|| text(end.to_owned()).font(theme::small()).color(l.t.mut_).nowrap().shrink_by(0.0)))
}

/// The same, to press.
pub(super) fn way(key: &str, mark: El, name: &str, end: &str, l: &Look) -> El {
    let said = if end.is_empty() { name.to_owned() } else { format!("{name}, {end}") };
    line(key, mark, name, end, l).role("button").label(said).focusable(true).hover_fill(l.t.up)
}

fn all_key(name: &str) -> (String, u64) {
    (format!("act-all-{name}"), 0)
}

/// The first few, and the way to the rest.
fn few(app: &App, name: &'static str, mut rows: Vec<El>, l: &Look) -> Vec<El> {
    let (n, open) = (rows.len(), app.opened.contains(&all_key(name)));
    if n <= FEW + 1 {
        return rows;
    }
    if !open {
        rows.truncate(FEW);
    }
    let says = if open { "Show less".to_owned() } else { format!("Show {} more", n - FEW) };
    rows.push(act(&format!("more-{name}"), &says, l).mx(-8.0).on_press(move |s: &mut App| s.toggle_open(&all_key(name))));
    rows
}

/// The pictures, small, three in a row: a press shows one whole, and the arrows go through them.
fn shots(app: &App, id: &str, all: &[&Made], w: f32, l: &Look) -> Vec<El> {
    let side = ((w - 16.0) / 3.0).floor();
    let open = app.opened.contains(&all_key("pictures"));
    let shown = if open { all.len() } else { all.len().min(SHOTS) };
    let one = |m: &Made, i: usize| {
        let key = crate::pics::file_of(id, &m.at);
        let (it, more) = (m.clone(), all.len() - shown);
        let base = el().key(format!("shot-{i}")).size(side, 72.0).radius(theme::round(8.0)).fill(l.t.up);
        let base = match app.pics.get(&key) {
            Some(Pic::Here(p)) if p.error().is_none() => base.clip_rounded(8.0).pixels_fit(p.pixels(), SurfaceFit::Fill),
            Some(Pic::Here(_) | Pic::Gone(_)) => base.center().child(ic(&icons::PICTURE, 16.0, l.t.mut_)),
            _ => base.on_layout(move |s: &mut App, _: [f32; 4]| s.want_pic(&key)),
        };
        if more > 0 && i + 1 == shown {
            // the last one says how many there are behind it
            let veil = el().absolute(0.0, 0.0).size(side, 72.0).radius(theme::round(8.0)).fill(rune::Color::BLACK.alpha(0.6)).center();
            let n = text(format!("+{more}")).font(theme::row_b()).color(rune::Color::WHITE);
            return base
                .child(veil.child(n))
                .role("button")
                .label(format!("Show {more} more pictures"))
                .focusable(true)
                .on_press(move |s: &mut App| s.toggle_open(&all_key("pictures")));
        }
        // over the picture: a white one on a white page still has an edge
        base.child(el().absolute(0.0, 0.0).size(side, 72.0).radius(theme::round(8.0)).border(1.0, l.t.line).inert())
            .role("button")
            .label(format!("Show whole: {}", m.name))
            .help(m.name.clone())
            .focusable(true)
            .on_press(move |s: &mut App, tx: &mut rune::Tx| s.open_made(&it, tx))
    };
    all[..shown]
        .chunks(3)
        .enumerate()
        .map(|(r, three)| {
            let each = three.iter().enumerate().map(|(c, m)| one(m, r * 3 + c));
            row().key(format!("shots-{r}")).w_full().pt(if r == 0 { 4.0 } else { 8.0 }).gap(8.0).children(each)
        })
        .collect()
}

fn outputs(app: &App, id: &str, w: f32, l: &Look) -> Option<El> {
    let all = made(&app.turns);
    let pics: Vec<&Made> = all.iter().filter(|m| m.kind == Kind::Picture).collect();
    let mut rows = shots(app, id, &pics, w, l);
    if !rows.is_empty() && pics.len() < all.len() {
        rows.push(el().h(8.0));
    }
    let rest = all.iter().filter(|m| m.kind != Kind::Picture).enumerate().map(|(i, m)| {
        let (mark, word) = match m.kind {
            Kind::Film => (&icons::PLAY, "Video"),
            Kind::Page => (&icons::GLOBE, "Page"),
            Kind::Thing => (&icons::STUFF, "My Stuff"),
            _ => (&icons::FILE, "Doc"),
        };
        let kept = (m.kind == Kind::Thing).then(|| app.thing(&m.at).map_or("Something kept", |x| s(x, "title")));
        let it = m.clone();
        way(&format!("made-{i}"), ic(mark, 16.0, l.t.mut_), kept.unwrap_or(&m.name), word, l)
            .help(m.at.clone())
            .on_press(move |s: &mut App, tx: &mut rune::Tx| s.open_made(&it, tx))
    });
    rows.extend(few(app, "made", rest.collect(), l));
    part("Made", None, rows, l)
}

fn changes(app: &App, id: &str, t: &Value, l: &Look) -> Option<El> {
    let mut rows = Vec::new();
    let n = t
        .pointer("/changed/files")
        .map_or(0, |f| f.as_i64().unwrap_or_else(|| f.as_array().map_or(0, |a| i64::try_from(a.len()).unwrap_or(0))));
    if let Some(lines) = super::plus_minus(t, l) {
        let name = if n > 0 { crate::review::count(n, "file") } else { "Files".to_owned() };
        rows.push(
            way("act-files", ic(&icons::LINES, 16.0, l.t.mut_), &name, "", l)
                .child(lines)
                .on_press(|s: &mut App| s.show(Some(Tab::Review))),
        );
    }
    for (i, x) in ship_items(t).iter().filter(|x| x.number > 0 || live(x)).enumerate() {
        let name = if x.number > 0 { format!("#{}", x.number) } else { x.words.clone() };
        let says = if matches!(x.keep, Keep::Fixing(_)) { work::tried(&x.keep) } else { x.words.clone() };
        let says = if x.number > 0 { says } else { String::new() };
        let (url, on) = (x.url.clone(), id.to_owned());
        // the number first, and what's left for how it stands
        let mut r = way(&format!("act-pr-{i}"), super::panel::stand_mark(x.stand, l), &name, "", l)
            .on_press(|s: &mut App| s.show(Some(Tab::Review)));
        if !says.is_empty() {
            r = r.child(text(says).font(theme::small()).color(l.t.mut_).truncate().shrink().min_w(0.0));
        }
        if let Some((label, go)) =
            work::keeps(x.stand, &x.keep).filter(|_| x.number > 0 && matches!(x.stand, Stand::Failed | Stand::Conflict))
        {
            r = r.child(work::small(&format!("act-fix-{i}"), label, false, l).on_press(move |s: &mut App| s.keep_fixing(&on, &url, go)));
        }
        rows.push(r);
    }
    part("Changes", None, few(app, "changes", rows, l), l)
}

fn running(app: &App, id: &str, l: &Look) -> Option<El> {
    let u = app.uses.now.as_ref().filter(|_| app.uses.task == id)?;
    let mut rows: Vec<El> = Vec::new();
    for x in &u.servers {
        let (url, pid, task) = (format!("http://localhost:{}/", x.port), x.pid, id.to_owned());
        let stop = icon_button(&format!("act-stop-{pid}"), &icons::STOP, "Stop it", l)
            .size(l.tall(28.0), l.tall(28.0))
            .on_press(move |s: &mut App| s.stop_procs(&[pid]));
        rows.push(
            way(
                &format!("act-srv-{}", x.port),
                ic(&icons::GLOBE, 16.0, l.t.mut_),
                &called(&x.command),
                &format!("localhost:{}", x.port),
                l,
            )
            .help(x.command.clone())
            .on_press(move |s: &mut App| {
                if !s.show_page(&url) {
                    s.go_out(&task, &url);
                }
            })
            .child(stop),
        );
    }
    let ran = app.uses.ran.iter().filter(|r| r.running).enumerate();
    rows.extend(ran.map(|(i, r)| {
        let first = r.command.lines().next().unwrap_or_default();
        let name = if r.what.is_empty() { first } else { &r.what };
        way(&format!("act-ran-{i}"), super::at_work(12.0, l), name, &App::since(r.at), l)
            .help(r.command.clone())
            .on_press(|s: &mut App| s.show(Some(Tab::Uses)))
    }));
    if !u.left.is_empty() {
        // what a server above says already isn't said again
        let n = u.left.iter().filter(|p| !u.servers.iter().any(|x| x.pid == p.pid)).count();
        if n > 0 {
            let name = if n == 1 { "1 process left behind".to_owned() } else { format!("{n} processes left behind") };
            rows.push(way("act-left", ic(&icons::SHELL, 16.0, l.t.mut_), &name, "", l).on_press(|s: &mut App| s.show(Some(Tab::Uses))));
        }
    }
    part("Running", None, few(app, "running", rows, l), l)
}

/// What it has running takes this much memory, and its folder this much of the disk. Their lines are there while it's
/// first measured, so nothing moves when it is; a folder nobody measures has none.
fn weighs(app: &App, id: &str, l: &Look) -> Vec<El> {
    let read = &app.uses;
    if read.task == id && !read.bad.is_empty() {
        return Vec::new();
    }
    let now = read.now.as_ref().filter(|_| read.task == id);
    let of = |has: f64, all: f64| if all > 0.0 { format!("{} of {}", size(has), size(all)) } else { size(has) };
    let memory = now.map_or_else(String::new, |u| {
        if u.count == 0 && u.left.is_empty() { "Nothing runs".to_owned() } else { of(u.memory, u.all_memory) }
    });
    let place = read.place().filter(|_| read.task == id);
    let disk = match place {
        None => Some(String::new()),
        Some(f) => match f.bytes {
            Some(all) if f.build > 0.0 => Some(format!("{}, {} of builds", size(all), size(f.build))),
            Some(all) => Some(size(all)),
            None => f.measuring.then(|| "Measuring\u{2026}".to_owned()),
        },
    };
    let whose = if place.is_some_and(|f| !f.own) { "The project's folder, shared by all that works in it" } else { "Its folder" };
    let one = |key: &str, i: &'static rune::Icon, name: &str, says: &str| {
        way(key, ic(i, 16.0, l.t.mut_), name, says, l).on_press(|s: &mut App| s.show(Some(Tab::Uses)))
    };
    let mut rows = vec![one("act-memory", &icons::CHIP, "Memory", &memory).help("What it has running now")];
    rows.extend(disk.map(|d| one("act-disk", &icons::DISK, "Disk", &d).help(whose)));
    rows
}

fn logo(agent: &str, l: &Look) -> El {
    let (mark, color) = crate::logos::of(agent, &l.t).unwrap_or((&icons::CREW, l.t.mut_));
    ic(mark, 16.0, color)
}

/// One agent's stretch: when it began and what it did in it. A thin line goes on to who took over.
fn stint(app: &App, x: &Stint, i: usize, last: bool, l: &Look) -> El {
    let agent = app.named(&x.agent, "").0;
    let model = x.models.iter().map(|m| app.named(&x.agent, m).1).collect::<Vec<_>>().join(", ");
    let mut did = crate::review::count(x.messages, "message");
    if x.took >= 1000 {
        // a minute is close enough past the first
        let ms = if x.took < 60_000 { x.took } else { x.took / 60_000 * 60_000 };
        did = format!("{did}, {}", duration(ms).trim_end_matches(" 0s"));
    }
    let at = if x.at > 0 { crate::clock::began(x.at, crate::state::now_ms()) } else { String::new() };
    let label = [agent.as_str(), &model, &did, &at].into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(", ");
    let quiet = |w: String| text(w).font(theme::small()).color(l.t.mut_);
    let mark = col()
        .w(16.0)
        .shrink_by(0.0)
        .pt(6.0)
        .items_center()
        .child(el().size(16.0, 20.0).center().shrink_by(0.0).child(logo(&x.agent, l)))
        .children((!last).then(|| el().key("then").w(1.0).grow(1.0).mt(4.0).fill(l.t.line)));
    let name = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(text(agent).font(theme::row()).color(l.t.ink).nowrap().shrink_by(0.0))
        .child(quiet(model).truncate().grow(1.0).min_w(0.0))
        .children((!at.is_empty()).then(|| quiet(at).nowrap().shrink_by(0.0)));
    let turn = x.turn.clone();
    row()
        .key(format!("act-had-{i}"))
        .px(8.0)
        .mx(-8.0)
        .gap(12.0)
        .radius(theme::round(8.0))
        .child(mark)
        .child(col().grow(1.0).min_w(0.0).py(6.0).child(name).child(quiet(did).truncate()))
        .role("button")
        .label(label)
        .focusable(true)
        .hover_fill(l.t.up)
        .on_press(move |s: &mut App, tx: &mut rune::Tx| s.to_answer(&turn, tx))
}

/// Who had the task, one after the other, once more than one did. The latest are in sight: one of them has it now.
fn agents(app: &App, had: &[Stint], l: &Look) -> Option<El> {
    if had.len() < 2 {
        return None;
    }
    let open = app.opened.contains(&all_key("agents"));
    let folds = had.len() > FEW + 1;
    let from = if folds && !open { had.len() - FEW } else { 0 };
    let mut rows = Vec::new();
    if folds {
        let says = if open { "Show less".to_owned() } else { format!("Show {from} earlier") };
        rows.push(act("more-agents", &says, l).mx(-8.0).on_press(|s: &mut App| s.toggle_open(&all_key("agents"))));
    }
    rows.extend(had.iter().enumerate().skip(from).map(|(i, x)| stint(app, x, i, i + 1 == had.len(), l)));
    part("Agents, in order", None, rows, l)
}

fn place(app: &App, id: &str, t: &Value, had: &[Stint], l: &Look) -> Option<El> {
    let quiet = |i| ic(i, 16.0, l.t.mut_);
    let mut rows = vec![line("act-pc", quiet(&icons::PC), &app.where_is(id), "", l)];
    let (cwd, branch) = (s(t, "cwd").to_owned(), s(t, "branch").to_owned());
    let folder = app.project(t);
    if !folder.is_empty() {
        let r = if app.is_here(id) && !cwd.is_empty() {
            let to = cwd.clone();
            way("act-folder", quiet(&icons::FOLDER), &folder, "", l).on_press(move |s: &mut App, tx: &mut rune::Tx| s.reveal(&to, tx))
        } else {
            line("act-folder", quiet(&icons::FOLDER), &folder, "", l)
        };
        rows.push(r.help(cwd));
    }
    if !branch.is_empty() {
        let b = branch.clone();
        rows.push(
            way("act-branch", quiet(&icons::BRANCH), &branch, "", l)
                .help("Copy the branch")
                .on_press(move |s: &mut App, tx: &mut rune::Tx| s.copied(b.clone(), "the branch", tx)),
        );
    }
    // several had it: they have a part of their own
    if had.len() < 2 {
        let (agent, model) = app.named(s(t, "agent"), s(t, "model"));
        rows.push(line("act-agent", logo(s(t, "agent"), l), &agent, &model, l));
    }
    if let Some((has, of, p)) = super::used::share(t) {
        let says = format!("{} of {}", super::used::much(has), super::used::much(of));
        let r = way("act-context", quiet(&icons::GAUGE), &format!("Context {}", crate::ends::pct(p)), &says, l);
        rows.push(r.on_press(|s: &mut App| s.show(Some(Tab::Uses))));
    }
    rows.extend(weighs(app, id, l));
    part("Where", None, rows, l)
}

pub fn view(app: &App, id: &str, w: f32, l: &Look) -> El {
    let Some(t) = app.task(id) else { return el() };
    let help = app.doer(t).map(|m| {
        let to = s(m, "id").to_owned();
        way("act-doer", super::crew::face(m, 16.0), s(m, "name"), "In your crew", l)
            .on_press(move |s: &mut App| s.go(Page::Member(to.clone())))
    });
    let help: Vec<El> = help.into_iter().chain(few(app, "helpers", work::helper_rows(app, id, l), l)).collect();
    let had = stints(app.turns_of(id));
    let parts = [
        place(app, id, t, &had, l),
        agents(app, &had, l),
        part("Forked from", None, work::fork_row(app, t, l).into_iter().collect(), l),
        part(if wisp_view::model::is_side(t) { "Beside" } else { "Called by" }, None, work::caller_row(app, t, l).into_iter().collect(), l),
        work::goal_part(app, id, t, l),
        part("Helpers", None, help, l),
        part("Side discussions", None, few(app, "sides", work::side_rows(app, id, l), l), l),
        part("Next", None, few(app, "next", super::ways::next_rows(app, id, l), l), l),
        outputs(app, id, w - 40.0, l),
        changes(app, id, t, l),
        running(app, id, l),
    ];
    col().key("activity").grow(1.0).min_h(0.0).w_full().scroll(rune::ScrollSpec::default()).child(
        col().w_full().px(20.0).pt(4.0).pb(24.0 + if l.phone { l.bottom } else { 0.0 }).gap(20.0).children(parts.into_iter().flatten()),
    )
}

#[cfg(test)]
mod tests {
    use rune::{Env, Runtime};
    use serde_json::json;
    use wisp_protocol::Row;

    use crate::link::{Link, News};
    use crate::panel::Tab;
    use crate::state::{App, Page};

    fn open(wide: f32) -> Runtime<App> {
        let mut rt = Runtime::new(App::with(Link::offline()), crate::ui::view, (wide, 800.0), Env::default());
        rt.frame(0.02);
        rt.update(|s, _| {
            let t = json!({ "id": "t", "state": "review", "title": "T", "cwd": "/code/web", "created_at": 1, "updated_at": 2 });
            s.hear(vec![News::Snapshot("list".to_owned(), vec![Row { e: "session".to_owned(), id: "t".to_owned(), v: t }])]);
            s.go(Page::Task("t".to_owned()));
        });
        rt
    }

    /// Where something is, across: from and to.
    fn at(rt: &mut Runtime<App>, key: &str) -> Option<[f32; 2]> {
        for _ in 0..40 {
            rt.frame(0.02);
        }
        rt.elements().iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting).map(|e| [e.rect[0], e.rect[0] + e.rect[2]])
    }

    #[test]
    fn activity_and_the_panel_open_and_close_on_their_own() {
        let mut rt = open(1500.0);
        rt.update(|s, _| s.toggle_activity());
        assert!(at(&mut rt, "activity-side").is_some());
        rt.update(|s, _| s.toggle_panel());
        let (list, panel) = (at(&mut rt, "activity-side").expect("still there"), at(&mut rt, "panel").expect("beside it"));
        assert!(list[1] <= panel[0] + 1.0, "{list:?} then {panel:?}");
        rt.update(|s, _| s.toggle_activity());
        assert!(at(&mut rt, "activity-side").is_none() && at(&mut rt, "panel").is_some(), "the panel stays");
        rt.update(|s, _| {
            s.toggle_activity();
            s.toggle_panel();
        });
        assert!(at(&mut rt, "activity-side").is_some() && at(&mut rt, "panel").is_none(), "Activity stays");
        assert_eq!(rt.state.panel.tab, None::<Tab>);
    }

    #[test]
    fn it_gives_way_to_the_conversation_and_is_never_lost() {
        for wide in [1500.0, 1280.0, 1000.0, 820.0] {
            let mut rt = open(wide);
            rt.update(|s, _| {
                s.toggle_activity();
                s.panel.list = Some(560.0);
            });
            let alone = at(&mut rt, "activity-side").expect("there");
            assert!(alone[1] <= wide + 1.0 && alone[1] - alone[0] >= super::LEAST - 1.0, "{wide}: {alone:?}");
            rt.update(|s, _| s.toggle_panel());
            // the panel has the whole page where there's no room for two
            if let (Some(list), Some(panel)) = (at(&mut rt, "activity-side"), at(&mut rt, "panel")) {
                assert!(list[1] <= panel[0] + 1.0, "{wide}: {list:?} then {panel:?}");
            }
        }
    }

    #[test]
    fn on_a_phone_it_has_the_page_and_back_closes_it() {
        let mut rt = open(390.0);
        rt.update(|s, _| s.toggle_activity());
        assert!(at(&mut rt, "panel-close").is_some() && at(&mut rt, "prompt").is_none());
        rt.update(|s, tx| {
            s.step_back(tx);
        });
        assert!(!rt.state.panel.activity && at(&mut rt, "prompt").is_some());
    }

    #[test]
    fn a_fork_says_where_it_came_from_and_a_press_goes_there() {
        let mut rt = open(1500.0);
        rt.update(|s, _| {
            s.toggle_activity();
            let row = |id: &str, more: serde_json::Value| {
                let mut v = json!({ "id": id, "state": "review", "title": id, "cwd": "/code/web", "created_at": 1, "updated_at": 2 });
                v.as_object_mut().expect("a row").extend(more.as_object().cloned().unwrap_or_default());
                Row { e: "session".to_owned(), id: id.to_owned(), v }
            };
            let from = |id: &str| json!({ "forkedFrom": { "id": id, "title": "Fix login", "turn": 2 } });
            let rows = vec![row("main", json!({})), row("t", from("main")), row("orphan", from("gone"))];
            s.hear(vec![News::Snapshot("list".to_owned(), rows)]);
        });
        assert!(at(&mut rt, "helper-main").is_some(), "the task it came from");
        rt.update(|s, _| s.go(Page::Task("orphan".to_owned())));
        assert!(at(&mut rt, "act-fork-gone").is_some(), "deleted since: its name");
        rt.update(|s, _| s.go(Page::Task("main".to_owned())));
        assert!(at(&mut rt, "act-fork-gone").is_none() && at(&mut rt, "helper-main").is_none(), "not a fork: no such part");
    }

    /// A task these agents had, a message each.
    fn had_by(wide: f32, agents: &[(&str, &str)]) -> Runtime<App> {
        let mut rt = open(wide);
        rt.update(|s, _| {
            let now = crate::state::now_ms();
            let turns = agents.iter().enumerate().map(|(i, (agent, model))| {
                let at = now - 60_000 + i64::try_from(i).unwrap() * 1000;
                let v = json!({ "id": format!("u{i}"), "session_id": "t", "idx": i, "prompt": "hello", "answer": "Hi. ".repeat(400),
                    "status": "done", "agent": agent, "model": model, "started_at": at, "ended_at": at + 9000 });
                Row { e: "turn".to_owned(), id: format!("u{i}"), v }
            });
            let task = json!({ "id": "t", "state": "review", "title": "T", "agent": agents[agents.len() - 1].0, "updated_at": 2 });
            let rows = std::iter::once(Row { e: "session".to_owned(), id: "t".to_owned(), v: task }).chain(turns).collect();
            s.hear(vec![News::Snapshot("session:t".to_owned(), rows)]);
            s.toggle_activity();
        });
        rt
    }

    #[test]
    fn who_had_the_task_is_there_in_order_once_two_did() {
        let mut one = had_by(1500.0, &[("claude", "opus"), ("claude", "sonnet")]);
        assert!(at(&mut one, "act-agent").is_some() && at(&mut one, "act-had-0").is_none(), "one agent: as it was");

        let mut rt = had_by(1500.0, &[("claude", "opus"), ("claude", "sonnet"), ("antigravity", ""), ("claude", "opus")]);
        assert!(at(&mut rt, "act-agent").is_none(), "said once");
        assert!(at(&mut rt, "act-had-2").is_some() && at(&mut rt, "act-had-3").is_none());
        let had = crate::activity::stints(&rt.state.turns);
        let said: Vec<_> = had.iter().map(|x| (x.agent.as_str(), x.models.join("+"), x.messages, x.took, x.turn.as_str())).collect();
        let (first, last) = ("opus+sonnet".to_owned(), "opus".to_owned());
        assert_eq!(
            said,
            [("claude", first, 2, 18_000, "u0"), ("antigravity", String::new(), 1, 9000, "u2"), ("claude", last, 1, 9000, "u3")]
        );
    }

    #[test]
    fn many_handoffs_keep_the_latest_in_sight() {
        let all: Vec<_> = (0..9).map(|i| if i % 2 == 0 { ("claude", "") } else { ("codex", "") }).collect();
        let mut rt = had_by(1500.0, &all);
        assert!(at(&mut rt, "act-had-3").is_none() && at(&mut rt, "act-had-4").is_some() && at(&mut rt, "act-had-8").is_some());
        rt.update(|s, _| s.toggle_open(&super::all_key("agents")));
        assert!(at(&mut rt, "act-had-0").is_some() && at(&mut rt, "act-had-8").is_some());
    }

    #[test]
    fn a_press_goes_to_where_that_agent_began() {
        for wide in [1500.0, 390.0] {
            let mut rt = had_by(wide, &[("claude", ""), ("codex", ""), ("claude", "")]);
            assert!(at(&mut rt, "act-had-1").is_some());
            rt.update(|s, tx| s.to_answer("u1", tx));
            let _ = at(&mut rt, "u1");
            let y = rt.elements().iter().find(|e| e.key.as_deref() == Some("u1")).expect("on screen").rect[1];
            assert!((0.0..200.0).contains(&y), "{wide}: {y}");
            assert_eq!(rt.state.panel.activity, wide > 1000.0, "on a phone it makes way for the conversation");
        }
    }
}
