//! What every settings-like page shares: reads the wisp answers and that are asked again when something changed them,
//! commands that say what they did, and one kind of form.

use std::rc::Rc;

use rune::TextEdit;
use serde_json::{Map, Value, json};

use crate::link::For;
use crate::state::App;

/// One thing a page asked for: what came last stays while it's asked again.
#[derive(Debug, Clone, Default)]
pub struct Read {
    pub cmd: String,
    pub args: Value,
    pub v: Option<Value>,
    /// why it has nothing to show
    pub bad: String,
    pub busy: bool,
    again: bool,
}

/// How a field is filled in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kind {
    Line,
    /// `you@host` or a web address: a phone's keyboard has its signs and corrects nothing
    Address,
    /// several lines
    Area,
    /// shown as dots, never kept
    Secret,
    Number,
    /// one of these: what it sends, and its name
    Pick(Vec<(String, String)>),
    /// an agent, its model and how hard it thinks, from the prompt box's own list: `claude|opus|high`
    Run(crate::goes::Runs),
    /// what it may do, from the same; with a name for none, none is a choice
    Mode(String),
    /// a computer by its id, from the same
    Place(crate::goes::Places),
    Switch,
    /// one per line, sent as a list
    List,
}

impl Kind {
    /// It's filled in by typing.
    #[must_use]
    pub const fn is_typed(&self) -> bool {
        !matches!(self, Self::Switch | Self::Pick(_) | Self::Run(_) | Self::Mode(_) | Self::Place(_))
    }
}

#[derive(Debug, Clone)]
pub struct Field {
    /// where its value goes; `a.b` goes inside `a`
    pub id: String,
    pub name: String,
    pub hint: String,
    /// said under it, whatever is typed
    pub under: String,
    pub kind: Kind,
    pub text: TextEdit,
    pub on: bool,
    pub must: bool,
    /// shown only while another field is one of these
    pub when: Option<(String, Vec<String>)>,
}

type Send = Rc<dyn Fn(&mut App, Value)>;

/// A form over the page.
#[derive(Clone)]
pub struct Sheet {
    pub title: String,
    pub note: String,
    pub fields: Vec<Field>,
    pub go: String,
    pub danger: bool,
    /// a plugin asks for this, not you, since then: only a press on its button is a yes, and not one that was on its way
    pub theirs: Option<crate::sys::Instant>,
    pub busy: bool,
    pub bad: String,
    /// what's wrong is in a field here, not the wisp's answer: it goes as soon as it's right
    pub unfit: bool,
    /// what it held when the wisp said no: changed since, what it said is over
    pub tried: Value,
    /// words to copy or read, under the note
    pub code: String,
    pub send: Send,
    /// something else it can do, beside its buttons
    pub also: Option<(String, Does)>,
    /// what the choices so far come to, under them
    pub says: Option<Says>,
    /// what it held as it opened
    pub was: Option<Value>,
    /// what to do when it's closed without an answer
    pub no: Option<Does>,
}

/// How long something a plugin asks stands there before a press answers it: longer than between a double click's two.
const SEEN: std::time::Duration = std::time::Duration::from_millis(700);

type Does = Rc<dyn Fn(&mut App)>;
type Says = Rc<dyn Fn(&App, &Value) -> String>;

impl std::fmt::Debug for Sheet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Sheet").field("title", &self.title).field("fields", &self.fields).finish_non_exhaustive()
    }
}

#[must_use]
pub fn field(id: &str, name: &str, kind: Kind) -> Field {
    Field {
        id: id.to_owned(),
        name: name.to_owned(),
        hint: String::new(),
        under: String::new(),
        kind,
        text: TextEdit::new(""),
        on: false,
        must: false,
        when: None,
    }
}

impl Field {
    #[must_use]
    pub fn under(mut self, h: &str) -> Self {
        h.clone_into(&mut self.under);
        self
    }
    #[must_use]
    pub fn hint(mut self, h: &str) -> Self {
        h.clone_into(&mut self.hint);
        self
    }
    #[must_use]
    pub fn is(mut self, v: &str) -> Self {
        self.text = TextEdit::new(v);
        self
    }
    #[must_use]
    pub fn on(mut self, on: bool) -> Self {
        self.on = on;
        self
    }
    #[must_use]
    pub fn must(mut self) -> Self {
        self.must = true;
        self
    }
    #[must_use]
    pub fn when(mut self, id: &str, one_of: &[&str]) -> Self {
        self.when = Some((id.to_owned(), one_of.iter().map(|x| (*x).to_owned()).collect()));
        self
    }
}

impl Sheet {
    #[must_use]
    pub fn new(title: &str, go: &str, send: impl Fn(&mut App, Value) + 'static) -> Self {
        Self {
            title: title.to_owned(),
            note: String::new(),
            fields: Vec::new(),
            go: go.to_owned(),
            danger: false,
            theirs: None,
            busy: false,
            bad: String::new(),
            unfit: false,
            tried: Value::Null,
            code: String::new(),
            send: Rc::new(send),
            also: None,
            says: None,
            was: None,
            no: None,
        }
    }
    #[must_use]
    pub fn note(mut self, n: impl Into<String>) -> Self {
        self.note = n.into();
        self
    }
    #[must_use]
    pub fn code(mut self, n: impl Into<String>) -> Self {
        self.code = n.into();
        self
    }
    #[must_use]
    pub fn with(mut self, f: Field) -> Self {
        self.fields.push(f);
        self
    }
    #[must_use]
    pub fn also(mut self, name: &str, does: impl Fn(&mut App) + 'static) -> Self {
        self.also = Some((name.to_owned(), Rc::new(does)));
        self
    }
    #[must_use]
    pub fn says(mut self, f: impl Fn(&App, &Value) -> String + 'static) -> Self {
        self.says = Some(Rc::new(f));
        self
    }
    #[must_use]
    pub fn or_else(mut self, does: impl Fn(&mut App) + 'static) -> Self {
        self.no = Some(Rc::new(does));
        self
    }
    /// What's typed so far, whatever's missing.
    #[must_use]
    pub fn typed(&self) -> Value {
        self.fields.iter().map(|f| (f.id.clone(), if f.kind == Kind::Switch { json!(f.on) } else { json!(f.text.text) })).collect()
    }
    #[must_use]
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }

    /// Whether this field is asked for, by what the others say.
    pub fn asks(&self, f: &Field) -> bool {
        f.when.as_ref().is_none_or(|(id, one_of)| {
            self.fields.iter().find(|x| x.id == *id).is_some_and(|x| {
                self.asks(x) && one_of.iter().any(|v| if x.kind == Kind::Switch { (v == "true") == x.on } else { *v == x.text.text })
            })
        })
    }

    /// What to say is wrong now.
    #[must_use]
    pub fn complaint(&self) -> String {
        if self.unfit {
            self.values().err().unwrap_or_default()
        } else if self.tried.is_null() || self.tried == self.typed() {
            self.bad.clone()
        } else {
            String::new()
        }
    }

    /// What it says, as a command's arguments. An empty field isn't there; the error names one that has to be.
    pub fn values(&self) -> Result<Value, String> {
        let mut out = json!({});
        for f in self.fields.iter().filter(|f| self.asks(f)) {
            let t = f.text.text.trim();
            let v = match &f.kind {
                Kind::Switch => json!(f.on),
                _ if t.is_empty() => {
                    if f.must {
                        return Err(if f.kind == Kind::Area {
                            "Write something first".to_owned()
                        } else {
                            format!("{} is missing", f.name)
                        });
                    }
                    continue;
                }
                Kind::Number => match (t.parse::<i64>(), t.parse::<f64>()) {
                    (Ok(n), _) => json!(n),
                    (_, Ok(n)) => json!(n),
                    _ => return Err(format!("{} has to be a number", f.name)),
                },
                Kind::List => json!(t.lines().map(str::trim).filter(|x| !x.is_empty()).collect::<Vec<_>>()),
                _ => json!(t),
            };
            put(&mut out, &f.id, v);
        }
        Ok(out)
    }
}

/// Puts a value at `a.b`, making what's on the way.
pub fn put(at: &mut Value, path: &str, v: Value) {
    if !at.is_object() {
        *at = Value::Object(Map::new());
    }
    let Some(o) = at.as_object_mut() else { return };
    match path.split_once('.') {
        None => {
            o.insert(path.to_owned(), v);
        }
        Some((a, rest)) => put(o.entry(a.to_owned()).or_insert_with(|| json!({})), rest, v),
    }
}

/// The wisp's agents, as it last found them.
pub const HARNESSES: &str = "plugin:wisp.runtime:harnesses";

impl App {
    /// Asks for something a page shows. What it was stays until the answer is in.
    pub fn read(&mut self, key: &str, cmd: &str, args: Value) {
        let r = self.reads.entry(key.to_owned()).or_default();
        if r.args != args || r.cmd != cmd {
            r.v = None;
            r.bad.clear();
        }
        (r.cmd, r.args) = (cmd.to_owned(), args.clone());
        if r.busy {
            r.again = true;
            return;
        }
        r.busy = true;
        let link = if key == "login" { self.login_link() } else { &self.link };
        link.cmd(cmd, args, For::Read(key.to_owned()));
    }

    /// While this page is on screen, news on a topic makes these reads old.
    pub fn follow(&mut self, topic: &str, key: &str) {
        let f = (topic.to_owned(), key.to_owned());
        if self.follows.contains(&f) {
            return;
        }
        if !self.follows.iter().any(|x| x.0 == topic) {
            self.link.watch(topic.to_owned(), true);
        }
        self.follows.push(f);
    }

    pub fn unfollow(&mut self) {
        // the sandboxes that start are in the list on every page, and any page's box says when its agent is signed out,
        // and the sidebar's foot says whose wisp this is
        let (stay, go) = std::mem::take(&mut self.follows).into_iter().partition(|f: &(String, String)| {
            matches!(f.1.as_str(), "launches" | "computers" | "ratings" | "update" | "pairs" | "agents" | "grid" | "pad")
        });
        self.follows = stay;
        let mut topics: Vec<String> = go.into_iter().map(|f| f.0).filter(|t| !self.follows.iter().any(|f| f.0 == *t)).collect();
        topics.sort();
        topics.dedup();
        let stay = &self.follows;
        self.rows.retain(|k, _| stay.iter().any(|f| f.0 == k.0));
        for t in topics {
            self.link.watch(t, false);
        }
    }

    /// What changed in the rows of the topics it follows.
    pub fn fold_rows(&mut self, ops: &[wisp_protocol::EntityOp]) {
        use wisp_protocol::Change;
        for o in ops.iter().filter(|o| self.follows.iter().any(|f| f.0 == o.topic.as_str())) {
            let k = (o.topic.as_str().to_owned(), o.e.clone(), o.id.clone());
            match &o.change {
                Change::Upsert { v } => {
                    self.rows.insert(k, v.clone());
                }
                Change::Del => {
                    self.rows.remove(&k);
                }
                Change::Patch { ops } => {
                    if let Some(v) = self.rows.get_mut(&k) {
                        let _ = wisp_protocol::apply_patch(v, ops);
                    }
                }
                Change::Append { .. } => {}
            }
        }
    }

    /// The rows of one kind, on a topic this page follows.
    pub fn rows_of<'a>(&'a self, kind: &'a str) -> impl Iterator<Item = (&'a str, &'a Value)> {
        self.rows.iter().filter(move |(k, _)| k.1 == kind).map(|(k, v)| (k.2.as_str(), v))
    }

    pub fn moved(&mut self, topics: &[String]) {
        if topics.iter().any(|t| t == "machines") {
            self.link.cmd("machines.list", json!({}), For::Machines);
        }
        // one signed in or out somewhere else, came or went: the box and the picker follow
        if topics.iter().any(|t| t == HARNESSES) {
            self.link.cmd("runtime.agents", json!({}), For::Agents);
        }
        if topics.iter().any(|t| t == wisp_pad_api::TOPIC) {
            self.pad.heard = true;
            self.pad_heard();
        }
        let mut keys: Vec<String> = self.follows.iter().filter(|f| topics.contains(&f.0)).map(|f| f.1.clone()).collect();
        keys.sort();
        keys.dedup();
        self.reread(&keys);
    }

    /// Asks again for everything whose key starts with one of these.
    pub fn reread(&mut self, keys: &[String]) {
        let all: Vec<(String, String, Value)> = self
            .reads
            .iter()
            .filter(|(k, _)| keys.iter().any(|x| k.starts_with(x.as_str())))
            .map(|(k, r)| (k.clone(), r.cmd.clone(), r.args.clone()))
            .collect();
        for (k, cmd, args) in all {
            self.read(&k, &cmd, args);
        }
    }

    pub fn got(&self, key: &str) -> &Value {
        self.reads.get(key).and_then(|r| r.v.as_ref()).unwrap_or(&Value::Null)
    }

    /// What there is to say instead of its content: it's on its way, or why it can't come.
    pub fn unread(&self, key: &str) -> Option<String> {
        match self.reads.get(key) {
            Some(r) if r.v.is_some() => None,
            Some(r) if !r.bad.is_empty() => Some(r.bad.clone()),
            _ => Some("One moment".to_owned()),
        }
    }

    pub fn read_came(&mut self, key: &str, v: Result<Value, String>) {
        let Some(r) = self.reads.get_mut(key) else { return };
        r.busy = false;
        match v {
            Ok(v) => {
                r.bad.clear();
                if key == "olds" {
                    self.olds.came(&v);
                }
                r.v = Some(v);
            }
            Err(e) => r.bad = e,
        }
        if std::mem::take(&mut r.again) {
            let (cmd, args) = (r.cmd.clone(), r.args.clone());
            self.read(key, &cmd, args);
        }
        if self.find.is_some() {
            self.look_up();
        }
    }

    /// Does something: says so once it's done, asks again for what it changed, and closes the form it came from.
    pub fn act(&mut self, cmd: &str, args: Value, said: &str, again: &[&str]) {
        if let Some(s) = &mut self.sheet {
            s.busy = true;
            s.bad.clear();
        } else if !cmd.starts_with("accounts.login") {
            let (of, said, again) = (cmd.to_owned(), said.to_owned(), again.iter().map(|x| (*x).to_owned()).collect::<Vec<_>>());
            return self.then_told("", cmd, args, move |a, r| a.did(&of, said, &again, r));
        }
        let link = if cmd.starts_with("accounts.login") { self.login_link() } else { &self.link };
        link.cmd(
            cmd,
            args,
            For::Did { cmd: cmd.to_owned(), said: said.to_owned(), again: again.iter().map(|x| (*x).to_owned()).collect() },
        );
    }

    pub fn did(&mut self, cmd: &str, said: String, again: &[String], r: Result<Value, String>) {
        match r {
            Ok(v) => {
                // the form that asked, not one opened since
                if self.sheet.as_ref().is_some_and(|s| s.busy) {
                    self.sheet = None;
                }
                self.after(cmd, &v);
                if !said.is_empty() {
                    self.say(said);
                }
                self.reread(again);
            }
            Err(e) => {
                if let Some(s) = self.sheet.as_mut().filter(|s| s.busy) {
                    s.busy = false;
                    s.tried = s.typed();
                    s.bad = e;
                    return;
                }
                self.say(e);
                // a switch that moved as it was pressed
                self.reread(again);
            }
        }
    }

    /// Puts the form away unanswered.
    /// The keyboard goes back to what you were writing when a form closes: the open file, else the message.
    fn back_to_words(&mut self) {
        if self.panel.file.is_some() {
            self.focus = Some(self.editor_now());
        } else if cfg!(not(phone)) {
            // a phone's keyboard comes up when the box is touched
            self.popped = true;
        }
    }

    pub fn shut_sheet(&mut self) {
        let Some(sheet) = self.sheet.take() else { return };
        self.pop = None;
        self.back_to_words();
        if let Some(no) = &sheet.no {
            return no(self);
        }
        // what you wrote isn't lost to a stray Escape
        if sheet.was.as_ref().is_some_and(|w| *w != sheet.typed()) && !sheet.busy {
            let kept = std::cell::RefCell::new(Some(sheet));
            self.undoable("Closed without saving", move |s| s.sheet = kept.take());
        }
    }

    /// What it asked is done: nothing typed there is lost.
    pub fn done_sheet(&mut self) {
        self.sheet = None;
        self.back_to_words();
    }

    pub fn open_sheet(&mut self, mut s: Sheet, tx: &mut rune::Tx) {
        s.was = Some(s.typed());
        let first = s.fields.iter().find(|f| f.kind.is_typed()).map(|f| f.id.clone());
        self.sheet = Some(s);
        if let Some(id) = first {
            tx.focus_when_shown(format!("f-{id}"), true);
        } else {
            tx.focus_when_shown("sheet-go", false);
        }
    }

    /// Asks before something that can't be taken back.
    pub fn sure(&mut self, title: &str, note: &str, go: &str, does: impl Fn(&mut Self) + 'static) {
        self.sheet = Some(Sheet::new(title, go, move |s, _| does(s)).note(note).danger());
        // or what had the keyboard under it keeps it
        self.focus = Some("sheet-go");
    }

    pub fn send_sheet(&mut self) {
        let Some(s) = &mut self.sheet else { return };
        if s.busy || s.theirs.is_some_and(|t| t.elapsed() < SEEN) {
            return;
        }
        match s.values() {
            Ok(v) => {
                // what was wrong with the last try is over
                s.bad.clear();
                s.unfit = false;
                s.tried = Value::Null;
                let send = s.send.clone();
                send(self, v);
                // one that asked the wisp waits for its answer; any other is over
                if self.sheet.as_ref().is_some_and(|x| !x.busy && x.bad.is_empty() && Rc::ptr_eq(&x.send, &send)) {
                    self.sheet = None;
                    if self.focus.is_none() {
                        self.back_to_words();
                    }
                }
            }
            Err(e) => (s.bad, s.unfit) = (e, true),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Kind, Sheet, field};

    fn sheet() -> Sheet {
        Sheet::new("t", "Go", |_, _| {})
            .with(field("name", "Name", Kind::Line).must().is("ci"))
            .with(field("on.kind", "When", Kind::Pick(vec![])).is("cron"))
            .with(field("on.cron", "Schedule", Kind::Line).must().when("on.kind", &["cron"]).is("0 9 * * *"))
            .with(field("on.url", "Address", Kind::Line).must().when("on.kind", &["web"]))
            .with(field("max", "At most", Kind::Number).is("3"))
            .with(field("users", "Who", Kind::List).is("a\n\n b "))
            .with(field("quiet", "Quiet", Kind::Switch))
    }

    #[test]
    fn a_form_says_only_what_it_asks() {
        assert_eq!(
            sheet().values(),
            Ok(json!({ "name": "ci", "on": { "kind": "cron", "cron": "0 9 * * *" }, "max": 3, "users": ["a", "b"], "quiet": false }))
        );
    }

    #[test]
    fn a_form_names_what_is_missing_or_wrong() {
        let mut s = sheet();
        s.fields[1] = s.fields[1].clone().is("web");
        assert_eq!(s.values(), Err("Address is missing".to_owned()));
        s.fields[1] = s.fields[1].clone().is("cron");
        s.fields[4] = s.fields[4].clone().is("many");
        assert_eq!(s.values(), Err("At most has to be a number".to_owned()));
    }
}
