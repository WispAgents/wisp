//! The command palette (Ctrl-K or `:`) and the pickers (`@`, `/`): a fuzzy match over items of every kind (tasks,
//! views, catalogue commands, settings, crew, machines, My Stuff, files).

/// Manual task ordering actions on the selected task (Needs you, Working, Scheduled, For later).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderOp {
    Top,
    Up,
    Down,
    Reset,
}

/// What choosing an item does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    OpenTask(String),
    View(String),
    /// a catalogue command: the composer gets `/<id> `
    Command(String),
    /// an `@` mention or a path, put in the composer
    Insert(String),
    Setting(String),
    /// a scope of the Go to palette (`/task`, `/machine`, `/project`): choosing it completes the word, and what's typed
    /// after it searches that scope alone
    Scope(String),
    /// run the TUI on this machine (its id; None: this computer)
    Machine(Option<String>),
    /// every computer's tasks in one list (the app's All computers)
    AllComputers,
    /// show this project's tasks in the sidebar (its name; None: every project)
    Project(Option<String>),
    /// where `/sandbox` sends a sandbox (a destination's name, or `grid`), ADR-0192
    Destination(String),
    /// `/rewind`: a message to go back to before, and going (ADR-0253)
    RewindTo {
        task: String,
        turn: String,
    },
    Rewind {
        task: String,
        turn: String,
        files: bool,
        stop: bool,
    },
    /// reorder the selected task within its section
    TaskOrder(OrderOp),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub label: String,
    /// what kind it is, shown dim at the right (task, view, command, setting, crew, file…)
    pub kind: String,
    pub pick: Pick,
}

/// A fuzzy score: every query char in order, word starts and contiguous runs better, gaps worse; None when it
/// doesn't match. Each place the first char occurs is tried as the start.
pub fn score(query: &str, label: &str) -> Option<i64> {
    let q: Vec<char> = query.to_lowercase().chars().filter(|c| !c.is_whitespace()).collect();
    if q.is_empty() {
        return Some(0);
    }
    let l: Vec<char> = label.to_lowercase().chars().collect();
    (0..l.len()).filter(|i| l[*i] == q[0]).filter_map(|start| from(&q, &l, start)).max()
}

fn from(q: &[char], l: &[char], start: usize) -> Option<i64> {
    let mut at = start;
    let mut score = -i64::try_from(start).unwrap_or(0) / 4;
    let mut last: Option<usize> = None;
    for c in q {
        let i = (at..l.len()).find(|i| l[*i] == *c)?;
        score += 10;
        if last.is_some_and(|p| p + 1 == i) {
            score += 15;
        }
        if i == 0 || !l[i - 1].is_alphanumeric() {
            score += 8;
        }
        score -= i64::try_from(i - at).unwrap_or(0);
        last = Some(i);
        at = i + 1;
    }
    Some(score)
}

/// An item's score: each word typed matches, in any order (`add mach` finds *machines add*), in its label or, for a
/// command, the words it's typed as (TRY-7). One word scores as before.
fn item_score(query: &str, it: &Item) -> Option<i64> {
    let command = matches!(&it.pick, Pick::Command(_)) || matches!(&it.pick, Pick::Insert(t) if t.starts_with('/'));
    let words: Vec<&str> = query.split_whitespace().collect();
    if words.len() <= 1 {
        let own = score(query, &it.label);
        return if command { own.max(score(query, &it.kind)) } else { own };
    }
    words.iter().try_fold(0, |sum, w| {
        let best = if command { score(w, &it.label).max(score(w, &it.kind)) } else { score(w, &it.label) };
        best.map(|b| sum + b)
    })
}

/// The best matches, best first (ties keep their order).
pub fn filter<'a>(items: &'a [Item], query: &str, max: usize) -> Vec<&'a Item> {
    let mut v: Vec<(i64, usize, &Item)> =
        items.iter().enumerate().filter_map(|(i, it)| item_score(query, it).map(|s| (s, i, it))).collect();
    v.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    v.into_iter().take(max).map(|x| x.2).collect()
}

/// A scope of the Go to palette: the word typed after `/`, what it's for, and its items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Scope {
    pub word: String,
    pub hint: String,
    pub items: Vec<Item>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Palette {
    pub title: String,
    pub query: String,
    pub items: Vec<Item>,
    pub sel: usize,
    /// what a query starting with `/` searches: `/` lists them, `/machine box` searches the machines for "box"
    pub scopes: Vec<Scope>,
    /// the scope items `/` lists, made once
    heads: Vec<Item>,
}

impl Palette {
    pub fn new(title: &str, items: Vec<Item>) -> Self {
        Self { title: title.into(), items, ..Self::default() }
    }

    /// With scopes: `/task`, `/machine`, `/project`… narrow the palette to one kind.
    #[must_use]
    pub fn scoped(mut self, scopes: Vec<Scope>) -> Self {
        self.heads = scopes
            .iter()
            .map(|s| Item { label: format!("/{}", s.word), kind: s.hint.clone(), pick: Pick::Scope(s.word.clone()) })
            .collect();
        self.scopes = scopes;
        self
    }

    /// The scope the query is in and what's typed after it: `/machine bo` → (machine, "bo"); None: no scope (not
    /// `/`-led, or the word isn't finished with a space yet).
    pub fn scope(&self) -> Option<(&Scope, &str)> {
        let rest = self.query.strip_prefix('/')?;
        let (word, q) = rest.split_once(' ')?;
        self.scopes.iter().find(|s| s.word == word).map(|s| (s, q.trim_start()))
    }

    pub fn shown(&self) -> Vec<&Item> {
        if let Some((sc, q)) = self.scope() {
            return filter(&sc.items, q, 50);
        }
        match self.query.strip_prefix('/') {
            // `/` and the start of a word: the scopes it could be
            Some(w) if !self.scopes.is_empty() && !w.contains(' ') => {
                self.heads.iter().filter(|h| h.label[1..].starts_with(w) || score(w, &h.label).is_some()).collect()
            }
            _ => filter(&self.items, &self.query, 50),
        }
    }

    /// Tab or Enter on a scope: its word finished, the palette now searches it. False: the highlighted item isn't one.
    pub fn complete(&mut self) -> bool {
        let Some(Item { pick: Pick::Scope(w), .. }) = self.chosen() else { return false };
        self.query = format!("/{w} ");
        self.sel = 0;
        true
    }
    pub fn chosen(&self) -> Option<Item> {
        self.shown().get(self.sel).map(|i| (*i).clone())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn it(label: &str) -> Item {
        Item { label: label.into(), kind: "x".into(), pick: Pick::View(label.into()) }
    }

    #[test]
    fn fuzzy_finds_in_order_and_ranks_word_starts() {
        assert!(score("fl", "Fix the login").is_some());
        assert!(score("lf", "Fix the login").is_none(), "in order");
        let items = [
            Item { label: "Add a machine".into(), kind: "machines add".into(), pick: Pick::Command("machines add".into()) },
            Item { label: "Machines".into(), kind: "view".into(), pick: Pick::View("machines".into()) },
            Item { label: "Fix the view".into(), kind: "task".into(), pick: Pick::OpenTask("t1".into()) },
        ];
        let got = |q: &str| filter(&items, q, 9).iter().map(|i| i.label.clone()).collect::<Vec<_>>();
        assert_eq!(got("add mach"), ["Add a machine"], "each word, any order, the command's words too");
        assert_eq!(got("machines add"), ["Add a machine"]);
        assert!(!got("view").contains(&"Machines".to_owned()), "a view's kind isn't searched");
        let items = vec![it("settings"), it("ship it"), it("show stuff")];
        let got: Vec<&str> = filter(&items, "st", 5).iter().map(|i| i.label.as_str()).collect();
        assert_eq!(got[0], "show stuff", "a word start wins: {got:?}");
        assert_eq!(filter(&items, "", 5).len(), 3);
        let p = Palette { query: "ship".into(), ..Palette::new("x", items) };
        assert_eq!(p.chosen().unwrap().label, "ship it");
    }

    /// One shortcut for everything (owner, 2026-12-07): `/` lists the scopes, Tab finishes the word, and what's typed
    /// after it searches that scope alone.
    #[test]
    fn a_slash_scope_narrows_the_palette() {
        let m = |id: &str| Item { label: id.into(), kind: "machine".into(), pick: Pick::Machine(Some(id.into())) };
        let scopes = vec![
            Scope { word: "task".into(), hint: "go to a task".into(), items: vec![it("Fix the box")] },
            Scope { word: "machine".into(), hint: "switch computer".into(), items: vec![m("box"), m("laptop")] },
            Scope { word: "project".into(), hint: "show one project".into(), items: Vec::new() },
        ];
        let mut p = Palette::new("Go to", vec![it("box view")]).scoped(scopes);
        let labels = |p: &Palette| p.shown().iter().map(|i| i.label.clone()).collect::<Vec<_>>();
        assert_eq!(labels(&p), ["box view"], "no slash: everything");
        p.query = "/".into();
        assert_eq!(labels(&p), ["/task", "/machine", "/project"]);
        p.query = "/ma".into();
        assert_eq!(labels(&p), ["/machine"]);
        assert!(p.complete());
        assert_eq!(p.query, "/machine ");
        assert_eq!(labels(&p), ["box", "laptop"], "the machines alone");
        p.query.push_str("lap");
        assert_eq!(p.chosen().unwrap().pick, Pick::Machine(Some("laptop".into())));
        assert!(!p.complete(), "a machine isn't a scope");
        p.query = "/nope x".into();
        assert!(p.scope().is_none() && labels(&p).is_empty(), "an unknown scope finds nothing");
    }
}
