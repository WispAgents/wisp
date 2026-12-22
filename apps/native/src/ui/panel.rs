//! The panel beside a task, as it's drawn: a tab bar, then the changed files, or the pull requests and their checks.

use rune::{Cursor, El, col, el, row, text, text_input};
use serde_json::Value;
use wisp_view::model::s;

use super::{Look, button, ic, icon_button};
use crate::icons;
use crate::panel::{At, Item, Stand, Tab, pr_item, run_item, ship_items};
use crate::state::App;
use crate::theme;

const ROW_H: f32 = 20.0;
const HEAD_H: f32 = 40.0;
/// Narrower than this, neither the conversation nor the panel can be read.
const LEAST: f32 = 340.0;

pub fn width(app: &App, room: f32) -> f32 {
    let most = (room - 360.0).max(LEAST);
    app.panel
        .w
        .unwrap_or(if app.panel.tab == Some(Tab::Preview) { (room * 0.58).min(1100.0) } else { (room * 0.46).min(680.0) })
        .clamp(LEAST, most)
}

pub fn view(app: &App, id: &str, room: f32, l: &Look) -> El {
    let w = width(app, room);
    let tab = app.panel.tab.unwrap_or(Tab::Changes);
    let one = |k: &'static str, name: &'static str, t: Tab| {
        let on = t == tab;
        text(name)
            .key(k)
            .role("tab")
            .focusable(true)
            .font(if on { theme::ROW_B } else { theme::ROW })
            .color(if on { l.t.ink } else { l.t.mut_ })
            .on_press(move |s: &mut App| s.show(Some(t)))
    };
    let mut bar = row().key("tabs").w_full().h(52.0).pl(20.0).pr(12.0 + l.trail).gap(18.0).center_y();
    bar = bar.child(one("tab-changes", "Changes", Tab::Changes));
    if app.task(id).is_some_and(|t| !ship_items(t).is_empty() || t.get("toShip").is_some_and(Value::is_object)) {
        bar = bar.child(one("tab-ship", "Pull request", Tab::Ship));
    }
    if !l.phone {
        bar = bar.child(one("tab-preview", "Preview", Tab::Preview));
        bar = bar.child(one("tab-shell", "Shell", Tab::Shell).on_press(|s: &mut App, tx: &mut rune::Tx| {
            s.show(Some(Tab::Shell));
            tx.focus_when_shown("screen", false);
        }));
    }
    if app.beside.is_some() {
        bar = bar.child(one("tab-side", "Side", Tab::Side));
    }
    bar = bar.child(el().grow(1.0)).child(icon_button("panel-close", &icons::X, "Close the panel", l).on_press(|s: &mut App| s.show(None)));
    let body = match tab {
        Tab::Changes => changes(app, l),
        Tab::Ship => ship(app, id, l),
        Tab::Preview => super::preview::view(app, l),
        Tab::Shell => super::shell::view(app, id, l),
        Tab::Side => super::task::beside(app, l),
    };
    let grip = el().key("grip").w(9.0).h_full().absolute(-4.0, 0.0).cursor(Cursor::ResizeColumn).on_drag(
        move |s: &mut App, d: &mut rune::Drag, _: &mut rune::Tx| {
            if d.phase == rune::Phase::Down {
                d.data = w;
            }
            s.panel.w = Some(d.data - d.dx);
        },
    );
    row()
        .key("panel")
        .w(w)
        .h_full()
        .shrink_by(0.0)
        .child(el().w(1.0).h_full().fill(l.t.line))
        .child(col().grow(1.0).min_w(0.0).h_full().child(bar).child(body))
        .child(grip)
}

fn say(words: &str, l: &Look) -> El {
    col().w_full().px(20.0).py(12.0).child(super::words("say", words.to_owned(), theme::ROW, l.t.mut_))
}

fn changes(app: &App, l: &Look) -> El {
    let p = &app.panel;
    let Some(files) = &p.files else { return say("Reading the files", l) };
    if files.is_empty() {
        return say(if p.none.is_empty() { "Nothing has changed." } else { &p.none }, l);
    }
    let look = *l;
    col().key("files").grow(1.0).min_h(0.0).w_full().scroll(rune::ScrollSpec::default()).child(
        col()
            .w_full()
            .pb(24.0)
            .growth(rune::GrowthSpec::default())
            .virtual_rows(p.at.len(), ROW_H, at_key, move |s: &App, i| line(s, i, &look)),
    )
}

fn at_key(s: &App, i: usize) -> std::borrow::Cow<'_, str> {
    let path = |f: usize| s.panel.files.iter().flatten().nth(f).map_or("", |f| f.path.as_str());
    match s.panel.at.get(i) {
        Some(At::Head(f)) => format!("h:{}", path(*f)).into(),
        Some(At::Row(f, r)) => format!("r{r}:{}", path(*f)).into(),
        Some(At::Say(f)) => format!("s:{}", path(*f)).into(),
        _ => format!("g{i}").into(),
    }
}

fn line(app: &App, i: usize, l: &Look) -> El {
    let Some(at) = app.panel.at.get(i) else { return el() };
    let files = app.panel.files.as_deref().unwrap_or_default();
    match *at {
        At::Gap => el().h(14.0),
        At::Head(f) => files.get(f).map_or_else(el, |x| {
            let open = app.panel.open.contains(&x.path);
            row()
                .role("button")
                .label(x.path.clone())
                .focusable(true)
                .w_full()
                .h(HEAD_H)
                .px(20.0)
                .gap(9.0)
                .center_y()
                .hover_fill(l.t.hov)
                .child(ic(&icons::CHEV, 13.0, l.t.mut_).rotate(if open { std::f32::consts::FRAC_PI_2 } else { 0.0 }))
                // the end of a path says which file it is
                .child(text(x.path.clone()).font(theme::CODE).color(l.t.ink).grow(1.0).truncate_head())
                .child(text(format!("+{}", x.add)).font(theme::CODE).color(l.t.fin))
                .child(text(format!("\u{2212}{}", x.del)).font(theme::CODE).color(l.t.bad))
                .on_press(move |s: &mut App| s.fold_file(f))
                .on_secondary_press({
                    let path = x.path.clone();
                    move |s: &mut App, at: rune::PointerPress, tx: &mut rune::Tx| s.file_menu(&path, at, tx)
                })
        }),
        At::Say(f) => files.get(f).map_or_else(el, |x| {
            let words = if x.held {
                "Reading it".to_owned()
            } else if x.more > 0 {
                format!("{} more lines, too long to show here", x.more)
            } else {
                x.note.to_owned()
            };
            row().h(28.0).px(20.0).center_y().child(text(words).font(theme::SMALL).color(l.t.mut_))
        }),
        At::Row(f, r) => files.get(f).and_then(|x| x.rows.get(r)).map_or_else(el, |x| {
            let (path, line) = (files[f].path.clone(), x.text.clone());
            diff_line(x.op, &x.text, l)
                .on_secondary_press(move |s: &mut App, at: rune::PointerPress, tx: &mut rune::Tx| s.line_menu(&path, &line, at, tx))
        }),
    }
}

/// One line of a diff, here and in an answer.
#[must_use]
pub fn diff_line(op: char, words: &str, l: &Look) -> El {
    let (bg, fg) = match op {
        '+' => (Some(l.t.fin.alpha(0.13)), l.t.ink),
        '-' => (Some(l.t.bad.alpha(0.13)), l.t.ink),
        _ => (None, l.t.mut_),
    };
    let sign = if op == '…' { ' ' } else { op };
    let mut r = row().w_full().h(ROW_H).px(20.0).gap(10.0).center_y();
    if let Some(bg) = bg {
        r = r.fill(bg);
    }
    r.child(text(sign.to_string()).font(theme::CODE).color(fg).w(8.0))
        .child(text(words.to_owned()).font(theme::CODE).color(fg).grow(1.0).nowrap().clip_x().selectable(true))
}

#[must_use]
pub fn stand_mark(st: Stand, l: &Look) -> El {
    match st {
        Stand::Conflict | Stand::Failed => ic(&icons::X, 15.0, l.t.bad),
        Stand::Running => super::ring(13.0, l),
        Stand::Ready => ic(&icons::CHECK, 15.0, l.t.fin),
        Stand::Open => el().size(13.0, 13.0).radius(6.5).border(1.6, l.t.mut_),
        Stand::Ran | Stand::Merged | Stand::Closed => ic(&icons::CHECK, 15.0, l.t.mut_),
    }
}

fn ship(app: &App, id: &str, l: &Look) -> El {
    let t = app.task(id);
    let mut c = col().w_full().px(20.0).pb(24.0);
    let mut some = false;
    for p in app.panel.prs.iter().flatten() {
        some = true;
        c = c.child(pull(p, l));
    }
    let runs: Vec<&Value> = t.and_then(|t| t.get("runs")).and_then(Value::as_array).into_iter().flatten().collect();
    if !runs.is_empty() {
        some = true;
        let mut b = col().key("runs").w_full().mt(18.0).child(text("Runs").font(theme::STRONG).color(l.t.ink)).gap(2.0);
        for (i, u) in runs.iter().enumerate() {
            b = b.child(check(i, &run_item(u), "", l));
        }
        c = c.child(b);
    }
    if let Some(d) = app.panel.draft.as_ref().filter(|_| !some) {
        return col().grow(1.0).min_h(0.0).w_full().key("draft").scroll(rune::ScrollSpec::default()).child(
            col()
                .w_full()
                .px(20.0)
                .pb(24.0)
                .gap(12.0)
                .child(text(format!("{} into {}", d.branch, d.base)).font(theme::SMALL).color(l.t.mut_).truncate())
                .child(
                    field("pr-title", "Title", l).child(
                        text_input(&d.title, theme::BODY)
                            .key("pr-title-in")
                            .label("Title")
                            .color(l.t.ink)
                            .w_full()
                            .on_edit_opt(|s: &mut App| s.panel.draft.as_mut().map(|d| &mut d.title))
                            .on_submit(|s: &mut App, _: &mut rune::Tx| s.open_pr()),
                    ),
                )
                .child(
                    field("pr-body", "What it says", l).child(
                        text_input(&d.body, theme::ROW)
                            .key("pr-body-in")
                            .label("What it says")
                            .color(l.t.ink)
                            .w_full()
                            .wrap()
                            .min_h(160.0)
                            .max_h(420.0)
                            .on_edit_opt(|s: &mut App| s.panel.draft.as_mut().map(|d| &mut d.body)),
                    ),
                )
                .child(row().child(
                    button("pr-open", if app.panel.busy { "Opening" } else { "Open pull request" }, true, l).on_press(App::open_pr),
                )),
        );
    }
    if !some {
        return say(if app.panel.none.is_empty() { "Asking GitHub" } else { &app.panel.none }, l);
    }
    col().key("prs").grow(1.0).min_h(0.0).w_full().scroll(rune::ScrollSpec::default()).child(c)
}

fn field(key: &'static str, name: &str, l: &Look) -> El {
    col()
        .key(key)
        .w_full()
        .gap(6.0)
        .px(14.0)
        .py(10.0)
        .radius(10.0)
        .fill(l.t.up)
        .child(text(name.to_owned()).font(theme::SMALL).color(l.t.mut_))
}

fn check(i: usize, it: &Item, time: &str, l: &Look) -> El {
    let url = it.url.clone();
    row()
        .key(format!("check-{i}"))
        .role("link")
        .label(it.words.clone())
        .focusable(true)
        .w_full()
        .min_h(32.0)
        .gap(11.0)
        .center_y()
        .child(el().size(16.0, 16.0).center().child(stand_mark(it.stand, l)))
        .child(text(it.words.clone()).font(theme::ROW).color(l.t.ink).grow(1.0).truncate())
        .child(text(time.to_owned()).font(theme::SMALL).color(l.t.mut_))
        .on_press(move |_: &mut App, tx: &mut rune::Tx| {
            let _ = tx.open_url(&url);
        })
}

fn pull(p: &Value, l: &Look) -> El {
    let it = pr_item(p);
    let url = it.url.clone();
    let mut c = col()
        .key(format!("pr-{}", it.number))
        .w_full()
        .pt(8.0)
        .pb(16.0)
        .gap(3.0)
        .child(
            text(format!("#{} {}", it.number, s(p, "title")))
                .key("pr-name")
                .role("link")
                .focusable(true)
                .font(theme::STRONG)
                .color(l.t.ink)
                .wrap()
                .w_full()
                .on_press(move |_: &mut App, tx: &mut rune::Tx| {
                    let _ = tx.open_url(&url);
                }),
        )
        .child(text(format!("{}, {}", s(p, "repo"), it.words.to_lowercase())).font(theme::ROW).color(l.t.mut_).truncate());
    let mut list = col().w_full().mt(10.0);
    let checks: Vec<&Value> = p.get("checkList").and_then(Value::as_array).into_iter().flatten().collect();
    // what failed is what you came for
    let order = |c: &&&Value| match s(c, "state") {
        "fail" => 0,
        "pending" | "running" => 1,
        _ => 2,
    };
    let mut sorted: Vec<&&Value> = checks.iter().collect();
    sorted.sort_by_key(order);
    for (i, c) in sorted.iter().enumerate() {
        let stand = match s(c, "state") {
            "fail" => Stand::Failed,
            "pending" | "running" => Stand::Running,
            "pass" => Stand::Ready,
            _ => Stand::Ran,
        };
        let ms = c.get("ms").and_then(Value::as_i64).unwrap_or(0);
        let time = if stand == Stand::Running { "running".to_owned() } else { wisp_runtime_api::feed_words::duration(ms) };
        list = list.child(check(i, &Item { number: 0, stand, words: s(c, "name").to_owned(), url: s(c, "url").to_owned() }, &time, l));
    }
    c = c.child(list);
    let notes = p
        .get("threads")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .chain(p.get("notes").and_then(Value::as_array).into_iter().flatten());
    for (i, x) in notes.take(20).enumerate() {
        let first = x.pointer("/comments/0").unwrap_or(x);
        let (who, body) = (s(first, "author"), s(first, "body"));
        if !body.is_empty() {
            c = c.child(
                col()
                    .key(format!("note-{i}"))
                    .w_full()
                    .mt(12.0)
                    .gap(2.0)
                    .child(text(who.to_owned()).font(theme::ROW_B).color(l.t.ink))
                    .child(text(body.to_owned()).font(theme::ROW).color(l.t.mut_).wrap().w_full().max_lines(8).selectable(true)),
            );
        }
    }
    c
}
