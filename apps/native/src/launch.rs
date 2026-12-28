//! The other ways a prompt can begin: several agents on one job, one job done two ways, a draft, after another task,
//! or at a time you wrote. And what brings a prompt back: one sent before (↑), or one your plan's limit stopped.

use std::collections::BTreeMap;

use rune::{TextEdit, Tx};
use serde_json::{Value, json};
use wisp_view::model::s;

use crate::clock::{self, Back};
use crate::compose::{Extra, File, lower};
use crate::link::{For, Then};
use crate::state::{App, Pop, now_ms};

/// How many agents can do one job at once.
pub const MOST: usize = 4;
/// How many prompts ↑ can bring back.
const KEPT: usize = 50;
/// The refusal of a send that would take a plan past your line.
pub const HOLD: &str = "budget_hold";

/// What the second of two runs does differently. Nothing set: nothing to try.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Way {
    /// the model its helpers run on; `Some("")` is the task's own
    pub sub: Option<String>,
    pub no_skills: bool,
}

impl Way {
    #[must_use]
    pub fn differs(&self) -> bool {
        self.sub.is_some() || self.no_skills
    }

    fn sent(&self) -> Value {
        let mut v = json!({});
        if let Some(m) = &self.sub {
            v["subagentModel"] = json!(m);
        }
        if self.no_skills {
            v["skills"] = json!("off");
        }
        v
    }

    #[must_use]
    pub fn said(&self) -> String {
        let sub = self.sub.as_ref().map(|m| match m.as_str() {
            "" => "helpers on its own model".to_owned(),
            m => format!("helpers on {}{}", m[..1].to_uppercase(), &m[1..]),
        });
        let l: Vec<String> = sub.into_iter().chain(self.no_skills.then(|| "without skills".to_owned())).collect();
        l.join(", ")
    }
}

/// A send your plan's limit stopped: the words are back in the box, and this says why.
#[derive(Debug, Clone, PartialEq)]
pub struct Hold {
    /// whose draft it is
    pub key: String,
    pub say: String,
    pub until: Option<i64>,
}

/// What came before this prompt: the ones you sent, the one on its way, the one held back, and what you've put away.
#[derive(Debug, Default)]
pub struct Past {
    /// the prompts sent from here, the newest last, and the one ↑ has brought back
    pub prompts: Vec<String>,
    pub at: Option<usize>,
    /// what was sent and isn't taken yet, the newest last
    pub sent: Vec<Sent>,
    /// the words the wisp hasn't answered yet, the newest last
    pub on_way: Vec<OnWay>,
    /// what steers a working agent that hasn't taken it in yet: its task, and its first line
    pub steered: Vec<(String, String)>,
    /// the number of the send being made (0: none is), and how many there were
    pub n: u64,
    pub made: u64,
    /// how many of the ones on their way are shown
    pub shown: usize,
    pub hold: Option<Hold>,
    /// this send goes past the line you set for a plan
    pub anyway: bool,
    /// when each run on the compare page last moved, as it was read
    pub versus: BTreeMap<String, i64>,
    /// what each of those runs changed, or why that can't be said
    pub changed: BTreeMap<String, Result<Vec<crate::panel::File>, String>>,
    /// the notes about other tasks on the same files, put away, by task and what they said
    pub passed: BTreeMap<String, String>,
    /// the project made ready while you write
    pub warm: crate::reach::Warm,
    /// the forks being made, and the page each was asked for on
    pub forks: Vec<(String, crate::state::Page)>,
    /// the tasks being made
    pub begun: Vec<crate::begun::Begun>,
    /// how a long list on a page is shown, by the page
    pub views: BTreeMap<&'static str, String>,
}

impl Past {
    /// Kept until it's taken. A few are enough: one that's planned for later is never answered here.
    pub fn sends(&mut self, x: Sent) {
        self.sent.push(x);
        if self.sent.len() > 8 {
            self.sent.remove(0);
        }
    }

    pub fn took(&mut self, n: u64) -> Option<Sent> {
        let i = self.sent.iter().position(|x| x.n == n)?;
        Some(self.sent.remove(i))
    }

    /// Whether more of what you sent has taken longer than a moment since it was last asked: that's a line to show.
    pub fn gone_late(&mut self, now: i64) -> bool {
        let n = self.on_way.iter().filter(|x| now - x.at >= MOMENT).count();
        std::mem::replace(&mut self.shown, n) != n
    }

    /// The wisp answered this send: its line goes. One without a number is known by its task.
    pub fn answered(&mut self, n: u64, task: &str) {
        if let Some(i) = self.on_way.iter().position(|x| x.n == n && (n > 0 || x.key == task)) {
            self.on_way.remove(i);
        }
    }
}

/// How long the wisp may take before what you sent is shown on its way, in ms.
pub const MOMENT: i64 = 200;

/// Words on their way: the send's number, whose box they came from, and when.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OnWay {
    pub n: u64,
    pub key: String,
    pub at: i64,
    pub words: String,
}

/// What was sent, to put back whole if it's refused.
#[derive(Debug, Clone)]
pub struct Sent {
    pub n: u64,
    /// the page it was sent from
    pub page: crate::state::Page,
    pub key: String,
    pub text: String,
    pub files: Vec<File>,
    pub links: Vec<(String, String)>,
    pub extra: Extra,
    pub comments: Vec<crate::review::Comment>,
    /// the computer it was to go to, when that isn't the task's own
    pub to: Option<crate::compose::Place>,
    pub pins: Vec<crate::pins::Pin>,
}

/// What Send does with a new task's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Start {
    Now,
    /// kept until you start it
    Draft(String),
    /// once this task is settled
    After(String, String),
    At {
        at: i64,
        words: String,
        remind: bool,
    },
}

/// `/draft words`, `/after @Task words`, or words that begin with a time.
#[must_use]
pub fn start_of(text: &str, now: i64, times: bool) -> Start {
    let t = text.trim();
    let after_word = |cmd: &str| t.strip_prefix(cmd).filter(|r| r.starts_with(char::is_whitespace)).map(str::trim_start);
    if let Some(rest) = after_word("/draft").filter(|r| !r.is_empty()) {
        return Start::Draft(rest.to_owned());
    }
    if let Some(rest) = after_word("/after")
        && let Some((id, words)) = task_first(rest)
    {
        return Start::After(id, words);
    }
    match clock::lead(t, now).filter(|_| times) {
        Some((at, words, remind)) => Start::At { at, words, remind },
        None => Start::Now,
    }
}

/// `@[Title](wisp:id) the rest` as the id and the rest.
fn task_first(t: &str) -> Option<(String, String)> {
    let at = t.strip_prefix("@[")?.split_once("](wisp:")?.1;
    let (id, rest) = at.split_once(')')?;
    (!rest.trim().is_empty()).then(|| (id.to_owned(), rest.trim().to_owned()))
}

/// The newest last, each once.
pub fn remember(list: &mut Vec<String>, text: &str) {
    let t = text.trim();
    if t.is_empty() {
        return;
    }
    list.retain(|x| x != t);
    list.push(t.to_owned());
    if list.len() > KEPT {
        list.drain(..list.len() - KEPT);
    }
}

/// Where ↑ (`back`) or ↓ goes from here: the place in the list, None for an empty box. The outer None leaves the key to
/// the box, which has words of its own.
#[must_use]
pub fn step(list: &[String], now: &str, at: Option<usize>, back: bool) -> Option<Option<usize>> {
    let on = at.filter(|i| list.get(*i).is_some_and(|x| x == now));
    match (back, on) {
        (true, Some(i)) => i.checked_sub(1).map(Some),
        (true, None) if now.trim().is_empty() => list.len().checked_sub(1).map(Some),
        (false, Some(i)) => Some(Some(i + 1).filter(|i| *i < list.len())),
        _ => None,
    }
}

/// "Claude Code's weekly window is at 91%. This may take it to 96%."
fn hold_words(v: &Value, name: &str) -> Option<String> {
    #[allow(clippy::cast_possible_truncation)]
    let pct = |x: f64| (x * 100.0).floor() as i64;
    let used = v.get("used")?.as_f64()?;
    let to = v.pointer("/to/1").and_then(Value::as_f64).unwrap_or(used);
    let window = if s(v, "label").is_empty() { "usage".to_owned() } else { lower(s(v, "label")) };
    let head = format!("{name}'s {window} window is at {}%", pct(used));
    Some(if to - used < 0.005 {
        format!("{head}, past your {}% line.", pct(v.get("line").and_then(Value::as_f64).unwrap_or(0.9)))
    } else if to >= 1.0 {
        format!("{head}. This may take it past its limit.")
    } else {
        format!("{head}. This may take it to {}%.", pct(to))
    })
}

impl App {
    /// ↑ and ↓ in the prompt box. False: the key is the box's own.
    pub fn recall(&mut self, back: bool) -> bool {
        let now = self.drafts.get(self.draft_key()).map_or_else(String::new, |d| d.text.clone());
        let Some(to) = step(&self.past.prompts, &now, self.past.at, back) else { return false };
        let words = to.and_then(|i| self.past.prompts.get(i)).cloned().unwrap_or_default();
        self.write(&words);
        self.past.at = to;
        self.suggest = None;
        true
    }

    /// Enter in the prompt box, as Settings has it: some send with ⌘Enter, always or once there's a second line. False: the
    /// box does what it always does.
    pub fn enter(&mut self, cmd: bool, shift: bool, tx: &mut Tx) -> bool {
        if cmd {
            self.send(tx);
            return true;
        }
        let many = self.draft().is_some_and(|d| d.text.contains('\n'));
        let line = match self.conf("settings.sendShortcut").as_str() {
            Some("mod-enter") => true,
            Some("mod-enter-multiline") => many,
            _ => false,
        };
        if line
            && !shift
            && let Some(d) = self.draft()
        {
            d.insert("\n");
            return true;
        }
        false
    }

    /// ⇧Tab: the next mode.
    pub fn next_mode(&mut self) {
        let modes = crate::ui::prompt::MODES;
        let id = (!self.starts()).then(|| self.draft_key().to_owned());
        let now = id.as_ref().and_then(|id| self.task(id)).map_or_else(|| self.pick.mode.clone(), |t| s(t, "mode").to_owned());
        let at = modes.iter().position(|m| m.0 == now).unwrap_or(modes.len() - 1);
        self.set_mode(id.as_deref(), modes[(at + 1) % modes.len()].0);
    }

    /// One more agent on the same job, or one fewer.
    pub fn also(&mut self, agent: &str, model: &str) {
        let who = (agent.to_owned(), model.to_owned());
        if self.extra.also.contains(&who) {
            self.extra.also.retain(|x| *x != who);
        } else if self.extra.also.len() + 1 < MOST {
            self.extra.also.push(who);
            self.extra.way = Way::default();
        } else {
            self.say(format!("{MOST} agents is the most for one job"));
        }
    }

    /// What the picked agent lets the second run change.
    pub fn can_vary(&self) -> Vec<String> {
        self.agents.iter().find(|a| a.id == self.pick.agent).map_or_default(|a| a.varies.clone())
    }

    /// Starts one job on several agents, or twice with one thing changed. The first one opens.
    pub fn send_several(&mut self, a: &Value) {
        if self.extra.way.differs() {
            self.there().cmd("runtime.trial", json!({ "task": a, "vary": self.extra.way.sent() }), first_of_runs(self.created()));
            self.say("Two runs of it, side by side".to_owned());
            return;
        }
        let group = format!("g-{:012x}", now_ms());
        let mut lead = a.clone();
        lead["ext"] = json!({ "wisp.runtime": { "group": group } });
        self.off("", s(a, "prompt"));
        self.begin_task(lead.clone());
        for (agent, model) in &self.extra.also {
            let mut b = lead.clone();
            b["agent"] = json!(agent);
            if let Some(o) = b.as_object_mut() {
                o.remove("effort");
                o.remove("model");
            }
            if !model.is_empty() {
                b["model"] = json!(model);
            }
            self.there().cmd("runtime.create", b, For::Other);
        }
        self.say(format!("{} agents are on it, side by side", self.extra.also.len() + 1));
    }

    /// A send came back. Its words and what went with them are in the box again; a plan near its limit says so there.
    pub fn sent_back(&mut self, n: u64, why: String) {
        let why =
            if why == crate::link::GONE { format!("Not sent: can't reach {}. It's still in the box.", self.home_said()) } else { why };
        let Some(x) = self.past.took(n) else {
            return self.refused(if why == HOLD { "Your plan is near its limit".to_owned() } else { why });
        };
        if crate::beside::about(&x.key) == Some(self.draft_key()) {
            self.panel.asked = None;
        }
        if let Some(p) = x.to.clone() {
            self.moves.insert(x.key.clone(), p);
        }
        let untouched = self.drafts.get(&x.key).is_none_or(|d| d.text.trim().is_empty());
        if untouched {
            let end = x.text.len();
            let mut d = TextEdit::new(x.text);
            d.set_caret(end);
            self.drafts.insert(x.key.clone(), d);
            if !x.files.is_empty() {
                self.files.insert(x.key.clone(), x.files);
            }
            if !x.links.is_empty() {
                self.linked.insert(x.key.clone(), x.links);
            }
            if x.key == self.draft_key() {
                self.extra = x.extra;
            } else {
                self.extras.insert(x.key.clone(), x.extra);
            }
            if !x.comments.is_empty() {
                self.comments.insert(x.key.clone(), x.comments);
            }
            if !x.pins.is_empty() {
                self.notes_back(&x.key, x.pins);
            }
        }
        // the line that offers to send it anyway is over the main box only
        if why == HOLD && crate::beside::about(&x.key).is_some() {
            return self.refused("Your plan is near its limit. Pick another agent for it, or ask again later".to_owned());
        }
        if why != HOLD {
            return self.refused(why);
        }
        let run = if x.key.is_empty() { self.pick.clone() } else { self.run_of(&x.key) };
        let mut a = json!({ "agent": run.agent });
        if !x.key.is_empty() {
            a["session"] = json!(x.key);
        }
        let name = self.named(&run.agent, "").0;
        self.past.hold = Some(Hold { key: x.key.clone(), say: format!("{name} is near the limit of its plan."), until: None });
        let then = Then::new(move |me, r| {
            let Ok(v) = r else { return };
            if let Some(h) = &mut me.past.hold
                && let Some(w) = hold_words(&v, &name)
            {
                h.say = w;
                h.until = v.get("resetsAt").and_then(Value::as_i64);
            }
        });
        self.link.cmd("budget.ask", a, For::Then(then));
    }

    /// The held send: now all the same, or once the plan starts over.
    pub fn send_held(&mut self, wait: bool, tx: &mut Tx) {
        let Some(h) = self.past.hold.take() else { return };
        if wait {
            self.extra.when = h.until.map(Back::At);
        } else {
            self.past.anyway = true;
        }
        self.send(tx);
        self.past.anyway = false;
    }

    /// A folder it may work in besides its own.
    pub fn also_in(&mut self, path: &str) {
        let l = &mut self.extra.dirs;
        if let Some(i) = l.iter().position(|x| x == path) {
            l.remove(i);
        } else {
            l.push(path.to_owned());
        }
    }

    pub fn pick_folder(&mut self, tx: &mut Tx) {
        self.pop = None;
        self.folder("Another folder", tx, |a, p| {
            if !a.extra.dirs.contains(&p) {
                a.extra.dirs.push(p);
            }
        });
    }

    /// The queue in another order: this one a place up or down.
    pub fn move_queued(&mut self, id: &str, item: &str, by: isize) {
        let Some(o) = self.open_of(id) else { return };
        let mut order: Vec<String> = o.queue().into_iter().map(|q| q.0).collect();
        let Some(at) = order.iter().position(|x| x == item) else { return };
        let Some(to) = at.checked_add_signed(by).filter(|t| *t < order.len()) else { return };
        order.swap(at, to);
        self.on(id).cmd("runtime.queue.order", json!({ "id": id, "order": order }), For::Other);
    }

    /// Dropped on another: before it, or after.
    pub fn land_queued(&mut self, id: &str, item: &str, on: &str, after: bool) {
        let Some(o) = self.open_of(id) else { return };
        let was: Vec<String> = o.queue().into_iter().map(|q| q.0).collect();
        let mut order: Vec<String> = was.iter().filter(|x| *x != item).cloned().collect();
        let Some(at) = order.iter().position(|x| x == on) else { return };
        order.insert(at + usize::from(after), item.to_owned());
        if order != was {
            self.on(id).cmd("runtime.queue.order", json!({ "id": id, "order": order }), For::Other);
        }
    }

    pub fn edit_queued(&mut self, id: &str, item: &str, words: &str, tx: &mut Tx) {
        use crate::desk::{Kind, Sheet, field};
        let (id, item) = (id.to_owned(), item.to_owned());
        let sheet = Sheet::new("Change what it gets next", "Save", move |a, v| {
            a.on(&id).cmd("runtime.queue.text", json!({ "id": id, "itemId": item, "text": s(&v, "text") }), For::Other);
            a.sheet = None;
        });
        self.open_sheet(sheet.with(field("text", "", Kind::Area).is(&crate::suggest::decoded(words)).must()), tx);
    }

    /// What you can do with a message that waits.
    pub fn queue_menu(&mut self, id: &str, item: &str, words: &str, at: rune::PointerPress, tx: &mut Tx) {
        use rune::{PopupItem, PopupMenu};
        let order: Vec<String> = self.open_of(id).map_or_default(|o| o.queue().into_iter().map(|q| q.0).collect());
        let place = order.iter().position(|x| x == item).unwrap_or(0);
        let above = place.checked_sub(1).and_then(|i| order.get(i)).cloned();
        let menu = PopupMenu::new()
            .item(PopupItem::new("now", "Send now"))
            .item(PopupItem::new("edit", "Change the words…"))
            .separator()
            .item(PopupItem::new("up", "Move up").enabled(place > 0))
            .item(PopupItem::new("down", "Move down").enabled(place + 1 < order.len()))
            .item(PopupItem::new("join", "Join with the one above").enabled(above.is_some()))
            .separator()
            .item(PopupItem::new("drop", "Don't send it").destructive(true));
        let (id, item, words) = (id.to_owned(), item.to_owned(), words.to_owned());
        tx.popup_menu(menu, at, move |a: &mut Self, got: Option<&str>, tx: &mut Tx| {
            let one = json!({ "id": id, "itemId": item });
            match got {
                Some("now") => a.on(&id).cmd("runtime.queue.sendNow", one, For::Said("It stops what it's doing and reads this".to_owned())),
                Some("edit") => a.edit_queued(&id, &item, &words, tx),
                Some("up") => a.move_queued(&id, &item, -1),
                Some("down") => a.move_queued(&id, &item, 1),
                Some("join") => {
                    if let Some(up) = &above {
                        a.on(&id).cmd("runtime.queue.merge", json!({ "id": id, "ids": [up, item] }), For::Other);
                    }
                }
                Some("drop") => a.on(&id).cmd("runtime.queue.cancel", one, For::Other),
                _ => {}
            }
        });
    }

    /// An agent and model picked: first among the recent ones.
    pub fn picked_before(&mut self, agent: &str, model: &str) {
        let mut p = self.conf("runtime.picker").clone();
        let me = json!({ "agent": agent, "model": model });
        let mut l: Vec<Value> = p.get("recent").and_then(Value::as_array).cloned().unwrap_or_default();
        if l.first() == Some(&me) {
            return;
        }
        l.retain(|x| *x != me);
        l.insert(0, me);
        l.truncate(5);
        if !p.is_object() {
            p = json!({});
        }
        p["recent"] = json!(l);
        self.set("runtime.picker", &p);
    }

    /// Stars a model, or takes its star away.
    pub fn star(&mut self, agent: &str, model: &str) {
        let mut p = self.conf("runtime.picker").clone();
        let me = json!({ "agent": agent, "model": model });
        let mut l: Vec<Value> = p.get("favourites").and_then(Value::as_array).cloned().unwrap_or_default();
        if l.contains(&me) {
            l.retain(|x| *x != me);
        } else {
            l.push(me);
        }
        if !p.is_object() {
            p = json!({});
        }
        p["favourites"] = json!(l);
        self.set("runtime.picker", &p);
    }

    /// The models starred, or picked lately.
    #[must_use]
    pub fn picks(&self, which: &str) -> Vec<(String, String)> {
        let l = self.conf("runtime.picker").get(which).and_then(Value::as_array).into_iter().flatten();
        l.map(|x| (s(x, "agent").to_owned(), s(x, "model").to_owned())).filter(|x| self.agents.iter().any(|a| a.id == x.0)).collect()
    }

    pub fn open_ways(&mut self, tx: &mut Tx) {
        self.extra.also.clear();
        self.open_pop(Pop::Ways, tx);
    }
}

/// Opens the first of a trial's two runs.
fn first_of_runs(why: For) -> For {
    let For::Created(n, from) = why else { return why };
    For::Then(Then::new(move |a: &mut App, r: Result<Value, String>| match r {
        Ok(v) => {
            let id = v.pointer("/runs/0/id").and_then(Value::as_str).unwrap_or_default().to_owned();
            a.past.took(n);
            a.came(n, &from, &id);
        }
        Err(e) => a.sent_back(n, e),
    }))
}

#[cfg(test)]
mod tests {
    use super::{Start, Way, hold_words, remember, start_of, step};
    use serde_json::json;

    const NOW: i64 = 1_798_000_000_000;

    fn on_way(p: &super::Past) -> Vec<&str> {
        p.on_way.iter().map(|x| x.words.as_str()).collect()
    }

    #[test]
    fn each_box_keeps_its_goal_and_each_send_its_line() {
        use crate::state::Page;
        let mut a = crate::state::App::with(crate::link::Link::offline());
        a.turn_to(Page::New);
        a.extra.goal = Some(rune::TextEdit::new("the build is green"));
        a.turn_to(Page::Task("t".into()));
        assert!(a.extra.goal.is_none(), "a task's box has none of it");
        a.extra.dirs.push("/x".into());
        a.turn_to(Page::New);
        assert!(a.extra.goal.is_some() && a.extra.dirs.is_empty(), "a new task has one box");
        for (n, words) in [(1, "one"), (2, "two")] {
            a.past.n = n;
            a.off("", words);
        }
        a.past.n = 0;
        a.off("t", "three");
        assert_eq!(on_way(&a.past), ["one", "two", "three"]);
        a.past.answered(0, "u");
        a.past.answered(2, "");
        assert_eq!(on_way(&a.past), ["one", "three"]);
        a.past.answered(0, "t");
        assert_eq!(on_way(&a.past), ["one"]);
        // the first came while the second's still going, or while you're elsewhere: you stay where you are
        a.came(2, &Page::New, "new");
        assert_eq!(a.page, Page::New);
        a.past.answered(1, "");
        a.came(1, &Page::Crew, "new");
        assert_eq!(a.page, Page::New);
        a.came(1, &Page::New, "new");
        assert_eq!(a.page, Page::Task("new".into()));
    }

    #[test]
    fn a_prompt_can_wait_for_you_for_a_task_or_for_a_time() {
        assert_eq!(start_of("/draft try the new parser", NOW, true), Start::Draft("try the new parser".to_owned()));
        assert_eq!(start_of("/draft", NOW, true), Start::Now);
        assert_eq!(
            start_of("/after @[Fix login](wisp:01ab) write the notes", NOW, true),
            Start::After("01ab".to_owned(), "write the notes".to_owned())
        );
        assert_eq!(start_of("/after lunch", NOW, true), Start::Now);
        let Start::At { at, words, remind } = start_of("in 5 minutes, run the tests", NOW, true) else { panic!("a time") };
        assert_eq!((at, words.as_str(), remind), (NOW + 300_000, "run the tests", false));
        let Start::At { at, words, remind } = start_of("remind me to look at the build in 1 hour", NOW, true) else { panic!("a reminder") };
        assert_eq!((at, words.as_str(), remind), (NOW + 3_600_000, "look at the build", true));
        for plain in ["make the cron run at 2pm", "Monday standup notes", "in the parser, fix the loop", "at least try", "a day in 5 hours"]
        {
            assert_eq!(start_of(plain, NOW, true), Start::Now, "{plain}");
        }
        assert_eq!(start_of("in 5 minutes run it", NOW, false), Start::Now, "Read times is off");
    }

    #[test]
    fn the_arrows_walk_what_was_sent_and_leave_a_draft_alone() {
        let mut l = Vec::new();
        for x in ["one", "two", "one", "three", " "] {
            remember(&mut l, x);
        }
        assert_eq!(l, ["two", "one", "three"]);
        assert_eq!(step(&l, "", None, true), Some(Some(2)));
        assert_eq!(step(&l, "three", Some(2), true), Some(Some(1)));
        assert_eq!(step(&l, "two", Some(0), true), None);
        assert_eq!(step(&l, "three", Some(2), false), Some(None));
        assert_eq!(step(&l, "three!", Some(2), true), None, "changed: a draft of its own");
        assert_eq!(step(&l, "", None, false), None);
        for i in 0..80 {
            remember(&mut l, &i.to_string());
        }
        assert_eq!((l.len(), l[0].as_str()), (50, "30"));
    }

    #[test]
    fn a_held_send_says_where_the_plan_stands() {
        let v = json!({ "used": 0.91, "to": [0.94, 0.96], "line": 0.9, "label": "Weekly" });
        assert_eq!(hold_words(&v, "Codex").as_deref(), Some("Codex's weekly window is at 91%. This may take it to 96%."));
        let past = json!({ "used": 0.93, "to": [0.93, 0.93], "line": 0.9, "label": "" });
        assert_eq!(hold_words(&past, "Codex").as_deref(), Some("Codex's usage window is at 93%, past your 90% line."));
    }

    #[test]
    fn two_ways_say_what_differs() {
        let w = Way { sub: Some("haiku".to_owned()), no_skills: true };
        assert_eq!((w.said(), w.differs()), ("helpers on Haiku, without skills".to_owned(), true));
        assert!(!Way::default().differs());
    }
}
