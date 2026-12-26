//! Settings, Past sessions: what other agents did on this computer, by project, to go on with here.

use rune::{El, col, el, row, text, text_input};

use super::desk::{act, few, quiet};
use super::leaves::tick;
use super::{Look, ago, button, ic, words};
use crate::icons;
use crate::olds::{GONE, Old, name};
use crate::state::App;
use crate::theme;

const FIND: &str = "olds";

/// Every agent there's a session of, the most used first.
fn agents(app: &App) -> Vec<(String, usize)> {
    let mut out: Vec<(String, usize)> = Vec::new();
    for o in app.olds.every() {
        match out.iter_mut().find(|x| x.0 == o.agent) {
            Some(x) => x.1 += 1,
            None => out.push((o.agent.clone(), 1)),
        }
    }
    out.sort_by_key(|x| std::cmp::Reverse(x.1));
    out
}

/// What Home says there is; None when there's nothing to bring in.
#[must_use]
pub fn tip(app: &App) -> Option<String> {
    let n = app.olds.every().filter(|o| !o.here).count();
    let from: Vec<String> = agents(app).into_iter().map(|a| app.named(&a.0, "").0).collect();
    let whose = match from.as_slice() {
        [] => return None,
        [a] => a.clone(),
        [a, b] => format!("{a} and {b}"),
        [a, rest @ ..] => format!("{a} and {} others", rest.len()),
    };
    match n {
        0 => None,
        1 => Some(format!("1 from {whose} is on {}", place(app))),
        n => Some(format!("{n} from {whose} are on {}", place(app))),
    }
}

fn place(app: &App) -> &'static str {
    if app.is_local() { "this computer" } else { "the computer wisp runs on" }
}

pub fn view(app: &App, l: &Look) -> Vec<El> {
    let says = format!("What you did with other agents on {}. Bring one in to go on with it here.", place(app));
    let mut out = vec![words("sub", says, theme::body(), l.t.mut_)];
    if app.olds.list.is_none() {
        let say = app.unread("olds").unwrap_or_default();
        out.push(super::desk::unread(app, "olds", &say, l).mt(16.0));
        return out;
    }
    if app.olds.every().next().is_none() {
        out.push(quiet("There are none.", l).mt(16.0));
        return out;
    }
    let q = app.typing.get(FIND).map_or("", |e| e.text.as_str());
    out.push(tools(app, l));
    let found = app.olds.by_project(q);
    if found.is_empty() {
        out.push(quiet("No session by those words", l));
        return out;
    }
    let narrowed = !q.trim().is_empty() || !app.olds.agent.is_empty();
    let rows = found.into_iter().map(|(root, list)| project(app, root, &list, narrowed, l)).collect();
    out.extend(few(app, "olds", rows, 20, l));
    out
}

fn tools(app: &App, l: &Look) -> El {
    let none = rune::TextEdit::new("");
    let field = row()
        .key("olds-search")
        .grow(1.0)
        .min_w(0.0)
        .h(l.tall(32.0))
        .px(12.0)
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .fill(l.t.up)
        .child(ic(&icons::SEARCH, 16.0, l.t.mut_))
        .child(
            text_input(app.typing.get(FIND).unwrap_or(&none), theme::row())
                .single_line()
                .key("olds-q")
                .py(2.0)
                .label("Search sessions")
                .placeholder("Search sessions", l.t.mut_)
                .color(l.t.ink)
                .grow(1.0)
                .min_w(0.0)
                .on_edit(|s: &mut App| s.typing.entry(FIND.to_owned()).or_insert_with(|| rune::TextEdit::new(""))),
        );
    let mut r = row().w_full().mt(16.0).mb(8.0).gap(8.0).center_y().child(field);
    let who = agents(app);
    if who.len() > 1 {
        let list = std::iter::once((String::new(), "All agents".to_owned())).chain(who.into_iter().map(|a| {
            let called = app.named(&a.0, "").0;
            (a.0, called)
        }));
        r = r.child(
            super::settings::chooses("olds-agent", list.collect(), &app.olds.agent, l, |s: &mut App, v| v.clone_into(&mut s.olds.agent))
                .shrink_by(0.0),
        );
    }
    r
}

/// Ticked, not, or some of them.
fn mark(on: usize, all: usize, l: &Look) -> El {
    if on == 0 || on == all {
        return tick(on > 0, l);
    }
    el().size(16.0, 16.0).center().radius(5.0).fill(l.t.ink).child(el().w(8.0).h(1.6).radius(1.0).fill(l.t.bg))
}

fn project(app: &App, root: &str, list: &[&Old], found: bool, l: &Look) -> El {
    let ids: Vec<String> = list.iter().filter(|o| !o.here).map(|o| o.id.clone()).collect();
    let on = list.iter().filter(|o| app.olds.ticked(o)).count();
    let open = found || app.olds.open.contains(root);
    let count = match (ids.len(), on) {
        (0, _) => "All in wisp".to_owned(),
        (n, 0) => n.to_string(),
        (n, k) => format!("{k} of {n}"),
    };
    let mut names = row().grow(1.0).min_w(0.0).gap(8.0).center_y().child(
        text(name(root).to_owned()).font(theme::row_b()).color(l.t.ink).truncate().shrink_by(if l.phone { 1.0 } else { 0.0 }).min_w(0.0),
    );
    if !l.phone && root != GONE {
        names = names.child(text(crate::compose::tilde(root)).font(theme::small()).color(l.t.mut_).truncate().shrink().min_w(0.0));
    }
    let chev = ic(&icons::CHEV, 12.0, l.t.mut_).rotate(if open { std::f32::consts::FRAC_PI_2 } else { 0.0 });
    let folds = root.to_owned();
    let head = row()
        .key("head")
        .role("button")
        .label(format!("{}, {count}. {}", name(root), if open { "Fold" } else { "Unfold" }))
        .focusable(true)
        .grow(1.0)
        .min_w(0.0)
        .h_full()
        .gap(8.0)
        .center_y()
        .child(names)
        .child(text(count).font(theme::small()).color(l.t.mut_).nowrap())
        .child(chev)
        .on_press(move |s: &mut App| {
            if !s.olds.open.remove(&folds) {
                s.olds.open.insert(folds.clone());
            }
        });
    let mut r = row().h(l.tall(40.0)).px(12.0).mx(-12.0).radius(theme::round(8.0)).hover_fill(l.t.up).center_y();
    r = if ids.is_empty() {
        r.child(el().w(28.0).shrink_by(0.0))
    } else {
        let some = on > 0;
        r.child(
            row()
                .key("tick")
                .role("checkbox")
                .checked(some)
                .label(format!("All of {}", name(root)))
                .focusable(true)
                .h_full()
                .pr(12.0)
                .center_y()
                .shrink_by(0.0)
                .child(mark(on, ids.len(), l))
                .on_press(move |s: &mut App| s.turn_olds(&ids)),
        )
    };
    let mut c = col().key(format!("old-{root}")).w_full().child(r.child(head));
    if open {
        let rows = list.iter().map(|o| session(app, o, l)).collect();
        let rows = col().grow(1.0).min_w(0.0).children(few(app, &format!("old-{root}"), rows, 6, l));
        // under the project's name, past its tick
        c = c.child(row().w_full().pb(8.0).gap(12.0).child(el().size(16.0, 16.0).shrink_by(0.0)).child(rows));
    }
    c
}

fn session(app: &App, o: &Old, l: &Look) -> El {
    let on = app.olds.ticked(o);
    let logo = crate::logos::of(&o.agent, &l.t).unwrap_or((&icons::CREW, l.t.mut_));
    let title = if o.title.is_empty() { "Untitled".to_owned() } else { o.title.clone() };
    let when = if o.here { "In wisp".to_owned() } else { ago(o.at) };
    let whose = app.named(&o.agent, "").0;
    let r = row()
        .key(format!("s-{}", o.id))
        .h(l.tall(32.0))
        .px(12.0)
        .mx(-12.0)
        .gap(12.0)
        .center_y()
        .radius(theme::round(8.0))
        .child(if o.here { el().size(16.0, 16.0) } else { tick(on, l) })
        .child(ic(logo.0, 16.0, logo.1).shrink_by(0.0))
        .child(text(title.clone()).font(theme::row()).color(if o.here { l.t.mut_ } else { l.t.ink }).truncate().grow(1.0).min_w(0.0))
        .child(text(when.clone()).font(theme::small()).color(l.t.mut_).nowrap());
    let label = format!("{title}. {whose}, {when}");
    if o.here {
        return r.label(label);
    }
    let id = o.id.clone();
    r.role("checkbox").checked(on).label(label).focusable(true).hover_fill(l.t.up).on_press(move |s: &mut App| s.olds.turn(&id))
}

/// Under the list, always in sight: how many are ticked and what brings them in, then how far along it is.
pub fn foot(app: &App, l: &Look) -> Option<El> {
    let n = app.olds.every().filter(|o| app.olds.ticked(o)).count();
    let inner = if let Some(c) = &app.olds.coming {
        #[allow(clippy::cast_precision_loss)] // a few thousand
        let part = c.done as f32 / c.all.max(1) as f32;
        let says = format!("{} of {} are in. You can go on working meanwhile.", c.done, c.all);
        col().w_full().gap(8.0).child(words("coming", says, theme::small(), l.t.mut_)).child(far(part, l))
    } else if n > 0 {
        let none = act("olds-none", "Untick all", l).on_press(|s: &mut App| {
            s.olds.recent = false;
            s.olds.turned.clear();
        });
        row()
            .w_full()
            .gap(8.0)
            .center_y()
            .child(if l.phone {
                el().grow(1.0)
            } else {
                words("stay", "They stay where they are too.", theme::small(), l.t.mut_).grow(1.0).min_w(0.0)
            })
            .child(none.shrink_by(0.0))
            .child(button("olds-go", &format!("Bring in {n}"), true, l).shrink_by(0.0).on_press(App::bring_olds))
    } else if app.olds.said.is_empty() {
        return None;
    } else {
        words("said", app.olds.said.clone(), theme::small(), l.t.mut_)
    };
    Some(inner)
}

fn far(p: f32, l: &Look) -> El {
    el().w_full().h(3.0).radius(1.5).fill(l.t.line).child(el().w_frac(p).h(3.0).radius(1.5).fill(l.t.ink))
}
