//! Home says in a sentence what needs you, lets you answer there, then what is working and what finished.

use rune::{El, col, el, row, text};
use serde_json::Value;
use wisp_view::model::s;
use wisp_view::sections::Section;

use super::{Look, button, column, dot, header, ic, plus_minus, prompt, when, words};
use crate::clock::said;
use crate::compose::lower;
use crate::icons;
use crate::panel::{Item, Stand, Tab, ship_items};
use crate::state::{App, Page, now_ms};
use crate::theme;

/// How many finished tasks Home lists: the newest. The sidebar has them all.
const FINISHED: usize = 12;

#[must_use]
pub fn number(n: usize) -> String {
    const W: [&str; 10] = ["No", "One", "Two", "Three", "Four", "Five", "Six", "Seven", "Eight", "Nine"];
    W.get(n).map_or_else(|| n.to_string(), |w| (*w).to_owned())
}

/// The sentence at the top.
#[must_use]
pub fn sentence(asking: usize, working: usize) -> String {
    match (asking, working) {
        (1, _) => "One task needs you".to_owned(),
        (n, _) if n > 1 => format!("{} tasks need you", number(n)),
        (_, w) if w > 0 => "Nothing needs you".to_owned(),
        _ => "All quiet".to_owned(),
    }
}

/// Finished, with a pull request nothing stands in the way of: it waits for you, as a question does.
#[must_use]
pub fn to_merge(t: &Value) -> Option<Item> {
    if s(t, "state") != "review" {
        return None;
    }
    ship_items(t).into_iter().find(|i| i.stand == Stand::Ready && i.number > 0)
}

/// Everything that needs you: what asks or failed, and what is ready to merge.
pub fn needs(app: &App) -> Vec<(&String, &Value)> {
    let of = |sec: Section| app.list(sec).iter().filter_map(|id| Some((id, app.task(id)?)));
    of(Section::NeedsYou)
        .filter(|(_, t)| s(t, "state") != "review" || stuck(t) || to_merge(t).is_some())
        .chain(of(Section::Scheduled).filter(|(_, t)| to_merge(t).is_some()))
        .collect()
}

/// It ended without doing what was asked: signed out, at a limit, turned down, blocked or failed.
#[must_use]
pub fn stuck(t: &Value) -> bool {
    !matches!(s(t, "state"), "running" | "done") && matches!(s(t, "status"), "blocked" | "failed" | "held")
}

pub fn view(app: &App, l: &Look) -> El {
    let of = |sec: Section| app.list(sec).iter().filter_map(|id| Some((id, app.task(id)?))).collect::<Vec<_>>();
    let ask = needs(app);
    let mut work = of(Section::Working);
    // pinned tasks are in the list whatever their state; here each stands with its like
    let (busy, still): (Vec<_>, Vec<_>) = of(Section::Pinned).into_iter().partition(|(_, t)| s(t, "state") == "running");
    work.extend(busy);
    let mut done: Vec<_> =
        of(Section::NeedsYou).into_iter().filter(|(_, t)| s(t, "state") == "review" && !stuck(t) && to_merge(t).is_none()).collect();
    done.extend(still);
    let wait: Vec<_> = of(Section::Scheduled).into_iter().filter(|(_, t)| to_merge(t).is_none()).collect();
    let mut c = col().w_full();
    if app.loaded {
        c = c.child(words("line", sentence(ask.len(), work.len()), theme::TITLE, l.t.ink));
        let sub: Vec<String> = [(work.len(), "working"), (wait.len(), "waiting"), (done.len(), "finished")]
            .iter()
            .filter(|x| x.0 > 0)
            .map(|(n, w)| format!("{n} {w}"))
            .collect();
        if !sub.is_empty() {
            c = c.child(words("sub", sub.join(", "), theme::BODY, l.t.mut_).mt(4.0));
        }
    }
    if let Some(o) = app.outage() {
        c = c.children(outage(app, o, l));
    }
    let spare = app.spare();
    if !spare.is_empty() {
        c = c.child(col().key("spare").w_full().mt(18.0).children(spare.iter().map(|x| spares(app, x, l))));
    }
    if !ask.is_empty() {
        // the ones stuck on an agent that isn't answering are in its card
        let held: Vec<String> = app.outage().map(|o| app.stuck_on(o)).into_iter().flatten().map(|x| x.0).collect();
        let cards = ask.iter().filter(|x| !held.contains(x.0)).map(|(id, t)| card(app, id, t, l)).collect::<Vec<_>>();
        c = c.child(col().key("asks").w_full().mt(26.0).gap(12.0).children(cards));
    }
    if !work.is_empty() {
        c = c.child(section("Working", work.iter().map(|(id, t)| line(app, id, t, s(t, "title"), &doing(app, id, t), l)).collect(), l));
    }
    if !wait.is_empty() {
        c = c.child(section("Waiting", wait.iter().map(|(id, t)| line(app, id, t, s(t, "title"), &waits(t), l)).collect(), l));
    }
    if !done.is_empty() {
        let rows = done.iter().take(FINISHED).map(|(id, t)| line(app, id, t, s(t, "title"), &first_line(s(t, "preview")), l)).collect();
        let ids: Vec<String> = done.iter().map(|(id, _)| (*id).clone()).collect();
        let more = done.len().saturating_sub(FINISHED);
        let mut sec = section("Finished", rows, l);
        if more > 0 {
            sec = sec.child(text(format!("{more} more in the list on the left")).font(theme::SMALL).color(l.t.mut_).mt(6.0));
        }
        let all = text("Settle all")
            .key("settle-all")
            .role("button")
            .focusable(true)
            .font(theme::SMALL_B)
            .color(l.t.mut_)
            .hover_group()
            .group_color(l.t.ink)
            .on_press(move |s: &mut App| s.settle_all(&ids));
        c = c.child(sec.child(row().key("all").absolute(0.0, 0.0).w_full().justify_end().child(all)));
    }
    col().w_full().h_full().child(header(None, None, Vec::new(), l)).child(column("home", c, l)).child(prompt::view(
        app,
        None,
        Vec::new(),
        l,
    ))
}

/// A plan that resets soon with much of it left: a line, a way to use it, a way to put it away.
fn spares(app: &App, x: &crate::spare::Spare, l: &Look) -> El {
    let name = app.named(&x.agent, "").0;
    let whose = if x.account.is_empty() { name.clone() } else { format!("{name} ({})", x.account) };
    let when = super::spend::at(x.resets);
    let says = format!("{:.0}% of {whose}'s {} limit is unused, and it resets {when}", x.left * 100.0, x.label);
    let logo = crate::logos::of(&x.agent, &l.t).unwrap_or((&icons::CREW, l.t.mut_));
    let (go, no) = (x.clone(), x.clone());
    row()
        .key(format!("spare-{}", x.key))
        .w_full()
        .min_h(36.0)
        .gap(10.0)
        .center_y()
        .child(ic(logo.0, 16.0, logo.1))
        .child(text(says).font(theme::ROW).color(l.t.mut_).wrap().grow(1.0).min_w(0.0))
        .child(super::desk::act("use", &format!("Use {name}"), l).on_press(move |s: &mut App| s.use_spare(&go)))
        .child(
            super::icon_button("hide", &icons::X, "Hide until it resets", l)
                .size(28.0, 28.0)
                .on_press(move |s: &mut App| s.hide_spare(&no)),
        )
}

/// An agent whose maker isn't answering, and the tasks stuck on it: they go on elsewhere together, or stay.
fn outage(app: &App, o: &Value, l: &Look) -> Option<El> {
    let tasks = app.stuck_on(o);
    if tasks.is_empty() {
        return None;
    }
    let from = s(o, "agent").to_owned();
    let name = app.named(&from, "").0;
    let mins = ((now_ms() - o.get("since").and_then(Value::as_i64).unwrap_or(0)) / 60_000).max(1);
    let why = match s(o, "class") {
        "capacity" => format!("Its model has had no room for {mins} min. That's {name}'s side, not your plan."),
        "auth" => format!("The account has been turned away for {mins} min: signed out, or suspended."),
        _ => format!("Its servers have been failing for {mins} min. That's {name}'s side, not your plan."),
    };
    let go: Vec<String> = tasks.iter().filter(|t| !app.down.stay.contains(&t.0)).map(|t| t.0.clone()).collect();
    let rows = tasks.iter().map(|(id, title)| {
        let (on, id) = (!app.down.stay.contains(id), id.clone());
        let mark = if on { ic(&icons::CHECK, 14.0, l.t.ink) } else { el().size(14.0, 14.0) };
        row()
            .key(format!("stay-{id}"))
            .role("checkbox")
            .checked(on)
            .focusable(true)
            .w_full()
            .h(30.0)
            .gap(10.0)
            .center_y()
            .child(mark)
            .child(text(title.clone()).font(theme::ROW).color(if on { l.t.ink } else { l.t.mut_ }).truncate().grow(1.0).min_w(0.0))
            .on_press(move |s: &mut App| {
                if !s.down.stay.remove(&id) {
                    s.down.stay.insert(id.clone());
                }
            })
    });
    let mut c = col().key("outage").w_full().mt(26.0).px(18.0).py(15.0).gap(12.0).radius(14.0).fill(l.t.up).child(
        col()
            .w_full()
            .gap(5.0)
            .child(words(
                "title",
                format!("{name} isn't answering on {}", crate::member::count(tasks.len(), "task")),
                theme::STRONG,
                l.t.ink,
            ))
            .child(words("why", why, theme::ROW, l.t.mut_)),
    );
    c = c.child(col().w_full().children(rows));
    let mut acts = row().w_full().gap(8.0).flex_wrap();
    if let Some(to) = app.way_out(&from) {
        let (a, b, target, n) = (from.clone(), from.clone(), app.named(&to, "").0, go.len());
        let say = if n == 1 { format!("Move it to {target}") } else { format!("Move {n} to {target}") };
        let go_on = button("move-stuck", &say, true, l).opacity(if n == 0 || app.down.busy { 0.5 } else { 1.0 });
        acts = acts
            .child(go_on.on_press(move |s: &mut App| {
                if !go.is_empty() && !s.down.busy {
                    s.move_stuck(&a, &to, &go, false);
                }
            }))
            .child(
                button("move-else", "Another agent", false, l)
                    .fill(l.t.hov)
                    .on_press(move |s: &mut App, tx: &mut rune::Tx| s.way_out_menu(&b, "move-else", tx)),
            );
    } else {
        c = c.child(words("none", "No other agent is set up here. Add one in Settings, under Agents.", theme::ROW, l.t.ink));
    }
    Some(c.child(acts.child(button("move-not", "Not now", false, l).fill(l.t.hov).on_press(move |s: &mut App| s.put_outage(&from)))))
}

/// What a waiting task waits for: its pull request or run, or the time its agent carries on.
#[must_use]
pub fn waits(t: &Value) -> String {
    if let Some(i) = ship_items(t).first() {
        return if i.number > 0 { format!("#{}: {}", i.number, i.words) } else { i.words.clone() };
    }
    let next = wisp_view::sections::later(t).iter().filter_map(|x| x.get("at").and_then(Value::as_i64)).min();
    next.map_or_else(|| first_line(s(t, "preview")), |at| format!("Carries on {}", lower(&said(at, now_ms()))))
}

#[must_use]
pub fn section(title: &str, rows: Vec<El>, l: &Look) -> El {
    col().key(title.to_owned()).w_full().mt(30.0).child(text(title.to_owned()).font(theme::SMALL_B).color(l.t.mut_).mb(4.0)).children(rows)
}

/// What a working task is doing now, whose job it is, and how many help it.
fn doing(app: &App, id: &str, t: &Value) -> String {
    let live = first_line(s(t, "live"));
    let mut say = if live.is_empty() { "Starting".to_owned() } else { live };
    if let Some(m) = app.member(crate::crew::of(t)) {
        say = format!("{}: {say}", s(m, "name"));
    }
    match app.kids.get(id).map_or(0, Vec::len) {
        0 => say,
        1 => format!("{say}, one helper"),
        n => format!("{say}, {} helpers", number(n).to_lowercase()),
    }
}

#[must_use]
pub fn first_line(x: &str) -> String {
    x.lines()
        .map(|l| l.trim_start_matches(['#', '>', '*', '-', ' ']).trim())
        .find(|l| !l.is_empty())
        .unwrap_or_default()
        .replace("**", "")
        .replace('`', "")
}

/// One task as a line: what it is, and one line under it. Under the pointer, what puts it away.
pub fn line(app: &App, id: &str, t: &Value, title: &str, under: &str, l: &Look) -> El {
    let go = id.to_owned();
    let mut words = col().grow(1.0).min_w(0.0).child(text(title.to_owned()).font(theme::ROW_B).color(l.t.ink).truncate());
    if !under.is_empty() {
        words = words.child(text(under.to_owned()).font(theme::ROW).color(l.t.mut_).truncate());
    }
    let mut r = row()
        .key(format!("line-{id}"))
        .role("button")
        .label(title.to_owned())
        .focusable(true)
        .hover_group()
        .px(12.0)
        .py(9.0)
        .mx(-12.0)
        .gap(13.0)
        .center_y()
        .radius(10.0)
        .hover_fill(l.t.up)
        .child(dot(t, l).help(by(app, id, t)))
        .child(words);
    if !l.phone {
        r = r.children(plus_minus(t, l));
    }
    // the same columns on every line, whatever it can do: the agent's mark, then the time
    let time = row().min_w(30.0).justify_end().shrink_by(0.0).child(when(t, l));
    let end = if l.phone {
        time
    } else {
        let seen = row().h(30.0).center_y().gap(12.0).child(who(app, id, t, l)).child(time);
        if s(t, "state") == "running" {
            seen
        } else {
            el().shrink_by(0.0).min_w(QUICK).child(seen.w_full().justify_end().group_opacity(1.0, 0.0)).child(quick(id, l))
        }
    };
    super::with_menu(r, id).child(end).on_press(move |s: &mut App| s.go(Page::Task(go.clone())))
}

/// Which agent does it, on which model and computer.
fn by(app: &App, id: &str, t: &Value) -> String {
    let (agent, model) = app.named(s(t, "agent"), s(t, "model"));
    let mut all = vec![agent, model, app.where_is(id)];
    all.retain(|x| !x.is_empty());
    all.join(", ")
}

/// The agent's mark, and the computer when it isn't this one.
fn who(app: &App, id: &str, t: &Value, l: &Look) -> El {
    let logo = crate::logos::of(s(t, "agent"), &l.t).unwrap_or((&icons::CREW, l.t.mut_));
    let mut r = row().gap(7.0).center_y().help(by(app, id, t));
    if app.machine_of(id).is_some() {
        r = r.child(ic(&icons::CLOUD, 15.0, l.t.mut_)).child(text(app.where_is(id)).font(theme::SMALL).color(l.t.mut_));
    }
    r.child(ic(logo.0, 16.0, logo.1))
}

/// Two buttons side by side.
const QUICK: f32 = 60.0;

/// For later and Settle, where the agent and the time were.
fn quick(id: &str, l: &Look) -> El {
    let (a, b) = (id.to_owned(), id.to_owned());
    let one = |k: String, i: &'static rune::Icon, name: &str| {
        el().key(k)
            .role("button")
            .label(name.to_owned())
            .help(name.to_owned())
            .size(30.0, 30.0)
            .center()
            .radius(7.0)
            .hover_fill(l.t.hov)
            .child(ic(i, 16.0, l.t.mut_))
    };
    row()
        .key("quick")
        .absolute(0.0, 0.0)
        .w_full()
        .justify_end()
        .group_opacity(0.0, 1.0)
        .child(one(format!("later-{id}"), &icons::LATER, "For later").on_press(move |s: &mut App| s.back = Some(a.clone())))
        .child(one(format!("settle-{id}"), &icons::CHECK, "Settle").on_press(move |s: &mut App| s.settle(&b)))
}

/// What a stopped task asks, in a line: its question, or why it failed.
pub fn asks(t: &Value) -> String {
    let q = t.pointer("/ext/wisp.runtime/ask/question").and_then(Value::as_str).unwrap_or_else(|| s(t, "question"));
    if !q.is_empty() {
        return q.to_owned();
    }
    let why = first_line(s(t, "preview"));
    if why.is_empty() && s(t, "state") == "error" { "It stopped with an error.".to_owned() } else { why }
}

/// What stopped it, when that's its agent's doing and not a question.
pub fn halted(app: &App, t: &Value) -> Option<String> {
    let name = app.named(s(t, "agent"), "").0;
    if s(t, "status") == "held" {
        return crate::ends::held(t.get("held")?, &name).map(|h| h.title);
    }
    match s(t, "stuck") {
        "capacity" => return Some(format!("{name}'s model has no room right now")),
        "server" => return Some(format!("{name}'s servers didn't answer")),
        "auth" => return Some(format!("{name} turned your account away")),
        _ => {}
    }
    Some(match s(t, "halt") {
        "signedOut" => format!("{name} is signed out"),
        "limit" => format!("{name} is at its usage limit"),
        "refused" => format!("{name} turned this down"),
        _ => return None,
    })
}

/// A task that needs you, big enough to read, with what you can say right there.
pub fn card(app: &App, id: &str, t: &Value, l: &Look) -> El {
    let ready = to_merge(t);
    let said = ready.as_ref().map_or_else(|| halted(app, t).unwrap_or_else(|| asks(t)), |i| format!("#{} is ready to merge", i.number));
    let go = id.to_owned();
    let mark = if ready.is_some() { super::mark(l.t.ask) } else { dot(t, l) };
    let head = col()
        .key("open")
        .role("button")
        .label(said.clone())
        .focusable(true)
        .w_full()
        .gap(5.0)
        .child(text(said).font(theme::STRONG).color(l.t.ink).wrap().max_lines(4).w_full())
        .child(
            row()
                .w_full()
                .gap(8.0)
                .center_y()
                .child(mark)
                .child(text(s(t, "title").to_owned()).font(theme::SMALL).color(l.t.mut_).grow(1.0).truncate())
                .child(when(t, l)),
        )
        .on_press(move |s: &mut App| s.go(Page::Task(go.clone())));
    let mut card = col().key(format!("ask-{id}")).w_full().px(18.0).py(15.0).gap(13.0).radius(14.0).fill(l.t.up).child(head);
    let ask = t.pointer("/ext/wisp.runtime/ask").filter(|a| !a.is_null());
    if let Some(a) = ask {
        let options: Vec<String> = super::task::options_of(a);
        if !options.is_empty() {
            card = card.child(super::task::answers(app, id, Some(s(a, "id")), &options, l));
        }
    } else if ready.is_some() {
        let (a, b) = (id.to_owned(), id.to_owned());
        card = card.child(
            row().gap(8.0).child(button(&format!("merge-{id}"), "Merge", true, l).on_press(move |s: &mut App| s.merge(&a))).child(
                button("look", "Look first", false, l).fill(l.t.line).on_press(move |s: &mut App| {
                    s.go(Page::Task(b.clone()));
                    s.show(Some(Tab::Review));
                }),
            ),
        );
    }
    card
}

pub fn new_task(app: &App, l: &Look) -> El {
    let c = col()
        .w_full()
        .child(words("line", "What should get done?", theme::TITLE, l.t.ink))
        .child(words("sub", "Say it in your own words. You can leave; it carries on.", theme::BODY, l.t.mut_).mt(4.0));
    col().w_full().h_full().child(header(None, None, Vec::new(), l)).child(column("new", c, l)).child(prompt::view(
        app,
        None,
        Vec::new(),
        l,
    ))
}

#[cfg(test)]
mod tests {
    use super::{first_line, sentence, stuck, to_merge, waits};

    #[test]
    fn home_says_it_in_a_sentence() {
        assert_eq!(sentence(3, 2), "Three tasks need you");
        assert_eq!(sentence(1, 0), "One task needs you");
        assert_eq!(sentence(0, 2), "Nothing needs you");
        assert_eq!(sentence(0, 0), "All quiet");
        assert_eq!(sentence(14, 0), "14 tasks need you");
    }

    #[test]
    fn a_pull_request_with_nothing_in_its_way_needs_you_and_one_still_checked_waits() {
        let t = |state: &str, checks: serde_json::Value| serde_json::json!({ "state": state, "pr": { "number": 7, "state": "OPEN", "checks": checks } });
        let ok = serde_json::json!({ "pass": 3, "fail": 0, "pending": 0 });
        assert_eq!(to_merge(&t("review", ok.clone())).map(|i| i.number), Some(7));
        assert!(to_merge(&t("running", ok)).is_none(), "its agent is still at it");
        let busy = t("review", serde_json::json!({ "pass": 1, "fail": 0, "pending": 2 }));
        assert!(to_merge(&busy).is_none());
        assert!(waits(&busy).starts_with("#7: "), "{}", waits(&busy));
    }

    #[test]
    fn a_task_that_stopped_short_needs_you_until_it_goes_on() {
        let t = |state: &str, status: &str| serde_json::json!({ "state": state, "status": status });
        assert!(stuck(&t("review", "blocked")) && stuck(&t("review", "failed")));
        assert!(!stuck(&t("review", "done")) && !stuck(&t("running", "blocked")) && !stuck(&t("done", "failed")));
    }

    #[test]
    fn a_preview_line_is_words_not_markdown() {
        assert_eq!(first_line("\n## **Fixed** the `retry`\nmore"), "Fixed the retry");
    }
}
