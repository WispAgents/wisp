//! An answer's rich blocks, drawn quietly in the conversation. A kind it doesn't know says so and opens
//! in the browser, so nothing in an answer goes missing silently.

use rune::{El, col, el, row, text};
use rune_kit::markdown::Markdown;
use serde_json::Value;
use wisp_view::model::s;

use super::{Look, ic, reads as words};
use crate::edits::lines_of;
use crate::files::Shows;
use crate::icons;
use crate::state::{App, Turn};
use crate::theme;

fn items(b: &Value) -> impl Iterator<Item = &Value> {
    b.get("items").and_then(Value::as_array).into_iter().flatten()
}

/// What choosing one of a question's options says.
pub fn reply_of(o: &Value) -> &str {
    let reply = s(o, "reply");
    if reply.is_empty() { s(o, "label") } else { reply }
}

pub fn view(app: &App, id: &str, b: &Value, i: usize, last: bool, l: &Look) -> El {
    let c = col().key(format!("block-{i}")).w_full().mt(16.0).gap(6.0);
    let titled = |c: El| {
        let t = s(b, "title");
        if t.is_empty() { c } else { c.child(words("title", t, theme::row_b(), l.t.ink)) }
    };
    match s(b, "type") {
        "markdown" => c.child(super::bits::prose(app, id, s(b, "text"), l, |n, words| {
            let key = if n == 0 { format!("block-md-{i}") } else { format!("block-md-{i}-{n}") };
            super::diagram::among(Markdown::new(words.to_owned()), l)
                .highlights(crate::seek::marks(words))
                .key(key)
                .selectable(true)
                .scroll_wide(true)
                .wrap_anywhere(true)
                .on_link_tx(|s: &mut App, url, tx| s.follow_url(url, tx))
                .build(&crate::kit(&l.t))
                // the turn it's in is one: a drag goes on past this block
                .selection_group(false)
                .w_full()
        })),
        "hero" => {
            let sum = s(b, "summary");
            let c = c.child(words("title", s(b, "title"), theme::head(), l.t.ink).selectable(true));
            if sum.is_empty() { c } else { c.child(words("sum", sum, theme::body(), l.t.ink).selectable(true)) }
        }
        "callout" => {
            let tone = match s(b, "tone") {
                "danger" => l.t.bad,
                "warn" => l.t.ask,
                "success" => l.t.fin,
                _ => l.t.mut_,
            };
            titled(c).child(
                row()
                    .w_full()
                    .gap(8.0)
                    .items_start()
                    .child(el().mt(8.0).size(7.0, 7.0).radius(3.5).fill(tone))
                    .child(words("text", s(b, "text"), theme::row(), l.t.ink).grow(1.0).min_w(0.0)),
            )
        }
        "doc" => super::doc::card(id, b, c, l),
        "checklist" | "steps" => list_of(b, c, l),
        "tests" => super::rich::tests(b, c, l),
        "files" | "tree" => titled(c).child(files(items(b).enumerate().map(|(n, x)| {
            let dir = app.task(id).map_or("", |t| s(t, "cwd"));
            file(
                n,
                inside(dir, s(x, "path")),
                s(x, "change"),
                text(s(x, "note").to_owned()).font(theme::small()).color(l.t.mut_).truncate(),
                l,
            )
        }))),
        "question" => question(app, id, b, i, (!last).then_some(""), l),
        "actions" => {
            // a phone's are as wide as the page, one under the other; elsewhere they stand side by side
            let r = if l.phone { col() } else { row().flex_wrap() };
            c.child(
                r.key("steps")
                    .w_full()
                    .gap(8.0)
                    .children(items(b).filter(|_| last).enumerate().filter_map(|(n, x)| next_step(id, n, x, l))),
            )
        }
        "next" => c.mt(12.0).gap(2.0).children(items(b).filter(|_| last).enumerate().filter_map(|(n, x)| idea(id, n, x, l))),
        "image" => {
            let (key, caption) = (crate::pics::file_of(id, s(b, "path")), s(b, "caption"));
            let c = c.child(super::pics::view(app, &key, caption, wide(l), serde_json::from_value(b["size"].clone()).ok(), l));
            if caption.is_empty() { c } else { c.child(words("caption", caption, theme::small(), l.t.mut_)) }
        }
        _ => more(app, id, b, c, l),
    }
}

/// A question an answer ends with, in its card. `picked`: nothing while it waits, else the answer you took, empty when you
/// said something else.
pub(super) fn question(app: &App, id: &str, b: &Value, i: usize, picked: Option<&str>, l: &Look) -> El {
    let (key, asks) = (format!("block-{i}"), s(b, "question"));
    let card = match picked {
        Some(p) if !super::shown::rich(b) => return super::task::answered(&key, asks, p, l).mt(16.0),
        Some(_) => super::task::outlined(&key, l).py(16.0).gap(12.0),
        None => super::task::asking(&key, l),
    };
    let card = card.mt(16.0).child(words("q", asks, theme::strong(), l.t.ink));
    let of = id.to_owned();
    if super::shown::rich(b) {
        let says = b.clone();
        let pick = move |s: &mut App, i: usize, tx: &mut rune::Tx| {
            if let Some(o) = says["options"].get(i) {
                s.answer(&of, None, reply_of(o), tx);
            }
        };
        // the card's sides and its line
        let inside = Look { col: wide(l) - 34.0, ..*l };
        return card.child(super::shown::ways(app, id, b, picked, &inside, pick));
    }
    let options: Vec<&Value> = b.get("options").and_then(Value::as_array).into_iter().flatten().collect();
    if options.is_empty() {
        return card;
    }
    card.child(super::task::answers_in("options", l).children(options.into_iter().enumerate().map(|(n, o)| {
        let (id, say) = (of.clone(), reply_of(o).to_owned());
        let b = super::choice(&format!("o{n}"), s(o, "label"), n == 0, l)
            .on_press(move |s: &mut App, tx: &mut rune::Tx| s.answer(&id, None, &say, tx));
        if l.phone { b.w_full() } else { b }
    })))
}

/// What a suggestion is called, and what pressing it says.
fn said(x: &Value) -> Option<(&str, &str)> {
    let (label, say) = x.as_str().map_or_else(|| (s(x, "label"), reply_of(x)), |t| (t, t));
    (!say.is_empty()).then_some((if label.is_empty() { say } else { label }, say))
}

/// What to do next, as a button: the first is the one to press. One that runs a command shows what would run, so it's
/// never pressed blind.
fn next_step(id: &str, n: usize, x: &Value, l: &Look) -> Option<El> {
    let (key, main, run) = (format!("n{n}"), n == 0, s(x, "command").to_owned());
    let b = if run.is_empty() {
        let (label, say) = said(x)?;
        let (id, say) = (id.to_owned(), say.to_owned());
        super::choice(&key, label, main, l).on_press(move |s: &mut App, tx: &mut rune::Tx| s.answer(&id, None, &say, tx))
    } else {
        let label = s(x, "label");
        let (ink, soft) = if main { (l.t.on_main, l.t.on_main.alpha(0.7)) } else { (l.t.ink, l.t.mut_) };
        super::pressable(&key, &format!("{label}: runs {run}"), main, l)
            .max_w_full()
            .child(ic(&icons::PLAY, 14.0, ink))
            .children((!label.is_empty()).then(|| text(label.to_owned()).font(theme::row_b()).color(ink).truncate().shrink().min_w(0.0)))
            .child(text(run.clone()).font(theme::CODE).color(soft).truncate().shrink_by(400.0).min_w(0.0))
            .on_press(move |s: &mut App| s.run_here(&run))
    };
    Some(if l.phone { b.w_full() } else { b })
}

/// Something else you could ask for: a sentence, and under the pointer the arrow that says it sends.
fn idea(id: &str, n: usize, x: &Value, l: &Look) -> Option<El> {
    let (label, say) = said(x)?;
    let (id, say) = (id.to_owned(), say.to_owned());
    Some(
        row()
            .key(format!("n{n}"))
            .role("button")
            .label(label.to_owned())
            .focusable(true)
            .min_h(l.tall(32.0))
            .mx(-8.0)
            .px(8.0)
            .py(if l.finger { 12.0 } else { 6.0 })
            .gap(12.0)
            .center_y()
            .radius(theme::round(8.0))
            .hover_fill(l.t.hov)
            .hover_group()
            .child(text(label.to_owned()).font(theme::row()).color(l.t.mut_).wrap().max_lines(3).grow(1.0).min_w(0.0))
            .children((!l.finger).then(|| el().group_opacity(0.0, 1.0).child(ic(&icons::UP, 14.0, l.t.ink))))
            .on_press(move |s: &mut App, tx: &mut rune::Tx| s.answer(&id, None, &say, tx)),
    )
}

/// Files an answer names, one under the other: each opens beside the conversation.
fn files(rows: impl Iterator<Item = El>) -> El {
    col().key("files").w_full().radius(theme::round(12.0)).clip_rounded(12.0).children(rows)
}

fn file(n: usize, path: &str, change: &str, end: El, l: &Look) -> El {
    let what = match change {
        "added" => "new",
        "deleted" | "renamed" => change,
        _ => "",
    };
    let shows = (change == "deleted").then_some(Shows::Diff);
    file_row(format!("f{n}"), path, shows, l)
        .children((!what.is_empty()).then(|| text(what.to_owned()).font(theme::small()).color(l.t.mut_).nowrap()))
        .child(end)
        .child(ic(&icons::CHEV, 14.0, l.t.mut_))
}

/// A file to press: its name, then where it is.
fn file_row(key: String, path: &str, shows: Option<Shows>, l: &Look) -> El {
    let (dir, name) = path.rsplit_once('/').unwrap_or(("", path));
    let (open, menu) = (path.to_owned(), path.to_owned());
    row()
        .key(key)
        .role("button")
        .label(format!("Open {path}"))
        .focusable(true)
        .w_full()
        .h(l.tall(36.0))
        .px(12.0)
        .gap(8.0)
        .center_y()
        .fill(l.t.up)
        .hover_fill(l.t.hov)
        .child(ic(&icons::FILE, 16.0, l.t.mut_))
        .child(text(name.to_owned()).font(theme::row_b()).color(l.t.ink).truncate().shrink().min_w(0.0))
        .child(text(dir.to_owned()).font(theme::small()).color(l.t.mut_).truncate_head().grow(1.0).shrink_by(400.0).min_w(0.0))
        .on_secondary_press(move |s: &mut App, at: rune::PointerPress, tx: &mut rune::Tx| s.file_menu(&menu, at, tx))
        .on_press(move |s: &mut App| s.open_file_said(&open, shows))
}

/// A file's path within its task's folder: some agents name files whole, and through a link (`/private/tmp`).
pub(super) fn inside<'a>(dir: &str, path: &'a str) -> &'a str {
    if let Some(i) = path.find(dir).filter(|_| !dir.is_empty()) {
        return path[i + dir.len()..].trim_start_matches('/');
    }
    // a fork carries the words of the task it came from, which worked in a copy of its own
    path.split_once("/worktrees/").and_then(|(_, x)| x.split_once('/')).map_or(path, |x| x.1)
}

/// The files a turn changed, under its answer; past a few they're read in Changes.
pub fn changed(app: &App, turn: &Turn, l: &Look) -> El {
    const FEW: usize = 5;
    let root = app.work().map_or_else(String::new, |w| w.0);
    let of = app.owner_of(turn);
    let cwd = app.task(&of).map_or("", |t| s(t, "cwd"));
    let rows = turn.edited().iter().take(FEW).enumerate();
    let rows = rows.map(|(n, x)| file(n, inside(&root, inside(cwd, &x.file)), x.change, super::counts(x.count('+'), x.count('-'), l), l));
    let left = turn.changes.len().saturating_sub(FEW);
    let rest = (left > 0).then(|| {
        row()
            .key("rest")
            .role("button")
            .label("Show every changed file")
            .focusable(true)
            .w_full()
            .h(l.tall(36.0))
            .px(12.0)
            .gap(8.0)
            .center_y()
            .fill(l.t.up)
            .hover_fill(l.t.hov)
            .child(text(format!("{left} more in Review")).font(theme::row()).color(l.t.mut_).grow(1.0))
            .child(ic(&icons::CHEV, 14.0, l.t.mut_))
            .on_press(|s: &mut App| s.show(Some(crate::panel::Tab::Review)))
    });
    col().key("changed").w_full().mt(12.0).child(files(rows.chain(rest)))
}

/// How wide something in an answer may be: the column, or what a narrow window leaves of it.
pub fn wide(l: &Look) -> f32 {
    let room = if l.phone { l.width - 36.0 } else { l.width - l.side - 48.0 };
    room.min(l.col)
}

/// What numbers and records an answer carries.
fn more(app: &App, id: &str, b: &Value, c: El, l: &Look) -> El {
    let title = s(b, "title");
    let c = if title.is_empty() { c } else { c.child(words("title", title, theme::row_b(), l.t.ink)) };
    match s(b, "type") {
        "stats" => c.child(row().key("stats").w_full().gap(24.0).flex_wrap().children(items(b).enumerate().map(|(n, x)| stat(n, x, l)))),
        "chart" => chart(b, c, l),
        "code" | "terminal" => {
            let own = (s(b, "type") == "code").then(|| super::bits::code(app, id, s(b, "language"), s(b, "code"), l)).flatten();
            c.child(own.unwrap_or_else(|| code(b, l)))
        }
        "diff" => diff(app, id, b, c, l),
        "commits" => c.children(items(b).enumerate().map(|(n, x)| commit(n, x, l))),
        "walk" => c.child(super::shown::walk(app, id, b, l.most.is_some(), l)),
        "compare" if let Some(two) = super::shown::swipe(app, id, b, l) => c.child(two),
        "compare" => c.child(
            row()
                .key("sides")
                .w_full()
                .gap(24.0)
                .items_start()
                .children(["before", "after"].iter().map(|k| side(b.get(*k).unwrap_or(&Value::Null), k, l))),
        ),
        "flow" => match super::diagram::flow(b, l) {
            Some(drawn) => c.child(drawn),
            None => flow(b, c, l),
        },
        "map" => super::rich::places(b, c, l),
        "graph" => super::rich::graph(b, c, l),
        "task" => {
            let to = s(b, "id").to_owned();
            let t = app.task(&to);
            let name = t.map_or("A task", |t| s(t, "title")).to_owned();
            // no word on it: how it stands
            let note = if s(b, "note").is_empty() {
                t.map_or_else(String::new, |t| crate::settings::capital(super::stands(t)))
            } else {
                s(b, "note").to_owned()
            };
            open_row(c, &name, &note, l, move |s, _| s.go(crate::state::Page::Task(to.clone())))
        }
        "video" => {
            let path = s(b, "path").to_owned();
            let named = if s(b, "source").is_empty() { &path } else { s(b, "source") };
            let file = named.rsplit('/').next().unwrap_or("A video").to_owned();
            let name = if s(b, "caption").is_empty() { file } else { s(b, "caption").to_owned() };
            let title = name.clone();
            let url = app.on(id).address(&crate::pics::file_of(id, &path));
            let larger = url.clone();
            let c = c.child(super::films::view(app, &url, &name, wide(l), l, move |s| s.watch_film(&larger, &title)));
            // its words under it, as a picture has them; one with none keeps its file's name
            c.child(words("caption", &name, theme::small(), l.t.mut_))
        }
        "stuff" => {
            let of = s(b, "id").to_owned();
            let it = app.thing(&of);
            let name = it.map_or("No longer in My Stuff", |x| s(x, "title")).to_owned();
            let under = if s(b, "note").is_empty() { it.map_or_else(String::new, crate::stuff::facts) } else { s(b, "note").to_owned() };
            open_row(
                c,
                &name,
                &under,
                l,
                move |s, _| {
                    if s.thing(&of).is_some() { s.open_thing(&of) } else { s.go(crate::state::Page::Stuff) }
                },
            )
        }
        "change" => super::change::card(app, id, b, c, l),
        // one a plugin of yours adds: its fields are in what it's drawn as
        _ if b.get("view").is_some_and(Value::is_object) => match crate::piece::clean(&b["view"]) {
            Some(n) => c.child(super::piece::still(app, &n, l)),
            None => elsewhere(app, id, b, c, l),
        },
        _ => elsewhere(app, id, b, c, l),
    }
}

/// A kind this app doesn't know: one press opens the task in the browser.
fn elsewhere(app: &App, id: &str, b: &Value, c: El, l: &Look) -> El {
    let say = [s(b, "note"), s(b, "caption")].into_iter().find(|x| !x.is_empty()).unwrap_or("Something this version can't show");
    let url = app.link.address(&format!("/#/s/{id}"));
    open_row(c, say, "Opens in your browser", l, move |_, tx| drop(tx.open_url(&url)))
}

fn open_row(c: El, name: &str, under: &str, l: &Look, go: impl Fn(&mut App, &mut rune::Tx) + 'static) -> El {
    let mut names = col().grow(1.0).min_w(0.0).child(text(name.to_owned()).font(theme::row_b()).color(l.t.ink).truncate());
    if !under.is_empty() {
        names = names.child(text(under.to_owned()).font(theme::small()).color(l.t.mut_).truncate());
    }
    c.child(
        row()
            .key("open")
            .role("button")
            .label(format!("Open {name}"))
            .focusable(true)
            .w_full()
            .px(12.0)
            .py(8.0)
            .gap(12.0)
            .center_y()
            .radius(theme::round(12.0))
            .fill(l.t.up)
            .hover_fill(l.t.hov)
            .child(names)
            .child(ic(&icons::CHEV, 14.0, l.t.mut_))
            .on_press(move |s: &mut App, tx: &mut rune::Tx| go(s, tx)),
    )
}

fn num(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str().and_then(|t| t.trim().parse().ok()))
}

/// A value as its agent wrote it.
fn shown(v: &Value) -> String {
    v.as_str().map_or_else(|| if v.is_null() { "–".to_owned() } else { v.to_string() }, str::to_owned)
}

fn stat(n: usize, x: &Value, l: &Look) -> El {
    let tone = match s(x, "tone") {
        "good" => l.t.fin,
        "bad" => l.t.bad,
        _ => l.t.ink,
    };
    let unit = s(x, "unit");
    let v = shown(x.get("value").unwrap_or(&Value::Null));
    let big = if unit.is_empty() { v } else { format!("{v} {unit}") };
    let mut top = row().gap(8.0).items_baseline().child(text(big).font(theme::head()).color(tone).nowrap());
    if !s(x, "delta").is_empty() {
        top = top.child(text(s(x, "delta").to_owned()).font(theme::small()).color(l.t.mut_).nowrap());
    }
    col().key(format!("stat{n}")).child(top).child(text(s(x, "label").to_owned()).font(theme::small()).color(l.t.mut_).nowrap())
}

/// One bar an item, against the largest, its number beside it.
fn chart(b: &Value, c: El, l: &Look) -> El {
    let most = items(b).filter_map(|x| x.get("value").and_then(num)).fold(0.0_f64, |m, v| m.max(v.abs()));
    c.children(items(b).enumerate().map(|(n, x)| {
        let v = x.get("value").unwrap_or(&Value::Null);
        let part = num(v).map_or(0.0, |v| if most > 0.0 { v.abs() / most } else { 0.0 });
        let said = if s(b, "unit").is_empty() { shown(v) } else { format!("{} {}", shown(v), s(b, "unit")) };
        #[allow(clippy::cast_possible_truncation)] // a share of the bar, 0 to 1
        let part = part as f32;
        row()
            .key(format!("bar{n}"))
            .w_full()
            .h(24.0)
            .gap(12.0)
            .center_y()
            .child(text(s(x, "label").to_owned()).font(theme::row()).color(l.t.mut_).w(150.0).shrink_by(0.0).truncate())
            .child(row().grow(1.0).min_w(0.0).child(el().h(8.0).radius(4.0).fill(l.t.run).w_frac(part.max(0.004))))
            .child(text(said).font(theme::row()).color(l.t.ink).min_w(64.0).shrink_by(0.0).nowrap())
    }))
}

/// What somebody said beside the work: the size of the panel's own words.
pub fn note(key: &'static str, body: &str, l: &Look) -> El {
    let style = crate::reading(&l.t).body_font(theme::row()).diagram_max_width(wide(l) - 32.0);
    Markdown::new(body.to_owned())
        .key(key)
        .selectable(true)
        .wrap_anywhere(true)
        .style(style)
        .on_link_tx(|s: &mut App, url, tx| s.follow_url(url, tx))
        .build(&crate::kit(&l.t))
        .w_full()
}

pub fn md(key: &'static str, body: &str, l: &Look) -> El {
    prose(key, body, l).on_link_tx(App::follow_url).build(&crate::kit(&l.t)).w_full()
}

fn prose(key: &'static str, body: &str, l: &Look) -> Markdown {
    super::diagram::among(Markdown::new(body.to_owned()), l)
        .highlights(crate::seek::marks(body))
        .key(key)
        .selectable(true)
        .scroll_wide(true)
        .wrap_anywhere(true)
}

/// What a plugin's links start with. A browser, a menu and a screen reader follow an address they know by themselves,
/// and nobody would be asked: this one only the app knows.
const ASK: &str = "ask:";

/// A plugin's words: its links ask before they go anywhere, and an address that isn't written as a link is only words.
pub fn md_asks(key: &'static str, body: &str, l: &Look) -> El {
    prose(key, &asking(body), l)
        .link_targets(|to| to.starts_with(ASK))
        .link_menu(false)
        .on_link_tx(|s: &mut App, to, _| s.follow_piece(to.strip_prefix(ASK).unwrap_or(to)))
        .build(&crate::kit(&l.t))
        .w_full()
}

fn asking(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    while let Some(i) = rest.find("](") {
        let after = &rest[i + 2..];
        let skip = after.len() - after.trim_start().len();
        let skip = skip + usize::from(after[skip..].starts_with('<'));
        out.push_str(&rest[..i + 2 + skip]);
        out.push_str(ASK);
        rest = &after[skip..];
    }
    out + rest
}

/// Code and a command's output read as code does in the prose around them.
fn code(b: &Value, l: &Look) -> El {
    let (lang, body) = if s(b, "type") == "code" {
        (s(b, "language"), s(b, "code").to_owned())
    } else {
        let cmd = if s(b, "command").is_empty() { String::new() } else { format!("$ {}\n", s(b, "command")) };
        ("", format!("{cmd}{}", s(b, "output")))
    };
    // longer than any fence inside it
    let fence = "`".repeat(body.split(|c| c != '`').map(str::len).max().unwrap_or(0).max(2) + 1);
    md("code", &format!("{fence}{lang}\n{}\n{fence}", body.trim_end()), l).clip_rounded(12.0)
}

/// Rows of a diff shown in an answer; past them it's read in the file's own tab.
const DIFF_ROWS: usize = 40;

fn diff(app: &App, id: &str, b: &Value, c: El, l: &Look) -> El {
    let file = inside(app.task(id).map_or("", |t| s(t, "cwd")), s(b, "file"));
    let mut rows = lines_of(s(b, "before"), s(b, "after"));
    if rows.is_empty() {
        let turn =
            app.turns.iter().rev().chain(app.beside.iter().flat_map(|b| b.turns.iter().rev())).find(|t| t.blocks.iter().any(|x| x == b));
        rows = turn.into_iter().flat_map(Turn::edited).find(|x| x.file.ends_with(file)).map_or_else(Vec::new, |x| x.rows.clone());
    }
    let of = |op| rows.iter().filter(|r| r.0 == op).count();
    let head = file_row("diff-head".to_owned(), file, Some(Shows::Diff), l).child(super::counts(of('+'), of('-'), l)).child(ic(
        &icons::CHEV,
        14.0,
        l.t.mut_,
    ));
    let c = if s(b, "caption").is_empty() { c } else { c.child(words("caption", s(b, "caption"), theme::row(), l.t.ink)) };
    let whole = col().key("diff-card").w_full().radius(theme::round(12.0)).clip_rounded(12.0).child(head);
    if rows.is_empty() {
        return c.child(whole);
    }
    let left = rows.len().saturating_sub(DIFF_ROWS);
    let body = col().key("diff").w_full().pt(4.0).pb(8.0).fill(l.t.up).children(
        rows.into_iter().take(DIFF_ROWS).enumerate().map(|(n, (op, t))| super::review::plain_row(op, file, &t, l).key(format!("d{n}"))),
    );
    let c = c.child(whole.child(body));
    if left == 0 { c } else { c.child(words("left", format!("{left} more lines in its diff"), theme::small(), l.t.mut_)) }
}

fn commit(n: usize, x: &Value, l: &Look) -> El {
    let count = |k: &str| x.get(k).and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok()).unwrap_or(0);
    let r = row()
        .key(format!("commit{n}"))
        .w_full()
        .min_h(28.0)
        .gap(12.0)
        .center_y()
        .child(text(s(x, "hash").chars().take(8).collect::<String>()).font(theme::CODE).color(l.t.mut_).nowrap())
        .child(text(s(x, "message").to_owned()).font(theme::row()).color(l.t.ink).truncate().grow(1.0).min_w(0.0));
    if count("additions") + count("deletions") == 0 { r } else { r.child(super::counts(count("additions"), count("deletions"), l)) }
}

fn side(b: &Value, key: &str, l: &Look) -> El {
    let label = if s(b, "label").is_empty() { if key == "before" { "Before" } else { "After" } } else { s(b, "label") };
    col()
        .key(key.to_owned())
        .grow(1.0)
        .flex_basis(0.0)
        .min_w(0.0)
        .gap(6.0)
        .child(text(label.to_owned()).font(theme::small_b()).color(l.t.mut_))
        .children(items(b).enumerate().map(|(n, x)| words("i", x.as_str().unwrap_or_default(), theme::row(), l.t.ink).key(format!("i{n}"))))
}

/// Where things go, one step a line: a flow with too much in it to draw.
fn flow(b: &Value, c: El, l: &Look) -> El {
    let nodes: Vec<(&str, &str)> = b
        .get("nodes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(|n| (s(n, "id"), if s(n, "label").is_empty() { s(n, "id") } else { s(n, "label") }))
        .collect();
    let name = |id: &str| nodes.iter().find(|n| n.0 == id).map_or_else(|| id.to_owned(), |n| n.1.to_owned());
    let mut steps: Vec<(String, String, String)> = b
        .get("edges")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_array)
        .map(|e| {
            let at = |i: usize| e.get(i).and_then(Value::as_str).unwrap_or_default();
            (name(at(0)), name(at(1)), at(2).to_owned())
        })
        .collect();
    if steps.is_empty() {
        steps = nodes.windows(2).map(|w| (w[0].1.to_owned(), w[1].1.to_owned(), String::new())).collect();
    }
    c.children(steps.into_iter().enumerate().map(|(n, (a, z, why))| {
        row()
            .key(format!("e{n}"))
            .w_full()
            .min_h(28.0)
            .gap(8.0)
            .center_y()
            .child(text(a).font(theme::row()).color(l.t.ink).nowrap())
            .child(ic(&icons::CHEV, 14.0, l.t.mut_))
            .child(text(z).font(theme::row()).color(l.t.ink).nowrap())
            .child(text(why).font(theme::row()).color(l.t.mut_).truncate().shrink().min_w(0.0))
    }))
}

/// How a line of a list stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stood {
    Done,
    Now,
    Open,
    Skipped,
    Failed,
}

fn stood(x: &Value) -> Stood {
    match s(x, "status") {
        "failed" => Stood::Failed,
        "skipped" => Stood::Skipped,
        "running" | "doing" | "in_progress" => Stood::Now,
        st if x.get("done").and_then(Value::as_bool).unwrap_or(st == "done") => Stood::Done,
        _ => Stood::Open,
    }
}

/// "3 of 7", once a list is long enough to lose count of.
fn counted(b: &Value) -> Option<String> {
    let all = items(b).count();
    let done = items(b).filter(|x| stood(x) == Stood::Done).count();
    (all > 2 && items(b).any(|x| matches!(stood(x), Stood::Open | Stood::Now))).then(|| format!("{done} of {all}"))
}

/// A checklist, or the steps a turn says it took. While something is left, what's done steps back.
fn list_of(b: &Value, c: El, l: &Look) -> El {
    let title = s(b, "title");
    let head = (!title.is_empty()).then(|| {
        row()
            .w_full()
            .gap(8.0)
            .mb(2.0)
            .child(text(title.to_owned()).key("title").font(theme::row_b()).color(l.t.ink).wrap().shrink().min_w(0.0))
            .children(counted(b).map(|n| text(n).font(theme::row()).color(l.t.mut_).nowrap().shrink_by(0.0)))
    });
    let left = items(b).any(|x| matches!(stood(x), Stood::Open | Stood::Now));
    c.gap(8.0).children(head).children(items(b).enumerate().map(|(n, x)| step(n, x, left, l)))
}

fn step(n: usize, x: &Value, left: bool, l: &Look) -> El {
    let at = stood(x);
    let label = if s(x, "text").is_empty() { s(x, "title") } else { s(x, "text") };
    // every mark is as wide, so the words start in one line down the list
    let disc = || el().size(16.0, 16.0).radius(theme::round(8.0)).center();
    let (mark, name) = match at {
        Stood::Done => (disc().fill(l.t.fin.alpha(0.18)).child(ic(&icons::CHECK, 12.0, l.t.fin)), "Done"),
        Stood::Failed => (disc().fill(l.t.bad.alpha(0.18)).child(ic(&icons::X, 10.0, l.t.bad)), "Failed"),
        Stood::Now => (disc().child(super::at_work(14.0, l)), "Being done"),
        Stood::Skipped => (disc().border(1.5, l.t.mut_.alpha(0.45)).child(el().size(6.0, 1.5).radius(0.75).fill(l.t.mut_)), "Skipped"),
        Stood::Open => (disc().border(1.5, l.t.mut_.alpha(0.6)), "To do"),
    };
    let quiet = at == Stood::Skipped || at == Stood::Done && left;
    let mut said = col().grow(1.0).min_w(0.0).child(words("t", label, theme::row(), if quiet { l.t.mut_ } else { l.t.ink }));
    if !s(x, "detail").is_empty() {
        said = said.child(words("d", s(x, "detail"), theme::small(), l.t.mut_));
    }
    let mark = el().size(16.0, 20.0).center().shrink_by(0.0).child(mark.role("img").label(name));
    row().key(format!("i{n}")).w_full().gap(8.0).items_start().child(mark).child(said)
}

#[cfg(test)]
mod tests {
    use super::inside;

    #[test]
    fn a_plugins_links_are_ones_only_the_app_follows() {
        let of = super::asking;
        assert_eq!(of("[a](https://a.test) b [c]( <mailto:x>)"), "[a](ask:https://a.test) b [c]( <ask:mailto:x>)");
        assert_eq!(of("no link, https://a.test [a]"), "no link, https://a.test [a]");
    }

    #[test]
    fn a_list_counts_what_is_done_while_something_is_left() {
        use super::{Stood, counted, stood};
        use serde_json::json;
        let mut b =
            json!({ "items": [{ "text": "a", "done": true }, { "text": "b", "done": false }, { "text": "c", "status": "skipped" }] });
        assert_eq!(counted(&b).as_deref(), Some("1 of 3"));
        assert_eq!(stood(&json!({ "status": "in_progress" })), Stood::Now);
        assert_eq!(stood(&json!({ "status": "done" })), Stood::Done);
        b["items"] = json!([{ "done": true }, { "done": true }, { "done": true }]);
        assert_eq!(counted(&b), None);
    }

    #[test]
    fn a_file_is_named_from_its_folder_a_forks_too() {
        assert_eq!(inside("/tmp/w/web-1", "/private/tmp/w/web-1/src/a.ts"), "src/a.ts");
        assert_eq!(inside("/h/worktrees/web-2", "/h/worktrees/web-1/src/a.ts"), "src/a.ts");
        assert_eq!(inside("/h/web", "/etc/hosts"), "/etc/hosts");
        assert_eq!(inside("", "a.ts"), "a.ts");
    }
}
