//! The Resources tab: what a task takes of its agent's context and of the computer, what it has running, and what it ran.

use rune::{El, col, row, text};
use serde_json::Value;

use super::desk::{act, line, meter, quiet};
use super::parts::note;
use super::trees::size;
use super::{Look, button, used, words};
use crate::ends::pct;
use crate::state::App;
use crate::theme;
use crate::uses::{Proc, Ran, Uses, took};

/// The commands shown before you ask for them all.
const FEW: usize = 6;

pub(super) fn head(name: &str, right: Option<El>, l: &Look) -> El {
    row()
        .key(format!("h-{name}"))
        .w_full()
        .min_h(32.0)
        .mt(20.0)
        .center_y()
        .child(text(name.to_owned()).font(theme::small_b()).color(l.t.mut_).grow(1.0))
        .children(right)
}

/// One of the four at the top: its name, how much, and what that is of.
fn gauge(name: &'static str, has: String, of: String, part: f64, l: &Look) -> El {
    #[expect(clippy::cast_possible_truncation, reason = "a bar's width")]
    let p = part as f32;
    col()
        .key(name)
        .grow(1.0)
        .flex_basis(0.0)
        .min_w(150.0)
        .gap(4.0)
        .child(text(name).font(theme::row()).color(l.t.mut_))
        .child(text(has).font(theme::head()).color(l.t.ink).nowrap())
        .child(meter(p, l))
        .child(text(of).font(theme::small()).color(l.t.mut_).truncate())
}

fn part(a: f64, of: f64) -> f64 {
    if of > 0.0 { (a / of).clamp(0.0, 1.0) } else { 0.0 }
}

fn gauges(app: &App, t: &Value, u: Option<&Uses>, l: &Look) -> El {
    let mut all = Vec::new();
    if let Some((has, of, p)) = used::share(t) {
        all.push(gauge("Context", used::much(has), format!("of {} tokens", used::much(of)), p, l));
    }
    if let Some(u) = u {
        let live = !u.on.is_empty() || !u.left.is_empty() || u.count > 0;
        if live {
            all.push(gauge("Processor", pct(u.processor()), format!("of {:.0} cores", u.cores), u.processor(), l));
            all.push(gauge("Memory", size(u.memory), format!("of {}", size(u.all_memory)), part(u.memory, u.all_memory), l));
        }
        if let Some((b, f)) = app.uses.place().and_then(|f| Some((f.bytes?, f))) {
            let whose = if f.own { "its folder" } else { "the project's folder" };
            all.push(gauge("Disk", size(b), whose.to_owned(), part(b, u.all_disk), l));
        }
    }
    // two by two, so a third never stands alone at another width
    let mut c = col().key("gauges").w_full().gap(20.0);
    let mut it = all.into_iter().peekable();
    while it.peek().is_some() {
        let mut r = row().w_full().gap(24.0).child(it.next().unwrap_or_else(rune::el));
        r = r.child(it.next().unwrap_or_else(|| rune::el().grow(1.0).flex_basis(0.0).min_w(150.0)));
        c = c.child(r);
    }
    c
}

/// The program's own name: its path and arguments go under it.
fn name(command: &str) -> &str {
    let first = command.split(' ').next().unwrap_or(command);
    first.rsplit('/').next().filter(|x| !x.is_empty()).unwrap_or(command)
}

fn proc(p: &Proc, l: &Look) -> El {
    let pid = p.pid;
    let title = if p.agent { "The agent" } else { name(&p.command) };
    let under = format!("{} memory, {:.0}% of a core, {}", size(p.memory), p.cpu, App::since(p.since));
    let mut right = Vec::new();
    if !p.agent {
        right.push(button("stop", "Stop", false, l).on_press(move |s: &mut App| s.stop_procs(&[pid])));
    }
    line(&format!("p{pid}"), None, title, &under, right, l).help(p.command.clone())
}

fn ran_row(r: &Ran, l: &Look) -> El {
    let end = match (r.running, r.took) {
        (true, _) => "running".to_owned(),
        (_, Some(ms)) => took(ms),
        _ => String::new(),
    };
    let first = r.command.lines().next().unwrap_or_default().to_owned();
    let mut c = col().grow(1.0).min_w(0.0);
    if !r.what.is_empty() {
        c = c.child(text(r.what.clone()).font(theme::row()).color(l.t.ink).truncate());
    }
    let ink = if r.what.is_empty() { l.t.ink } else { l.t.mut_ };
    c = c.child(text(first).font(theme::CODE).color(ink).truncate());
    row()
        .key(format!("ran-{}", r.key))
        .w_full()
        .min_h(36.0)
        .py(4.0)
        .gap(12.0)
        .center_y()
        .child(c)
        .child(note(&end, l).shrink_by(0.0))
        .help(r.command.clone())
}

fn running(u: &Uses, l: &Look) -> Vec<El> {
    let mut out = Vec::new();
    if !u.on.is_empty() {
        out.push(head("Running now", None, l));
        out.extend(u.on.iter().map(|p| proc(p, l)));
        if u.count > u.on.len() {
            out.push(quiet(&format!("And {} smaller ones", u.count - u.on.len()), l));
        }
    }
    if !u.left.is_empty() {
        let pids: Vec<i64> = u.left.iter().map(|p| p.pid).collect();
        let all = (pids.len() > 1).then(|| act("stop-left", "Stop all", l).on_press(move |s: &mut App| s.stop_procs(&pids)));
        out.push(head("Left running after it finished", all, l));
        out.extend(u.left.iter().map(|p| proc(p, l)));
    }
    out
}

fn folder(app: &App, u: &Uses, l: &Look) -> Option<El> {
    let f = app.uses.place()?;
    if f.build <= 0.0 {
        return None;
    }
    let says = if !f.own {
        "In the project's folder, shared by all that works in it"
    } else if u.busy {
        "It can go once the task is finished"
    } else {
        "The next build makes it again"
    };
    let right = if app.uses.clearing {
        vec![text("Deleting").font(theme::row()).color(l.t.mut_)]
    } else if u.busy || !f.own || u.build <= 0.0 {
        Vec::new()
    } else {
        vec![button("clear", "Delete", false, l).on_press(App::clear_build)]
    };
    Some(line("build", None, &format!("{} of build output", size(f.build)), says, right, l))
}

fn commands(app: &App, l: &Look) -> Vec<El> {
    let all = &app.uses.ran;
    if all.is_empty() {
        return Vec::new();
    }
    let shown = if app.uses.all { all.len() } else { FEW };
    let more = (all.len() > FEW).then(|| {
        let says = if app.uses.all { "Show fewer".to_owned() } else { format!("Show all {}", all.len()) };
        act("ran-all", &says, l).on_press(|s: &mut App| s.uses.all = !s.uses.all)
    });
    let mut out = vec![head("Commands it ran", more, l)];
    out.extend(all.iter().take(shown).map(|r| ran_row(r, l)));
    out
}

pub fn view(app: &App, id: &str, l: &Look) -> El {
    let Some(t) = app.task(id) else { return rune::el() };
    let u = app.uses.now.as_ref().filter(|_| app.uses.task == id);
    let mut c = col().key("uses").w_full().px(24.0).pt(12.0).pb(32.0).child(gauges(app, t, u, l));
    c = c.children(used::compact(id, t, l));
    if !app.uses.bad.is_empty() && u.is_none() {
        c = c.child(super::warned("quiet", app.uses.bad.clone(), l).py(8.0));
    } else if u.is_none() {
        c = c.child(quiet("Reading what it uses\u{2026}", l));
    }
    if let Some(u) = u {
        if u.on.is_empty() && u.left.is_empty() {
            let place = if app.uses.place().is_none_or(|f| f.own) {
                "Nothing of it is running."
            } else {
                "Nothing of it is running, and it has no folder of its own."
            };
            c = c.child(words("idle", place, theme::row(), l.t.mut_).pt(20.0));
        }
        c = c.children(running(u, l));
        c = c.children(folder(app, u, l).map(|x| x.mt(16.0)));
    }
    c = c.children(commands(app, l));
    c = c.child(used::spent(app, t, l));
    col().key("uses-scroll").grow(1.0).min_h(0.0).w_full().scroll(rune::ScrollSpec::default()).child(c)
}
