//! The prompt's rarer lists: several agents on one job, one job done two ways, more folders; and the lines over the
//! box: a send your plan's limit stopped, and what the agent gets next.

use rune::{El, col, el, row, text};
use serde_json::{Value, json};
use wisp_view::model::s;

use super::picker::{foot, head, lines, rule, with_icon};
use super::prompt::option;
use super::{Look, ic, icon_button, words};
use crate::icons;
use crate::link::For;
use crate::state::{App, Page};
use crate::theme;

/// The agents that do the same job beside the one in the box.
pub fn also(app: &App, l: &Look) -> El {
    let mut rows = vec![head("On the same job, each in its own copy", l)];
    for a in &app.agents {
        let logo = crate::logos::of(&a.id, &l.t).unwrap_or((&icons::CREW, l.t.mut_));
        for (m, name) in &a.models {
            let (agent, model) = (a.id.clone(), m.clone());
            // the one in the box is on it already
            if app.pick.agent == agent && app.pick.model == model {
                continue;
            }
            let on = app.extra.also.iter().any(|x| x.0 == agent && x.1 == model);
            let label = if m.is_empty() { a.name.clone() } else { format!("{}, {name}", a.name) };
            rows.push(
                with_icon(logo, option(&format!("also-{agent}:{m}"), &label, None, on, l))
                    .on_press(move |s: &mut App| s.also(&agent, &model)),
            );
        }
    }
    let done = words("also-says", "You compare what they did, and keep one.", theme::small(), l.t.mut_).px(16.0).py(8.0);
    col().w_full().child(lines(rows)).child(rule(l)).child(done)
}

/// What the second of two runs changes.
pub fn ways(app: &App, l: &Look) -> El {
    let w = &app.extra.way;
    let can = app.can_vary();
    let can = |x: &str| can.iter().any(|c| c == x);
    let mut c = col().w_full().padding(16.0).gap(12.0).child(text("Try it two ways").font(theme::head()).color(l.t.ink)).child(words(
        "ways-say",
        "It runs twice, side by side. The second run changes this:",
        theme::row(),
        l.t.mut_,
    ));
    let line = |name: &str, r: El| {
        row()
            .w_full()
            .min_h(32.0)
            .gap(12.0)
            .center_y()
            .justify_between()
            .child(text(name.to_owned()).font(theme::row_b()).color(l.t.ink))
            .child(r)
    };
    if can("subagentModel") {
        let now = match w.sub.as_deref() {
            None => "same",
            Some("") => "task",
            Some(m) => m,
        };
        let r = super::settings::segments(
            "way-sub",
            &pairs(&[("same", "The same"), ("haiku", "Haiku"), ("sonnet", "Sonnet")]),
            now,
            l,
            |s, v| {
                s.extra.way.sub = (v != "same").then(|| v.to_owned());
            },
        );
        c = c.child(line("Its helpers run on", r));
    }
    if can("skills") {
        let now = if w.no_skills { "off" } else { "on" };
        let r = super::settings::segments("way-skills", &pairs(&[("on", "On"), ("off", "Off")]), now, l, |s, v| {
            s.extra.way.no_skills = v == "off";
        });
        c = c.child(line("Skills", r));
    }
    c.child(row().w_full().justify_end().child(super::button("ways-done", "Done", w.differs(), l).on_press(
        |s: &mut App, tx: &mut rune::Tx| {
            s.pop = None;
            tx.focus("prompt", false);
        },
    )))
}

fn pairs(l: &[(&str, &str)]) -> Vec<(String, String)> {
    l.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect()
}

/// Folders besides the project's own.
pub fn folders(app: &App, l: &Look) -> El {
    let mut rows = vec![head("It may work in these too", l)];
    for p in app.projects().list.iter().filter(|p| p.id != app.pick.project && !p.path.is_empty()) {
        let path = p.path.clone();
        let on = app.extra.dirs.contains(&path);
        rows.push(
            option(&format!("dir-{}", p.id), &p.id, Some(&crate::compose::tilde(&p.path)), on, l)
                .on_press(move |s: &mut App| s.also_in(&path)),
        );
    }
    col()
        .w_full()
        .child(lines(rows))
        .child(rule(l))
        .child(foot("dir-other", &icons::FOLDER, "Another folder…", l).on_press(|s: &mut App, tx: &mut rune::Tx| s.pick_folder(tx)))
}

/// A send your plan's limit stopped, over the words it was.
pub fn held(app: &App, l: &Look) -> Option<El> {
    let h = app.past.hold.as_ref().filter(|h| h.key == app.draft_key())?;
    let act = |key: &str, name: String, main: bool| super::button(key, &name, main, l).h(l.tall(28.0)).shrink_by(0.0);
    let mut acts = row().gap(6.0).center_y().shrink_by(0.0);
    if let Some(at) = h.until {
        let when = crate::compose::lower(&crate::clock::said(at, crate::state::now_ms()));
        acts = acts
            .child(act("hold-wait", format!("Wait until {when}"), false).on_press(|s: &mut App, tx: &mut rune::Tx| s.send_held(true, tx)));
    }
    let name = if app.starts() { "Start anyway" } else { "Send anyway" };
    acts = acts.child(act("hold-go", name.to_owned(), true).on_press(|s: &mut App, tx: &mut rune::Tx| s.send_held(false, tx)));
    let says = words("hold-say", h.say.clone(), theme::row(), l.t.ink).grow(1.0).min_w(0.0);
    let body =
        if l.phone { col().w_full().gap(8.0).child(says).child(acts) } else { row().w_full().gap(12.0).center_y().child(says).child(acts) };
    Some(body.key("hold").px(16.0).py(8.0))
}

/// Up to this many wait in sight over the box.
const SHOWN: usize = 3;

/// What goes to this task by itself, and when: the soonest first. Its menu sends it now, moves it, changes its words.
pub fn due(app: &App, id: &str, l: &Look) -> Vec<El> {
    if super::work::told(app, l) {
        return Vec::new();
    }
    let all: Vec<&Value> = app.task(id).into_iter().flat_map(wisp_view::sections::later).collect();
    let more = all.len().saturating_sub(SHOWN);
    let mut rows: Vec<El> = all.into_iter().take(SHOWN).map(|x| goes(id, app.task(id), x, l)).collect();
    if more > 0 {
        let say = super::desk::act("due-more", &format!("{more} more in Automations"), l).on_press(|s: &mut App| s.go(Page::Scheduled));
        rows.push(row().key("due-rest").w_full().px(8.0).child(say));
    }
    rows
}

/// The same in the Activity panel: a press has its menu.
pub fn next_rows(app: &App, id: &str, l: &Look) -> Vec<El> {
    let one = |x: &Value| {
        let (item, of, text) = (s(x, "id").to_owned(), id.to_owned(), s(x, "text").to_owned());
        let r = super::activity::way(
            &format!("soon-m-{item}"),
            ic(&icons::CLOCK, 16.0, l.t.mut_),
            &goes_words(x),
            &goes_at(app.task(id), x),
            l,
        );
        r.on_press(move |_: &mut App, tx: &mut rune::Tx| App::soon_menu(&item, &of, &text, true, tx))
    };
    app.task(id).into_iter().flat_map(wisp_view::sections::later).map(one).collect()
}

/// When it goes. Its time can pass while the agent works or waits for you: it goes right after that, so that's said.
fn goes_at(t: Option<&Value>, x: &Value) -> String {
    let now = crate::state::now_ms();
    match x.get("at").and_then(Value::as_i64) {
        None => String::new(),
        Some(at) if at > now => crate::clock::said(at, now),
        Some(_) => match t.map_or("", |t| s(t, "state")) {
            "running" => "Right after this",
            "waiting" => "Once you've answered",
            _ => "In a moment",
        }
        .to_owned(),
    }
}

fn goes_words(x: &Value) -> String {
    let said = s(x, "text");
    match s(x, "waitingOn") {
        "" if said == crate::ends::AFTER_LIMIT => "It carries on where the limit stopped it".to_owned(),
        "" if x.get("remind") == Some(&Value::Bool(true)) && said == crate::state::SAVED => "Comes back to New task".to_owned(),
        "" => super::home::first_line(&crate::suggest::decoded(said)),
        on => format!("Check-in: {on}"),
    }
}

fn goes(id: &str, t: Option<&Value>, x: &Value, l: &Look) -> El {
    let (item, said) = (s(x, "id").to_owned(), s(x, "text").to_owned());
    let (at, words) = (goes_at(t, x), goes_words(x));
    let (key, of) = (item.clone(), id.to_owned());
    let menu = move |_: &mut App, tx: &mut rune::Tx| App::soon_menu(&key, &of, &said, true, tx);
    row()
        .key(format!("due-{item}"))
        .w_full()
        .h(l.tall(32.0))
        .pl(16.0)
        .pr(4.0)
        .gap(8.0)
        .center_y()
        .child(ic(&icons::CLOCK, 14.0, l.t.mut_))
        .child(text(at).font(theme::small_b()).color(l.t.mut_).shrink_by(0.0))
        .child(text(words).font(theme::row()).color(l.t.ink).grow(1.0).min_w(0.0).truncate())
        .child(icon_button(&format!("soon-m-{item}"), &icons::MORE, "More", l).size(l.tall(28.0), l.tall(28.0)).on_press(menu))
}

/// What the agent gets once it's done with this: each message, in order.
pub fn queue(app: &App, id: &str, l: &Look) -> Vec<El> {
    let Some(o) = app.open.as_ref().filter(|o| o.task == id) else { return Vec::new() };
    let mut list = o.queue();
    // before its first turn, the first is what it starts with
    if !list.is_empty() && o.turns().is_empty() {
        list.remove(0);
    }
    if list.is_empty() {
        return Vec::new();
    }
    let held = app.task(id).is_some_and(|t| wisp_view::sections::truthy(t, "queueHeld"));
    let mut v = Vec::new();
    if held {
        let of = id.to_owned();
        v.push(
            row()
                .key("queue-held")
                .w_full()
                .px(12.0)
                .py(4.0)
                .gap(12.0)
                .center_y()
                .child(text("You stopped it, so these wait for you").font(theme::row()).color(l.t.mut_).grow(1.0).truncate())
                .child(super::desk::act("queue-go", "Send them", l).on_press(move |s: &mut App| {
                    s.on(&of).cmd("runtime.queue.edit", json!({ "id": of, "items": [], "held": false }), For::Other);
                })),
        );
    }
    // many of them would push the conversation off the page: the next two, then how many follow
    let key = format!("queue:{id}");
    let many = list.len() > SHOWN;
    let open = !many || app.longer.contains(&key);
    let mut rows = Vec::new();
    for (i, (item, said, _)) in list.iter().enumerate().take(if open { list.len() } else { SHOWN - 1 }) {
        let mark = match (held, i) {
            (true, _) => "Held",
            (_, 0) => "Next",
            _ => "Then",
        };
        let one = waiting(item, said, mark, id, l);
        rows.push(if list.len() > 1 { moves(app, id, item, said, one, l) } else { one });
    }
    if !many {
        v.extend(rows);
        return v;
    }
    let say = if open { "Show fewer".to_owned() } else { format!("{} more after these", list.len() + 1 - SHOWN) };
    let list = col().key("queue-list").w_full();
    v.push(if open { list.max_h(176.0).scroll(rune::ScrollSpec::default()).children(rows) } else { list.children(rows) });
    v.push(row().key("queue-rest").w_full().px(8.0).pb(6.0).child(super::desk::act("queue-more", &say, l).on_press(move |s: &mut App| {
        if !s.longer.remove(&key) {
            s.longer.insert(key.clone());
        }
    })));
    v
}

/// One in hand, over the others.
struct Held(String);

/// Dragged over another, it goes there: a line shows where.
fn moves(app: &App, id: &str, item: &str, said: &str, r: El, l: &Look) -> El {
    let h = l.tall(32.0);
    let (me, on, over, to) = (item.to_owned(), item.to_owned(), item.to_owned(), item.to_owned());
    let (task, look, words) = (id.to_owned(), *l, super::home::first_line(&crate::suggest::decoded(said)));
    let mut r = r
        .draggable(move |_: &App| Some(rune::DragPayload::new(Held(me.clone()))))
        .drag_preview(move |_: &App| {
            row()
                .h(h)
                .max_w(280.0)
                .px(12.0)
                .center_y()
                .radius(theme::round(8.0))
                .fill(look.t.bg)
                .border(1.0, look.t.line)
                .shadow(4.0, 16.0, look.t.shade)
                .child(text(words.clone()).font(theme::row()).color(look.t.ink).truncate())
        })
        .accepts_payload(move |_: &App, p: &rune::DragPayload| p.downcast_ref::<Held>().is_some_and(|x| x.0 != on))
        .on_payload_hover(move |s: &mut App, p: &rune::PayloadHover, _: &mut rune::Tx| {
            s.over = p.point().map(|at| (over.clone(), at.y > h / 2.0));
        })
        .on_payload_drop(move |s: &mut App, p: &rune::DragPayload, at: rune::PointerEvent, _: &mut rune::Tx| {
            s.over = None;
            if let Some(x) = p.downcast_ref::<Held>() {
                s.land_queued(&task, &x.0, &to, at.y > h / 2.0);
            }
        })
        .on_payload_drag_end(|s: &mut App, _: rune::PayloadDragOutcome, _: &mut rune::Tx| s.over = None);
    if let Some((_, after)) = app.over.as_ref().filter(|x| x.0 == item) {
        let y = if *after { h - 1.0 } else { -1.0 };
        r = r.child(el().key("lands").absolute(12.0, y).w((l.col - 24.0).min(l.width - l.side - 60.0)).h(2.0).radius(1.0).fill(l.t.run));
    }
    r
}

fn waiting(item: &str, said: &str, mark: &str, id: &str, l: &Look) -> El {
    let open = {
        let (id, item, said) = (id.to_owned(), item.to_owned(), said.to_owned());
        move |s: &mut App, at: rune::PointerPress, tx: &mut rune::Tx| s.queue_menu(&id, &item, &said, at, tx)
    };
    let change = {
        let (id, item, said) = (id.to_owned(), item.to_owned(), said.to_owned());
        move |s: &mut App, tx: &mut rune::Tx| s.edit_queued(&id, &item, &said, tx)
    };
    let one = json!({ "id": id, "itemId": item });
    let (now, of) = (one.clone(), id.to_owned());
    let (gone, task) = (one, id.to_owned());
    row()
        .key(format!("next-{item}"))
        .w_full()
        .h(l.tall(32.0))
        .pl(16.0)
        .pr(4.0)
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .hover_fill(l.t.hov)
        .hover_group()
        // the whole line, so it can be picked up by its words too
        .role("button")
        .label("Change it")
        .on_press(change)
        .on_secondary_press(open)
        .child(text(mark.to_owned()).font(theme::small_b()).color(l.t.mut_).w(34.0).shrink_by(0.0))
        .child(
            text(super::home::first_line(&crate::suggest::decoded(said)))
                .key("change")
                .font(theme::row())
                .color(l.t.ink)
                .grow(1.0)
                .min_w(0.0)
                .truncate(),
        )
        // where there's little room the words are what counts: holding it offers this too
        .children((l.width >= 360.0).then(|| {
            super::desk::act("now", "Send now", l).on_press(move |s: &mut App| {
                s.on(&of).cmd("runtime.queue.sendNow", now.clone(), For::Said("It stops what it's doing and reads this".to_owned()));
            })
        }))
        .child(
            icon_button("drop", &icons::X, "Don't send it", l)
                .size(l.tall(28.0), l.tall(28.0))
                .on_press(move |s: &mut App| s.on(&task).cmd("runtime.queue.cancel", gone.clone(), For::Other)),
        )
}

/// Another task that changes the same files: which one, which files, and a way there.
pub fn overlaps(app: &App, t: &Value, l: &Look) -> Option<El> {
    let list = t.get("overlaps").and_then(Value::as_array).filter(|x| !x.is_empty())?;
    let said =
        |o: &Value| format!("{}{}{}", s(o, "id"), o.get("files").unwrap_or(&Value::Null), o.get("conflicts").unwrap_or(&Value::Null));
    let all: String = list.iter().map(said).collect();
    let id = s(t, "id").to_owned();
    if app.past.passed.get(&id) == Some(&all) {
        return None;
    }
    let o = &list[0];
    let other = s(o, "id").to_owned();
    let title = app.task(&other).map_or("Another task", |t| s(t, "title"));
    let names = |k: &str| {
        let l: Vec<&str> = o.get(k).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
        let short = |p: &str| p.rsplit('/').next().unwrap_or(p).to_owned();
        match l.len() {
            0 => String::new(),
            1 | 2 => l.iter().map(|p| short(p)).collect::<Vec<_>>().join(" and "),
            n => format!("{} and {} more files", short(l[0]), n - 1),
        }
    };
    let clash = names("conflicts");
    let what = if clash.is_empty() { format!("also changes {}", names("files")) } else { format!("conflicts with this in {clash}") };
    let more = if list.len() > 1 { format!(", and {} more tasks do", list.len() - 1) } else { String::new() };
    Some(
        row()
            .key("overlap")
            .w_full()
            .min_h(32.0)
            .pl(16.0)
            .pr(4.0)
            .gap(8.0)
            .center_y()
            .child(ic(&icons::BRANCH, 16.0, if clash.is_empty() { l.t.mut_ } else { l.t.ask }))
            .child(text(format!("“{title}” {what}{more}")).font(theme::row()).color(l.t.ink).grow(1.0).min_w(0.0).truncate())
            .child(
                super::desk::act("overlap-open", "Open it", l).on_press(move |s: &mut App| s.go(crate::state::Page::Task(other.clone()))),
            )
            .child(icon_button("overlap-off", &icons::X, "Hide until something changes", l).size(l.tall(28.0), l.tall(28.0)).on_press(
                move |s: &mut App| {
                    s.past.passed.insert(id.clone(), all.clone());
                },
            )),
    )
}

/// The other runs of the same job, and the way to put them side by side.
pub fn same_job(app: &App, t: &Value, l: &Look) -> Option<El> {
    let group = s(t, "groupId").to_owned();
    let others: Vec<&Value> = app.runs_of(&group).into_iter().filter(|x| s(x, "id") != s(t, "id")).collect();
    let first = others.first()?;
    let who = if others.len() == 1 {
        let (agent, _) = app.named(s(first, "agent"), "");
        if s(first, "agent") == s(t, "agent") { "Another run".to_owned() } else { agent }
    } else {
        format!("{} other agents", others.len())
    };
    let busy = others.iter().any(|x| s(x, "state") == "running");
    let what = match (others.len() > 1, busy) {
        (true, true) => "are on this job too",
        (false, true) => "is on this job too",
        _ => "did this job too",
    };
    Some(
        row()
            .key("same-job")
            .w_full()
            .min_h(l.tall(32.0))
            .pl(16.0)
            .pr(8.0)
            .gap(8.0)
            .center_y()
            .child(ic(&icons::WIDE, 16.0, l.t.mut_))
            .child(text(format!("{who} {what}")).font(theme::row()).color(l.t.ink).grow(1.0).min_w(0.0).truncate())
            .child(super::desk::act("compare", "Compare", l).on_press(move |s: &mut App| s.go(crate::state::Page::Versus(group.clone())))),
    )
}

/// The words a cold reply would cost, once the agent's memory of the conversation has lapsed.
pub fn cold(app: &App, id: &str, l: &Look) -> Option<El> {
    let c = app.got(&format!("cold:{id}")).get("cache").filter(|c| c.is_object())?;
    let gone =
        c.get("cold") == Some(&Value::Bool(true)) || c.get("coldAt").and_then(Value::as_i64).is_some_and(|at| crate::state::now_ms() >= at);
    // while it works its agent has the conversation at hand: what you add costs nothing more
    let works = app.task(id).is_some_and(|t| s(t, "state") == "running");
    if works || !gone || app.drafts.get(id).is_none_or(|d| d.text.trim().is_empty()) {
        return None;
    }
    let of = id.to_owned();
    let n = c.get("tokens").and_then(Value::as_u64).unwrap_or(0);
    Some(
        row()
            .key("cold")
            .w_full()
            .min_h(32.0)
            .px(16.0)
            .gap(8.0)
            .center_y()
            .child(ic(&icons::CLOCK, 16.0, l.t.mut_))
            .child(
                text(format!("After this break, your next message costs about {} more", about(n)))
                    .font(theme::row())
                    .color(l.t.mut_)
                    .grow(1.0)
                    .min_w(0.0)
                    .truncate()
                    .help("Agents keep a conversation at hand for a while. That ran out, so it's read again from the start, once"),
            )
            .child(
                super::desk::act("cold-shorten", "Compact it first", l)
                    .help("The agent sums the conversation up, and reads the summary from then on")
                    .on_press(move |s: &mut App| {
                        s.compact(&of);
                    }),
            ),
    )
}

/// 483214 as "480k tokens".
fn about(n: u64) -> String {
    let n = (n + 5_000) / 10_000 * 10_000;
    if n >= 1_000_000 { format!("{}.{}M tokens", n / 1_000_000, n % 1_000_000 / 100_000) } else { format!("{}k tokens", n / 1000) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_is_due_while_the_agent_works_goes_right_after_it() {
        let x = serde_json::json!({ "at": crate::state::now_ms() - 60_000 });
        let of = |st: &str| super::goes_at(Some(&serde_json::json!({ "state": st })), &x);
        assert_eq!(
            (of("running"), of("waiting"), of("review")),
            ("Right after this".into(), "Once you've answered".into(), "In a moment".into())
        );
        let ahead = serde_json::json!({ "at": crate::state::now_ms() + 3_600_000 });
        assert!(super::goes_at(None, &ahead).contains(':'));
    }

    #[test]
    fn tokens_are_said_roughly() {
        assert_eq!(super::about(483_214), "480k tokens");
        assert_eq!(super::about(1_240_000), "1.2M tokens");
    }
}
