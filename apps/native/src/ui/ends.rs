//! What stands around an answer: the card of a turn that stopped short or hasn't started, and the quiet line under one
//! that's done.

use rune::{El, col, row, text};

use super::{Look, button, ic, words};
use crate::ends::{Asks, Halt, held, moved, pct, takers};
use crate::icons;
use crate::state::{App, Turn, now_ms};
use crate::theme;
use wisp_view::model::s;

fn card(key: &str, title: &str, why: &str, l: &Look) -> El {
    let c = col()
        .key(key.to_owned())
        .w_full()
        .mt(14.0)
        .px(16.0)
        .py(14.0)
        .gap(6.0)
        .radius(12.0)
        .fill(l.t.up)
        .child(text(title.to_owned()).font(theme::STRONG).color(l.t.ink).wrap().w_full());
    if why.is_empty() { c } else { c.child(words("why", why, theme::ROW, l.t.mut_).selectable(true)) }
}

fn buttons(list: Vec<El>) -> El {
    row().key("do").w_full().mt(6.0).gap(8.0).flex_wrap().center_y().children(list)
}

/// Why it stopped short, and what can be done now. Only the last turn's can still be acted on.
pub fn halt(app: &App, id: &str, turn: &Turn, last: bool, l: &Look) -> Option<El> {
    let h = turn.ends.halt.as_ref()?;
    let name = app.named(&turn.by.agent, "").0;
    let (task, me) = (id.to_owned(), turn.id.clone());
    match h {
        Halt::SignedOut => {
            let c = card("halt", &format!("{name} is signed out"), if last { "Sign in and this runs again." } else { "" }, l);
            Some(if last {
                c.child(buttons(vec![button("halt-in", "Sign in", true, l).on_press(move |s: &mut App| s.sign_in_for(&task, &me))]))
            } else {
                c
            })
        }
        Halt::Limit { says, until, extra, waiting, others } => {
            // you chose to wait: it goes on by itself then
            let set = app.task(id).into_iter().flat_map(wisp_view::sections::later).find(|x| s(x, "text") == crate::ends::AFTER_LIMIT);
            let at = set.and_then(|x| x.get("at")).and_then(serde_json::Value::as_i64);
            let c = card("halt", &format!("{name} is at its usage limit"), if at.is_some() && last { "" } else { says }, l);
            Some(if last { c.child(limit(app, id, turn, (at.unwrap_or(*until), *waiting || at.is_some()), others, extra, l)) } else { c })
        }
        Halt::Refused { says, agent, vendor } => {
            let c = card("halt", &format!("{name} turned this down"), says, l);
            if !last {
                return Some(c);
            }
            let list = takers(agent, vendor, &app.agents);
            if list.is_empty() {
                let none = "No agent on another company's model is here to take it. Settings can add one, or say it another way.";
                return Some(c.child(words("none", none, theme::ROW, l.t.mut_)));
            }
            let each = list.into_iter().enumerate().map(|(i, (a, m))| {
                let (task, say) = (task.clone(), turn.prompt.clone());
                let (to, on) = app.named(&a, &m);
                button(&format!("halt-{a}"), &format!("Hand it to {to}"), i == 0, l)
                    .help(if on.is_empty() {
                        "The same words, with what this task has seen".to_owned()
                    } else {
                        format!("The same words, on {on}")
                    })
                    .on_press(move |s: &mut App, tx: &mut rune::Tx| {
                        s.hand_on(&task, Some((&a, &m)), Some(&crate::suggest::decoded(&say)), tx);
                    })
            });
            Some(c.child(buttons(each.collect())))
        }
    }
}

fn limit(app: &App, id: &str, turn: &Turn, (until, waiting): (i64, bool), others: &[(String, String)], extra: &str, l: &Look) -> El {
    let mut list = Vec::new();
    let at = crate::clock::said(until, now_ms()).replacen("Today", "today", 1).replacen("Tomorrow", "tomorrow", 1);
    if waiting && until > 0 {
        return text(format!("It carries on {at}, once the limit starts over")).font(theme::ROW).color(l.t.ink).wrap();
    }
    if until > now_ms() {
        let of = id.to_owned();
        list.push(button("halt-wait", &format!("Wait until {at}"), true, l).on_press(move |s: &mut App| s.wait_for_reset(&of, until)));
    } else {
        let (of, me) = (id.to_owned(), turn.id.clone());
        list.push(button("halt-again", "Run it again", true, l).on_press(move |s: &mut App| s.rerun(&of, &me, None)));
    }
    for (a, label) in others {
        let (of, me, a) = (id.to_owned(), turn.id.clone(), a.clone());
        list.push(
            button(&format!("halt-on-{a}"), &format!("Use {label}"), false, l)
                .help("The same words, on your other account")
                .on_press(move |s: &mut App| s.rerun(&of, &me, Some(&a))),
        );
    }
    if let Some((a, left)) = app.roomiest(&turn.by.agent) {
        let of = id.to_owned();
        let name = app.named(&a, "").0;
        let tip = left.map_or_else(|| "It gets what this task has seen".to_owned(), |x| format!("Its plan has {} left", pct(x)));
        list.push(
            button("halt-hand", &format!("Hand it to {name}"), false, l)
                .help(tip)
                .on_press(move |s: &mut App, tx: &mut rune::Tx| s.hand_on(&of, Some((&a, "")), None, tx)),
        );
    }
    if !extra.is_empty() {
        let url = extra.to_owned();
        list.push(button("halt-more", "Get extra usage", false, l).on_press(move |_: &mut App, tx: &mut rune::Tx| {
            let _ = tx.open_url(&url);
        }));
    }
    buttons(list)
}

/// A run that waits for a yes: what holds it, what it would run, and the ways on.
pub fn holding(app: &App, id: &str, turn: &Turn, l: &Look) -> Option<El> {
    // settled as it stood: nothing waits for an answer any more
    if app.task(id).is_some_and(|t| s(t, "state") == "done") {
        return None;
    }
    let h = held(&turn.ends.held, &app.named(&turn.by.agent, "").0)?;
    let mut c = card("held", &h.title, &h.why, l);
    if !h.items.is_empty() {
        c = c.child(
            col()
                .key("asks")
                .w_full()
                .mt(8.0)
                .gap(12.0)
                .children(h.items.iter().enumerate().map(|(i, a)| program(app, id, i, a, l)).collect::<Vec<_>>()),
        );
    }
    if h.busy {
        return Some(c.child(
            row().mt(8.0).gap(9.0).center_y().child(super::ring(12.0, l)).child(text("Setting up").font(theme::ROW).color(l.t.mut_)),
        ));
    }
    let go = |key: &str, name: &str, what: &'static str, main: bool| {
        let (of, me) = (id.to_owned(), turn.id.clone());
        let b = button(key, name, main, l);
        (if main { b } else { b.fill(l.t.line) }).on_press(move |s: &mut App| s.release(&of, &me, what))
    };
    let mut list = vec![go("held-go", h.start, "start", true)];
    if h.without {
        list.push(
            go("held-without", "Run without them", "without", false).help("Only your own settings: none of its hooks, servers or setup"),
        );
    }
    list.push(go("held-skip", "Skip this run", "skip", false));
    Some(c.child(buttons(list)))
}

fn program(app: &App, id: &str, i: usize, a: &Asks, l: &Look) -> El {
    let mut top = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .child(text(a.kind).font(theme::ROW).color(l.t.mut_).nowrap())
        .child(text(a.name.clone()).font(theme::ROW_B).color(l.t.ink).truncate().shrink());
    if !a.file.is_empty() {
        let file = a.file.clone();
        let mut f = text(a.file.clone()).key("file").font(theme::SMALL).color(l.t.mut_).truncate().shrink();
        if app.is_here(id) {
            f = f.role("button").focusable(true).help("Read it here").on_press(move |s: &mut App| s.edit_file(&file, 0));
        }
        top = top.child(f);
    }
    col()
        .key(format!("ask-{i}"))
        .w_full()
        .gap(4.0)
        .child(top)
        .child(text(a.command.clone()).key("command").font(theme::CODE).color(l.t.ink).wrap().w_full().selectable(true))
}

/// Under a finished answer, there while the pointer is on the turn: copy it, say how it was, and what it cost. Money
/// past the plan doesn't wait for the pointer.
pub fn foot(app: &App, id: &str, turn: &Turn, l: &Look) -> El {
    let e = &turn.ends;
    let rest = if l.phone { 1.0 } else { 0.0 };
    let small = |key: &str, i: &'static rune::Icon, tip: &str, on: bool| el_button(key, i, tip, on, l);
    let mut r = row().key("foot").w_full().h(30.0).mt(6.0).ml(-7.0).gap(2.0).center_y();
    let mut acts = row().key("foot-do").gap(2.0).center_y().shrink_by(0.0);
    if !turn.answer.is_empty() {
        let words = turn.answer.clone();
        acts = acts.child(
            small("copy", &icons::COPY, "Copy the answer", false)
                .on_press(move |s: &mut App, tx: &mut rune::Tx| s.copied(words.clone(), "the answer", tx)),
        );
    }
    // off where the wisp was started with feedback off
    let rates = app.rows_of("telemetry.state").all(|(_, v)| v.get("feedback").and_then(serde_json::Value::as_bool) != Some(false));
    for (key, i, tip, good) in
        [("good", &icons::GOOD, "A good answer", true), ("poor", &icons::POOR, "Not a good answer", false)].into_iter().filter(|_| rates)
    {
        let (of, me) = (id.to_owned(), turn.id.clone());
        acts = acts
            .child(small(key, i, tip, e.rated == Some(good)).on_press(move |s: &mut App, tx: &mut rune::Tx| s.rate(&of, &me, good, tx)));
    }
    r = r.child(if e.rated.is_some() { acts } else { acts.group_opacity(rest, 1.0) });
    let mut cost: Vec<String> = Vec::new();
    cost.extend(turn.took.filter(|ms| *ms >= 1000).map(super::task::took));
    if turn.tokens > 0 {
        cost.push(super::task::tokens(turn.tokens));
    }
    cost.extend(e.cached.map(|c| format!("{} from its cache", pct(c))));
    cost.extend(e.plan.first().map(|(w, x)| format!("{} of your {w}", pct(*x))));
    cost.extend(e.inside.clone());
    if let Some((word, why)) = e.over {
        r = r.child(text(word).key("over").font(theme::SMALL).color(l.t.ask).ml(8.0).nowrap().help(why));
    }
    if !cost.is_empty() {
        r = r.child(
            text(cost.join(", "))
                .key("cost")
                .font(theme::SMALL)
                .color(l.t.mut_)
                .ml(8.0)
                .truncate()
                .shrink()
                .min_w(0.0)
                .group_opacity(rest, 1.0),
        );
    }
    r
}

fn el_button(key: &str, i: &'static rune::Icon, tip: &str, on: bool, l: &Look) -> El {
    let side = if l.phone { 40.0 } else { 28.0 };
    rune::el()
        .key(key.to_owned())
        .role("button")
        .label(tip.to_owned())
        .focusable(true)
        .size(side, side)
        .center()
        .radius(8.0)
        .hover_fill(l.t.hov)
        .help(tip.to_owned())
        .child(ic(i, 15.0, if on { l.t.ink } else { l.t.mut_ }))
}

/// The line under a prompt that took the task to another agent: who had it before, and what this one was given.
pub fn went_on(app: &App, turn: &Turn, l: &Look) -> Option<El> {
    let (agent, model, short) = turn.ends.from.as_ref()?;
    let (was, m) = app.named(agent, model);
    let now = app.named(&turn.by.agent, "").0;
    let was = if m.is_empty() { was } else { format!("{was}, {m}") };
    let got = if *short { "a summary of what came before" } else { "everything that came before" };
    Some(words("went-on", format!("{now} took over from {was}, with {got}."), theme::SMALL, l.t.mut_).mt(10.0))
}

/// One quiet line before an answer: its agent isn't the one that gave the last.
pub fn since(app: &App, id: &str, turn: &Turn, l: &Look) -> Option<El> {
    let turns = app.turns_of(id);
    let before = turns
        .iter()
        .rev()
        .filter(|t| t.idx < turn.idx)
        .find(|t| t.by.agent == turn.by.agent && t.ends.account == turn.ends.account && !t.ends.cli.version.is_empty())?;
    let says = moved(&before.ends.cli, &turn.ends.cli, &app.named(&turn.by.agent, "").0)?;
    Some(
        words("since", says, theme::SMALL, l.t.mut_)
            .mt(8.0)
            .help("If this answer reads differently, that may be why. A change on its maker's side doesn't show here."),
    )
}
