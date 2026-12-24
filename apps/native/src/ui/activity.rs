//! The Activity panel: a task at a glance, in a slim list beside its conversation. Its goal, who helps, what comes
//! next, what it made, its changes, what it left running and where it works. A part with nothing in it isn't there.

use rune::{El, SurfaceFit, col, el, row, text};
use serde_json::Value;
use wisp_view::model::s;

use super::desk::act;
use super::{Look, ic, icon_button, work};
use crate::activity::{Kind, Made, called, made};
use crate::icons;
use crate::panel::{Keep, Stand, Tab, live, ship_items};
use crate::pics::Pic;
use crate::state::{App, Page};
use crate::theme;

/// Slim: the conversation keeps its room.
pub const WIDE: f32 = 320.0;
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
        let (url, pid) = (format!("http://localhost:{}/", x.port), x.pid);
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
                    s.visit = Some(url.clone());
                }
            })
            .child(stop),
        );
    }
    let ran = app.uses.ran.iter().filter(|r| r.running).enumerate();
    rows.extend(ran.map(|(i, r)| {
        let first = r.command.lines().next().unwrap_or_default();
        let name = if r.what.is_empty() { first } else { &r.what };
        way(&format!("act-ran-{i}"), super::ring(12.0, l), name, &App::since(r.at), l)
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

fn place(app: &App, id: &str, t: &Value, l: &Look) -> Option<El> {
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
    let (agent, model) = app.named(s(t, "agent"), s(t, "model"));
    let logo = crate::logos::of(s(t, "agent"), &l.t).unwrap_or((&icons::CREW, l.t.mut_));
    rows.push(line("act-agent", ic(logo.0, 16.0, logo.1), &agent, &model, l));
    if let Some((has, of, p)) = super::used::share(t) {
        let says = format!("{} of {}", super::used::much(has), super::used::much(of));
        let r = way("act-context", quiet(&icons::GAUGE), &format!("Context {}", crate::ends::pct(p)), &says, l);
        rows.push(r.on_press(|s: &mut App| s.show(Some(Tab::Uses))));
    }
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
    let parts = [
        work::goal_part(app, id, t, l),
        part("Helpers", None, help, l),
        part("Next", None, few(app, "next", super::ways::next_rows(app, id, l), l), l),
        outputs(app, id, w - 40.0, l),
        changes(app, id, t, l),
        running(app, id, l),
        place(app, id, t, l),
    ];
    col().key("activity").grow(1.0).min_h(0.0).w_full().scroll(rune::ScrollSpec::default()).child(
        col().w_full().px(20.0).pt(4.0).pb(24.0 + if l.phone { l.bottom } else { 0.0 }).gap(20.0).children(parts.into_iter().flatten()),
    )
}
