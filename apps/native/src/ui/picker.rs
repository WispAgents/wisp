//! The lists that open over the page from the prompt box: they float beside what opened them, and nothing under them moves.

use rune::{Align, El, Icon, Side, col, el, row, text, text_input};
use serde_json::{Value, json};
use wisp_view::model::s;

use super::prompt::{MODES, effort_name, option, pick_files};
use super::{Look, ic, words};
use crate::compose::Place;
use crate::desk::Kind;
use crate::goes::{Goes, Places};
use crate::icons;
use crate::link::For;
use crate::state::{Agent, App, Page, Pop};
use crate::theme;

/// The most judges a goal can have, as the wisp has it.
const JUDGES: usize = 5;

/// What the list is for: the open task, or something new.
fn on(app: &App) -> Option<&str> {
    match &app.page {
        _ if app.pop_for == Goes::Side => app.beside.as_ref().map(|b| b.t.task.as_str()),
        _ if app.pop_for != Goes::Box => None,
        Page::Task(id) => Some(id),
        _ => None,
    }
}

/// What a list is called, for who hears it.
const fn called(pop: Pop) -> &'static str {
    match pop {
        Pop::Agent => "Agent and model",
        Pop::Mode => "What it may do",
        Pop::Project => "Project",
        Pop::Place => "Computer",
        Pop::Plus => "Add",
        Pop::Team | Pop::Helpers => "Helpers",
        Pop::Also => "Several agents",
        Pop::Ways => "Two ways",
        Pop::Folders => "Folders",
        Pop::Recipes => "Recipes",
        Pop::When => "When",
        Pop::Issue => "Issues",
        Pop::Goal | Pop::Aim => "Goal",
        Pop::Ships => "Pull requests and runs",
    }
}

/// The open list, where it belongs. `lift`: how far the box reaches over the pickers in it.
pub fn view(app: &App, pop: Pop, lift: Option<f32>, l: &Look) -> El {
    let id = on(app);
    let its = match &app.pop_for {
        Goes::Field(id) => format!("set-f-{id}"),
        Goes::Cleans => "set-cleans".to_owned(),
        Goes::Box | Goes::Side | Goes::Helper | Goes::Also => String::new(),
    };
    let (key, w): (&str, f32) = match pop {
        Pop::Also | Pop::Agent if app.pop_for != Goes::Box && app.pop_for != Goes::Side => ("plus", 560.0),
        Pop::Agent | Pop::Also => ("pick-agent", 560.0),
        Pop::Mode => ("pick-mode", 320.0),
        Pop::Project => ("pick-project", 340.0),
        Pop::Place => ("pick-place", 360.0),
        Pop::Team | Pop::Folders | Pop::Recipes => ("plus", 380.0),
        Pop::Goal | Pop::Issue | Pop::Ways => ("plus", 460.0),
        Pop::Plus | Pop::When => ("plus", 330.0),
        Pop::Aim => ("goal-chip", 520.0),
        Pop::Helpers => ("helpers-all", 560.0),
        Pop::Ships => ("ship-0", 560.0),
    };
    let body = match pop {
        Pop::Agent | Pop::Also => agents(app, id, l),
        Pop::Mode => modes(app, id, l),
        Pop::Project => projects(app, l),
        Pop::Place if !its.is_empty() => spots(app, l),
        Pop::Place => id.map_or_else(|| places(app, l), |id| goes_on(app, id, l)),
        Pop::Plus => pluses(app, id, l),
        Pop::Team => super::team::view(app, l),
        Pop::Ways => super::ways::ways(app, l),
        Pop::Folders => super::ways::folders(app, l),
        Pop::Recipes => super::autos::kept(app, l),
        Pop::When => whens(app, l),
        Pop::Issue => issues(app, l),
        Pop::Goal => goal(app, id, l),
        Pop::Aim => id.map_or_else(el, |id| super::work::goal_list(app, id, l)),
        Pop::Helpers => id.map_or_else(el, |id| super::work::helpers_list(app, id, l)),
        Pop::Ships => id.map_or_else(el, |id| super::work::ship_list(app, id, l)),
    };
    let menu = col()
        .key("pop")
        .role("menu")
        .label(called(pop))
        .w(w.min(l.width - 24.0))
        .radius(theme::round(12.0))
        .fill(l.t.bg)
        .border(1.0, l.t.line)
        .shadow(12.0, 36.0, l.t.shade)
        .hit()
        .child(body.shrink().min_h(0.0));
    // under what opened it, in a form or among settings
    if !its.is_empty() {
        return menu.anchored_fit(its, Side::Bottom, Align::End, 6.0).anchored_margin(12.0);
    }
    // over the box beside, whole: its panel is narrow
    if app.pop_for == Goes::Side {
        return menu.anchored_fit("side-box", Side::Top, Align::End, 6.0).anchored_margin(12.0);
    }
    // the plus stands at the box's own edge, so what it opens can sit right on the box
    if key == "plus" {
        return menu.anchored_fit("box", Side::Top, Align::Start, 6.0).anchored_margin(12.0);
    }
    // these stand over the box, so nothing typed comes between them and what they open
    if matches!(key, "pick-project" | "pick-place" | "goal-chip" | "helpers-all" | "ship-0") {
        return menu.anchored_fit(key, Side::Top, Align::Start, 6.0).anchored_margin(12.0);
    }
    // over the box, not over what's written in it: as far up as the box, however tall it is, reaches over what opened it
    menu.anchored_fit(key, Side::Top, Align::Start, lift.unwrap_or(40.0) + 6.0).anchored_margin(12.0)
}

/// What `@` and `/` offer, over the box they're typed in.
#[must_use]
pub fn offered(x: &crate::suggest::Suggest, l: &Look) -> El {
    let mut c = col()
        .key("offered")
        .role("menu")
        .w(460.0_f32.min(l.width - 24.0))
        .padding(6.0)
        .radius(theme::round(12.0))
        .fill(l.t.bg)
        .border(1.0, l.t.line)
        .shadow(12.0, 36.0, l.t.shade)
        .hit();
    for (i, it) in x.items.iter().enumerate() {
        let mut r = row()
            .key(format!("offer-{i}"))
            .role("menuitem")
            .label(format!("{} {}", it.label, it.detail))
            .w_full()
            .h(l.tall(32.0))
            .px(12.0)
            .gap(8.0)
            .center_y()
            .radius(theme::round(8.0))
            .my(1.0)
            .hover_fill(l.t.hov)
            .child(text(it.label.clone()).font(theme::row()).color(l.t.ink).shrink().truncate())
            .child(text(it.detail.clone()).font(theme::small()).color(l.t.mut_).grow(1.0).min_w(40.0).truncate());
        if i == x.at {
            r = r.fill(l.t.hov);
        }
        c = c.child(r.on_press(move |s: &mut App, tx: &mut rune::Tx| s.pick_suggest(i, tx)));
    }
    c.anchored_fit("box", Side::Top, Align::Start, 6.0).anchored_margin(12.0)
}

/// A list that scrolls when it's long.
pub fn lines(rows: Vec<El>) -> El {
    col()
        .key("lines")
        .w_full()
        .shrink()
        .min_h(0.0)
        .max_h(360.0)
        .padding(6.0)
        .scroll(rune::ScrollSpec::default())
        .scroll_edge_fade(24.0)
        .children(rows)
}

pub fn head(name: &str, l: &Look) -> El {
    text(name.to_owned()).font(theme::small_b()).color(l.t.mut_).px(12.0).pt(8.0).pb(4.0)
}

/// What you type to find something in the list.
fn search(app: &App, hint: &str, l: &Look) -> El {
    row().w_full().h(40.0).px(16.0).gap(8.0).center_y().child(ic(&icons::SEARCH, 16.0, l.t.mut_)).child(
        text_input(&app.pop_q, theme::row())
            .single_line()
            .key("pop-q")
            .py(2.0)
            .label(hint.to_owned())
            .placeholder(hint.to_owned(), l.t.mut_)
            .color(l.t.ink)
            .grow(1.0)
            .min_w(0.0)
            .on_edit(|s: &mut App| &mut s.pop_q)
            .on_submit(|s: &mut App, tx: &mut rune::Tx| s.pick_first(tx)),
    )
}

pub fn rule(l: &Look) -> El {
    el().w_full().h(1.0).fill(l.t.line)
}

fn has(q: &str, words: &str) -> bool {
    let words = words.to_lowercase();
    q.split_whitespace().all(|w| words.contains(&w.to_lowercase()))
}

/// Every model whose name or agent has these words, in the agents' order.
fn found<'a>(app: &'a App, q: &str) -> Vec<(&'a Agent, &'a (String, String))> {
    let not = app.asks_runs().not;
    app.agents
        .iter()
        .filter(|a| a.id != not)
        .flat_map(|a| a.models.iter().map(move |m| (a, m)))
        .filter(|(a, m)| app.offers_run(&a.id, &m.0))
        .filter(|(a, m)| has(q, &format!("{} {} {}", a.name, m.1, m.0)))
        .collect()
}

impl App {
    fn issues_from(&mut self, from: &str) {
        from.clone_into(&mut self.issue_from);
        self.pop_q = rune::TextEdit::new("");
        self.read_issues();
    }

    /// Opens one of the prompt's lists, or closes it.
    pub fn open_pop(&mut self, pop: Pop, tx: &mut rune::Tx) {
        if self.pop == Some(pop) {
            self.pop = None;
            return;
        }
        self.pop = Some(pop);
        self.pop_for = if pop == Pop::Also { Goes::Also } else { Goes::Box };
        self.pop_q = rune::TextEdit::new("");
        self.pop_more = false;
        let id = on(self).map(str::to_owned);
        match pop {
            Pop::Agent | Pop::Also => {
                self.pop_agent = id.map_or_else(|| self.pick.agent.clone(), |id| self.run_of(&id).agent);
                if self.pop_agent.is_empty() {
                    self.pop_agent = self.agents.first().map_or_else(String::new, |a| a.id.clone());
                }
                self.read("limits", "budget.planWindows", json!({}));
                self.ask_agents();
                self.preview_auto();
                self.ask_default();
            }
            Pop::Place => self.read("dests", "sandbox.dest.list", json!({})),
            Pop::Issue => self.read_issues(),
            Pop::Recipes => self.read_recipes(),
            Pop::Goal if self.extra.goal.is_none() => {
                let had = id.and_then(|id| self.goal_of(&id));
                self.extra.judged = had.is_some();
                let (words, judges, vote) = had.unwrap_or_default();
                self.extra.goal = Some(rune::TextEdit::new(words));
                (self.extra.judges, self.extra.vote) = (judges, vote);
                self.ask_judges();
            }
            _ => {}
        }
        match pop {
            Pop::Agent | Pop::Also | Pop::Project => tx.focus_when_shown("pop-q", true),
            Pop::Goal => tx.focus_when_shown("goal-in", false),
            _ => {}
        }
    }

    /// A list closed without picking: a goal nobody wrote isn't one.
    pub fn close_pop(&mut self) {
        if self.extra.goal.as_ref().is_some_and(|g| g.text.trim().is_empty()) {
            self.drop_goal();
        }
        self.pop = None;
    }

    pub fn drop_goal(&mut self) {
        self.extra.goal = None;
        self.extra.judges.clear();
        self.extra.vote.clear();
        self.extra.judged = false;
    }

    /// The open task's goal: its words, who judges it, and how they vote.
    fn goal_of(&self, id: &str) -> Option<(String, Vec<String>, String)> {
        let g = self.task(id)?.get("goal").filter(|g| g.is_object())?;
        Some((s(g, "text").to_owned(), crate::compose::judges_in(g), s(g, "vote").to_owned()))
    }

    pub fn preview_auto(&mut self) {
        let words = self.drafts.get(self.draft_key()).map_or_else(String::new, |d| d.text.clone());
        self.read("auto-pick", "router.preview", json!({ "prompt": words }));
    }

    /// Which model an agent runs when you leave it to its own settings: it reads them itself, for the folder the task
    /// starts in.
    fn ask_default(&mut self) {
        let agent = self.pop_agent.clone();
        if agent == AUTO || agent == RECENT || !self.agents.iter().any(|a| a.id == agent && !a.out) {
            return;
        }
        let cwd = match on(self) {
            Some(id) => self.task(id).map_or("", |t| s(t, "cwd")).to_owned(),
            None => self.projects().list.iter().find(|p| p.id == self.pick.project).map_or_else(String::new, |p| p.path.clone()),
        };
        let mut args = json!({ "agent": agent });
        if !cwd.is_empty() {
            args["cwd"] = json!(cwd);
        }
        self.read(&format!("default-{agent}"), "runtime.defaultModel", args);
    }

    /// Enter in a search takes the first thing it found.
    fn pick_first(&mut self, tx: &mut rune::Tx) {
        let q = self.pop_q.text.clone();
        match self.pop {
            Some(Pop::Issue) => {
                let first = shown_issues(self, q.trim()).next().map(|x| x.0);
                match first {
                    Some(i) => self.from_issue(i, tx),
                    None => self.read_issues(),
                }
            }
            Some(Pop::Agent | Pop::Also) => {
                if let Some((a, m)) = found(self, &q).first().map(|(a, m)| (a.id.clone(), m.0.clone())) {
                    self.choose(&a, &m);
                }
                return self.picked_one(tx);
            }
            Some(Pop::Project) => {
                let mine = self.only_here().into_iter().map(|p| p.0);
                if let Some(p) = self.projects().list.iter().map(|p| p.id.clone()).chain(mine).find(|p| has(&q, p)) {
                    self.pick.project = p;
                }
            }
            _ => return,
        }
        self.pop = None;
        tx.focus("prompt", false);
    }

    fn choose(&mut self, agent: &str, model: &str) {
        if !self.pop_for.is_box() {
            let effort = self.run_there().effort;
            self.give_run(agent, model, &effort);
            return self.picked_before(agent, model);
        }
        let id = on(self).map(str::to_owned);
        let effort = id.as_deref().map_or_else(|| self.pick.effort.clone(), |id| self.run_of(id).effort);
        self.run_on(id.as_deref(), agent, model, &effort);
        self.picked_before(agent, model);
        if id.is_none() {
            agent.clone_into(&mut self.pop_agent);
        }
    }
}

/// The part of its plan an agent has used, the fullest window of the account it runs on.
pub fn used(app: &App, agent: &str) -> Option<f64> {
    let list = app.got("limits").as_array()?;
    list.iter().filter(|w| s(w, "agent") == agent).filter_map(|w| w.get("used").and_then(Value::as_f64)).max_by(f64::total_cmp)
}

/// The agents wisp can run that aren't on this computer.
fn missing(app: &App) -> Vec<&Value> {
    let all = app.got("agents").as_array().into_iter().flatten();
    all.filter(|a| a.get("available") != Some(&Value::Bool(true)) && a.get("signedIn") != Some(&Value::Bool(false)))
        .filter(|a| !app.agents.iter().any(|x| x.id == s(a, "id")) && a.pointer("/setup/command").is_some())
        .collect()
}

/// Agents beside their models; how hard it thinks under both.
fn agents(app: &App, id: Option<&str>, l: &Look) -> El {
    let own = !app.pop_for.is_box();
    let (asks, now) = (app.asks_runs(), if own { app.run_there() } else { id.map_or_else(|| app.pick.clone(), |id| app.run_of(id)) });
    let q = app.pop_q.text.trim().to_owned();
    let mut c = col().w_full().child(search(app, "Search agents and models", l)).child(rule(l));
    if app.agents.is_empty() {
        let get = missing(app).into_iter().map(|a| super::agents::to_get(a, l)).collect();
        let c = c.child(words("none", "No coding agent on this computer yet.", theme::row(), l.t.mut_).px(16.0).py(12.0)).child(lines(get));
        return c.child(rule(l)).child(manage(l));
    }
    if q.is_empty() {
        let mut left = col()
            .key("pop-agents")
            .w(if l.phone { 150.0 } else { 210.0 })
            .shrink_by(0.0)
            .h_full()
            .padding(6.0)
            .gap(1.0)
            .scroll(rune::ScrollSpec::default());
        if !app.picks("recent").is_empty() || !app.picks("favourites").is_empty() {
            left = left.child(agent_row(RECENT, "Recent", None, (&icons::CLOCK, l.t.mut_), app.pop_agent == RECENT, false, l));
        }
        if !asks.usual.is_empty() {
            left = left.child(usual(&asks.usual, now.agent.is_empty(), l));
        }
        if !own && id.is_none() && app.conf("runtime.auto") == &Value::Bool(true) {
            let open = app.pop_agent == AUTO;
            left = left.child(agent_row(
                AUTO,
                "Auto",
                Some("Picks for you".to_owned()),
                (&icons::AGAIN, l.t.mut_),
                open,
                now.agent == AUTO,
                l,
            ));
        }
        for a in app.agents.iter().filter(|a| a.id != asks.not) {
            let logo = crate::logos::of(&a.id, &l.t).unwrap_or((&icons::CREW, l.t.mut_));
            let gone = if a.out { Some("Signed out".to_owned()) } else { used(app, &a.id).map(plan_used) };
            left = left.child(agent_row(&a.id, &a.name, gone, logo, app.pop_agent == a.id, now.agent == a.id, l));
        }
        // a form left for another page would close
        if !own && !missing(app).is_empty() {
            let logo = (&icons::PLUS, l.t.mut_);
            left = left.child(agent_row(MISSING, "Get another", None, logo, app.pop_agent == MISSING, false, l));
        }
        let mut right = col().key(format!("models-{}", app.pop_agent)).grow(1.0).min_w(0.0).h_full().padding(6.0).gap(1.0);
        right = right.scroll(rune::ScrollSpec::default());
        if app.pop_agent == AUTO {
            right = right.child(super::autopick::view(app, l));
        } else if app.pop_agent == MISSING {
            right = right.children(missing(app).into_iter().map(|a| super::agents::to_get(a, l)));
        } else if app.pop_agent == RECENT {
            right = right.children(recent(app, &now, l));
        } else if let Some(a) = app.agents.iter().find(|a| a.id == app.pop_agent) {
            if a.out {
                right = right.child(signed_out(a, l));
            } else {
                for m in a.models.iter().filter(|m| app.offers_run(&a.id, &m.0)) {
                    right = right.child(model(app, a, m, None, &now, l));
                }
            }
        }
        // a low window takes its room from here
        let both = row().w_full().h(300.0).shrink().min_h(0.0);
        c = c.child(both.child(left).child(el().w(1.0).h_full().fill(l.t.line)).child(right));
    } else {
        let list = found(app, &q);
        let rows = if list.is_empty() {
            vec![words("none", "No agent or model by that name", theme::row(), l.t.mut_).px(12.0).py(8.0)]
        } else {
            list.into_iter().take(40).map(|(a, m)| model(app, a, m, crate::logos::of(&a.id, &l.t), &now, l)).collect()
        };
        c = c.child(lines(rows).h(300.0));
    }
    let levels = thinking(app, id, &now, l).filter(|_| app.pop_for.is_box() || matches!(app.pop_for, Goes::Field(_)));
    let thinks = app.pop_for.is_box() || matches!(app.pop_for, Goes::Field(_));
    // its room is always there: a list that grew or shrank would move under the pointer
    let none = if app.pop_agent == AUTO { "Auto decides how hard it thinks" } else { "" };
    let none = || row().key("thinking").w_full().h(44.0).px(12.0).center_y().child(text(none).font(theme::small()).color(l.t.mut_));
    if thinks && !matches!(app.pop_agent.as_str(), RECENT | MISSING) || levels.is_some() {
        c = c.child(rule(l)).child(levels.unwrap_or_else(none));
    }
    if own {
        return if app.pop_for == Goes::Also { c.child(rule(l)).child(super::ways::also_says(l)) } else { c };
    }
    if let Some(t) = whose(app, id, &now, l) {
        c = c.child(t.mt(-4.0));
    }
    c.child(rule(l)).child(manage(l))
}

/// The agent that picks the agent.
pub const AUTO: &str = "auto";
/// What you starred, and what you picked lately.
const RECENT: &str = "recent";
/// The agents that aren't on this computer yet.
const MISSING: &str = "missing";

/// The mark of an agent; none while there's no agent.
pub fn face_of(agent: &str, l: &Look) -> Option<(&'static Icon, rune::Color)> {
    (!agent.is_empty()).then(|| crate::logos::of(agent, &l.t).unwrap_or((&icons::CREW, l.t.mut_)))
}

/// Naming no agent: whoever asked says what comes of that.
fn usual(name: &str, on: bool, l: &Look) -> El {
    option("agent-usual", name, None, on, l).py(8.0).on_press(|s: &mut App, tx: &mut rune::Tx| {
        s.give_run("", "", "");
        s.picked_one(tx);
    })
}

fn recent(app: &App, now: &crate::state::Pick, l: &Look) -> Vec<El> {
    let of = |which: &str| -> Vec<El> {
        let not = app.asks_runs().not;
        let found = app.picks(which).into_iter().filter(|x| x.0 != not && app.offers_run(&x.0, &x.1)).filter_map(|(a, m)| {
            let a = app.agents.iter().find(|x| x.id == a)?;
            let m = a.models.iter().find(|x| x.0 == m)?;
            Some(model(app, a, m, crate::logos::of(&a.id, &l.t), now, l))
        });
        found.collect()
    };
    let (stars, lately) = (of("favourites"), of("recent"));
    let mut v = Vec::new();
    if !stars.is_empty() {
        v.push(col().key("starred").w_full().gap(1.0).child(head("Starred", l)).children(stars));
    }
    if !lately.is_empty() {
        v.push(col().key("lately").w_full().gap(1.0).child(head("Lately", l)).children(lately));
    }
    v
}

fn agent_row(id: &str, name: &str, says: Option<String>, logo: (&'static Icon, rune::Color), open: bool, picked: bool, l: &Look) -> El {
    let me = id.to_owned();
    let mut names = col().grow(1.0).min_w(0.0).child(text(name.to_owned()).font(theme::row_b()).color(l.t.ink).truncate());
    let heard = says.as_ref().map_or_else(|| name.to_owned(), |x| format!("{name}, {x}"));
    names = names.children(says.map(|x| text(x).font(theme::small()).color(l.t.mut_).truncate()));
    let mut r = row()
        .key(format!("agent-{id}"))
        .role("menuitem")
        .label(heard)
        .focusable(true)
        .w_full()
        .min_h(l.tall(36.0))
        .py(4.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .my(1.0)
        .hover_fill(l.t.hov)
        .child(ic(logo.0, 20.0, logo.1))
        .child(names)
        .children((picked && !l.phone).then(|| ic(&icons::CHECK, 14.0, l.t.fin)))
        .on_press(move |s: &mut App| {
            me.clone_into(&mut s.pop_agent);
            s.ask_default();
            if me == AUTO {
                AUTO.clone_into(&mut s.pick.agent);
                s.auto_shown = true;
                s.pick.model.clear();
                s.pick.effort.clear();
                s.pick_kept = true;
                s.keep_pick();
            }
        });
    if open {
        r = r.fill(l.t.up);
    }
    r
}

fn model(app: &App, a: &Agent, m: &(String, String), logo: Option<(&'static Icon, rune::Color)>, now: &crate::state::Pick, l: &Look) -> El {
    let (agent, id) = (a.id.clone(), m.0.clone());
    let also = app.pop_for == Goes::Also && app.extra.also.iter().any(|x| x.0 == a.id && x.1 == m.0);
    let picked = also || now.agent == a.id && now.model == m.0;
    let starred = app.picks("favourites").iter().any(|x| x.0 == a.id && x.1 == m.0);
    let (sa, sm) = (a.id.clone(), m.0.clone());
    let star = el()
        .key("star")
        .role("button")
        .label(if starred { "Take the star away" } else { "Star it" })
        .help(if starred { "Take the star away" } else { "Star it" })
        .focusable(true)
        .size(l.tall(24.0), l.tall(24.0))
        .center()
        .group_opacity(if starred || l.finger { 1.0 } else { 0.0 }, 1.0)
        .child(ic(if starred { &icons::STARRED } else { &icons::STAR }, 14.0, if starred { l.t.ink } else { l.t.mut_ }))
        .on_press(move |s: &mut App| s.star(&sa, &sm));
    let hint = a.models.iter().position(|x| x.0 == m.0).and_then(|i| a.hints.get(i)).cloned().unwrap_or_default();
    let own = app.got(&format!("default-{}", a.id)).as_str().filter(|x| m.0.is_empty() && !x.is_empty());
    let hint = own.map_or(hint, |x| format!("{x} now"));
    let hint = if l.phone || logo.is_some() { String::new() } else { hint };
    let named = if logo.is_some() { format!("{}, {}", a.name, m.1) } else { m.1.clone() };
    row()
        .key(format!("{}:{}", a.id, m.0))
        .role("menuitemradio")
        .label(if hint.is_empty() { named.clone() } else { format!("{named}. {hint}") })
        .focusable(true)
        .w_full()
        .min_h(if l.finger { 44.0 } else { 32.0 })
        .px(if l.phone { 8.0 } else { 12.0 })
        .gap(if l.phone { 4.0 } else { 8.0 })
        .center_y()
        .radius(theme::round(8.0))
        .my(1.0)
        .hover_fill(l.t.hov)
        .hover_group()
        .children(logo.map(|x| ic(x.0, 16.0, x.1)))
        .child(if l.phone {
            text(named).font(theme::row()).color(l.t.ink).truncate().grow(1.0).min_w(0.0)
        } else {
            text(named).font(theme::row()).color(l.t.ink).shrink_by(0.0)
        })
        .children((!l.phone).then(|| text(hint).font(theme::small()).color(l.t.mut_).grow(1.0).min_w(0.0).truncate()))
        .child(star)
        .children(picked.then(|| ic(&icons::CHECK, 14.0, l.t.fin)))
        .on_press(move |s: &mut App, tx: &mut rune::Tx| {
            s.choose(&agent, &id);
            s.picked_one(tx);
        })
}

/// How hard it thinks: the levels of the agent picked, one of them on.
fn thinking(app: &App, id: Option<&str>, now: &crate::state::Pick, l: &Look) -> Option<El> {
    // looking at another one: a level picks that agent with it
    let look = crate::state::Pick { agent: app.pop_agent.clone(), model: String::new(), effort: String::new(), ..now.clone() };
    let picked = app.pop_agent == now.agent;
    let now = if picked { now } else { &look };
    let of = now.agent.as_str();
    let a = app.agents.iter().find(|a| a.id == of).filter(|a| !a.efforts.is_empty())?;
    let each = std::iter::once(String::new()).chain(a.efforts.iter().cloned()).map(|e| {
        let (id, now) = (id.map(str::to_owned), now.clone());
        let name = if e.is_empty() { "Default".to_owned() } else { effort_name(&e) };
        one_of(format!("think-{e}"), name, picked && now.effort == e, l).on_press(move |s: &mut App| {
            if s.pop_for.is_box() {
                s.run_on(id.as_deref(), &now.agent, &now.model, &e);
            } else {
                s.give_run(&now.agent, &now.model, &e);
            }
        })
    });
    Some(choice("Thinking", "levels", each.collect(), l).key("thinking"))
}

/// A row of choices, one of them on.
fn choice(name: &str, key: &'static str, each: Vec<El>, l: &Look) -> El {
    let name = text(name.to_owned()).font(theme::small_b()).color(l.t.mut_).shrink_by(0.0);
    if l.phone {
        // a line of its own, two where the phone is too narrow for one
        let r = row().key(key).w_full().padding(2.0).gap(2.0).radius(theme::round(8.0)).fill(l.t.up).flex_wrap();
        let r = r.children(each.into_iter().map(|e| e.px(6.0).grow(1.0)));
        return col().w_full().px(12.0).py(8.0).gap(8.0).child(name).child(r);
    }
    let r = row().key(key).padding(2.0).gap(2.0).radius(theme::round(8.0)).fill(l.t.up).shrink().flex_wrap().children(each);
    row().w_full().px(12.0).py(8.0).gap(12.0).center_y().justify_between().child(name).child(r)
}

fn one_of(key: String, name: String, on: bool, l: &Look) -> El {
    let b = el().key(key).role("radio").checked(on).focusable(true).px(8.0).h(l.tall(24.0)).center().radius(theme::round(8.0));
    let b = b.child(text(name).font(theme::small_b()).color(if on { l.t.ink } else { l.t.mut_ }).nowrap());
    if on { b.fill(l.t.bg) } else { b }
}

/// Which of the agent's accounts a new task runs on, when it has more than one.
fn whose(app: &App, id: Option<&str>, now: &crate::state::Pick, l: &Look) -> Option<El> {
    if id.is_some() || app.pop_agent != now.agent || app.place != Place::Here {
        return None;
    }
    let list = app.got("accounts").as_array()?.iter().find(|a| s(a, "agent") == now.agent)?.get("accounts")?.as_array()?;
    if list.len() < 2 {
        return None;
    }
    let mut each = vec![
        one_of("account-".to_owned(), "Auto".to_owned(), now.account.is_empty(), l)
            .help("Your saved account. One at its limit is passed over")
            .on_press(|s: &mut App| s.pick.account.clear()),
    ];
    for a in list {
        let me = s(a, "id").to_owned();
        let name = if s(a, "label").is_empty() { s(a, "email") } else { s(a, "label") }.to_owned();
        let state = match s(a, "state") {
            "limit" => ", at its limit",
            "signedOut" => ", signed out",
            _ => "",
        };
        let b = one_of(format!("account-{me}"), format!("{name}{state}"), now.account == me, l);
        each.push(b.on_press(move |s: &mut App| s.pick.account.clone_from(&me)));
    }
    Some(choice("Account", "accounts", each, l))
}

/// An agent that's here, with nobody signed in.
fn signed_out(a: &crate::state::Agent, l: &Look) -> El {
    let id = a.id.clone();
    let says = words("out-says", format!("{} is on this computer, but signed out.", a.name), theme::row(), l.t.mut_);
    col().w_full().px(12.0).py(8.0).gap(12.0).child(says).child(row().child(super::button("pop-sign-in", "Sign in", true, l).on_press(
        move |s: &mut App| {
            s.pop = None;
            s.go(Page::Settings(crate::settings::Part::Agents));
            s.sign_in(&id, "");
        },
    )))
}

fn plan_used(u: f64) -> String {
    // a share of it, 0 to 1
    if u >= 0.995 { "At its limit".to_owned() } else { format!("{:.0}% used", u * 100.0) }
}

fn manage(l: &Look) -> El {
    foot("manage-agents", &icons::GEAR, "Accounts, sign-in and updates", l)
        .on_press(|s: &mut App| s.go(Page::Settings(crate::settings::Part::Agents)))
}

/// The line at the end of a list that leads to where its things are looked after.
pub fn foot(key: &str, i: &'static Icon, name: &str, l: &Look) -> El {
    row()
        .key(key.to_owned())
        .role("menuitem")
        .focusable(true)
        .w_full()
        .h(l.tall(40.0))
        // where the rows over it start: their own room and the list's
        .px(16.0)
        .gap(8.0)
        .center_y()
        .child(ic(i, 16.0, l.t.mut_))
        .child(text(name.to_owned()).font(theme::row()).color(l.t.mut_).grow(1.0).truncate())
        .child(ic(&icons::CHEV, 12.0, l.t.mut_))
}

fn modes(app: &App, id: Option<&str>, l: &Look) -> El {
    let field = app.field_for();
    let usual = field.map(|f| &f.kind).and_then(|k| if let Kind::Mode(x) = k { Some(x.as_str()) } else { None }).filter(|x| !x.is_empty());
    let now = match field {
        Some(f) => f.text.text.as_str(),
        None => id.and_then(|id| app.task(id)).map_or(app.pick.mode.as_str(), |t| s(t, "mode")),
    };
    let now = if now.is_empty() && usual.is_none() { "auto" } else { now };
    let rows = MODES.iter().map(|(m, name, says)| {
        let (on, m) = (id.map(str::to_owned), *m);
        option(m, name, Some(says), now == m, l).on_press(move |s: &mut App, tx: &mut rune::Tx| {
            if s.pop_for.is_box() {
                s.pop = None;
                return s.set_mode(on.as_deref(), m);
            }
            s.set_field(m);
            s.picked_one(tx);
        })
    });
    let none = usual.map(|x| {
        option("mode-usual", x, None, now.is_empty(), l).on_press(|s: &mut App, tx: &mut rune::Tx| {
            s.set_field("");
            s.picked_one(tx);
        })
    });
    let mut rows: Vec<El> = none.into_iter().chain(rows).collect();
    // a task a chat started asks before it acts, until you say more
    if let Some(cap) = id.and_then(|id| app.task(id)).map(|t| s(t, "capped")).filter(|c| !c.is_empty()) {
        let says = format!("A message from a chat started this, so it stays at {} until you pick more here", super::prompt::mode_name(cap));
        rows.push(text(says).key("capped").font(theme::small()).color(l.t.mut_).wrap().w_full().px(12.0).py(8.0));
    }
    lines(rows)
}

fn projects(app: &App, l: &Look) -> El {
    let q = app.pop_q.text.trim();
    let mut rows = Vec::new();
    for p in app.projects().list.iter().filter(|p| has(q, &p.id)) {
        let (name, path) = (p.id.clone(), crate::compose::tilde(&p.path));
        let menu = p.id.clone();
        rows.push(
            option(
                &format!("project-{}", p.id),
                &p.id,
                Some(&path).filter(|p| !p.is_empty()).map(String::as_str),
                app.pick.project == p.id,
                l,
            )
            .on_press(move |s: &mut App| {
                s.pop = None;
                s.picked = true;
                s.pick.project.clone_from(&name);
            })
            .on_secondary_press(move |s: &mut App, at: rune::PointerPress, tx: &mut rune::Tx| s.project_menu(&menu, at, tx)),
        );
    }
    let mine: Vec<_> = app.only_here().into_iter().filter(|p| has(q, &p.0)).collect();
    if let (false, crate::compose::Place::Far(id)) = (mine.is_empty(), &app.place) {
        rows.push(head(&format!("Not on {} yet: it gets them when you send", app.place_name(id)), l));
    }
    for (name, path) in mine {
        let row = option(&format!("project-{name}"), &name, Some(&crate::compose::tilde(&path)), app.pick.project == name, l);
        rows.push(row.on_press(move |s: &mut App| {
            s.pop = None;
            s.picked = true;
            s.pick.project.clone_from(&name);
        }));
    }
    if q.is_empty() {
        rows.push(option("no-project", "No project", Some("In a folder of its own"), app.pick.project.is_empty(), l).on_press(
            |s: &mut App| {
                s.pop = None;
                s.picked = true;
                s.pick.project.clear();
            },
        ));
    } else if rows.is_empty() {
        rows.push(words("none", "No project by that name", theme::row(), l.t.mut_).px(12.0).py(8.0));
    }
    col().w_full().child(search(app, "Search projects", l)).child(rule(l)).child(lines(rows)).child(rule(l)).child(
        foot("project-new", &icons::PLUS, "Add a project", l).on_press(|s: &mut App, tx: &mut rune::Tx| {
            s.pop = None;
            s.new_project(tx);
        }),
    )
}

/// When it goes.
fn whens(app: &App, l: &Look) -> El {
    let now = crate::state::now_ms();
    let mut rows = vec![head("Send it", l)];
    for (i, (b, name)) in crate::clock::BACKS.iter().take(3).enumerate() {
        let b = *b;
        let says = crate::clock::back_at(b, now).map(|at| crate::clock::said(at, now));
        rows.push(option(&format!("when-{i}"), name, says.as_deref(), app.extra.when == Some(b), l).on_press(move |s: &mut App| {
            s.pop = None;
            s.extra.when = Some(b);
        }));
    }
    rows.push(option("when-at", "Another time…", None, matches!(app.extra.when, Some(crate::clock::Back::At(_))), l).on_press(
        |s: &mut App, tx: &mut rune::Tx| {
            s.pop = None;
            s.ask_time("Send it", "Set the time", |a, at| a.extra.when = Some(crate::clock::Back::At(at)), tx);
        },
    ));
    lines(rows)
}

/// The project's open issues.
fn issues(app: &App, l: &Look) -> El {
    let q = app.pop_q.text.trim();
    let from = [("github", "GitHub", true), ("linear", "Linear", app.issue_more[0]), ("jira", "Jira", app.issue_more[1])];
    let mut tabs = row().key("issue-from").w_full().px(8.0).pt(8.0).gap(4.0);
    for (id, name, there) in from {
        let on = app.issue_from == id;
        tabs = tabs.child(
            row()
                .key(format!("from-{id}"))
                .role("button")
                .label(name)
                .focusable(true)
                .h(l.tall(28.0))
                .px(12.0)
                .center_y()
                .radius(theme::round(8.0))
                .fill(if on { l.t.hov } else { rune::Color::TRANSPARENT })
                .hover_fill(l.t.hov)
                .child(text(if there { name.to_owned() } else { format!("Connect {name}") }).font(theme::row()).color(if on {
                    l.t.ink
                } else {
                    l.t.mut_
                }))
                .on_press(
                    move |s: &mut App| if there { s.issues_from(id) } else { s.go(Page::Settings(crate::settings::Part::Connectors)) },
                ),
        );
    }
    let mut rows = Vec::new();
    if !shown_issues(app, q).any(|_| true) {
        let says = if app.issues.is_empty() { app.issues_say.clone() } else { "None of these. Enter looks further".to_owned() };
        rows.push(words("issues-say", says, theme::row(), l.t.mut_).px(12.0).py(8.0));
        if matches!(app.issue_fix.as_str(), "linear" | "jira") {
            rows.push(
                foot("issue-fix", &icons::PLUG, "Open Connectors", l)
                    .on_press(|s: &mut App| s.go(Page::Settings(crate::settings::Part::Connectors))),
            );
        }
    }
    for (i, x) in shown_issues(app, q).take(60) {
        rows.push(
            option(&format!("issue-{i}"), s(x, "title"), Some(s(x, "ref")), false, l)
                .on_press(move |s: &mut App, tx: &mut rune::Tx| s.from_issue(i, tx)),
        );
    }
    col().w_full().child(search(app, "Search issues", l)).child(rule(l)).child(tabs).child(lines(rows))
}

/// The issues with these words in their number or title, each with its place in the whole list.
fn shown_issues<'a>(app: &'a App, q: &'a str) -> impl Iterator<Item = (usize, &'a Value)> {
    app.issues.iter().enumerate().filter(move |(_, x)| has(q, &format!("{} {}", s(x, "ref"), s(x, "title"))))
}

/// Where an open task's next message goes.
fn goes_on(app: &App, id: &str, l: &Look) -> El {
    let (now, on) = (app.place_of(id), app.goes_on(id));
    let mut rows = vec![head("Continue on", l)];
    let to = |r: El, p: Place| {
        let me = id.to_owned();
        r.on_press(move |s: &mut App| s.move_to(&me, p.clone()))
    };
    // the one it's on says so; the others how busy they are, as for a new task
    let here = |p: &Place| (*p == now).then_some("It's here now");
    rows.push(to(home_row(app, here(&Place::Here), on == Place::Here, l), Place::Here));
    for m in app.machines.iter().filter(|m| !crate::boxes::is_box(m)) {
        let p = Place::Far(s(m, "id").to_owned());
        rows.push(to(computer_row(m, "Asleep, picking it wakes it", here(&p), on == p, l), p));
    }
    if rows.len() > 2 {
        let says = "It starts from what's pushed, and is told what was said here.";
        rows.push(words("goes-says", says, theme::small(), l.t.mut_).px(12.0).py(8.0));
    }
    col().w_full().child(lines(rows)).child(rule(l)).child(
        foot("add-computer", &icons::PLUS, "Add a computer", l)
            .on_press(|s: &mut App| s.go(Page::Settings(crate::settings::Part::Computers))),
    )
}

fn busy(n: usize) -> String {
    match n {
        0 => "Free".to_owned(),
        1 => "1 task working".to_owned(),
        n => format!("{n} tasks working"),
    }
}

/// A computer in a list, with how it is before its name.
fn dotted(c: rune::Color, r: El, l: &Look) -> El {
    let mark = el().size(16.0, 16.0).center().child(el().size(8.0, 8.0).radius(4.0).fill(c));
    r.pl(36.0).child(mark.absolute(12.0, if l.phone { 16.0 } else { 12.0 }))
}

/// `now`: said instead of how busy it is.
fn home_row(app: &App, now: Option<&str>, on: bool, l: &Look) -> El {
    let says = now.map_or_else(|| busy(app.list(wisp_view::sections::Section::Working).len()), str::to_owned);
    dotted(l.t.fin, option("place-here", &app.home_name(), Some(&says), on, l), l)
}

fn computer_row(m: &Value, asleep: &str, now: Option<&str>, on: bool, l: &Look) -> El {
    let (c, words) = match s(m, "state") {
        "online" => (l.t.fin, busy(m.get("working").and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok()).unwrap_or(0))),
        "asleep" => (l.t.mut_, asleep.to_owned()),
        "connecting" | "reconnecting" => (l.t.ask, "Connecting".to_owned()),
        _ => (l.t.line, "Not connected".to_owned()),
    };
    dotted(c, option(&format!("place-{}", s(m, "id")), s(m, "name"), Some(now.unwrap_or(&words)), on, l), l)
}

fn sandbox_row(on: bool, l: &Look) -> El {
    let r = option("place-sandbox", "A new sandbox", Some("Nothing it does touches your computers"), on, l);
    with_icon((&icons::CLOUD, l.t.mut_), r)
}

/// The same computers for a form: none is woken for being named.
fn spots(app: &App, l: &Look) -> El {
    let Some(f) = app.field_for() else { return el() };
    let p = if let Kind::Place(p) = &f.kind { p.clone() } else { Places::default() };
    let now = f.text.text.as_str();
    let gives = |r: El, v: &str| {
        let v = v.to_owned();
        r.on_press(move |s: &mut App, tx: &mut rune::Tx| {
            s.set_field(&v);
            s.picked_one(tx);
        })
    };
    let mut rows = vec![head(&f.name, l)];
    if p.usual.is_empty() {
        rows.push(gives(home_row(app, None, now.is_empty(), l), ""));
    } else {
        rows.push(gives(with_icon((&icons::BRANCH, l.t.mut_), option("place-usual", &p.usual, None, now.is_empty(), l)), ""));
        // named by a file, never offered
        if now == "here" {
            rows.push(gives(home_row(app, None, true, l), "here"));
        }
    }
    for m in app.machines.iter().filter(|m| !crate::boxes::is_box(m) || s(m, "id") == now) {
        rows.push(gives(computer_row(m, "Asleep until it's needed", None, s(m, "id") == now, l), s(m, "id")));
    }
    if p.sandbox {
        rows.push(gives(sandbox_row(now == "sandbox", l), "sandbox"));
    }
    lines(rows)
}

pub const OWN_TREE: &str = "Own worktree";
pub const IN_PROJECT: &str = "Project folder";

/// Where a new task runs: here, one of your computers, or a sandbox.
fn places(app: &App, l: &Look) -> El {
    let mut rows =
        vec![head("Runs on", l), home_row(app, None, app.place == Place::Here, l).on_press(|s: &mut App| s.pick_place(Place::Here))];
    for m in app.machines.iter().filter(|m| !crate::boxes::is_box(m)) {
        let place = Place::Far(s(m, "id").to_owned());
        rows.push(
            computer_row(m, "Asleep, picking it wakes it", None, app.place == place, l)
                .on_press(move |s: &mut App| s.pick_place(place.clone())),
        );
    }
    let cloud = (&icons::CLOUD, l.t.mut_);
    rows.push(
        sandbox_row(app.place == Place::Sandbox(String::new()), l).on_press(|s: &mut App| s.pick_place(Place::Sandbox(String::new()))),
    );
    // your own accounts: one that isn't set up can't take a task
    let own = app.got("dests").get("destinations").and_then(Value::as_array).into_iter().flatten();
    for d in own.filter(|d| d.get("bootstrappedAt").and_then(Value::as_i64).is_some() && d.get("missing") != Some(&Value::Bool(true))) {
        let to = Place::Sandbox(s(d, "name").to_owned());
        let on = app.place == to;
        rows.push(
            with_icon(
                cloud,
                option(&format!("place-box-{}", s(d, "name")), &format!("Sandbox on {}", s(d, "name")), Some(s(d, "label")), on, l),
            )
            .on_press(move |s: &mut App| s.pick_place(to.clone())),
        );
    }
    let mut all = col().w_full().child(lines(rows)).child(rule(l));
    if app.picks_tree() {
        let own = app.own_tree(&app.pick.project);
        let each = [("tree-own", OWN_TREE, true), ("tree-project", IN_PROJECT, false)].map(|(key, name, tree)| {
            one_of(key.to_owned(), name.to_owned(), own == tree, l).on_press(move |s: &mut App| s.pick_tree(tree))
        });
        all = all.child(choice("Works in", "trees", each.into(), l).px(16.0)).child(rule(l));
    }
    all.child(
        foot("add-computer", &icons::PLUS, "Add a computer", l)
            .on_press(|s: &mut App| s.go(Page::Settings(crate::settings::Part::Computers))),
    )
}

/// A phone's three ways to a picture or a file, side by side.
fn shots(l: &Look) -> El {
    let one = |i: &'static Icon, key: &'static str, name: &'static str, does: fn(&mut App, &mut rune::Tx)| {
        col()
            .key(key)
            .role("menuitem")
            .label(name)
            .focusable(true)
            .grow(1.0)
            .flex_basis(0.0)
            .h(72.0)
            .gap(6.0)
            .center()
            .radius(theme::round(8.0))
            .fill(l.t.hov)
            .child(ic(i, 20.0, l.t.ink))
            .child(text(name).font(theme::small()).color(l.t.ink).nowrap())
            .on_press(move |s: &mut App, tx: &mut rune::Tx| {
                s.pop = None;
                does(s, tx);
            })
    };
    row()
        .key("shots")
        .w_full()
        .gap(8.0)
        .px(8.0)
        .py(8.0)
        .child(one(&icons::PHOTO, "add-photos", "Photos", |_, tx| crate::pick::photos(tx)))
        .child(one(&icons::CAMERA, "add-camera", "Camera", |s, _| s.take_picture()))
        .child(one(&icons::CLIP, "add-files", "Files", |_, tx| {
            crate::pick::files(tx, rune::FileDialogOptions::default(), |s, l, _| s.attach_picked(l));
        }))
}

/// What can go with a prompt.
fn pluses(app: &App, id: Option<&str>, l: &Look) -> El {
    // the box beside has its own + for what it has no room for, and nothing else
    let side = app.pop_for == Goes::Side;
    if side {
        return lines(super::in_box::rows(app, true, l));
    }
    let x = &app.extra;
    let one =
        |i: &'static Icon, key: &str, name: &str, says: &str, on: bool| with_icon((i, l.t.mut_), option(key, name, Some(says), on, l));
    let files = if crate::native::here() {
        shots(l)
    } else {
        let says = if l.phone { "Pictures, or anything it should read" } else { "Or drop them on the window" };
        one(&icons::CLIP, "add-files", "Attach files", says, false).on_press(|s: &mut App, tx: &mut rune::Tx| {
            s.pop = None;
            pick_files(tx);
        })
    };
    if matches!(app.page, Page::Member(_)) {
        return lines(std::iter::once(files).chain(super::in_box::rows(app, false, l)).collect());
    }
    // yours first: with little room this is the only place they are
    let mut rows = vec![files];
    rows.extend(super::in_box::rows(app, false, l));
    rows.extend([
        one(&icons::GOAL, "add-goal", "Set a goal", "Keeps going until it holds", x.goal.is_some())
            .on_press(|s: &mut App, tx: &mut rune::Tx| s.open_pop(Pop::Goal, tx)),
        one(&icons::HAND, "add-team", "Let others help", "It may hand parts to other agents", !app.team().is_empty())
            .on_press(|s: &mut App, tx: &mut rune::Tx| s.open_pop(Pop::Team, tx)),
    ]);
    if id.is_none() {
        rows.insert(
            1,
            one(&icons::PLAY, "add-recipe", "Run a recipe", "A prompt you keep, with its blanks", false)
                .on_press(|s: &mut App, tx: &mut rune::Tx| s.open_pop(Pop::Recipes, tx)),
        );
        rows.push(
            one(&icons::WIDE, "add-also", "Ask several agents", "Same job, then keep the best", !x.also.is_empty())
                .on_press(|s: &mut App, tx: &mut rune::Tx| s.open_pop(Pop::Also, tx)),
        );
        if !app.can_vary().is_empty() {
            rows.push(
                one(&icons::AGAIN, "add-ways", "Try it two ways", "Run it twice, one thing changed", x.way.differs())
                    .on_press(|s: &mut App, tx: &mut rune::Tx| s.open_ways(tx)),
            );
        }
        rows.push(
            one(&icons::FOLDER, "add-dirs", "More folders", "An app and its API, in one task", !x.dirs.is_empty())
                .on_press(|s: &mut App, tx: &mut rune::Tx| s.open_pop(Pop::Folders, tx)),
        );
        rows.push(
            one(&icons::FILE, "add-formula", "A formula or task file", "A wisp.yml of its own, for this task", x.file.is_some())
                .on_press(App::pick_formula),
        );
    }
    rows.push(
        one(&icons::CLOCK, "add-when", "Send it later", "Pick a time", x.when.is_some())
            .on_press(|s: &mut App, tx: &mut rune::Tx| s.open_pop(Pop::When, tx)),
    );
    if id.is_none() {
        rows.push(
            one(&icons::LATER, "add-issue", "From an issue", "From GitHub, Linear or Jira", false)
                .on_press(|s: &mut App, tx: &mut rune::Tx| s.open_pop(Pop::Issue, tx)),
        );
    }
    lines(rows).max_h(660.0)
}

/// A judge as people read it: "Claude Code, Opus, high", or a crew member's name.
pub fn judge_name(app: &App, j: &str) -> String {
    if let Some(m) = app.member(j) {
        return s(m, "name").to_owned();
    }
    let mut at = j.split('/');
    let (agent, model, effort) = (at.next().unwrap_or_default(), at.next().unwrap_or_default(), at.next().unwrap_or_default());
    let (a, m) = app.named(agent, model);
    let mut name = if a.is_empty() { agent.to_owned() } else { a };
    for part in [m, if effort.is_empty() { String::new() } else { effort_name(effort).to_lowercase() }] {
        if !part.is_empty() && part != "Default" {
            name = format!("{name}, {part}");
        }
    }
    name
}

/// How many of those who check have to agree.
fn votes(x: &crate::compose::Extra, l: &Look) -> El {
    let n = x.judges.len();
    let now = if x.vote.is_empty() { "majority" } else { &x.vote };
    let mut r = row().key("vote").gap(4.0);
    let most = ("majority", format!("{} of {n}", n / 2 + 1));
    let (all, any) = if n == 2 { ("Both", "Either") } else { ("All", "Any one") };
    for (v, name) in [most, ("all", all.to_owned()), ("any", any.to_owned())] {
        // most of two is both of them
        if n == 2 && v == "majority" {
            continue;
        }
        let on = now == v || (n == 2 && v == "all" && now == "majority");
        r = r.child(
            text(name)
                .key(format!("vote-{v}"))
                .role("radio")
                .checked(on)
                .focusable(true)
                .font(theme::small_b())
                .color(if on { l.t.bg } else { l.t.mut_ })
                .px(12.0)
                .py(4.0)
                .radius(theme::round(8.0))
                .fill(if on { l.t.ink } else { l.t.up })
                .on_press(move |s: &mut App| v.clone_into(&mut s.extra.vote)),
        );
    }
    row().w_full().gap(8.0).center_y().mt(4.0).child(text("Enough to agree").font(theme::row()).color(l.t.mut_)).child(r)
}

/// When it's done, who says so, and how many of them have to agree.
fn goal(app: &App, id: Option<&str>, l: &Look) -> El {
    let Some(g) = &app.extra.goal else { return el() };
    let x = &app.extra;
    let mut c = col()
        .w_full()
        .padding(16.0)
        .gap(12.0)
        .child(text("Work until").font(theme::head()).color(l.t.ink))
        .child(
            el().w_full().px(12.0).py(8.0).radius(theme::round(8.0)).fill(l.t.up).child(super::tall(
                "goal-box",
                160.0,
                text_input(g, theme::row())
                    .key("goal-in")
                    .label("Work until")
                    .placeholder("all tests pass and it works on a phone", l.t.mut_)
                    .color(l.t.ink)
                    .w_full()
                    .wrap()
                    .min_h(60.0)
                    .on_edit_opt(|s: &mut App| s.extra.goal.as_mut()),
            )),
        )
        .child(words(
            "goal-says",
            "It's checked after every round. While it doesn't hold, the task goes back with what's missing.",
            theme::small(),
            l.t.mut_,
        ));
    let mut who = col().key("judges").w_full().gap(2.0);
    who = who.child(text("Who checks it").font(theme::small_b()).color(l.t.mut_).mb(2.0));
    if x.judges.is_empty() {
        who = who.child(words("no-judge", "wisp's own quick check", theme::row(), l.t.ink).py(4.0));
    }
    for (i, j) in x.judges.iter().enumerate() {
        let logo = crate::logos::of(j.split('/').next().unwrap_or_default(), &l.t).unwrap_or((&icons::CREW, l.t.mut_));
        who = who.child(
            row()
                .key(format!("judge-{i}"))
                .w_full()
                .h(32.0)
                .gap(8.0)
                .center_y()
                .child(app.member(j).map_or_else(|| ic(logo.0, 16.0, logo.1), |m| super::crew::face(m, 18.0)))
                .child(text(judge_name(app, j)).font(theme::row()).color(l.t.ink).grow(1.0).truncate())
                .child(
                    super::icon_button("judge-off", &icons::X, "Remove", l)
                        .size(l.tall(28.0), l.tall(28.0))
                        .on_press(move |s: &mut App| drop(s.extra.judges.remove(i))),
                ),
        );
    }
    if x.judges.len() > 1 {
        who = who.child(votes(x, l));
    }
    if app.pop_more {
        let mut list = col().key("judge-list").w_full().max_h(204.0).mx(-12.0).mt(2.0);
        list = list.scroll(rune::ScrollSpec::default());
        for m in &app.crew {
            let id = s(m, "id").to_owned();
            list = list.child(
                marked(super::crew::face(m, 18.0), option(&format!("add-{id}"), s(m, "name"), None, x.judges.contains(&id), l))
                    .on_press(move |s: &mut App| s.add_judge(&id)),
            );
        }
        for a in &app.agents {
            let logo = crate::logos::of(&a.id, &l.t).unwrap_or((&icons::CREW, l.t.mut_));
            for (m, name) in &a.models {
                let j = if m.is_empty() { a.id.clone() } else { format!("{}/{m}", a.id) };
                let label = if m.is_empty() { a.name.clone() } else { format!("{}, {name}", a.name) };
                list = list.child(
                    with_icon(logo, option(&format!("add-{j}"), &label, None, x.judges.contains(&j), l))
                        .on_press(move |s: &mut App| s.add_judge(&j)),
                );
            }
        }
        who = who.child(list);
    } else if x.judges.len() < JUDGES {
        let mut acts =
            row().ml(-8.0).child(super::desk::act("judge-more", "Add someone to check", l).on_press(|s: &mut App| s.pop_more = true));
        if x.judged && !app.judges.is_null() && !app.usual_judges() {
            acts = acts.child(super::desk::act("judge-always", "Always check like this", l).on_press(|s: &mut App| s.always_judge()));
        }
        who = who.child(acts);
    }
    c = c.child(who);
    c.child(goal_foot(app, id, l))
}

fn goal_foot(app: &App, id: Option<&str>, l: &Look) -> El {
    let had = id.and_then(|id| app.task(id)).is_some_and(|t| t.get("goal").is_some_and(Value::is_object));
    let ready = app.extra.goal.as_ref().is_some_and(|g| !g.text.trim().is_empty());
    let of = id.map(str::to_owned);
    let mut foot = row().w_full().gap(8.0).mt(4.0).justify_end();
    if had || id.is_none() {
        let of = of.clone();
        foot = foot.child(super::button("goal-none", "No goal", false, l).on_press(move |s: &mut App| {
            if let Some(id) = of.as_ref().filter(|_| had) {
                s.on(id).cmd("goal.drop", json!({ "id": id }), For::Other);
            }
            s.drop_goal();
            s.pop = None;
        }));
    }
    let name = if id.is_some() { "Set the goal" } else { "Done" };
    foot = foot.child(super::button("goal-set", name, ready, l).on_press(move |s: &mut App, tx: &mut rune::Tx| {
        if ready {
            s.set_goal(of.as_deref(), tx);
        }
    }));
    foot
}

/// An option with its mark in front.
pub fn with_icon(i: (&'static Icon, rune::Color), r: El) -> El {
    marked(ic(i.0, 16.0, i.1), r)
}

/// An option with any small mark in front, in the middle of its first 38 points whatever its height.
pub fn marked(mark: El, r: El) -> El {
    r.pl(36.0).child(el().absolute(12.0, 0.0).h_frac(1.0).w(16.0).center().child(mark))
}
