//! My Stuff: what you and your agents kept. Its list, what is shown of it, and everything one thing can do.

use crate::sys::Instant;
use std::collections::BTreeMap;
use std::time::Duration;

use rune::{PopupItem, PopupMenu, TextEdit, Tx};
use serde_json::{Value, json};
use wisp_view::model::s;

use crate::clock;
use crate::desk::{Kind, Sheet, field};
use crate::link::{Bytes, For, Then};
use crate::state::{App, Page, now_ms};

/// The setting that says which apps have a place of their own: `<app>@home,<app>@task`.
pub const PINS: &str = "stuff.panes";
/// How long Undo can bring back what was removed.
const UNDO: Duration = Duration::from_secs(6);
/// The most apps pinned at once.
const MOST: usize = 8;

/// The kinds there are, many and one, in the order the page lists them.
pub const KINDS: [(&str, &str, &str); 7] = [
    ("app", "Apps", "App"),
    ("image", "Pictures", "Picture"),
    ("video", "Videos", "Video"),
    ("doc", "Docs", "Doc"),
    ("code", "Code", "Code"),
    ("file", "Files", "File"),
    ("link", "Links", "Link"),
];

/// What the page shows of it.
#[derive(Debug, Default)]
pub struct Shelf {
    pub q: TextEdit,
    pub kind: String,
    pub starred: bool,
    pub by_task: bool,
    pub lines: bool,
    /// the doc being read, and its words once they're here
    pub reading: Option<(String, Option<Result<String, String>>)>,
    /// removed, and gone for good at that time unless it's undone
    leaving: Option<(String, Instant)>,
    /// the ones on their way up
    pub coming: usize,
}

/// What a file is called without what it is, and its end in capitals.
#[must_use]
pub fn ending(name: &str) -> String {
    name.rsplit_once('.')
        .map(|x| x.1)
        .filter(|e| (1..=6).contains(&e.len()) && e.chars().all(char::is_alphanumeric))
        .unwrap_or_default()
        .to_uppercase()
}

#[must_use]
pub fn size(n: u64) -> String {
    let (mut v, mut i) = (n, 0);
    let mut tenth = 0;
    while v >= 1024 && i < 4 {
        tenth = v % 1024 * 10 / 1024;
        v /= 1024;
        i += 1;
    }
    let unit = ["B", "KB", "MB", "GB", "TB"][i];
    if v < 10 && tenth > 0 { format!("{v}.{tenth} {unit}") } else { format!("{v} {unit}") }
}

/// A name as a link can hold it.
#[must_use]
pub fn linkable(title: &str) -> String {
    title.replace(['[', ']', '(', ')'], " ").trim().to_owned()
}

/// Its address without what every address has.
#[must_use]
pub fn bare(url: &str) -> &str {
    let u = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://")).unwrap_or(url);
    u.strip_suffix('/').unwrap_or(u)
}

fn rev(it: &Value) -> i64 {
    it.get("rev").and_then(Value::as_i64).unwrap_or(1)
}

#[must_use]
pub fn file_of(it: &Value) -> String {
    format!("/api/stuff/{}/file?r={}", s(it, "id"), rev(it))
}

#[must_use]
pub fn cover_of(it: &Value) -> String {
    format!("/api/stuff/{}/cover?r={}", s(it, "id"), rev(it))
}

/// Something with words of its own to read here.
#[must_use]
pub fn texty(it: &Value) -> bool {
    it.get("excerpt").is_some_and(Value::is_string)
}

#[must_use]
pub fn has(it: &Value, k: &str) -> bool {
    it.get(k).is_some_and(|v| match v {
        Value::Null | Value::Bool(false) => false,
        Value::String(t) => !t.is_empty(),
        Value::Array(l) => !l.is_empty(),
        Value::Object(o) => !o.is_empty(),
        Value::Number(n) => n.as_f64() != Some(0.0),
        Value::Bool(true) => true,
    })
}

/// The public link shows an older version than this one.
#[must_use]
pub fn behind(it: &Value) -> bool {
    has(it, "published") && it.pointer("/published/rev").and_then(Value::as_i64).unwrap_or(1) != rev(it)
}

/// A language by its own name.
fn language(id: &str) -> String {
    let known = match id {
        "js" | "javascript" => "JavaScript",
        "ts" | "typescript" => "TypeScript",
        "tsx" | "jsx" | "html" | "css" | "json" | "yaml" | "toml" | "sql" | "csv" | "xml" | "svg" => return id.to_uppercase(),
        "sh" | "bash" | "zsh" => "Shell",
        "py" => "Python",
        "rs" => "Rust",
        "rb" => "Ruby",
        "cpp" => "C++",
        _ => {
            let mut c = id.chars();
            return c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect());
        }
    };
    known.to_owned()
}

/// What it is, in a few words: "App, 2 files, 12 KB".
#[must_use]
pub fn facts(it: &Value) -> String {
    let kind = s(it, "kind");
    let mut out = vec![KINDS.iter().find(|k| k.0 == kind).map_or("File", |k| k.2).to_owned()];
    let end = ending(s(it, "name"));
    if !s(it, "lang").is_empty() {
        out[0] = language(s(it, "lang"));
    } else if matches!(kind, "file" | "doc") && !end.is_empty() {
        out[0] = format!("{end} {}", out[0].to_lowercase());
    }
    if kind == "link" {
        bare(s(it, "url")).split('/').next().unwrap_or_default().clone_into(&mut out[0]);
    }
    match it.get("files").and_then(Value::as_u64) {
        Some(1) => out.push("1 file".to_owned()),
        Some(n) if n > 1 => out.push(format!("{n} files")),
        _ => {}
    }
    if let Some(n) = it.get("size").and_then(Value::as_u64).filter(|n| *n > 0 && kind != "link") {
        out.push(size(n));
    }
    out.join(", ")
}

/// Every word is somewhere in it: its title, name, note, #tags, task, address, kind, language or opening.
#[must_use]
pub fn matches(it: &Value, q: &str) -> bool {
    let tags = it.get("tags").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
    let tags = tags.fold(String::new(), |all, t| all + "#" + t + " ");
    let kind = KINDS.iter().find(|k| k.0 == s(it, "kind")).map_or("", |k| k.1);
    let open: String = s(it, "excerpt").chars().take(600).collect();
    let from = it.pointer("/from/title").and_then(Value::as_str).unwrap_or_default();
    let all =
        [s(it, "title"), s(it, "name"), s(it, "note"), &tags, from, s(it, "url"), kind, s(it, "lang"), &open].join(" ").to_lowercase();
    q.to_lowercase().split_whitespace().all(|w| all.contains(w))
}

/// Where the apps are pinned, in order: the app and its place.
#[must_use]
pub fn pins(v: &str) -> Vec<(String, String)> {
    v.split(',')
        .map(str::trim)
        .filter(|x| !x.is_empty())
        .map(|x| x.rsplit_once('@').map_or((x.to_owned(), "task".to_owned()), |(a, w)| (a.trim().to_owned(), w.trim().to_owned())))
        .collect()
}

/// The app a pin names: by its id, or by the name an agent gave it.
fn is_app(it: &Value, name: &str) -> bool {
    let low = name.to_lowercase();
    s(it, "kind") == "app" && (s(it, "id") == name || s(it, "name").to_lowercase() == low || s(it, "title").to_lowercase() == low)
}

/// The list's groups: their names, and their things in the order they came.
pub type Groups<'a> = Vec<(String, Vec<&'a Value>)>;

fn into<'a>(out: &mut Groups<'a>, name: String, it: &'a Value) {
    match out.iter_mut().find(|g| g.0 == name) {
        Some(g) => g.1.push(it),
        None => out.push((name, vec![it])),
    }
}

impl App {
    /// The page opened, or pinned apps need their names.
    pub fn open_stuff(&mut self) {
        self.follow("stuff", "stuff");
        self.read("stuff", "stuff.list", json!({}));
        self.read("stuff-to", "stuff.targets", json!({}));
    }

    /// Everything kept, but what's leaving.
    pub fn kept_things(&self) -> impl Iterator<Item = &Value> {
        let gone = self.stuff.leaving.as_ref().map(|x| x.0.as_str());
        self.got("stuff").as_array().into_iter().flatten().filter(move |x| Some(s(x, "id")) != gone)
    }

    #[must_use]
    pub fn thing(&self, id: &str) -> Option<&Value> {
        self.got("stuff").as_array()?.iter().find(|x| s(x, "id") == id)
    }

    /// What the words, the kind and the star leave.
    #[must_use]
    pub fn things(&self) -> Vec<&Value> {
        let (q, f) = (self.stuff.q.text.trim(), &self.stuff);
        let mut l: Vec<&Value> = self
            .kept_things()
            .filter(|x| (f.kind.is_empty() || s(x, "kind") == f.kind) && (!f.starred || has(x, "starred")) && matches(x, q))
            .collect();
        l.sort_by_key(|x| std::cmp::Reverse(x.get("at").and_then(Value::as_i64)));
        l
    }

    /// Today, Yesterday, This week, then months; or by the task each came from.
    #[must_use]
    pub fn stuff_groups(&self) -> Groups<'_> {
        let mut out: Groups = Vec::new();
        for it in self.things() {
            let name = if self.stuff.by_task {
                match it.pointer("/from/session").and_then(Value::as_str) {
                    None => "Kept by you".to_owned(),
                    Some(id) => {
                        match self.task(id).map_or_else(|| it.pointer("/from/title").and_then(Value::as_str), |t| Some(s(t, "title"))) {
                            Some(t) if !t.is_empty() => t.to_owned(),
                            _ => "A task that's gone".to_owned(),
                        }
                    }
                }
            } else {
                clock::group(it.get("at").and_then(Value::as_i64).unwrap_or(0), now_ms())
            };
            into(&mut out, name, it);
        }
        out
    }

    /// The apps pinned at a place.
    #[must_use]
    pub fn pinned(&self, place: &str) -> Vec<&Value> {
        let v = self.setting_text(PINS);
        let mut out: Vec<&Value> = Vec::new();
        for (app, at) in pins(&v) {
            if at == place
                && let Some(it) = self.kept_things().find(|x| is_app(x, &app))
                && !out.iter().any(|x| s(x, "id") == s(it, "id"))
            {
                out.push(it);
            }
        }
        out
    }

    fn setting_text(&self, key: &str) -> String {
        self.conf(key).as_str().unwrap_or_default().to_owned()
    }

    /// Whether any app is pinned: their names are needed before the page is opened.
    #[must_use]
    pub fn has_pins(&self) -> bool {
        !self.setting_text(PINS).trim().is_empty()
    }

    fn pin_app(&mut self, id: &str, place: &str, on: bool) {
        let Some(it) = self.thing(id).cloned() else { return };
        let mut l = pins(&self.setting_text(PINS));
        l.retain(|p| !(p.1 == place && is_app(&it, &p.0)));
        if on {
            if l.len() >= MOST {
                self.say(format!("{MOST} apps can be pinned. Unpin one first."));
                return;
            }
            l.push((id.to_owned(), place.to_owned()));
        }
        let v: Vec<String> = l.iter().map(|(a, w)| format!("{a}@{w}")).collect();
        self.set(PINS, &json!(v.join(",")));
        let at = if place == "home" { "in the sidebar" } else { "beside your tasks" };
        self.say(if on { format!("{} is {at}", s(&it, "title")) } else { format!("{} is no longer {at}", s(&it, "title")) });
    }

    /// Opens it the way its kind opens.
    pub fn open_thing(&mut self, id: &str) {
        let Some(it) = self.thing(id).cloned() else { return };
        match s(&it, "kind") {
            "app" => self.go(Page::App(id.to_owned())),
            "link" => self.visit = Some(s(&it, "url").to_owned()),
            "image" => {
                let key = file_of(&it);
                self.want_pic(&key);
                self.zoom = Some(key);
            }
            _ if texty(&it) => self.read_thing(&it),
            "video" => {
                let url = self.link.address(&file_of(&it));
                self.watch_film(&url, s(&it, "title"));
            }
            // a PDF: the browser shows it
            _ => self.visit = Some(self.link.address(&file_of(&it))),
        }
    }

    fn read_thing(&mut self, it: &Value) {
        let id = s(it, "id").to_owned();
        self.stuff.reading = Some((id.clone(), None));
        self.card = Some(crate::ui::Card::Reader);
        self.link.bytes(file_of(it), move |a, r| {
            if let Some((of, text)) = &mut a.stuff.reading
                && *of == id
            {
                *text = Some(r.map(|b| String::from_utf8_lossy(&b).into_owned()));
            }
        });
    }

    /// Files to keep, from the picker, a drop or the clipboard.
    pub fn keep_files(&mut self, paths: &[std::path::PathBuf]) {
        for p in paths.iter().filter(|p| p.is_file()) {
            let name = p.file_name().map_or_else(|| "file".to_owned(), |n| n.to_string_lossy().into_owned());
            self.keep_bytes(name, Bytes::File(p.clone()));
        }
    }

    pub fn keep_bytes(&mut self, name: String, from: Bytes) {
        self.stuff.coming += 1;
        let ty = crate::compose::mime(&name).to_owned();
        self.link.upload_to(
            "/api/stuff/upload",
            name.clone(),
            ty,
            from,
            For::Then(Then::new(move |a, r| {
                a.stuff.coming = a.stuff.coming.saturating_sub(1);
                match r {
                    Ok(_) => a.say(format!("Kept {name}")),
                    Err(e) => a.say(e),
                }
                a.reread(&["stuff".to_owned()]);
            })),
        );
    }

    /// What can be added: files, a link, a note, an app.
    pub fn add_stuff(&mut self, tx: &mut Tx) {
        let m = PopupMenu::new()
            .item(PopupItem::new("files", "Files…"))
            .item(PopupItem::new("link", "A link…"))
            .item(PopupItem::new("note", "A note…"))
            .separator()
            .item(PopupItem::new("make", "Make an app…"));
        tx.popup_menu(m, "stuff-add", |a: &mut Self, picked, tx| match picked {
            Some("files") => crate::pick::files(tx, rune::FileDialogOptions::default(), |a, l, _| a.attach_picked(l)),
            Some("link") => {
                let sheet = Sheet::new("Keep a link", "Keep it", |a, v| a.act("stuff.save", v, "Kept", &["stuff"]))
                    .with(field("url", "Address", Kind::Line).must().hint("https://"))
                    .with(field("title", "Name", Kind::Line).hint("What the page says it is"))
                    .with(field("note", "Note", Kind::Line));
                a.open_sheet(sheet, tx);
            }
            Some("note") => {
                let sheet = Sheet::new("Keep a note", "Keep it", |a, mut v| {
                    let name = s(&v, "title").trim().to_owned();
                    v["name"] = json!(format!("{}.md", if name.is_empty() { "Note" } else { &name }));
                    a.act("stuff.save", v, "Kept", &["stuff"]);
                })
                .with(field("title", "Name", Kind::Line).hint("Note"))
                .with(field("text", "Words", Kind::Area).must());
                a.open_sheet(sheet, tx);
            }
            Some("make") => a.make_app(tx),
            _ => {}
        });
    }

    /// An app an agent writes from what you say, or one wisp comes with.
    pub fn make_app(&mut self, tx: &mut Tx) {
        self.read("starters", "stuff.starters", json!({}));
        self.stuff_ask = TextEdit::new("");
        self.card = Some(crate::ui::Card::Make);
        tx.focus_when_shown("make-words", false);
    }

    pub fn make_it(&mut self) {
        let words = self.stuff_ask.text.trim().to_owned();
        if words.is_empty() {
            return;
        }
        self.card = None;
        // a folder of its own and the pane kind: the wisp tells its agent how an app is written and where it goes
        self.begin_task_here(json!({ "prompt": words, "ext": { "wisp.stuff": { "kind": "pane" } } }));
    }

    pub fn add_starter(&mut self, id: &str) {
        self.then_told("", "stuff.addStarter", json!({ "id": id }), |a, r| match r {
            Ok(v) => {
                a.card = None;
                let id = s(&v, "id").to_owned();
                a.read("stuff", "stuff.list", json!({}));
                a.go(if id.is_empty() { Page::Stuff } else { Page::App(id) });
            }
            Err(e) => a.say(e),
        });
    }

    /// Takes it off the page at once; it goes for good when Undo has gone.
    pub fn remove_thing(&mut self, id: &str) {
        self.forget_thing();
        let name = self.thing(id).map_or_default(|x| s(x, "title").to_owned());
        self.stuff.leaving = Some((id.to_owned(), Instant::now() + UNDO));
        if matches!(&self.page, Page::App(x) if x == id) {
            self.go(Page::Stuff);
        }
        self.undoable(&format!("Removed {name}"), |a| a.stuff.leaving = None);
        self.link.wake_in(UNDO.as_secs());
    }

    /// The one leaving is gone for good.
    fn forget_thing(&mut self) {
        if let Some((id, _)) = self.stuff.leaving.take() {
            if let Some(l) = self.reads.get_mut("stuff").and_then(|r| r.v.as_mut()).and_then(Value::as_array_mut) {
                l.retain(|x| s(x, "id") != id);
            }
            self.link.cmd("stuff.remove", json!({ "id": id }), For::Said(String::new()));
        }
    }

    pub fn stuff_due(&mut self) {
        if self.stuff.leaving.as_ref().is_some_and(|x| x.1 <= Instant::now()) {
            self.forget_thing();
        }
    }

    /// What one thing can do, in the same words and order everywhere.
    #[must_use]
    pub fn thing_menu(&self, id: &str) -> Option<PopupMenu> {
        let it = self.thing(id)?;
        let app = s(it, "kind") == "app";
        let item = |k: &str, n: &str| PopupItem::new(k.to_owned(), n.to_owned());
        let mut m = PopupMenu::new();
        let open = matches!(&self.page, Page::App(x) if x == id);
        if !open {
            m = m.item(item("open", if s(it, "kind") == "link" { "Open in the browser" } else { "Open" }));
        }
        if app {
            m = m.item(item("tab", "Open in the browser"));
            if has(it, "running") {
                m = m.item(item("stop", "Stop it"));
            }
        }
        m = m.item(item("use", "Use in a new task"));
        let from = it.pointer("/from/session").and_then(Value::as_str).filter(|t| self.task(t).is_some());
        if from.is_some() {
            m = m.item(item("task", "Open its task"));
        }
        if app && self.may_design() {
            m = m.item(item("design", "Edit it by pointing"));
        }
        if app {
            m = self.app_menu(it, m.separator());
        }
        m = m.separator();
        if s(it, "kind") == "link" {
            m = m.item(item("copy", "Copy its address"));
        } else if !app {
            if texty(it) {
                m = m.item(item("copy", "Copy its text"));
            }
            m = m.item(item("save", "Save a copy…"));
        }
        m = m.item(item("star", if has(it, "starred") { "Unstar" } else { "Star" })).item(item("edit", "Edit details…"));
        if let Some(at) = it.pointer("/prev/at").and_then(Value::as_i64) {
            m = m.item(item("restore", &format!("Bring back the version from {}", clock::said(at, now_ms()))));
        }
        if s(it, "kind") != "link" {
            m = m.item(item("folder", "Show in its folder"));
        }
        Some(m.separator().item(PopupItem::new("remove", "Remove").destructive(true)))
    }

    /// Shows this beside the task; a shell takes the keys at once.
    pub fn show_place(&mut self, p: &crate::ui::panel::Place, tx: &mut Tx) {
        use crate::panel::Tab;
        if p.spot.tab == Tab::App {
            self.panel.app.clone_from(&p.spot.app);
        }
        if p.spot.tab == Tab::Piece {
            self.panel.piece.clone_from(&p.spot.app);
        }
        if p.spot.tab == Tab::Side {
            return self.open_sides();
        }
        self.show_nth(p.spot.tab, p.spot.nth);
        match p.spot.tab {
            Tab::Shell => tx.focus_when_shown(self.screen_key(), false),
            Tab::File => tx.focus_when_shown(self.editor_now(), false),
            _ => {}
        }
    }

    /// The ones the panel's bar has no room for.
    pub fn more_places(list: &[crate::ui::panel::Place], from: &str, tx: &mut Tx) {
        let m = list.iter().fold(PopupMenu::new(), |m, p| m.item(PopupItem::new(p.key.clone(), p.name.clone())));
        let list = list.to_vec();
        tx.popup_menu(m, from.to_owned(), move |a: &mut Self, picked, tx| {
            if let Some(p) = picked.and_then(|k| list.iter().find(|p| p.key == k)) {
                a.show_place(p, tx);
            }
        });
    }

    /// What only an app can do: its places, its link, its data.
    fn app_menu(&self, it: &Value, mut m: PopupMenu) -> PopupMenu {
        let item = |k: &str, n: String| PopupItem::new(k.to_owned(), n);
        let at = |w: &str| self.pinned(w).iter().any(|x| s(x, "id") == s(it, "id"));
        m = m
            .item(item("pin-home", "Keep in the sidebar".to_owned()).checked(at("home")))
            .item(item("pin-task", "Keep beside every task".to_owned()).checked(at("task")));
        let to = self.got("stuff-to").as_array().and_then(|l| l.first()).map(|x| s(x, "host").to_owned());
        if has(it, "published") {
            m = m
                .separator()
                .item(item("pub-copy", "Copy its public link".to_owned()))
                .item(item("pub-open", "Open its public link".to_owned()));
            if behind(it) {
                m = m.item(item("publish", "Update its public link".to_owned()));
            }
            m = m.item(item("unpublish", "Take its public link down…".to_owned()));
        } else if let Some(h) = to {
            m = m.separator().item(item("publish", format!("Publish to {h}…")));
        }
        if has(it, "db") && has(it, "data") {
            m = m.item(item("reset", "Start its data again…".to_owned()));
        }
        if has(it, "allowed") || has(it, "changed") {
            m = m.item(item("revoke", "Take back what it may see".to_owned()));
        }
        m
    }

    pub fn thing_does(&mut self, id: &str, what: &str, tx: &mut Tx) {
        let Some(it) = self.thing(id).cloned() else { return };
        let (one, own) = (json!({ "id": id }), id.to_owned());
        let name = s(&it, "title").to_owned();
        let is = |w: &str| self.pinned(w).iter().any(|x| s(x, "id") == id);
        match what {
            "open" => self.open_thing(id),
            "tab" => {
                self.say("Opening it".to_owned());
                self.launched(id, |a, r| match r {
                    Ok(d) => a.visit = Some(d.url),
                    Err(e) => a.say(e),
                });
            }
            "stop" => {
                self.close_app(id);
                self.act("stuff.stop", one, "Stopped", &["stuff"]);
            }
            "use" => {
                self.go(Page::New);
                let shown = linkable(&name);
                self.write(&format!("@{shown} "));
                self.linked.entry(String::new()).or_default().push((shown, format!("stuff:{id}")));
                tx.focus("prompt", false);
            }
            "task" => {
                if let Some(t) = it.pointer("/from/session").and_then(Value::as_str) {
                    self.go(Page::Task(t.to_owned()));
                }
            }
            "design" => self.edit_app(id),
            "pin-home" => self.pin_app(id, "home", !is("home")),
            "pin-task" => self.pin_app(id, "task", !is("task")),
            "copy" if s(&it, "kind") == "link" => self.copied(s(&it, "url").to_owned(), "its address", tx),
            "copy" => {
                self.say("Copying its text".to_owned());
                self.link.bytes(file_of(&it), |a, r| match r {
                    Ok(b) => {
                        a.clip = Some(String::from_utf8_lossy(&b).into_owned());
                        a.say("Copied its text".to_owned());
                    }
                    Err(e) => a.say(e),
                });
            }
            "save" => Self::save_copy(&it, tx),
            "star" => self.act("stuff.update", json!({ "id": id, "starred": !has(&it, "starred") }), "", &["stuff"]),
            "edit" => self.edit_thing(&it, tx),
            "restore" => self.act("stuff.restore", one, "That version is back", &["stuff"]),
            "folder" => self.act("stuff.reveal", one, "", &[]),
            "remove" => self.remove_thing(id),
            "revoke" => {
                self.close_app(id);
                self.act("stuff.allow", json!({ "id": id, "uses": [] }), &format!("{name} sees nothing of your wisp now"), &["stuff"]);
            }
            "reset" => self.sure(
                &format!("Start {name}'s data again?"),
                "What it kept goes. It begins as it was first made.",
                "Start again",
                move |a| {
                    a.act("stuff.resetData", json!({ "id": own }), "Its data is as it began", &["stuff"]);
                },
            ),
            _ => self.link_does(&it, what, tx),
        }
    }

    /// An app's public link: made, updated, copied, taken down.
    fn link_does(&mut self, it: &Value, what: &str, tx: &mut Tx) {
        let id = s(it, "id").to_owned();
        let url = it.pointer("/published/url").and_then(Value::as_str).unwrap_or_default().to_owned();
        match what {
            "publish" => {
                let put = move |a: &mut Self| {
                    a.say("Making it public".to_owned());
                    a.link.cmd(
                        "stuff.publish",
                        json!({ "id": id }),
                        For::Then(Then::new(|a, r| {
                            match r {
                                Ok(v) => {
                                    a.clip = v.pointer("/published/url").and_then(Value::as_str).map(str::to_owned);
                                    a.say("It's public. Its link is copied.".to_owned());
                                }
                                Err(e) => a.say(e),
                            }
                            a.reread(&["stuff".to_owned()]);
                        })),
                    );
                };
                if url.is_empty() {
                    let data = if has(it, "db") { " What people do in it is kept there, and they all see the same." } else { "" };
                    let note = format!("Anyone with its link can open it.{data}");
                    self.sure(&format!("Publish {}?", s(it, "title")), &note, "Publish", put);
                    if let Some(x) = &mut self.sheet {
                        x.danger = false;
                    }
                } else {
                    put(self);
                }
            }
            "pub-copy" => self.copied(url, "its public link", tx),
            "pub-open" => self.visit = Some(url),
            "unpublish" => {
                self.sure("Take its public link down?", &format!("{} stops opening for everyone.", bare(&url)), "Take it down", move |a| {
                    a.act("stuff.unpublish", json!({ "id": id }), "Its public link is gone", &["stuff"]);
                });
            }
            _ => {}
        }
    }

    fn save_copy(it: &Value, tx: &mut Tx) {
        let from = file_of(it);
        Self::save_as(s(it, "name").to_owned(), tx, move |a, keep| {
            a.say("Saving it".to_owned());
            a.link.bytes(from, move |a, r| match r {
                Ok(b) => keep(a, b),
                Err(e) => a.say(e),
            });
        });
    }

    fn edit_thing(&mut self, it: &Value, tx: &mut Tx) {
        let id = s(it, "id").to_owned();
        let tags: Vec<&str> = it.get("tags").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
        let sheet = Sheet::new("Details", "Save", move |a, v| {
            let tags: Vec<&str> = s(&v, "tags").split([' ', ',']).map(|t| t.trim_start_matches('#')).filter(|t| !t.is_empty()).collect();
            // what was emptied is sent empty: left out, it would stay as it was
            a.act("stuff.update", json!({ "id": id, "title": s(&v, "title"), "note": s(&v, "note"), "tags": tags }), "Saved", &["stuff"]);
        })
        .with(field("title", "Name", Kind::Line).must().is(s(it, "title")))
        .with(field("note", "Note", Kind::Line).is(s(it, "note")))
        .with(field("tags", "Tags", Kind::Line).is(&tags.join(" ")).hint("release design"));
        self.open_sheet(sheet, tx);
    }

    /// How many of each kind the words and the star leave: only kinds there's something of.
    #[must_use]
    pub fn kind_counts(&self) -> Vec<(&'static str, &'static str, usize)> {
        let mut n: BTreeMap<&str, usize> = BTreeMap::new();
        for it in self.kept_things() {
            *n.entry(s(it, "kind")).or_default() += 1;
        }
        KINDS.iter().filter_map(|k| Some((k.0, k.1, *n.get(k.0)?))).collect()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{bare, behind, ending, facts, matches, pins, size};

    #[test]
    fn a_thing_says_what_it_is_in_a_few_words() {
        assert_eq!(facts(&json!({ "kind": "app", "name": "board", "files": 2, "size": 12_595 })), "App, 2 files, 12 KB");
        assert_eq!(facts(&json!({ "kind": "doc", "name": "plan.md", "size": 180 })), "MD doc, 180 B");
        assert_eq!(facts(&json!({ "kind": "code", "name": "a.rs", "lang": "rust", "size": 1536 })), "Rust, 1.5 KB");
        assert_eq!(facts(&json!({ "kind": "link", "name": "x", "url": "https://x.dev/a/b", "size": 9 })), "x.dev");
        assert_eq!((ending("a.tar.gz"), ending("Makefile"), ending("v1.0 final notes")), ("GZ".to_owned(), String::new(), String::new()));
        assert_eq!((size(0), size(1023), size(5 << 20)), ("0 B".to_owned(), "1023 B".to_owned(), "5 MB".to_owned()));
        assert_eq!(bare("https://x.dev/"), "x.dev");
    }

    #[test]
    fn it_is_found_by_any_of_its_words() {
        let it = json!({ "kind": "doc", "title": "Launch plan", "name": "plan.md", "tags": ["release"], "from": { "title": "Ship it" }, "excerpt": "Friday" });
        for q in ["", "LAUNCH", "#release", "ship friday", "docs plan"] {
            assert!(matches(&it, q), "{q}");
        }
        assert!(!matches(&it, "launch monday"));
    }

    #[test]
    fn pins_read_as_they_were_written() {
        let two = pins("a1@home, Agent board@task,,old");
        let as_is: Vec<(&str, &str)> = two.iter().map(|p| (p.0.as_str(), p.1.as_str())).collect();
        assert_eq!(as_is, [("a1", "home"), ("Agent board", "task"), ("old", "task")]);
    }

    #[test]
    fn a_public_link_is_behind_only_when_its_version_is() {
        assert!(!behind(&json!({ "rev": 3 })));
        assert!(!behind(&json!({ "rev": 3, "published": { "rev": 3 } })));
        assert!(behind(&json!({ "rev": 3, "published": { "rev": 2 } })));
    }
}
