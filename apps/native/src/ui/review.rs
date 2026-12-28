//! The panel's Review page: the pull request, what's left before it merges, its files with what was said under their
//! lines, and the one next step at the foot (ADR-0225).

use std::borrow::Cow;

use rune::{El, PopupItem, PopupMenu, col, el, row, text, text_input};
use rune_kit::syntax::{Highlighter, SyntaxTheme};
use serde_json::Value;
use wisp_view::model::s;

use super::desk::act;
use super::{Look, button, ic, icon_button, warned, words};
use crate::icons;
use crate::panel::{At, File, Keep, Seen, Stand, Tab, pr_item, run_item, tone};
use crate::review::{self, Act, Line, More, Step, count, list, n, yes};
use crate::state::App;
use crate::theme;

/// The least a line of code takes; a long one wraps.
const ROW_H: f32 = 20.0;
/// A line is what you press there.
const FINGER_H: f32 = 28.0;
const HEAD_H: f32 = 40.0;
/// Room for a line's number.
const NUM_W: f32 = 44.0;
const SIDE: f32 = 20.0;

/// A task's changes, `w` wide.
pub fn view(app: &App, id: &str, w: f32, l: &Look) -> El {
    let (look, of, by) = (*l, id.to_owned(), id.to_owned());
    let app = &app.seen(id);
    let list = col().key("review").grow(1.0).min_h(0.0).w_full().scroll(rune::ScrollSpec::default()).child(
        col().w_full().pb(24.0).growth(rune::GrowthSpec::default()).virtual_rows(
            app.panel.at.len(),
            ROW_H,
            move |s: &App, i| {
                let s = s.seen(&by);
                at_key(&s, s.panel.at.get(i).copied(), i)
            },
            move |s: &App, i| {
                let s = s.seen(&of);
                s.panel.at.get(i).map_or_else(el, |at| one(&s, *at, w, &look))
            },
        ),
    );
    col().grow(1.0).min_h(0.0).w_full().child(list).children(foot(app, id, l))
}

/// The changes of one file, in its own tab.
pub fn file(app: &App, id: &str, path: &str, w: f32, l: &Look) -> El {
    let (look, of, by) = (*l, (id.to_owned(), path.to_owned()), (id.to_owned(), path.to_owned()));
    let rows = app.panel.own.get(path).map_or(0, Vec::len);
    let list = col().key("file-diff").grow(1.0).min_h(0.0).w_full().scroll(rune::ScrollSpec::default()).child(
        col().w_full().pt(4.0).pb(24.0).growth(rune::GrowthSpec::default()).virtual_rows(
            rows,
            ROW_H,
            move |s: &App, i| {
                let s = s.seen(&by.0);
                at_key(&s, s.panel.own.get(&by.1).and_then(|x| x.get(i)).copied(), i)
            },
            move |s: &App, i| {
                let s = s.seen(&of.0);
                s.panel.own.get(&of.1).and_then(|x| x.get(i)).map_or_else(el, |at| one(&s, *at, w, &look))
            },
        ),
    );
    // what you said on its lines is sent from here too
    let said = app.comments.get(id).is_some_and(|x| !x.is_empty());
    col().grow(1.0).min_h(0.0).w_full().child(list).children(said.then(|| foot(&app.seen(id), id, l)).flatten())
}

fn path_of<'a>(s: &Seen<'a>, i: usize) -> &'a str {
    s.panel.files.iter().flatten().nth(i).map_or("", |f| f.d.path.as_str())
}

fn at_key(s: &Seen, at: Option<At>, i: usize) -> Cow<'static, str> {
    match at {
        Some(At::Top) => "top".into(),
        Some(At::Files) => "files".into(),
        Some(At::Head(f)) => format!("h:{}", path_of(s, f)).into(),
        Some(At::Hunk(f, h)) => format!("k{h}:{}", path_of(s, f)).into(),
        Some(At::Pair(f, a, b)) => format!(
            "p{}-{}:{}",
            a.map_or_else(String::new, |x| x.to_string()),
            b.map_or_else(String::new, |x| x.to_string()),
            path_of(s, f)
        )
        .into(),
        Some(At::Row(f, r) | At::Rest(f, r) | At::Same(f, r)) => format!("r{r}:{}", path_of(s, f)).into(),
        Some(At::Say(f)) => format!("s:{}", path_of(s, f)).into(),
        Some(At::Note(k)) => format!("n{k}").into(),
        Some(At::Mine(k)) => format!("m{k}").into(),
        Some(At::Write) => "write".into(),
        Some(At::Gap) | None => format!("g{i}").into(),
    }
}

fn one(app: &Seen, at: At, w: f32, l: &Look) -> El {
    let files = app.panel.files.as_deref().unwrap_or_default();
    match at {
        At::Top => top(app, l),
        At::Files => files_head(app, files, l),
        At::Gap => el().h(10.0),
        At::Head(f) => files.get(f).map_or_else(el, |x| head(app, f, x, l)),
        At::Hunk(f, h) => files.get(f).map_or_else(el, |x| hunk_head(x, h, l)),
        At::Row(f, r) => files.get(f).map_or_else(el, |x| code_row(x, r, None, l)),
        At::Same(f, r) => files.get(f).map_or_else(el, |x| code_row(x, r, Some(' '), l)),
        At::Pair(f, a, b) => files.get(f).map_or_else(el, |x| pair_row(x, (a, b), app.panel.look.quiet, l)),
        At::Rest(f, r) => files.get(f).and_then(|x| x.d.rows.get(r)).map_or_else(el, |x| {
            row().h(24.0).pl(SIDE + NUM_W + 16.0).center_y().child(text(same(x)).font(theme::small()).color(l.t.mut_))
        }),
        At::Say(f) => files.get(f).map_or_else(el, |x| {
            let r = row().min_h(28.0).pl(SIDE + 20.0).pr(12.0).gap(6.0).center_y();
            if x.is_pic() && app.panel.of.is_empty() {
                let room = w - SIDE * 2.0 - 14.0;
                return row().w_full().pl(SIDE + 12.0).pr(SIDE).py(8.0).child(super::pics::changed(app, app.id, &x.d.path, room, l));
            }
            let bare = app.panel.bare.contains(&x.d.path);
            if !x.d.masked && !bare {
                return r.child(text(x.why()).font(theme::small()).color(l.t.mut_).wrap());
            }
            let path = x.d.path.clone();
            r.child(text(if bare { "Its values are shown" } else { "Its values are hidden" }).font(theme::small()).color(l.t.mut_))
                .child(act("bare", if bare { "Hide them" } else { "Show them" }, l).on_press(move |s: &mut App| s.bare_file(&path)))
        }),
        At::Note(k) => note(app, k, l),
        At::Mine(k) => mine(app, k, l),
        At::Write => write(app, l),
    }
}

// ---- the pull request and what's left -----------------------------------------------------------------------------------

fn top(app: &Seen, l: &Look) -> El {
    let by = app.reviewer();
    let f = app.facts(&by);
    let mut c = col().w_full().px(SIDE).pt(4.0).pb(8.0);
    let prs = app.panel.prs.as_deref().unwrap_or_default();
    if prs.len() > 1 {
        let (says, bad) = stands(prs);
        c = c.child(
            row()
                .key("prs")
                .role("button")
                .label(format!("{} pull requests: {says}. Pick one", prs.len()))
                .focusable(true)
                .self_start()
                .h(if l.finger { 44.0 } else { 32.0 })
                .ml(-8.0)
                .px(8.0)
                .mb(4.0)
                .gap(6.0)
                .center_y()
                .radius(theme::round(8.0))
                .hover_fill(l.t.hov)
                .child(text(format!("{} pull requests", prs.len())).font(theme::row_b()).color(l.t.ink).nowrap())
                .child(ic(&icons::CHEV, 14.0, l.t.mut_).rotate(std::f32::consts::FRAC_PI_2))
                .child(text(says).font(theme::row()).color(if bad { l.t.bad } else { l.t.mut_ }).truncate().shrink())
                .on_press(|s: &mut App, tx: &mut rune::Tx| pick_menu(s, tx)),
        );
    }
    c = c.child(title(app, f.pr, l)).children(kept(app, f.pr, l));
    let lines = f.lines();
    if !lines.is_empty() {
        let mut b = col().key("lines").w_full().pt(8.0).gap(2.0);
        for x in &lines {
            b = b.child(line(app, x, &f, l));
        }
        c = c.child(b);
    }
    let runs: Vec<&Value> = crate::panel::runs_now(f.task);
    if !runs.is_empty() {
        let mut b = col().key("runs").w_full().pt(if lines.is_empty() { 8.0 } else { 2.0 }).gap(2.0);
        for (i, u) in runs.into_iter().enumerate() {
            b = b.child(run(i, u, l));
        }
        c = c.child(b);
    }
    match &app.panel.files {
        None => c.child(words("reading", "Reading the changes".to_owned(), theme::row(), l.t.mut_).mt(16.0)),
        Some(files) if files.is_empty() => {
            let say = if !app.panel.none.is_empty() {
                app.panel.none.clone()
            } else if f.pr.is_some() {
                "No files to show here.".to_owned()
            } else {
                "Nothing has changed yet.".to_owned()
            };
            c.child(words("none", say, theme::row(), l.t.mut_).mt(16.0))
        }
        Some(_) => c.children(l.finger.then(|| words("how", "Press a line to comment on it".to_owned(), theme::row(), l.t.mut_).mt(8.0))),
    }
}

/// What several pull requests come to: what's wrong first, else how many are open and how many are in.
fn stands(prs: &[Value]) -> (String, bool) {
    let count = |f: fn(Stand) -> bool| prs.iter().filter(|p| f(pr_item(p).stand)).count();
    let bad = count(|x| matches!(x, Stand::Failed | Stand::Conflict));
    let merged = count(|x| x == Stand::Merged);
    let closed = count(|x| x == Stand::Closed);
    let open = prs.len() - merged - closed;
    let mut says = Vec::new();
    for (n, word) in [(bad, "to fix"), (open - bad, "open"), (merged, "merged"), (closed, "closed")] {
        if n > 0 {
            says.push(if n == prs.len() { format!("all {word}") } else { format!("{n} {word}") });
        }
    }
    (says.join(", "), bad > 0)
}

/// Each by its number and title: the open ones first with where they stand, then those that are in. The repository is said
/// when they aren't all in one.
fn pick_menu(app: &App, tx: &mut rune::Tx) {
    let prs = app.panel.prs.as_deref().unwrap_or_default();
    let many = prs.iter().any(|p| s(p, "repo") != s(&prs[0], "repo"));
    let item = |i: usize, p: &Value| {
        let it = pr_item(p);
        let mut name = format!("#{}  {}", it.number, crate::pins::cut(s(p, "title"), 52));
        if many {
            name = format!("{} {name}", s(p, "repo").rsplit('/').next().unwrap_or_default());
        }
        if !matches!(it.stand, Stand::Merged | Stand::Closed) {
            name = format!("{name}  ({})", crate::compose::lower(&it.words));
        }
        PopupItem::new(i.to_string(), name).checked(i == app.panel.pr)
    };
    // the newest first, among the open ones and among the rest
    let (over, open): (Vec<_>, Vec<_>) =
        prs.iter().enumerate().rev().partition(|(_, p)| matches!(pr_item(p).stand, Stand::Merged | Stand::Closed));
    let mut m = open.iter().fold(PopupMenu::new(), |m, (i, p)| m.item(item(*i, p)));
    if !open.is_empty() && !over.is_empty() {
        m = m.separator();
    }
    m = over.iter().fold(m, |m, (i, p)| m.item(item(*i, p)));
    tx.popup_menu(m, "prs", |s: &mut App, picked, _| {
        if let Some(i) = picked.and_then(|x| x.parse().ok()) {
            s.pick_pr(i);
        }
    });
}

fn title(app: &Seen, pr: Option<&Value>, l: &Look) -> El {
    let Some(p) = pr else {
        // an own worktree goes without saying: the page's header names its branch
        let theirs = app.work().is_none() && app.panel.files.as_ref().is_some_and(|f| !f.is_empty());
        if !theirs {
            return el();
        }
        return words("title", "What its agent changed in the project's own folder".to_owned(), theme::row(), l.t.mut_);
    };
    let number = n(p, "number");
    let (url, name) = (s(p, "url").to_owned(), s(p, "title"));
    let name = if name.is_empty() { format!("Pull request #{number}") } else { name.to_owned() };
    let mut meta = vec![format!("into {}", review::base(p))];
    if !s(p, "author").is_empty() {
        meta.push(format!("by {}", s(p, "author")));
    }
    let busy = app.panel.asking == "now";
    let again = if busy {
        el().size(28.0, 28.0).center().child(super::at_work(13.0, l))
    } else {
        icon_button("check-now", &icons::AGAIN, &format!("Ask {} now", host(p)), l)
            .size(l.tall(28.0), l.tall(28.0))
            .on_press(App::check_now)
    };
    let more = icon_button("pr-more", &icons::MORE, "More for this pull request", l)
        .size(l.tall(28.0), l.tall(28.0))
        .on_press(|s: &mut App, tx: &mut rune::Tx| pr_menu(s, tx));
    let error = s(p, "error");
    col()
        .key("title")
        .w_full()
        .gap(2.0)
        .child(
            text(name)
                .key("pr-name")
                .role("link")
                .focusable(true)
                .font(theme::head())
                .color(l.t.ink)
                .wrap()
                .w_full()
                .help(format!("Open it on {}", host(p)))
                .on_press(move |_: &mut App, tx: &mut rune::Tx| {
                    let _ = tx.open_url(&url);
                }),
        )
        .child(
            row()
                .w_full()
                .gap(6.0)
                .center_y()
                .child(text(format!("#{number}")).font(theme::row_b()).color(l.t.ink))
                .child(text(meta.join(", ")).font(theme::row()).color(l.t.mut_).truncate().shrink())
                .child(el().grow(1.0))
                .child(again)
                .child(more),
        )
        // one that's merged or closed has nothing left to ask GitHub about
        .children((!error.is_empty() && matches!(s(p, "state"), "" | "OPEN")).then(|| warned("pr-error", error.to_owned(), l)))
}

/// The task goes on fixing what fails on this one by itself.
fn kept_fixing(app: &Seen, p: &Value) -> bool {
    let items = app.task(app.id).map_or_else(Vec::new, crate::panel::ship_items);
    items.iter().any(|i| i.url == s(p, "url") && matches!(i.keep, Keep::On | Keep::Fixing(_)))
}

/// Whether the task goes on fixing what fails on it: a switch, and where that stands.
fn kept(app: &Seen, pr: Option<&Value>, l: &Look) -> Option<El> {
    let p = pr.filter(|p| s(p, "state") == "OPEN")?;
    let (id, url) = (app.id.to_owned(), s(p, "url").to_owned());
    let it = crate::panel::ship_items(app.task(&id)?).into_iter().find(|i| i.url == url)?;
    let on = matches!(it.keep, Keep::On | Keep::Fixing(_));
    let says = match &it.keep {
        Keep::Off => "Until it's green. It never merges by itself".to_owned(),
        Keep::On => "Watching its checks and comments".to_owned(),
        Keep::Fixing(_) => super::work::tried(&it.keep),
        Keep::Stopped(why) if why.is_empty() => "It stopped: it needs you".to_owned(),
        Keep::Stopped(why) => why.clone(),
    };
    Some(
        row()
            .key("keep")
            .w_full()
            .min_h(32.0)
            .pt(8.0)
            .gap(8.0)
            .center_y()
            .child(text("Fix what fails").font(theme::row()).color(l.t.ink).nowrap().shrink_by(0.0))
            .child(text(says.clone()).font(theme::row()).color(l.t.mut_).grow(1.0).min_w(0.0).truncate().help(says))
            .child(
                super::settings::switch("keep-fixing", "Fix what fails", on, l).on_press(move |s: &mut App| s.keep_fixing(&id, &url, !on)),
            ),
    )
}

/// Where a pull request is, as it's called.
fn host(p: &Value) -> &str {
    Some(s(p, "forge")).filter(|f| !f.is_empty()).unwrap_or("GitHub")
}

fn pr_menu(app: &App, tx: &mut rune::Tx) {
    let Some(p) = app.pull() else { return };
    let (url, id, number) = (s(p, "url").to_owned(), app.draft_key().to_owned(), n(p, "number"));
    let t = app.task(&id);
    let own = t.and_then(|t| t.pointer("/pr/url")).and_then(Value::as_str) == Some(url.as_str());
    let st = if own { t.and_then(|t| t.get("steward")) } else { None }.filter(|x| x.is_object() && s(x, "step") != "stopped");
    let mode = st.map_or("off", |x| s(x, "mode"));
    let open = s(p, "state") == "OPEN";
    let gone = app.gone.get(&id).is_some_and(|g| !g.is_empty());
    let mut m = PopupMenu::new().item(PopupItem::new("open", format!("Open on {}", host(p)))).item(PopupItem::new("copy", "Copy its link"));
    if open {
        let one = |id: &str, name: &str| PopupItem::new(id, name).checked(id.trim_start_matches("green-") == mode);
        // another agent reads the task's own work, not a pull request from elsewhere
        if own {
            m = m.separator().item(one("green-review", "Fix what fails, and get it reviewed"));
        }
        if t.is_some_and(|t| yes(t, "riskOn")) {
            m = m.separator().item(PopupItem::new("risk", "Judge the merge risk again"));
        }
    }
    if gone {
        m = m.separator().item(PopupItem::new("back", "Bring back what you dismissed"));
    }
    m = m.separator().item(PopupItem::new("attach", "Follow another\u{2026}")).item(PopupItem::new("detach", "Stop following it"));
    tx.popup_menu(m, "pr-more", move |s: &mut App, picked, tx| match picked {
        Some("open") => {
            let _ = tx.open_url(&url);
        }
        Some("copy") => s.copied(url, "its link", tx),
        Some("risk") => s.act("risk.judge", serde_json::json!({ "id": id, "url": url }), "Judging it", &[]),
        Some("back") => {
            s.gone.remove(&id);
            s.keep();
            s.relay();
        }
        Some("attach") => s.attach_sheet(&id, tx),
        Some("detach") => {
            s.act("ship.attach", serde_json::json!({ "session": id, "pr": url, "remove": true }), &format!("#{number} is let go"), &[]);
        }
        Some(x) => {
            if let Some(mode) = x.strip_prefix("green-") {
                s.keep_green(&id, &url, mode);
            }
        }
        None => {}
    });
}

/// One thing between the work and its merge.
fn line(app: &Seen, x: &Line, f: &review::Facts, l: &Look) -> El {
    let open = app.panel.more.contains(&x.id);
    let asking = app.panel.asking == x.id;
    let id = x.id.clone();
    let mut r = row().w_full().min_h(32.0).gap(12.0).center_y().child(el().size(16.0, 16.0).center().child(mark(x.tone, l)));
    let mut say = row()
        .key("say")
        .grow(1.0)
        .min_w(0.0)
        .gap(6.0)
        .center_y()
        .child(text(x.words.clone()).font(theme::row()).color(l.t.ink).truncate().shrink())
        .children(
            (!x.also.is_empty()).then(|| text(x.also.clone()).font(theme::row()).color(l.t.mut_).truncate().shrink_by(3.0).min_w(0.0)),
        );
    if x.more.is_some() {
        say = say
            .role("button")
            .label(x.words.clone())
            .focusable(true)
            .child(ic(&icons::CHEV, 12.0, l.t.mut_).rotate(if open { std::f32::consts::FRAC_PI_2 } else { 0.0 }))
            .on_press(move |s: &mut App| {
                if !s.panel.more.remove(&id) {
                    s.panel.more.insert(id.clone());
                }
            });
    } else if !x.also.is_empty() {
        say = say.help(format!("{}, {}", x.words, x.also));
    }
    r = r.child(say);
    let log = s(&x.check, "url").to_owned();
    if !log.is_empty() {
        r = r.child(icon_button(&format!("log-{}", x.id), &icons::OPEN, "See its log", l).size(l.tall(28.0), l.tall(28.0)).on_press(
            move |_: &mut App, tx: &mut rune::Tx| {
                let _ = tx.open_url(&log);
            },
        ));
    }
    let w = app.standing();
    // the switch over it does these already
    let kept = matches!(x.act, Some(Act::Check | Act::Conflict | Act::Changes)) && f.pr.is_some_and(|p| kept_fixing(app, p));
    let may = f.pr.is_some_and(|p| s(p, "state") == "OPEN") && !kept && (w.asks || x.act == Some(Act::Review));
    if asking {
        r = r.child(el().size(28.0, 28.0).center().child(super::at_work(13.0, l)));
    } else if let Some(a) = x.act.filter(|_| may) {
        let name = if a == Act::Review { "Review it" } else { "Fix" };
        let me = x.clone();
        r = r.child(act(&format!("do-{}", x.id), name, l).mr(-8.0).on_press(move |s: &mut App, tx: &mut rune::Tx| s.line_do(&me, tx)));
    }
    let mut c = col().key(format!("line-{}", x.id)).w_full().child(r);
    if let Some(m) = x.more.filter(|_| open) {
        c = c.child(col().w_full().pl(24.0).pb(8.0).child(more(app, m, f, l)));
    }
    c
}

fn mark(t: review::Tone, l: &Look) -> El {
    if t == review::Tone::Warn {
        // a warning isn't a failure: a ring of its own colour, never a cross
        return el().size(13.0, 13.0).radius(6.5).border(1.6, l.t.ask);
    }
    super::panel::stand_mark(tone(t), l)
}

fn more(app: &Seen, m: More, f: &review::Facts, l: &Look) -> El {
    let Some(p) = f.pr else { return el() };
    match m {
        More::Running => checks(p, &["pending"], l),
        More::Failing => checks(p, &["fail"], l),
        More::Findings => findings(app, f, l),
        More::Risk => risk(app, f, l),
        More::Talk => talk(app, p, l),
        More::Passed => {
            let shown = f.lines().iter().any(|x| x.id == "risk");
            col().w_full().gap(8.0).child(checks(p, &["pass", "skip"], l)).children((!shown).then(|| risk(app, f, l)))
        }
    }
}

fn checks(p: &Value, which: &[&str], l: &Look) -> El {
    let mut c = col().w_full();
    for (i, x) in list(p, "checkList").filter(|c| which.contains(&s(c, "state"))).enumerate() {
        let time = match s(x, "state") {
            "pending" => "running".to_owned(),
            "skip" => "skipped".to_owned(),
            _ => review::took(n(x, "ms")),
        };
        let url = s(x, "url").to_owned();
        c = c.child(
            row()
                .key(format!("check-{i}"))
                .role("link")
                .label(s(x, "name").to_owned())
                .focusable(true)
                .w_full()
                .min_h(l.tall(28.0))
                .gap(12.0)
                .center_y()
                .child(text(s(x, "name").to_owned()).font(theme::row()).color(l.t.mut_).grow(1.0).truncate())
                .child(text(time).font(theme::small()).color(l.t.mut_).nowrap())
                .on_press(move |_: &mut App, tx: &mut rune::Tx| {
                    if !url.is_empty() {
                        let _ = tx.open_url(&url);
                    }
                }),
        );
    }
    c
}

fn findings(app: &Seen, f: &review::Facts, l: &Look) -> El {
    let mut c = col().w_full().gap(12.0);
    for (i, x) in f.findings().into_iter().enumerate() {
        let file = s(x, "file").to_owned();
        let sev = match (yes(x, "unasked"), s(x, "severity")) {
            (true, _) => ("Not asked for", l.t.ask),
            (_, "high") => ("High", l.t.bad),
            (_, "medium") => ("Medium", l.t.ask),
            _ => ("Low", l.t.mut_),
        };
        let mut b = col().key(format!("found-{i}")).w_full().gap(2.0).child(
            row()
                .w_full()
                .gap(8.0)
                .child(text(sev.0).font(theme::small_b()).color(sev.1))
                .child(text(review::spot(x, "file")).font(theme::small()).color(l.t.mut_).truncate_head().shrink()),
        );
        b = b.child(words("what", s(x, "text").to_owned(), theme::row(), l.t.ink));
        if !s(x, "rule").is_empty() {
            b = b.child(words("rule", format!("Breaks: {}", s(x, "rule")), theme::small(), l.t.mut_));
        }
        if !file.is_empty() {
            b = b.role("button").focusable(true).on_press(move |s: &mut App| s.show_file(&file));
        }
        c = c.child(b);
    }
    let _ = app;
    c
}

fn risk(app: &Seen, f: &review::Facts, l: &Look) -> El {
    let (at, v) = f.risk();
    let say = match at {
        "off" => return el(),
        "none" => "The merge risk isn't judged yet",
        "stale" => "Pushed to since its risk was judged",
        "running" => "Judging the merge risk",
        "low" => "Low risk to merge",
        "medium" => "Medium risk to merge",
        "high" => "High risk to merge",
        _ => "Couldn't judge the merge risk",
    };
    let score = v.get("score").and_then(Value::as_i64).filter(|_| at != "stale").map_or(String::new(), |x| format!(", {x} of 100"));
    let mut c = col().key("risk").w_full().gap(4.0).child(text(format!("{say}{score}")).font(theme::row_b()).color(l.t.ink));
    if !s(v, "summary").is_empty() {
        c = c.child(words("summary", s(v, "summary").to_owned(), theme::row(), l.t.ink));
    }
    for (i, r) in list(v, "reasons").filter_map(Value::as_str).enumerate() {
        c = c.child(words("why", r.to_owned(), theme::row(), l.t.mut_).key(format!("why-{i}")));
    }
    let who = v.pointer("/by/agent").and_then(Value::as_str).unwrap_or_default();
    if !who.is_empty() {
        let part = if yes(v, "partial") { ", from the start of a long change" } else { "" };
        c = c.child(text(format!("Judged by {}{part}", app.named(who, "").0)).font(theme::small()).color(l.t.mut_));
    }
    c
}

fn talk(app: &Seen, p: &Value, l: &Look) -> El {
    let t = review::talk(p);
    let has = |k: &str| app.panel.more.contains(k);
    let mut c = col().w_full().gap(12.0);
    for (i, r) in list(p, "reviewers").enumerate() {
        let (say, colour) = match s(r, "state") {
            "APPROVED" => ("Approved", l.t.fin),
            "CHANGES_REQUESTED" => ("Asked for changes", l.t.ask),
            _ => ("Commented", l.t.mut_),
        };
        c = c.child(
            row()
                .key(format!("by-{i}"))
                .w_full()
                .child(text(s(r, "author").to_owned()).font(theme::row_b()).color(l.t.ink).grow(1.0).truncate())
                .child(text(say).font(theme::row()).color(colour)),
        );
    }
    let old = if has("old") { t.old.as_slice() } else { &[] };
    for (i, x) in t.live.iter().chain(old).enumerate() {
        let file = s(x, "path").to_owned();
        let mut b = col().key(format!("thread-{i}")).w_full().gap(6.0).child(
            text(review::spot(x, "path"))
                .key("where")
                .role("button")
                .focusable(true)
                .font(theme::CODE)
                .color(l.t.mut_)
                .truncate_head()
                .on_press(move |s: &mut App| s.show_file(&file)),
        );
        for (k, x) in list(x, "notes").enumerate() {
            b = b.child(said(&format!("n{k}"), x, l));
        }
        c = c.child(b);
    }
    let bots = if has("bots") { t.bots.as_slice() } else { &[] };
    for (i, x) in t.people.iter().chain(bots).enumerate() {
        c = c.child(said(&format!("note-{i}"), x, l));
    }
    let len = |x: &[&Value]| i64::try_from(x.len()).unwrap_or(0);
    for (k, x, say) in [("old", len(&t.old), "on older code"), ("bots", len(&t.bots), "from bots")] {
        if x > 0 && !has(k) {
            c = c.child(act(&format!("more-{k}"), &format!("{} {say}", count(x, "comment")), l).ml(-8.0).on_press(move |s: &mut App| {
                s.panel.more.insert(k.to_owned());
            }));
        }
    }
    c
}

fn said(key: &str, x: &Value, l: &Look) -> El {
    let at = n(x, "at");
    let when = if at > 0 { super::ago(at) } else { String::new() };
    let url = s(x, "url").to_owned();
    col()
        .key(key.to_owned())
        .w_full()
        .gap(1.0)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(text(s(x, "author").to_owned()).key("who").font(theme::row_b()).color(l.t.ink).truncate().on_press(
                    move |_: &mut App, tx: &mut rune::Tx| {
                        if !url.is_empty() {
                            let _ = tx.open_url(&url);
                        }
                    },
                ))
                .child(text(when).font(theme::small()).color(l.t.mut_)),
        )
        .child(super::blocks::note("body", &review::gist(s(x, "body")), l))
}

fn run(i: usize, u: &Value, l: &Look) -> El {
    let it = run_item(u);
    let (url, key) = (it.url.clone(), format!("run-more-{i}"));
    let u2 = u.clone();
    let bad: Vec<&str> = list(u, "jobs").filter(|j| s(j, "conclusion") == "failure").map(|j| s(j, "name")).collect();
    row()
        .key(format!("run-{i}"))
        .w_full()
        .min_h(32.0)
        .gap(12.0)
        .center_y()
        .child(el().size(16.0, 16.0).center().child(super::panel::stand_mark(it.stand, l)))
        .child(
            row()
                .key("say")
                .role("link")
                .label(it.words.clone())
                .focusable(true)
                .grow(1.0)
                .min_w(0.0)
                .gap(6.0)
                .child(text(it.words).font(theme::row()).color(l.t.ink).truncate().shrink())
                .child(text(bad.join(", ")).font(theme::row()).color(l.t.mut_).truncate().shrink_by(3.0))
                .on_press(move |_: &mut App, tx: &mut rune::Tx| {
                    let _ = tx.open_url(&url);
                }),
        )
        .child(
            icon_button(&key.clone(), &icons::MORE, "More for this run", l)
                .size(l.tall(28.0), l.tall(28.0))
                .on_press(move |s: &mut App, tx: &mut rune::Tx| run_menu(s, &u2, &key, tx)),
        )
}

fn run_menu(app: &App, u: &Value, at: &str, tx: &mut rune::Tx) {
    let id = app.draft_key().to_owned();
    let (url, ended, wake) = (s(u, "url").to_owned(), s(u, "status") == "completed", yes(u, "wake"));
    let mut m = PopupMenu::new().item(PopupItem::new("open", "Open on GitHub"));
    if ended {
        if s(u, "conclusion") != "success" {
            m = m.item(PopupItem::new("failed", "Run what failed again"));
        }
        m = m.item(PopupItem::new("again", "Run it all again"));
    } else {
        m = m
            .item(PopupItem::new("wake", "Tell its agent when it ends").checked(wake))
            .item(PopupItem::new("stop", "Cancel it").destructive(true));
    }
    m = m.separator().item(PopupItem::new("off", "Stop following it"));
    tx.popup_menu(m, at, move |s: &mut App, picked, tx| {
        let mut a = serde_json::json!({ "session": id, "run": url });
        let (cmd, said) = match picked {
            Some("open") => {
                let _ = tx.open_url(&url);
                return;
            }
            Some("failed") => {
                a["failed"] = Value::Bool(true);
                ("ship.run_rerun", "Running what failed again")
            }
            Some("again") => ("ship.run_rerun", "Running it again"),
            Some("wake") => {
                a["wake"] = Value::Bool(!wake);
                ("ship.run_wake", if wake { "It ends quietly" } else { "Its agent hears when it ends" })
            }
            Some("stop") => ("ship.run_cancel", "Cancelled"),
            Some("off") => ("ship.run_detach", "Not followed any more"),
            _ => return,
        };
        s.act(cmd, a, said, &[]);
    });
}

// ---- the files ----------------------------------------------------------------------------------------------------------

fn sums(add: u32, del: u32, l: &Look) -> [El; 1] {
    [super::counts(add, del, l)]
}

impl App {
    /// How the changes are laid out.
    fn look_menu(&mut self, tx: &mut rune::Tx) {
        let m = PopupMenu::new()
            .item(PopupItem::new("sided", "Side by side").checked(self.panel.look.sided))
            .item(PopupItem::new("quiet", "Leave out changes in spaces").checked(self.panel.look.quiet));
        tx.popup_menu(m, "diff-look", |s: &mut App, picked, _| {
            match picked {
                Some("sided") => s.panel.look.sided = !s.panel.look.sided,
                Some("quiet") => s.panel.look.quiet = !s.panel.look.quiet,
                _ => return,
            }
            s.look_alike();
            // two columns of code need the page
            if s.panel.look.sided && picked == Some("sided") && !s.narrow.get() && s.out(Tab::Review, 0).is_none() {
                s.panel.wide = true;
            }
            s.relay();
            s.keep();
        });
    }
}

fn files_head(app: &Seen, files: &[File], l: &Look) -> El {
    let (add, del) = files.iter().fold((0, 0), |a, f| (a.0 + f.d.add, a.1 + f.d.del));
    let read = files.iter().filter(|f| app.panel.read(f)).count();
    let of = if read > 0 { format!(", {read} read") } else { String::new() };
    let shut = files.iter().all(|f| !app.panel.open.contains(&f.d.path));
    row()
        .w_full()
        .h(40.0)
        .px(SIDE)
        .gap(8.0)
        .center_y()
        .child(text(format!("{}{of}", count(i64::try_from(files.len()).unwrap_or(0), "file"))).font(theme::row()).color(l.t.mut_))
        .children(sums(add, del, l))
        .child(el().grow(1.0))
        .child(act("diff-look", "View", l).on_press(|s: &mut App, tx: &mut rune::Tx| s.look_menu(tx)))
        .child(act("fold-all", if shut { "Show all" } else { "Fold all" }, l).mr(-8.0).on_press(App::fold_all))
}

fn head(app: &Seen, i: usize, f: &File, l: &Look) -> El {
    let d = &f.d;
    let open = app.panel.open.contains(&d.path);
    let read = app.panel.read(f);
    let (dir, name) = d.path.rsplit_once('/').map_or(("", d.path.as_str()), |(a, b)| (a, b));
    let found = app.panel.said.iter().filter(|x| x.file == d.path && !x.finding.is_null()).count();
    let mut also: Vec<String> = Vec::new();
    match d.status {
        'A' => also.push("new".to_owned()),
        'D' => also.push("deleted".to_owned()),
        'R' => also.push(format!("was {}", d.from.as_deref().and_then(|x| x.rsplit('/').next()).unwrap_or("elsewhere"))),
        _ => {}
    }
    if d.staged == Some(true) {
        also.push(if d.unstaged == Some(true) { "partly staged" } else { "staged" }.to_owned());
    }
    let (path, path2, key) = (d.path.clone(), d.path.clone(), format!("file-more-{i}"));
    let at = key.clone();
    let ink = if read { l.t.mut_ } else { l.t.ink };
    let names = row()
        .grow(1.0)
        .min_w(0.0)
        .gap(8.0)
        .center_y()
        .child(text(name.to_owned()).font(theme::row_b()).color(ink).truncate().shrink())
        .children(
            (!dir.is_empty())
                .then(|| text(dir.to_owned()).font(theme::small()).color(l.t.mut_).truncate_head().shrink_by(400.0).min_w(0.0)),
        )
        .children((!also.is_empty()).then(|| text(also.join(", ")).font(theme::small()).color(l.t.mut_).nowrap()));
    let tick = el()
        .size(16.0, 16.0)
        .radius(theme::round(8.0))
        .center()
        .border(1.4, if read { l.t.fin } else { l.t.mut_.alpha(0.6) })
        .children(read.then(|| ic(&icons::CHECK, 12.0, l.t.fin)));
    row()
        .role("button")
        .label(d.path.clone())
        .focusable(true)
        .hover_group()
        .w_full()
        .h(HEAD_H)
        .px(SIDE)
        .gap(8.0)
        .center_y()
        .hover_fill(l.t.hov)
        .child(ic(&icons::CHEV, 14.0, l.t.mut_).rotate(if open { std::f32::consts::FRAC_PI_2 } else { 0.0 }))
        .child(names)
        .children(
            (found > 0).then(|| text(count(i64::try_from(found).unwrap_or(0), "finding")).font(theme::small_b()).color(l.t.bad).nowrap()),
        )
        .child(
            el().key("read")
                .role("checkbox")
                .label(if read { "Read" } else { "Mark as read" })
                .help(if read { "Read. It opens again when it changes" } else { "Mark as read" })
                .focusable(true)
                .size(l.tall(28.0), l.tall(28.0))
                .center()
                .group_opacity(if read { 1.0 } else { l.kept() }, 1.0)
                .child(tick)
                .on_press(move |s: &mut App| s.view_file(i)),
        )
        .child(
            icon_button(&key, &icons::MORE, "More for this file", l)
                .size(l.tall(28.0), l.tall(28.0))
                .group_opacity(l.kept(), 1.0)
                .on_press(move |s: &mut App, tx: &mut rune::Tx| s.file_menu(&path, at.as_str(), tx)),
        )
        // last, so they line up with the panel's edge and with each other
        .children((d.add + d.del > 0).then(|| sums(d.add, d.del, l)).into_iter().flatten())
        .on_press(move |s: &mut App| s.fold_file(i))
        .on_secondary_press(move |s: &mut App, at: rune::PointerPress, tx: &mut rune::Tx| s.file_menu(&path2, at, tx))
}

/// The lines a diff leaves out.
fn same(x: &wisp_git_api::Row) -> String {
    let n = i64::from(x.count.unwrap_or(0));
    if n > 0 { format!("{} the same", count(n, "line")) } else { String::new() }
}

/// The lines left out before a run of changed ones, and what can be done with it while the pointer's on it.
fn hunk_head(f: &File, i: usize, l: &Look) -> El {
    let Some(h) = f.hunks.get(i) else { return el() };
    let mut r = row()
        .hover_group()
        .w_full()
        .h(28.0)
        .pl(SIDE + NUM_W + 16.0)
        .pr(12.0)
        .gap(2.0)
        .center_y()
        .child(text(f.d.rows[..h.from].last().map_or_else(String::new, same)).font(theme::small()).color(l.t.mut_).grow(1.0));
    if !f.seen && f.dirty() && f.d.more == 0 {
        let (path, back) = (f.d.path.clone(), h.staged && !h.unstaged);
        if h.staged || h.unstaged {
            r = r.child(
                act(&format!("stage-{i}"), if back { "Unstage" } else { "Stage" }, l)
                    .group_opacity(l.kept(), 1.0)
                    .on_press(move |s: &mut App| s.stage_file(&path, Some(i), back)),
            );
        }
    }
    if !f.seen && matches!(f.d.status, 'M' | 'R') && f.d.more == 0 && !f.d.masked {
        let path = f.d.path.clone();
        r = r.child(
            act(&format!("revert-{i}"), "Put back", l)
                .help("Puts these lines back as they were before the task")
                .group_opacity(l.kept(), 1.0)
                .on_press(move |s: &mut App| s.revert(&path, Some(i))),
        );
    }
    r
}

/// How code reads in both looks: the page's own ink, with colour kept quiet.
fn syntax(l: &Look) -> SyntaxTheme {
    SyntaxTheme::from_kit(&crate::kit(&l.t))
}

/// The words of a line of code in their colours.
#[must_use]
pub fn code(path: &str, words: &str, l: &Look) -> El {
    let lang = rune_kit::syntax::lang_for_path(path);
    let spans = lang.and_then(|x| Highlighter::builtin().shared_color_spans(Some(x), words, &syntax(l), 0));
    let e = match spans {
        Some(s) if !s.is_empty() => text(words.to_owned()).color_spans_shared(s),
        _ => text(words.to_owned()),
    };
    e.font(theme::CODE).color(l.t.ink)
}

/// What went on one side, what came on the other.
fn pair_row(f: &File, (a, b): (Option<usize>, Option<usize>), quiet: bool, l: &Look) -> El {
    let of = |r: Option<usize>| r.and_then(|r| f.d.rows.get(r));
    let same = a == b || quiet && matches!((of(a), of(b)), (Some(x), Some(y)) if crate::pairs::alike(x, y));
    let half = |key: &str, r: Option<usize>| {
        let h = row().key(key.to_owned()).grow(1.0).flex_basis(0.0).min_w(0.0);
        match r {
            Some(r) => h.child(code_row(f, r, same.then_some(' '), l)),
            None => h.fill(l.t.up),
        }
    };
    row().w_full().child(half("went", a)).child(el().w(1.0).fill(l.t.line)).child(half("came", b))
}

/// A line of code; `as_` is what it counts as, when that isn't what git says.
fn code_row(f: &File, r: usize, as_: Option<char>, l: &Look) -> El {
    let Some(x) = f.d.rows.get(r) else { return el() };
    let words = x.text().replace('\t', "    ");
    let old = x.op == '-';
    let at = if old { x.a } else { x.b };
    let shown = at.filter(|n| !crate::panel::unnumbered(i64::from(*n)));
    let mut e = diff_row(as_.unwrap_or(x.op), shown, code(&f.d.path, &words, l), l).key(format!("r{r}"));
    let Some(num) = at.map(i64::from) else { return e };
    let (path, quote) = (f.d.path.clone(), x.text().to_owned());
    let (p2, q2) = (path.clone(), quote.clone());
    if l.finger {
        // a mark on every line would be all you see: the line itself is what you press
        e = e.role("button").label(if crate::panel::unnumbered(num) {
            format!("Comment on: {quote}")
        } else {
            format!("Comment on line {num}: {quote}")
        });
        e = e.on_press(move |s: &mut App, tx: &mut rune::Tx| s.write_on(&path, (old, num), &quote, tx));
        return e
            .min_h(FINGER_H)
            .center_y()
            .on_secondary_press(move |s: &mut App, at: rune::PointerPress, tx: &mut rune::Tx| s.line_menu(&p2, (old, num), &q2, at, tx));
    }
    e = e
        .child(
            el().key("add")
                .role("button")
                .label(if crate::panel::unnumbered(num) { "Comment on this line".to_owned() } else { format!("Comment on line {num}") })
                .size(20.0, 20.0)
                .radius(theme::round(6.0))
                .center()
                .fill(l.t.ink)
                .group_opacity(0.0, 1.0)
                .absolute(SIDE - 14.0, 0.0)
                .child(ic(&icons::PLUS, 14.0, l.t.bg))
                .on_press(move |s: &mut App, tx: &mut rune::Tx| s.write_on(&path, (old, num), &quote, tx)),
        )
        .hover_group();
    e.on_secondary_press(move |s: &mut App, at: rune::PointerPress, tx: &mut rune::Tx| s.line_menu(&p2, (old, num), &q2, at, tx))
}

/// One line of a diff, here and in an answer: its number, what happened to it, its words.
#[must_use]
pub fn diff_row(op: char, num: Option<u32>, words: El, l: &Look) -> El {
    let (bg, sign) = match op {
        '+' => (Some(l.t.fin), l.t.fin),
        '-' => (Some(l.t.bad), l.t.bad),
        _ => (None, l.t.mut_),
    };
    let mut r = row().w_full().min_h(ROW_H).pr(SIDE);
    if let Some(c) = bg {
        r = r.fill(c.alpha(if l.t.dark { 0.13 } else { 0.1 }));
    }
    if num.is_some() {
        let n = num.unwrap_or(0).to_string();
        r = r.child(row().w(SIDE + NUM_W - 8.0).justify_end().child(text(n).font(theme::CODE).color(if bg.is_some() {
            sign
        } else {
            l.t.mut_
        })));
    }
    let mark = if op == '-' { "\u{2212}".to_owned() } else { op.to_string() };
    r.child(text(mark).font(theme::CODE).color(sign).w(if num.is_some() { 24.0 } else { SIDE + 20.0 }).pl(if num.is_some() {
        8.0
    } else {
        SIDE
    }))
    .child(words.wrap_anywhere().grow(1.0).min_w(0.0).selectable(true))
}

// ---- what was said on a line --------------------------------------------------------------------------------------------

/// A box under a line: where its words start, so the code above it and the words line up.
fn under(key: &str, l: &Look) -> El {
    col().key(key.to_owned()).grow(1.0).min_w(0.0).px(12.0).py(12.0).gap(6.0).radius(theme::round(8.0)).fill(l.t.up)
}

fn place(inner: El) -> El {
    row().w_full().pl(SIDE + NUM_W - 6.0).pr(SIDE).py(6.0).child(inner)
}

fn note(app: &Seen, k: usize, l: &Look) -> El {
    let Some(x) = app.panel.said.get(k) else { return el() };
    let mut said = under("note", l);
    for (i, (who, body)) in x.words.iter().enumerate() {
        let who = (!who.is_empty()).then(|| text(who.clone()).font(theme::row_b()).color(l.t.ink));
        said = said.child(col().key(format!("said-{i}")).w_full().gap(1.0).children(who).child(super::blocks::note("words", body, l)));
    }
    if x.by.is_empty() {
        return place(said);
    }
    let mut foot = row().w_full().gap(2.0).center_y().child(text(x.by.clone()).font(theme::small()).color(l.t.mut_).grow(1.0).truncate());
    if !x.finding.is_null() {
        let (a, b) = (x.finding.clone(), x.finding.clone());
        if app.standing().asks {
            foot = foot.child(act("fix", "Fix", l).on_press(move |s: &mut App, tx: &mut rune::Tx| s.fix_finding(&a, tx)));
        }
        foot = foot.child(act("dismiss", "Dismiss", l).mr(-8.0).on_press(move |s: &mut App| s.dismiss(&b)));
    }
    place(said.child(foot))
}

fn mine(app: &Seen, k: usize, l: &Look) -> El {
    let Some(c) = app.comments.get(app.id).and_then(|c| c.get(k)) else { return el() };
    let Some(line) = c.line else { return el() };
    let (file, quote) = (c.on.clone(), c.quote.clone());
    let edit = move |s: &mut App, tx: &mut rune::Tx| s.write_on(&file, line, &quote, tx);
    place(
        under("mine", l).hover_group().child(
            row()
                .w_full()
                .gap(8.0)
                .child(super::preview::number(u64::try_from(k + 1).unwrap_or(1)))
                .child(words("words", c.note.clone(), theme::row(), l.t.ink).grow(1.0).min_w(0.0))
                .child(act("edit", "Edit", l).my(-4.0).group_opacity(l.kept(), 1.0).on_press(edit))
                .child(
                    icon_button("drop", &icons::X, "Remove this comment", l)
                        .size(l.tall(28.0), l.tall(28.0))
                        .my(-4.0)
                        .group_opacity(l.kept(), 1.0)
                        .on_press(move |s: &mut App| s.drop_comment(k)),
                ),
        ),
    )
}

fn write(app: &Seen, l: &Look) -> El {
    let Some(w) = &app.panel.writing else { return el() };
    let ready = !w.text.text.trim().is_empty();
    let of = app.id.to_owned();
    place(
        under("write", l)
            .child(super::tall(
                "comment-in",
                200.0,
                text_input(&w.text, theme::row())
                    .key(format!("comment-{}", app.id))
                    .label("Your comment")
                    .placeholder("What should change here?", l.t.mut_)
                    .color(l.t.ink)
                    .w_full()
                    .wrap()
                    .min_h(40.0)
                    // its own task's, wherever you are: a box that isn't told it lost the keys asks for them back
                    .on_edit_opt(move |s: &mut App| s.panel_of(&of)?.writing.as_mut().map(|w| &mut w.text))
                    .on_submit(|s: &mut App, _: &mut rune::Tx| s.keep_comment()),
            ))
            // a phone has no room for it beside the buttons
            .children(l.phone.then(|| text("It goes with your next message").font(theme::small()).color(l.t.mut_)))
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .center_y()
                    .child(
                        text(if l.phone { "" } else { "It goes with your next message" })
                            .font(theme::small())
                            .color(l.t.mut_)
                            .grow(1.0)
                            .truncate(),
                    )
                    .child(button("comment-no", "Cancel", false, l).on_press(|s: &mut App| {
                        s.panel.writing = None;
                        s.relay();
                    }))
                    .child(button("comment-go", "Comment", ready, l).on_press(App::keep_comment)),
            ),
    )
}

// ---- the foot -------------------------------------------------------------------------------------------------------------

fn step_name(app: &Seen, x: Step) -> String {
    match x {
        Step::Commit => "Commit".to_owned(),
        Step::Open => "Open pull request".to_owned(),
        Step::Push => format!("Push to #{}", app.pull().map_or(0, |p| n(p, "number"))),
        Step::Merge => "Merge".to_owned(),
        Step::FixAll => {
            let by = app.reviewer();
            match app.facts(&by).left() {
                1 => "Fix it".to_owned(),
                n => format!("Fix all {n}"),
            }
        }
    }
}

fn bar(l: &Look) -> El {
    row().w_full().min_h(56.0).px(SIDE).py(8.0).gap(8.0).center_y().fill(l.t.bg)
}

fn foot(app: &Seen, id: &str, l: &Look) -> Option<El> {
    let inner = if let Some(m) = &app.panel.commit {
        let of = id.to_owned();
        let title = app.task(id).map_or("", |t| s(t, "title")).to_owned();
        let staged = app.panel.files.iter().flatten().filter(|f| f.d.staged == Some(true)).count();
        let what =
            if staged > 0 { format!("{} staged", count(i64::try_from(staged).unwrap_or(0), "file")) } else { "All of it".to_owned() };
        bar(l)
            .child(
                el().grow(1.0).min_w(0.0).px(12.0).py(8.0).radius(theme::round(8.0)).fill(l.t.up).child(
                    text_input(m, theme::row())
                        // each task's is its own: two may be on screen
                        .key(format!("commit-{id}"))
                        .label("Commit message")
                        .placeholder(title, l.t.mut_)
                        .color(l.t.ink)
                        .w_full()
                        .single_line()
                        .on_edit_opt(move |s: &mut App| s.panel_of(&of)?.commit.as_mut())
                        .on_submit(|s: &mut App, _: &mut rune::Tx| s.commit()),
                ),
            )
            .child(text(what).font(theme::small()).color(l.t.mut_).nowrap())
            .child(button("commit-no", "Cancel", false, l).on_press(|s: &mut App| s.panel.commit = None))
            .child(button("commit-go", "Commit", true, l).on_press(App::commit))
    } else if let Some(say) = app.task(id).and_then(crate::ship::shipping) {
        bar(l).child(text(say).font(theme::row()).color(l.t.mut_))
    } else {
        let by = app.reviewer();
        let facts = app.facts(&by);
        let (say, mut acts) = review::foot(&facts, app.standing())?;
        if facts.findings().is_empty() && facts.pr.is_some_and(|p| kept_fixing(app, p)) {
            acts.retain(|a| *a != Step::FixAll);
        }
        // the buttons beside it say the rest
        let short = [" not committed", " with no pull request", " not pushed"].iter().find_map(|x| say.strip_suffix(x));
        let say = short.filter(|_| l.phone).map_or(say.clone(), str::to_owned);
        let mut b = bar(l).child(text(say).font(theme::row()).color(l.t.mut_).grow(1.0).truncate());
        let last = acts.len().saturating_sub(1);
        for (i, a) in acts.into_iter().enumerate() {
            let busy = (a == Step::FixAll && app.panel.asking == "all") || (a == Step::Commit && app.panel.asking == "commit");
            let name = if busy { "One moment".to_owned() } else { step_name(app, a) };
            b = b.child(
                button(&format!("step-{i}"), &name, i == last, l).on_press(move |s: &mut App, tx: &mut rune::Tx| s.next_step(a, tx)),
            );
        }
        b
    };
    Some(col().key("review-foot").w_full().child(el().w_full().h(1.0).fill(l.t.line)).child(inner))
}

/// Kept for the answers' own diffs: a line with no number.
#[must_use]
pub fn plain_row(op: char, path: &str, words: &str, l: &Look) -> El {
    diff_row(op, None, code(path, &words.replace('\t', "    "), l), l)
}

#[cfg(test)]
mod tests {
    use super::stands;
    use serde_json::json;

    #[test]
    fn several_pull_requests_say_what_they_come_to() {
        let pr = |state: &str, fail: i64| json!({ "number": 1, "state": state, "checks": { "pass": 1, "fail": fail, "pending": 0 } });
        let says = |all: &[serde_json::Value]| stands(all);
        assert_eq!(says(&[pr("MERGED", 0), pr("MERGED", 0)]), ("all merged".to_owned(), false));
        assert_eq!(says(&[pr("OPEN", 0), pr("MERGED", 0), pr("MERGED", 0)]), ("1 open, 2 merged".to_owned(), false));
        assert_eq!(says(&[pr("OPEN", 2), pr("OPEN", 0), pr("CLOSED", 0)]), ("1 to fix, 1 open, 1 closed".to_owned(), true));
    }
}
