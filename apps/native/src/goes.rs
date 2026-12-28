//! What a list of agents, modes or computers picks for. The prompt box, a form, Settings and a team all open the same
//! ones: what is picked there goes to whoever opened it.

use rune::Tx;

use crate::desk::{Field, Kind};
use crate::state::{App, Pick, Pop};
use crate::team::Helper;

/// Who gets what's picked.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Goes {
    /// the prompt box: the open task's next message, or a new one
    #[default]
    Box,
    /// the box of the task beside this one
    Side,
    /// a field of the open form
    Field(String),
    /// who cleans up what was dictated
    Cleans,
    /// one more helper for the team
    Helper,
    /// another agent on the same job
    Also,
}

/// What a form asks of a list of agents.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Runs {
    /// what picking none is called; empty: one has to be picked
    pub usual: String,
    /// an agent it can't be
    pub not: String,
}

/// What a form asks of a list of computers.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Places {
    /// what naming none is called; empty: this computer, by its name
    pub usual: String,
    /// a new sandbox is one of them
    pub sandbox: bool,
}

/// An agent, its model and how hard it thinks, as a form keeps them: `claude|opus|high`.
#[must_use]
pub fn run_text(agent: &str, model: &str, effort: &str) -> String {
    if agent.is_empty() { String::new() } else { format!("{agent}|{model}|{effort}") }
}

#[must_use]
pub fn run_from(x: &str) -> Pick {
    let mut each = x.split('|').map(str::to_owned);
    let mut next = || each.next().unwrap_or_default();
    Pick { agent: next(), model: next(), effort: next(), ..Pick::default() }
}

/// Dictation's cleaner is kept as `claude` or `claude:haiku`.
#[must_use]
pub fn cleaner(x: &str) -> Pick {
    let (agent, model) = x.split_once(':').unwrap_or((x, ""));
    Pick { agent: agent.to_owned(), model: model.to_owned(), ..Pick::default() }
}

impl Goes {
    /// A box you write in: what's picked is for a task's next message.
    #[must_use]
    pub const fn is_box(&self) -> bool {
        matches!(self, Self::Box | Self::Side)
    }
}

impl App {
    /// The form's field a list is open for.
    #[must_use]
    pub fn field_for(&self) -> Option<&Field> {
        let Goes::Field(id) = &self.pop_for else { return None };
        self.sheet.as_ref()?.fields.iter().find(|f| f.id == *id)
    }

    pub(crate) fn set_field(&mut self, v: &str) {
        let Goes::Field(id) = &self.pop_for else { return };
        if let Some(f) = self.sheet.as_mut().and_then(|s| s.fields.iter_mut().find(|f| f.id == *id)) {
            f.text = rune::TextEdit::new(v);
        }
    }

    /// What the list's opener has now, when that isn't the prompt box.
    #[must_use]
    pub fn run_there(&self) -> Pick {
        match &self.pop_for {
            Goes::Field(_) => self.field_for().map_or_default(|f| run_from(&f.text.text)),
            Goes::Cleans => cleaner(&self.cleans),
            Goes::Side => self.side_box().map_or_default(|k| self.run_of(&k)),
            Goes::Box | Goes::Helper | Goes::Also => Pick::default(),
        }
    }

    /// What the open list of agents asks: nothing of its own from the prompt box.
    #[must_use]
    pub fn asks_runs(&self) -> Runs {
        match (&self.pop_for, self.field_for().map(|f| &f.kind)) {
            (_, Some(Kind::Run(r))) => r.clone(),
            (Goes::Cleans, _) => Runs { usual: NOBODY.to_owned(), not: String::new() },
            _ => Runs::default(),
        }
    }

    /// Whether the list has this one: not the agent already in the box, when it's for more beside it.
    #[must_use]
    pub fn offers_run(&self, agent: &str, model: &str) -> bool {
        self.pop_for != Goes::Also || self.pick.agent != agent || self.pick.model != model
    }

    /// Opens a list for something other than the prompt box.
    pub fn open_for(&mut self, to: Goes, pop: Pop, tx: &mut Tx) {
        self.pop = None;
        self.open_pop(pop, tx);
        self.pop_for = to;
        if pop == Pop::Agent {
            self.pop_agent = self.first_look();
        }
    }

    /// The agent whose models stand there as the list opens.
    fn first_look(&self) -> String {
        let (now, not) = (self.run_there().agent, self.asks_runs().not);
        let mut can = self.agents.iter().filter(|a| a.id != not);
        let hit = can.clone().find(|a| a.id == now || self.pop_for == Goes::Also && a.id == self.pick.agent);
        hit.or_else(|| can.next()).map_or_default(|a| a.id.clone())
    }

    /// An agent and model picked for whoever opened the list.
    pub fn give_run(&mut self, agent: &str, model: &str, effort: &str) {
        let effort = if self.agents.iter().any(|a| a.id == agent && a.efforts.iter().any(|e| e == effort)) { effort } else { "" };
        match &self.pop_for {
            Goes::Box | Goes::Side => {}
            Goes::Field(_) => self.set_field(&run_text(agent, model, effort)),
            Goes::Cleans => {
                self.cleans = if model.is_empty() { agent.to_owned() } else { format!("{agent}:{model}") };
                self.keep();
            }
            Goes::Helper => self.add_helper(Helper { agent: agent.to_owned(), model: model.to_owned(), count: 1, ..Helper::default() }),
            Goes::Also => self.also(agent, model),
        }
    }

    /// Something was picked: the list closes, and the keyboard goes back to what opened it.
    pub fn picked_one(&mut self, tx: &mut Tx) {
        match std::mem::take(&mut self.pop_for) {
            Goes::Box => {
                self.pop = None;
                tx.focus("prompt", false);
            }
            Goes::Side => {
                self.pop = None;
                tx.focus(self.side_box().map_or("side-prompt", |k| self.field_of(&k)), false);
            }
            Goes::Field(id) => {
                self.pop = None;
                tx.focus(format!("set-f-{id}"), false);
            }
            Goes::Cleans => {
                self.pop = None;
                tx.focus("set-cleans", false);
            }
            Goes::Helper => self.pop = Some(Pop::Team),
            // several can be picked, so it stays
            Goes::Also => self.pop_for = Goes::Also,
        }
    }

    /// An agent, its model and how hard it thinks, in one line.
    #[must_use]
    pub fn run_named(&self, p: &Pick, usual: &str) -> String {
        if p.agent.is_empty() {
            return if usual.is_empty() { "Pick an agent".to_owned() } else { usual.to_owned() };
        }
        let (mut said, model) = self.named(&p.agent, &p.model);
        if !model.is_empty() {
            said = format!("{said}, {model}");
        }
        if !p.effort.is_empty() {
            said = format!("{said}, {}", crate::ui::prompt::effort_name(&p.effort).to_lowercase());
        }
        said
    }

    /// The computer a form names, by its id.
    #[must_use]
    pub fn spot_said(&self, id: &str, p: &Places) -> String {
        match id {
            "" if p.usual.is_empty() => self.home_name(),
            "" => p.usual.clone(),
            "here" => self.home_name(),
            "sandbox" => "A new sandbox".to_owned(),
            id => self.place_name(id),
        }
    }
}

/// What it's called when nobody cleans up what you say.
pub const NOBODY: &str = "Nobody, only the ums go";

#[cfg(test)]
mod tests {
    use rune::Tx;
    use rune::{Env, Runtime};
    use serde_json::json;

    use super::{Goes, Places, Runs, cleaner, run_from, run_text};
    use crate::desk::{Kind, Sheet, field};
    use crate::state::{Agent, App, Page, Pop};

    fn agent(id: &str, models: &[&str], efforts: &[&str]) -> Agent {
        let of = |l: &[&str]| -> Vec<String> { l.iter().map(|x| (*x).to_owned()).collect() };
        Agent {
            id: id.to_owned(),
            name: id.to_uppercase(),
            models: of(models).into_iter().map(|m| (m.clone(), m)).collect(),
            efforts: of(efforts),
            ..Agent::default()
        }
    }

    fn app() -> App {
        let mut a = App::with(crate::link::Link::offline());
        a.agents = vec![agent("claude", &["", "opus"], &["low", "high"]), agent("codex", &["gpt"], &[])];
        a.turn_to(Page::New);
        a.pick.agent = "claude".to_owned();
        a
    }

    fn running() -> Runtime<App> {
        let mut rt = Runtime::new(app(), crate::ui::view, (900.0, 800.0), Env::default());
        rt.frame(0.0);
        rt
    }

    fn with_form(f: impl Fn(&mut App, &mut Tx) + 'static) -> Runtime<App> {
        let mut rt = running();
        rt.update(move |s, tx| {
            let sheet = Sheet::new("Edit", "Save", |_, _| {})
                .with(field("run", "Runs on", Kind::Run(Runs::default())).is("claude||high"))
                .with(field("machine", "Computer", Kind::Place(Places::default())));
            s.open_sheet(sheet, tx);
            f(s, tx);
        });
        rt
    }

    #[test]
    fn a_run_reads_back_as_it_was_kept() {
        for (a, m, e) in [("claude", "opus", "high"), ("claude", "", ""), ("opencode", "zai/glm:free", "")] {
            let p = run_from(&run_text(a, m, e));
            assert_eq!((p.agent.as_str(), p.model.as_str(), p.effort.as_str()), (a, m, e));
        }
        assert_eq!(run_text("", "opus", "high"), "", "nobody picked: the field is empty, so it isn't sent");
        assert_eq!(cleaner("opencode:zai/glm:free").model, "zai/glm:free");
    }

    #[test]
    fn a_form_s_pick_stays_in_the_form() {
        let mut rt = with_form(|s, tx| s.open_for(Goes::Field("run".into()), Pop::Agent, tx));
        assert_eq!(rt.state.pop_agent, "claude");
        rt.update(|s, tx| {
            s.give_run("codex", "gpt", "high");
            s.picked_one(tx);
        });
        let s = &rt.state;
        assert_eq!(s.sheet.as_ref().map(|x| x.typed()["run"].clone()), Some(json!("codex|gpt|")), "codex has no such level");
        assert_eq!((s.pick.agent.as_str(), s.pop.is_none(), s.sheet.is_some()), ("claude", true, true), "the box keeps its own");
    }

    #[test]
    fn escape_closes_the_list_then_the_form() {
        let mut rt = with_form(|s, tx| s.open_for(Goes::Field("run".into()), Pop::Agent, tx));
        let escape = |s: &mut App, tx: &mut Tx| {
            crate::on_key(s, &rune::KeyEvent { key: rune::Key::Escape, mods: rune::Mods::default() }, tx);
        };
        rt.update(escape);
        assert!(rt.state.pop.is_none() && rt.state.sheet.is_some());
        rt.update(escape);
        assert!(rt.state.sheet.is_none());
    }

    #[test]
    fn a_list_opened_from_the_box_is_the_box_s_again() {
        let mut rt = with_form(|s, tx| s.open_for(Goes::Field("run".into()), Pop::Agent, tx));
        rt.update(|s, tx| {
            s.shut_sheet();
            s.open_pop(Pop::Agent, tx);
        });
        assert_eq!((rt.state.pop_for.clone(), rt.state.pop), (Goes::Box, Some(Pop::Agent)));
    }

    #[test]
    fn several_agents_are_picked_from_a_list_that_stays() {
        let mut rt = running();
        rt.update(|s, tx| {
            s.open_pop(Pop::Also, tx);
            for m in ["opus", "gpt"] {
                s.give_run(if m == "gpt" { "codex" } else { "claude" }, m, "");
                s.picked_one(tx);
            }
        });
        assert_eq!((rt.state.pop, rt.state.extra.also.len()), (Some(Pop::Also), 2));
        assert!(!rt.state.offers_run("claude", ""), "the one in the box is on it already");
        assert!(rt.state.offers_run("claude", "opus"));
    }

    #[test]
    fn a_computer_picked_in_a_form_is_named_and_not_woken() {
        let mut rt = with_form(|s, tx| {
            s.machines = vec![json!({ "id": "m1", "name": "Studio", "state": "asleep" })];
            s.open_for(Goes::Field("machine".into()), Pop::Place, tx);
        });
        rt.frame(0.1);
        rt.update(|s, tx| {
            s.set_field("m1");
            s.picked_one(tx);
        });
        let s = &rt.state;
        assert_eq!(s.sheet.as_ref().map(|x| x.typed()["machine"].clone()), Some(json!("m1")));
        assert_eq!(s.spot_said("m1", &Places::default()), "Studio");
        assert_eq!(s.place, crate::compose::Place::Here, "the box's own place stays");
    }

    #[test]
    fn a_helper_picked_brings_the_team_back() {
        let mut rt = running();
        rt.update(|s, tx| {
            s.open_for(Goes::Helper, Pop::Agent, tx);
            s.give_run("codex", "gpt", "");
            s.picked_one(tx);
        });
        assert_eq!((rt.state.pop, rt.state.team().len()), (Some(Pop::Team), 1));
    }
}
