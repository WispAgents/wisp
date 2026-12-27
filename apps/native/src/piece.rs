//! What a plugin of yours shows in Settings (ADR-0048): its code runs out of reach in a page that can load nothing, and
//! only says what it would like drawn, by name. That's read here and drawn with the app's own controls. What it asks of
//! wisp goes out as the plugin itself, held to what you let it do.

use std::collections::BTreeMap;
use std::time::Duration;

use serde_json::{Map, Value, json};
use wisp_view::model::s;

use crate::link::{For, Then};
use crate::state::{App, Page};
use crate::sys::Instant;
use crate::web::Web;

const PAGE: &str = include_str!("../assets/piece.html");
const ONLY: &str = "default-src 'none'; script-src 'unsafe-inline' blob:; worker-src blob:; frame-src 'self' about: data: blob:";

/// Around a page a plugin wrote itself, and what both may load: only what's written in them.
const SHEET: &str = include_str!("../assets/sheet.html");
const CLOSED: &str = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; font-src data:; media-src data: blob:; frame-src about:; base-uri 'none'; form-action 'none'";
/// How tall one is on New task and in a card when it doesn't say, and how many sections a plugin has there.
const TALL: f64 = 240.0;
const HOME: usize = 3;

/// The controls it may name.
const KIT: [&str; 12] =
    ["Stack", "Inline", "Text", "Button", "Input", "Switch", "Select", "SettingsRow", "ListRow", "Callout", "Code", "Markdown"];
/// The ones that hold others.
const HOLD: [&str; 4] = ["Stack", "Inline", "Text", "Callout"];
const NODES: usize = 2_000;
const DEEP: usize = 32;
const LONG: usize = 10_000;

/// One thing to draw.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    Words(String),
    Part { kind: &'static str, has: Map<String, Value>, inside: Vec<Node>, on: String },
}

fn cut(t: &str) -> String {
    t.chars().take(LONG).collect()
}

fn node(v: &Value, left: &mut usize, deep: usize) -> Option<Node> {
    if *left == 0 || deep > DEEP {
        return None;
    }
    *left -= 1;
    match v {
        Value::String(t) => return Some(Node::Words(cut(t))),
        Value::Number(n) => return Some(Node::Words(n.to_string())),
        _ => {}
    }
    let kind = KIT.into_iter().find(|k| *k == s(v, "c"))?;
    let has = v.get("p").and_then(Value::as_object).cloned().unwrap_or_default();
    // the one thing a row holds at its end is drawn as any other: read as its only child
    let inside = if kind == "SettingsRow" {
        has.get("control").and_then(|c| node(c, left, deep + 1)).into_iter().collect()
    } else if HOLD.contains(&kind) {
        v.get("k").and_then(Value::as_array).into_iter().flatten().filter_map(|k| node(k, left, deep + 1)).collect()
    } else {
        Vec::new()
    };
    let has = has.into_iter().filter(|(_, v)| !v.is_object()).map(|(k, v)| (k, v.as_str().map_or(v.clone(), |t| json!(cut(t))))).collect();
    let on = s(v, "on");
    let fine = on.len() <= 64 && on.chars().all(|c| c.is_ascii_alphanumeric() || "_.:-".contains(c));
    Some(Node::Part { kind, has, inside, on: if fine { on.to_owned() } else { String::new() } })
}

/// What it sent, kept to what the app draws: the rest is dropped.
#[must_use]
pub fn clean(v: &Value) -> Option<Node> {
    node(v, &mut { NODES }, 0)
}

impl Node {
    /// The fields in it: the event each sends, and what it says it holds.
    fn fields(&self, out: &mut Vec<(String, String)>) {
        if let Self::Part { kind, has, inside, on } = self {
            if *kind == "Input" && !on.is_empty() {
                out.push((on.clone(), has.get("value").and_then(Value::as_str).unwrap_or_default().to_owned()));
            }
            for k in inside {
                k.fields(out);
            }
        }
    }
}

pub struct Piece {
    pub plugin: String,
    pub id: String,
    pub title: String,
    module: String,
    /// a page it wrote itself, drawn as it is, and how tall it is where that isn't the whole page
    pub html: Option<String>,
    pub tall: f32,
    /// under New task's lists instead of over them
    pub bottom: bool,
    pub place: String,
    /// the colours its page was told last, and whether it was told to rest
    told: (Value, bool),
    pub web: Web,
    pub tree: Option<Node>,
    pub wrong: String,
    /// what you typed in each of its fields, until it says something else is in it
    sent: BTreeMap<String, Vec<String>>,
    /// it isn't kept yet: it only reads
    trying: bool,
    /// the task whose button it is, as it's told
    about: Option<Value>,
    /// it may open one thing: you just pressed something in it
    pub(crate) pressed: Option<Instant>,
    /// when its own page last opened something
    left: Option<Instant>,
    /// its code is there, and what it was told before that
    there: bool,
    early: Vec<Value>,
    /// a button in the prompt box: which box it was pressed in, and what it may do there
    pub into: Option<crate::box_piece::Into>,
}

/// The colours and letters its own page is drawn in, by the names its reference gives.
fn colours(t: &crate::theme::Theme, font: &str) -> Value {
    let sans = match font {
        "serif" => "ui-serif, Georgia, serif",
        "mono" => "ui-monospace, Menlo, Consolas, monospace",
        _ => "system-ui, sans-serif",
    };
    json!({ "dark": t.dark, "vars": {
        "--bg": t.bg.hex(), "--surface": t.up.hex(), "--hover": t.hov.hex(), "--line": t.line.hex(), "--ink": t.ink.hex(),
        "--muted": t.mut_.hex(), "--accent": t.main.hex(), "--on-accent": t.on_main.hex(), "--good": t.fin.hex(), "--bad": t.bad.hex(),
        "--sans": sans, "--mono": "ui-monospace, Menlo, Consolas, monospace", "--scheme": if t.dark { "dark" } else { "light" },
    } })
}

/// How long after a press it may still open what you pressed: it may ask wisp something first.
pub const SOON: Duration = Duration::from_secs(5);

/// The page on the web it would like opened.
fn page_of(to: &Value) -> Option<&str> {
    Some(s(to, "url")).filter(|u| u.starts_with("https://") && u.len() <= 2_000)
}

/// An address in letters that are what they look like: one that turns the line round, or breaks it, is written out.
fn plain(url: &str) -> String {
    let mut b = [0; 4];
    let mut out = String::new();
    for c in url.trim().chars() {
        if c.is_ascii_graphic() {
            out.push(c);
        } else {
            out.extend(c.encode_utf8(&mut b).bytes().map(|x| format!("%{x:02X}")));
        }
    }
    out
}

/// As it's asked about: whole, or said how much more there is.
fn shown(url: &str) -> String {
    const MOST: usize = 400;
    let more = url.len().saturating_sub(MOST);
    if more == 0 { url.to_owned() } else { format!("{}\u{2026} and {more} more characters", &url[..MOST]) }
}

impl Piece {
    fn new(v: &Value) -> Self {
        Self::of(v, false, None)
    }

    #[must_use]
    pub fn of(v: &Value, trying: bool, about: Option<Value>) -> Self {
        let html = v.get("html").and_then(Value::as_str).map(str::to_owned);
        let web =
            if html.is_some() { Web::sheet(SHEET.to_owned(), CLOSED.to_owned()) } else { Web::page(PAGE.to_owned(), ONLY.to_owned()) };
        #[allow(clippy::cast_possible_truncation)] // held above
        let tall = v.get("height").and_then(Value::as_f64).unwrap_or(TALL).clamp(40.0, 800.0) as f32;
        Self {
            html,
            tall,
            bottom: v.get("bottom") == Some(&Value::Bool(true)),
            place: s(v, "place").to_owned(),
            told: (Value::Null, false),
            left: None,
            trying,
            about,
            plugin: s(v, "plugin").to_owned(),
            id: s(v, "id").to_owned(),
            title: s(v, "title").to_owned(),
            module: s(v, "module").to_owned(),
            web,
            tree: None,
            wrong: String::new(),
            sent: BTreeMap::new(),
            pressed: None,
            there: false,
            early: Vec::new(),
            into: None,
        }
    }

    /// It's still this one, as wisp has it now.
    pub(crate) fn same(&self, v: &Value, trying: bool) -> bool {
        self.id == s(v, "id")
            && self.trying == trying
            && self.module == s(v, "module")
            && self.html.as_deref() == v.get("html").and_then(Value::as_str)
    }

    /// Something happened that it may answer. Before its code is there, it waits for it.
    pub(crate) fn tell(&mut self, on: &str, value: &Value) {
        let m = json!({ "t": "event", "on": on, "value": value });
        if self.there {
            self.post(&m);
        } else if self.early.len() < 50 {
            self.early.push(m);
        }
    }

    /// The task its tab stands beside.
    pub(crate) fn beside(&self) -> &str {
        self.about.as_ref().map_or("", |t| s(t, "id"))
    }

    #[must_use]
    pub(crate) fn is_there(&self) -> bool {
        self.there
    }

    /// What it's told once its page is there.
    #[must_use]
    pub fn early(&self) -> &[Value] {
        &self.early
    }

    pub(crate) fn post(&self, m: &Value) {
        self.web.call(&format!("stage.post({m})"));
    }

    /// Where the words typed in one of its fields are.
    #[must_use]
    pub fn field(&self, on: &str) -> String {
        format!("piece {} {on}", self.id)
    }
}

impl App {
    /// The panes of the plugins that are on, each run while Settings shows them.
    pub fn open_pieces(&mut self) {
        self.pieces.clear();
        if !crate::web::APPS {
            return;
        }
        let then = Then::new(|a: &mut Self, r| {
            let Ok(v) = r else { return };
            if a.page != Page::Settings(crate::settings::Part::Plugins) {
                return;
            }
            a.pieces = v.as_array().into_iter().flatten().filter(|u| s(u, "place") == "shell.settings").map(Piece::new).collect();
        });
        self.link.cmd("plugins.ui", json!({}), For::Then(then));
    }

    /// New task's sections: each runs while the page is open, and only the ones that changed start again.
    pub fn home_pieces(&mut self) {
        if self.page != Page::New {
            return;
        }
        // what a button in the box opened isn't the page's
        let (mut now, mut was): (Vec<Piece>, Vec<Piece>) = std::mem::take(&mut self.pieces).into_iter().partition(|p| p.into.is_some());
        if self.change.asking || !crate::web::APPS {
            self.pieces = now;
            return;
        }
        let all: Vec<Value> = self.pieces_in("shell.home").cloned().collect();
        for u in &all {
            let (id, trying) = (s(u, "id"), self.tried_piece(s(u, "id")).is_some());
            if now.iter().filter(|p| p.into.is_none() && p.plugin == s(u, "plugin")).count() == HOME {
                continue;
            }
            let mut new = Piece::of(u, trying, None);
            let same = |p: &Piece| p.id == id && p.trying == trying && p.module == new.module && p.html == new.html;
            if let Some(i) = was.iter().position(same) {
                let old = was.swap_remove(i);
                now.push(Piece { tall: new.tall, bottom: new.bottom, title: new.title, ..old });
                continue;
            }
            // as it was last time, until it says how it is now: nothing on the page jumps
            new.tree = self.change.drew.get(id).filter(|d| d.0 == new.module).map(|d| d.1.clone());
            now.push(new);
        }
        self.pieces = now;
    }

    /// Whether the window is the one in use, as its pages are told: asked only while there are any.
    pub fn rests_pieces(&self, cx: &rune::Cx<Self>) {
        if self.pieces.iter().chain(&self.ran).any(|p| p.html.is_some())
            && self.looked_at.replace(cx.window_focused()) != cx.window_focused()
            && let Some(w) = &self.waker
        {
            w();
        }
    }

    /// The pages plugins wrote are told what the app wears, and to rest while the window isn't the one in use.
    fn wear_pieces(&mut self) {
        if !self.pieces.iter().chain(&self.ran).any(|p| p.html.is_some() && !p.told.0.is_null()) {
            return;
        }
        let worn = colours(self.now(), &self.shape.font);
        let rests = !self.looked_at.get();
        for p in self.pieces.iter_mut().chain(&mut self.ran).filter(|p| p.html.is_some() && !p.told.0.is_null()) {
            if p.told.0 != worn {
                p.post(&json!({ "t": "theme", "look": worn }));
                p.told.0.clone_from(&worn);
            }
            if p.told.1 != rests {
                p.post(&json!({ "t": "still", "on": rests }));
                p.told.1 = rests;
            }
        }
    }

    /// Something was done to what it drew.
    pub fn piece_event(&mut self, id: &str, on: &str, value: Option<&Value>) {
        let Some(p) = self.pieces.iter_mut().chain(&mut self.ran).find(|p| p.id == id) else { return };
        if let Some(Value::String(t)) = value {
            let l = p.sent.entry(on.to_owned()).or_default();
            l.push(t.clone());
            let more = l.len().saturating_sub(200);
            l.drain(..more);
        }
        // words typed aren't a press: they'd open a page at the first letter
        p.pressed = (!value.is_some_and(Value::is_string)).then(Instant::now);
        p.post(&json!({ "t": "event", "on": on, "value": value }));
    }

    /// A plugin's link out: an address can carry what the plugin read, so you see it whole before it's opened.
    pub fn leave_for(&mut self, url: &str) {
        let to = plain(url);
        let note = shown(&to);
        let ask = crate::desk::Sheet::new("Open this page?", "Open", move |s, _| s.visit = Some(to.clone())).note(&note);
        self.sheet = Some(crate::desk::Sheet { theirs: Some(Instant::now()), ..ask });
        // the key you're still pressing isn't a yes
        self.focus = Some("sheet-no");
    }

    /// One kept while it was tried here starts again: it has all it asks for from now on.
    pub fn pieces_kept(&mut self) {
        if self.change.tried.is_some() {
            return;
        }
        for p in self.pieces.iter_mut().filter(|p| p.trying) {
            if let Some(u) = self.change.drawn.iter().find(|u| s(u, "id") == p.id) {
                *p = Piece { into: p.into.take(), ..Piece::of(u, false, p.about.take()) };
            }
        }
    }

    pub fn poll_pieces(&mut self) -> bool {
        let mut drew = false;
        self.wear_pieces();
        self.ask_draws();
        for i in 0..self.pieces.len() {
            let waker = self.waker.clone();
            let p = &mut self.pieces[i];
            if let Err(e) = p.web.fill(waker) {
                drew |= p.wrong != e;
                p.wrong = e;
                continue;
            }
            for m in p.web.take() {
                drew = true;
                self.piece_said(false, i, &m);
            }
        }
        for i in 0..self.ran.len() {
            let waker = self.waker.clone();
            let p = &mut self.ran[i];
            if let Err(e) = p.web.fill(waker) {
                // a tab says so in its place
                drew |= p.wrong != e;
                p.wrong = e;
                continue;
            }
            for m in p.web.take() {
                drew = true;
                self.piece_said(true, i, &m);
            }
        }
        drew
    }

    /// `ran`: it's one that runs with nothing to see.
    fn piece_said(&mut self, ran: bool, i: usize, m: &Value) {
        // it may have gone with what was said just before
        let now = *self.now();
        let Some(p) = (if ran { &mut self.ran } else { &mut self.pieces }).get_mut(i) else { return };
        match s(m, "t") {
            "ready" => {
                if let Some(h) = &p.html {
                    p.told = (colours(&now, &self.shape.font), !self.looked_at.get());
                    p.web.call(&format!("stage.load({},{},{})", json!(h), p.told.0, p.told.1));
                } else {
                    p.post(&json!({ "t": "load", "code": p.module }));
                }
                if let Some(t) = &p.about {
                    p.post(&json!({ "t": "event", "on": "task", "value": t }));
                }
                p.there = true;
                for m in std::mem::take(&mut p.early) {
                    p.post(&m);
                }
            }
            // one with no card has nowhere of its own to say it
            "error" if p.place == crate::acts::RUN || p.silent() => {
                let said = format!("{} stopped: {}", p.title, s(m, "message").chars().take(200).collect::<String>());
                self.toast(&said, None);
            }
            "error" => p.wrong = cut(s(m, "message")),
            "box" if !ran => self.box_asked(i, m),
            "act" => {
                let id = p.id.clone();
                self.act_asked(&id, m);
            }
            "drawn" if ran => {
                let id = p.id.clone();
                self.took_draw(&id, m);
            }
            "render" => {
                p.tree = m.get("tree").and_then(clean);
                let mut fields = Vec::new();
                if let Some(t) = &p.tree {
                    t.fields(&mut fields);
                    if p.place == "shell.home" {
                        self.change.drew.insert(p.id.clone(), (p.module.clone(), t.clone()));
                    }
                }
                for (on, holds) in fields {
                    let key = p.field(&on);
                    // what you typed comes back a moment later: only words it made itself go in the field
                    let yours = p.sent.get(&on).is_some_and(|l| l.contains(&holds));
                    if !self.typing.contains_key(&key) || !yours && self.typing.get(&key).is_some_and(|e| e.text != holds) {
                        p.sent.remove(&on);
                        self.typing.insert(key, rune::TextEdit::new(holds));
                    }
                }
            }
            "call" => {
                let (Some(n), cmd) = (m.get("id").cloned(), s(m, "cmd").to_owned()) else { return };
                let (id, plugin, trying) = (p.id.clone(), p.plugin.clone(), p.trying);
                let then = Then::new(move |a: &mut Self, r| {
                    let Some(p) = a.pieces.iter().chain(&a.ran).find(|p| p.id == id) else { return };
                    p.post(&match r {
                        Ok(v) => json!({ "t": "result", "id": n, "ok": true, "value": v }),
                        Err(e) => json!({ "t": "result", "id": n, "ok": false, "error": e }),
                    });
                });
                let args = m.get("args").cloned().unwrap_or_else(|| json!({}));
                if trying {
                    self.on(&self.change.by).cmd("plugins.try", json!({ "id": plugin, "cmd": cmd, "args": args }), For::Then(then));
                } else {
                    self.link.cmd_as(&plugin, &cmd, args, For::Then(then));
                }
            }
            // only what you just pressed, and once: it can't take you anywhere by itself
            "open" => {
                let yours = if p.html.is_some() {
                    // the browser knows of the press for as long
                    let one = m.get("pressed") == Some(&Value::Bool(true)) && p.left.is_none_or(|t| t.elapsed() > SOON);
                    if one {
                        p.left = Some(Instant::now());
                    }
                    one
                } else {
                    p.pressed.take().is_some_and(|t| t.elapsed() < SOON)
                };
                let to = m.get("to").filter(|_| yours).cloned().unwrap_or_default();
                if let Some(url) = page_of(&to) {
                    self.leave_for(url);
                } else if let Some(id) = self.task(s(&to, "task")).map(|t| s(t, "id").to_owned()) {
                    self.go(Page::Task(id));
                }
            }
            "wheel" if p.place == "shell.home" => {
                #[allow(clippy::cast_possible_truncation)] // held to a page
                let by = m.get("by").and_then(Value::as_f64).unwrap_or(0.0).clamp(-2_000.0, 2_000.0) as f32;
                self.change.down = (self.change.down + by).max(0.0);
                self.glide = Some(("new", self.change.down));
                // what's asked of the window here is done on its next turn
                if let Some(w) = &self.waker {
                    w();
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Node, clean, page_of, plain, shown};

    #[test]
    fn only_controls_the_app_has_are_drawn() {
        let t = clean(
            &json!({ "c": "Stack", "k": ["Hi", 3, { "c": "Iframe" }, { "c": "Button", "p": { "label": "Go", "x": {} }, "on": "go" }, { "c": "Button", "on": "a b" }] }),
        );
        let Some(Node::Part { kind: "Stack", inside, .. }) = t else { panic!("no stack") };
        assert_eq!(inside.len(), 4);
        assert_eq!(inside[1], Node::Words("3".into()));
        assert!(matches!(&inside[2], Node::Part { has, on, .. } if on == "go" && !has.contains_key("x")));
        assert!(matches!(&inside[3], Node::Part { on, .. } if on.is_empty()));
        assert_eq!(clean(&json!([1])), None);
    }

    #[test]
    fn it_opens_only_pages_on_the_web() {
        assert_eq!(page_of(&json!({ "url": "https://trywisp.dev" })), Some("https://trywisp.dev"));
        for no in
            [json!({}), json!("x"), json!({ "url": "http://a.test" }), json!({ "url": "file:///etc" }), json!({ "url": "javascript:1" })]
        {
            assert_eq!(page_of(&no), None, "{no}");
        }
    }

    #[test]
    fn an_address_is_what_it_looks_like() {
        assert_eq!(plain("https://a.test/?q=1#x"), "https://a.test/?q=1#x");
        assert_eq!(plain("https://a.test/\u{202e}moc\n\nx"), "https://a.test/%E2%80%AEmoc%0A%0Ax");
        assert_eq!(shown("https://a.test"), "https://a.test");
        assert!(shown(&"a".repeat(1_990)).ends_with("\u{2026} and 1590 more characters"));
    }

    #[test]
    fn a_tree_without_end_is_cut() {
        let mut deep = json!("in");
        for _ in 0..60 {
            deep = json!({ "c": "Stack", "k": [deep] });
        }
        assert!(!format!("{:?}", clean(&deep)).contains("Words"));
        let many: Vec<_> = (0..5000).map(|i| json!(i)).collect();
        assert!(matches!(clean(&json!({ "c": "Stack", "k": many })), Some(Node::Part { inside, .. }) if inside.len() < 2_000));
    }

    #[test]
    fn a_rows_control_is_what_it_holds() {
        let t = clean(
            &json!({ "c": "SettingsRow", "p": { "title": "Accent", "control": { "c": "Input", "p": { "value": "blue" }, "on": "set" } } }),
        );
        let mut f = Vec::new();
        t.unwrap().fields(&mut f);
        assert_eq!(f, vec![("set".to_owned(), "blue".to_owned())]);
    }
}
