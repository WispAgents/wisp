//! What a task works until, written in the box itself: a line of its own under your words, and who checks it.

use rune::{El, col, el, row, text, text_input};
use wisp_view::model::s;

use super::picker::{face_of, lines, marked, rule, with_icon};
use super::prompt::{effort_name, option};
use super::{Look, ic, icon_button};
use crate::compose::Extra;
use crate::icons;
use crate::state::{Agent, App, Pop};
use crate::theme;

/// The room the line needs to say who checks in words.
const WORDS: f32 = 480.0;

/// Opens the line, in the box's bar.
pub fn button(app: &App, named: bool, l: &Look) -> El {
    let on = app.extra.goal.is_some();
    let ink = if on { l.t.ink } else { l.t.mut_ };
    let r = row()
        .key("set-goal")
        .role("button")
        .label("Goal")
        .help("Keeps working until what you write holds")
        .focusable(true)
        .h(l.tall(32.0))
        .px(8.0)
        .gap(8.0)
        .center_y()
        .shrink_by(0.0)
        .radius(theme::round(8.0))
        .fill(if on { l.t.hov } else { rune::Color::TRANSPARENT })
        .hover_fill(l.t.hov)
        .child(ic(&icons::GOAL, 16.0, ink))
        .on_press(App::write_goal);
    if named { r.child(text("Goal").font(theme::row()).color(ink).nowrap()) } else { r.w(44.0).justify_center() }
}

/// The line: until what, who checks that, and its way out. It stays until it's sent or taken out.
pub fn line(app: &App, has: f32, l: &Look) -> Option<El> {
    let g = app.extra.goal.as_ref()?;
    let t = &l.t;
    let wide = has >= WORDS;
    let tall = l.tall(32.0);
    let field = text_input(g, theme::row())
        .key("goal-in")
        .spellcheck(app.spells)
        .label("Work until")
        .placeholder(if wide { "all tests pass and it works on a phone" } else { "all tests pass" }, t.mut_)
        .color(t.ink)
        .w_full()
        .wrap()
        .on_edit_opt(|s: &mut App| s.extra.goal.as_mut())
        .on_input_key(|s: &mut App, e: &rune::KeyEvent, tx: &mut rune::Tx| {
            let empty = s.extra.goal.as_ref().is_none_or(|g| g.text.is_empty());
            match &e.key {
                rune::Key::Enter if e.mods.cmd || (!e.mods.shift && s.goal_sends()) => s.enter_goal(tx),
                // held down to clear the line, it stops there: the next words are the prompt's
                rune::Key::Backspace if empty && tx.key_repeat() => {}
                rune::Key::Escape | rune::Key::Backspace if empty => {
                    s.drop_goal();
                    tx.focus("prompt", false);
                }
                rune::Key::Escape => tx.focus("prompt", false),
                _ => return false,
            }
            true
        });
    let line = row()
        .key("goal-line")
        .w_full()
        .gap(8.0)
        .items_start()
        .child(el().h(tall).center().shrink_by(0.0).child(ic(&icons::GOAL, 16.0, t.ink)))
        .child(row().h(tall).center_y().shrink_by(0.0).child(text("Until").font(theme::row_b()).color(t.ink).nowrap()))
        .child(el().grow(1.0).min_w(0.0).py((tall - 20.0) / 2.0).child(super::tall("goal-box", 100.0, field)))
        .child(who(app, wide, l))
        .child(icon_button("goal-off", &icons::X, "Remove the goal", l).size(tall, tall).on_press(|s: &mut App, tx: &mut rune::Tx| {
            s.drop_goal();
            tx.focus("prompt", false);
        }));
    Some(line)
}

/// The agent the task runs on: it checks itself unless you say who does.
fn itself(app: &App) -> String {
    if app.starts() { app.pick.agent.clone() } else { app.run_of(app.draft_key()).agent }
}

fn mark(app: &App, j: &str, l: &Look) -> El {
    let logo = face_of(j.split('/').next().unwrap_or_default(), l).unwrap_or((&icons::CREW, l.t.mut_));
    app.member(j).map_or_else(|| ic(logo.0, 16.0, logo.1), |m| super::crew::face(m, 18.0))
}

fn who(app: &App, wide: bool, l: &Look) -> El {
    let own = itself(app);
    let judges = &app.extra.judges;
    let says = match &judges[..] {
        [] => "Checks itself".to_owned(),
        [one] => format!("Checked by {}", name(app, one)),
        more => format!("Checked by {}", more.len()),
    };
    let marks = if judges.is_empty() { vec![mark(app, &own, l)] } else { judges.iter().take(3).map(|j| mark(app, j, l)).collect() };
    let marks = if wide { marks } else { marks.into_iter().take(1).collect() };
    row()
        .key("goal-who")
        .role("button")
        .label(format!("{says}. Change who checks"))
        .help("Who checks it after every round")
        .focusable(true)
        .h(l.tall(32.0))
        .px(8.0)
        .gap(6.0)
        .center_y()
        .shrink_by(0.0)
        .radius(theme::round(8.0))
        .fill(if app.pop == Some(Pop::Goal) { l.t.hov } else { rune::Color::TRANSPARENT })
        .hover_fill(l.t.hov)
        .children(marks)
        .children((!wide && judges.len() > 1).then(|| text(judges.len().to_string()).font(theme::row()).color(l.t.mut_)))
        .children(wide.then(|| text(says).font(theme::row()).color(l.t.mut_).max_w(200.0).truncate()))
        .on_press(|s: &mut App, tx: &mut rune::Tx| {
            s.pop_more = false;
            s.open_pop(Pop::Goal, tx);
        })
}

/// A judge as people read it: "Claude Code, Opus, high", or a crew member's name.
fn name(app: &App, j: &str) -> String {
    if let Some(m) = app.member(j) {
        return s(m, "name").to_owned();
    }
    let (agent, model, effort) = wisp_goal_api::parts(j);
    let (a, m) = app.named(&agent, &model);
    let mut name = if a.is_empty() { agent } else { a };
    for part in [m, if effort.is_empty() { String::new() } else { effort_name(&effort).to_lowercase() }] {
        if !part.is_empty() && part != "Default" {
            name = format!("{name}, {part}");
        }
    }
    name
}

/// Which agent and model a judge is, whatever it thinks with.
fn is(j: &str, agent: &str, model: &str) -> bool {
    let (a, m, _) = wisp_goal_api::parts(j);
    a == agent && m == model
}

/// Who can check it: the agent itself, any agent with its model on the right, your crew.
pub fn checkers(app: &App, l: &Look) -> El {
    let x = &app.extra;
    if let Some(a) = app.agents.iter().find(|a| app.pop_more && a.id == app.pop_agent) {
        return models(x, a, l);
    }
    let own = option("check-itself", "Whoever does the work", Some("The same agent, in a quick look on the side"), x.judges.is_empty(), l);
    let mut rows = vec![marked(mark(app, &itself(app), l), own).on_press(|s: &mut App| {
        s.extra.judges.clear();
        s.extra.judged = true;
    })];
    rows.extend(app.agents.iter().filter(|a| !a.out).map(|a| agent(x, a, l)));
    for m in &app.crew {
        let id = s(m, "id").to_owned();
        let on = x.judges.contains(&id);
        rows.push(
            marked(super::crew::face(m, 18.0), option(&format!("check-{id}"), s(m, "name"), None, on, l))
                .on_press(move |s: &mut App| s.check_with(&id)),
        );
    }
    let votes = row().key("vote").w_full().h(44.0).px(16.0).gap(4.0).center_y();
    let votes = if x.judges.len() > 1 {
        votes.child(text("Enough to agree").font(theme::row()).color(l.t.mut_).nowrap()).child(el().grow(1.0)).children(agree(x, l))
    } else {
        votes.child(text("Pick several and they vote").font(theme::small()).color(l.t.mut_))
    };
    let usual = !app.judges.is_null() && app.usual_judges();
    let always = option("judge-always", "Check every goal like this", None, usual, l);
    let always = if usual || app.judges.is_null() { always } else { always.on_press(|s: &mut App| s.always_judge()) };
    let always = el().w_full().px(6.0).py(4.0).child(always);
    col().w_full().child(lines(rows)).child(rule(l)).child(votes).child(rule(l)).child(always)
}

/// One agent: a press picks it as it is, its model is a press of its own.
fn agent(x: &Extra, a: &Agent, l: &Look) -> El {
    let picked: Vec<&String> = x.judges.iter().filter(|j| j.split('/').next() == Some(a.id.as_str())).collect();
    let named = |j: &String| {
        let model = wisp_goal_api::parts(j).1;
        a.models.iter().find(|m| m.0 == model).map_or_else(|| model.clone(), |m| m.1.clone())
    };
    let model = match &picked[..] {
        [] => "Default".to_owned(),
        [one] => Some(named(one)).filter(|x| !x.is_empty()).unwrap_or_else(|| "Default".to_owned()),
        more => format!("{} models", more.len()),
    };
    let (id, of) = (a.id.clone(), a.id.clone());
    let pick = with_icon(
        face_of(&a.id, l).unwrap_or((&icons::CREW, l.t.mut_)),
        option(&format!("check-{}", a.id), &a.name, None, !picked.is_empty(), l),
    )
    .on_press(move |s: &mut App| s.check_with(&id));
    let more = row()
        .key(format!("check-model-{}", a.id))
        .role("button")
        .label(format!("{}'s model: {model}", a.name))
        .focusable(true)
        .h(l.tall(32.0))
        .w(124.0)
        .px(8.0)
        .gap(4.0)
        .center_y()
        .justify_end()
        .shrink_by(0.0)
        .radius(theme::round(8.0))
        .hover_fill(l.t.hov)
        .child(text(model).font(theme::row()).color(l.t.mut_).truncate().shrink().min_w(0.0))
        .child(ic(&icons::NEXT, 12.0, l.t.mut_))
        .on_press(move |s: &mut App| {
            s.pop_agent.clone_from(&of);
            s.pop_more = true;
        });
    row().w_full().center_y().child(pick.grow(1.0).shrink().min_w(0.0)).children((a.models.len() > 1).then_some(more))
}

fn models(x: &Extra, a: &Agent, l: &Look) -> El {
    let back = row()
        .key("check-back")
        .role("menuitem")
        .label(format!("{}. Back to who checks", a.name))
        .focusable(true)
        .w_full()
        .h(l.tall(40.0))
        .px(16.0)
        .gap(8.0)
        .center_y()
        .child(ic(&icons::BACK, 16.0, l.t.mut_))
        .child(text(a.name.clone()).font(theme::row_b()).color(l.t.ink).truncate())
        .on_press(|s: &mut App| s.pop_more = false);
    let rows = a.models.iter().map(|(m, name)| {
        let (id, m) = (a.id.clone(), m.clone());
        let name = if m.is_empty() { "Default" } else { name };
        option(&format!("check-{id}/{m}"), name, None, x.judges.iter().any(|j| is(j, &id, &m)), l)
            .on_press(move |s: &mut App| s.check_model(&id, &m))
    });
    col().w_full().child(back).child(rule(l)).child(lines(rows.collect()))
}

/// How many of those who check have to agree.
fn agree(x: &Extra, l: &Look) -> Vec<El> {
    let n = x.judges.len();
    let now = if x.vote.is_empty() { "majority" } else { &x.vote };
    let (all, any) = if n == 2 { ("Both", "Either") } else { ("All", "Any") };
    let each = [("majority", format!("{} of {n}", n / 2 + 1)), ("all", all.to_owned()), ("any", any.to_owned())];
    // most of two is both of them
    let each = each.into_iter().filter(|(v, _)| n != 2 || *v != "majority");
    each.map(|(v, name)| {
        let on = now == v || (n == 2 && v == "all" && now == "majority");
        text(name)
            .key(format!("vote-{v}"))
            .role("radio")
            .checked(on)
            .focusable(true)
            .font(if on { theme::row_b() } else { theme::row() })
            .color(if on { l.t.ink } else { l.t.mut_ })
            .nowrap()
            .px(8.0)
            .py(4.0)
            .radius(theme::round(8.0))
            .fill(if on { l.t.hov } else { rune::Color::TRANSPARENT })
            .hover_fill(l.t.hov)
            .on_press(move |s: &mut App| v.clone_into(&mut s.extra.vote))
    })
    .collect()
}

/// The most judges a goal can have, as the wisp has it.
const JUDGES: usize = 5;

impl App {
    /// An agent or a crew member checks it, or no longer does.
    fn check_with(&mut self, who: &str) {
        let had = self.extra.judges.len();
        self.extra.judges.retain(|j| j.split('/').next() != Some(who));
        if self.extra.judges.len() == had {
            self.check_model(who, "");
        }
        self.extra.judged = true;
    }

    fn check_model(&mut self, agent: &str, model: &str) {
        let list = &mut self.extra.judges;
        self.extra.judged = true;
        if let Some(i) = list.iter().position(|j| is(j, agent, model)) {
            list.remove(i);
        } else if list.len() < JUDGES {
            list.push(if model.is_empty() { agent.to_owned() } else { format!("{agent}/{model}") });
        } else {
            self.say(format!("A goal has {JUDGES} checkers at most"));
        }
    }
}

/// Whether the task works towards a goal now: the line over the box says so, and changes it.
pub fn stands(app: &App) -> bool {
    !app.starts() && app.task(app.draft_key()).is_some_and(super::work::aims)
}

#[cfg(test)]
mod tests {
    use rune::{Env, Key, KeyEvent, Mods, Runtime};
    use serde_json::json;
    use wisp_protocol::Row;

    use crate::link::{Link, News};
    use crate::state::{App, Page};

    /// The window hears a key before the line does: there Escape would leave the task.
    #[test]
    fn escape_in_the_line_is_the_lines_own() {
        let mut rt = Runtime::new(App::with(Link::offline()), crate::ui::view, (1100.0, 760.0), Env::new(true, 2.0));
        let row = json!({ "id": "t", "agent": "claude", "state": "review", "title": "Fix the login", "created_at": 1, "updated_at": 2,
            "body": { "cwd": "/code/web" }, "summary": { "project": "web", "status": "review" } });
        rt.update(move |s, tx| {
            s.hear(vec![News::Snapshot("list".to_owned(), vec![Row { e: "session".to_owned(), id: "t".to_owned(), v: row }])]);
            s.go(Page::Task("t".to_owned()));
            s.write_goal(tx);
        });
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
        rt.update(|s, tx| {
            assert_eq!(tx.focused(), Some("goal-in"));
            assert!(!crate::on_key(s, &KeyEvent { key: Key::Escape, mods: Mods::default() }, tx));
            assert_eq!(s.page, Page::Task("t".to_owned()));
        });
    }
}
