//! A task's app in the Preview tab: run from its folder, or a server its agent started, and the notes made on it by
//! pointing (Design mode, ADR-0182). The notes go to the agent as the web app writes them.

use rune::TextEdit;
use serde_json::{Value, json};
use wisp_view::model::s;

use crate::link::{Bytes, For};
use crate::panel::Tab;
use crate::state::{App, Page};
use crate::term::{Kind, Term};
use crate::web::Web;

/// A phone's page, in its own pixels.
pub const PHONE: (u64, u64) = (390, 844);

#[derive(Default)]
pub struct Preview {
    pub task: String,
    /// `terminal.run.info`'s answer; None until it came
    pub info: Option<Value>,
    pub wrong: String,
    /// the command to run it with
    pub cmd: TextEdit,
    /// the port here the page comes through, once it's known
    pub port: Option<u16>,
    /// the page: where it is, and where the app was told to go last
    pub path: String,
    pub want: String,
    pub address: TextEdit,
    /// 0 by 0: as big as the tab
    pub size: (u64, u64),
    pub pointing: bool,
    /// the app's words instead of its page
    pub words: bool,
    rev: u64,
    /// the row's own counts when last followed: its page, its reloads
    go: u64,
    reload: u64,
}

/// A note on something of the page.
#[derive(Debug, Clone, PartialEq)]
pub struct Pin {
    pub n: u64,
    pub words: String,
    /// what the page said it's about
    pub on: Value,
    /// its picture, once it's up
    pub shot: Option<Value>,
}

impl Pin {
    /// What it's on, in a few words: the thing's own words, else its tag.
    #[must_use]
    pub fn name(&self) -> String {
        let t = s(&self.on, "text").trim();
        let t: String = if t.is_empty() { s(&self.on, "tag").to_owned() } else { t.chars().take(40).collect() };
        if t.is_empty() { "The page".to_owned() } else { t }
    }

    /// The note in the agent's words, as the web app writes it (`plugins/design/ui/src/model.ts` `item`).
    fn said(&self) -> String {
        let g = |k: &str| s(&self.on, k);
        let at = if matches!(g("page"), "" | "/") { String::new() } else { format!(" at {}", g("page")) };
        let tag = if g("tag").is_empty() { "an element" } else { g("tag") };
        let text: String = g("text").chars().take(80).collect();
        let text = if text.is_empty() { text } else { format!(" \"{text}\"") };
        let sel = if g("selector").is_empty() { String::new() } else { format!(" (selector: {})", g("selector")) };
        let n = |p: &str| self.on.pointer(p).and_then(Value::as_f64).unwrap_or(0.0);
        let (w, h) = (n("/viewport/width"), n("/viewport/height"));
        let vp = if w > 0.0 && h > 0.0 { format!(", page {w:.0}×{h:.0}") } else { String::new() };
        let pic = if self.shot.is_some() { format!(", screenshot design-{}.png", self.n) } else { String::new() };
        let mut out = format!("{}. On {tag}{text}{at}{sel}{vp}{pic}:\n{}", self.n, self.words);
        for (k, name, most) in [("html", "HTML", 1200), ("styles", "Styles", 600)] {
            if !g(k).is_empty() {
                out.push('\n');
                out.push_str(name);
                out.push_str(": ");
                out.extend(g(k).chars().take(most));
            }
        }
        out
    }
}

/// The notes at the top of a message, then what was typed.
pub fn with_notes(pins: &[Pin], app: &str, text: &str) -> String {
    if pins.is_empty() {
        return text.to_owned();
    }
    let body: Vec<String> = pins.iter().map(Pin::said).collect();
    let app = if app.is_empty() { String::new() } else { format!(" app=\"{}\"", app.replace('"', "'")) };
    let rest = if text.is_empty() { String::new() } else { format!("\n\n{text}") };
    format!("<design-notes{app}>\n{}\n</design-notes>{rest}", body.join("\n\n"))
}

/// A sent message's notes, each as what it's on and what was asked, and the words that went with them.
#[must_use]
pub fn notes_in(prompt: &str) -> Option<(Vec<(String, String)>, &str)> {
    let (_, x) = prompt.strip_prefix("<design-notes")?.split_once(">\n")?;
    let (body, rest) = x.split_once("\n</design-notes>")?;
    let mut out = Vec::new();
    for note in body.split("\n\n") {
        let mut lines = note.lines();
        let head = lines.next().unwrap_or_default();
        let Some((n, on)) = head.split_once(". On ").filter(|(n, _)| n.chars().all(|c| c.is_ascii_digit())) else { continue };
        let name = on.split('"').nth(1).filter(|t| !t.is_empty()).unwrap_or_else(|| on.split([' ', ':']).next().unwrap_or(on));
        out.push((format!("{n} {name}"), lines.next().unwrap_or_default().to_owned()));
    }
    Some((out, rest.trim_start()))
}

/// Where the app says it listens: the first address of this computer in what it wrote.
#[must_use]
pub fn address_in(said: &str) -> Option<(u16, String)> {
    let mut plain = String::with_capacity(said.len());
    let mut it = said.chars();
    while let Some(c) = it.next() {
        if c != '\x1b' {
            plain.push(c);
        } else if it.next() == Some('[') {
            // a colour in the middle of an address: Vite prints its port in bold
            it.by_ref().find(|c| ('@'..='~').contains(c));
        }
    }
    let mut rest = plain.as_str();
    while let Some(i) = rest.find("http") {
        rest = &rest[i + 4..];
        let x = rest.strip_prefix('s').unwrap_or(rest);
        let Some(x) = x.strip_prefix("://") else { continue };
        let Some(x) = ["localhost:", "127.0.0.1:", "0.0.0.0:", "[::1]:", "[::]:"].iter().find_map(|h| x.strip_prefix(h)) else { continue };
        let end = x.find(|c: char| !c.is_ascii_digit()).unwrap_or(x.len());
        let Some(port) = x[..end].parse().ok().filter(|p| *p > 0) else { continue };
        let path = x[end..].split(|c: char| c.is_whitespace() || "'\"<>`)".contains(c)).next().unwrap_or_default();
        let path = path.trim_end_matches(['.', ',', ';', ':']);
        return Some((port, if path.starts_with('/') { path.to_owned() } else { "/".to_owned() }));
    }
    None
}

/// What was typed as an address: a page of the app, or another server on that computer.
fn typed(v: &str) -> Option<(Option<u16>, String)> {
    let v = v.trim();
    if v.is_empty() {
        return None;
    }
    let bare = v.strip_prefix("http://").unwrap_or(v);
    if ["localhost", "127.0.0.1"].iter().any(|h| bare.starts_with(h)) {
        return address_in(&format!("http://{bare}")).map(|(p, path)| (Some(p), path));
    }
    if v.contains("://") {
        return None;
    }
    Some((None, if v.starts_with('/') { v.to_owned() } else { format!("/{v}") }))
}

fn port(v: &Value, k: &str) -> Option<u16> {
    v.get(k).and_then(Value::as_u64).and_then(|n| u16::try_from(n).ok()).filter(|n| *n > 0)
}

impl Preview {
    fn slot(t: &Value) -> Option<&Value> {
        t.pointer("/ext/wisp.terminal").or_else(|| t.pointer("/plugins/wisp.terminal"))
    }

    pub fn runs(&self) -> bool {
        self.info.as_ref().is_some_and(|i| i.get("open").and_then(Value::as_bool) == Some(true))
    }
}

/// What the row says about the task's app and its page: when it changes, the tab asks again.
#[must_use]
pub fn row_of(t: &Value) -> Value {
    Preview::slot(t).cloned().unwrap_or(Value::Null)
}

fn count(row: &Value, k: &str) -> u64 {
    row.pointer(&format!("/preview/{k}")).and_then(Value::as_u64).unwrap_or(0)
}

/// The port of the server its agent showed, if that's what the page is.
fn attached(row: &Value) -> Option<u16> {
    row.get("preview").and_then(|p| port(p, "attached"))
}

impl App {
    /// The address people read: the app's own, not the one the page comes through.
    pub fn address(&self) -> String {
        let row = self.task(&self.preview.task).map_or(Value::Null, row_of);
        let app = attached(&row).or_else(|| {
            let said = self.run.as_ref().and_then(|r| address_in(&r.said)).map(|x| x.0);
            said.or_else(|| self.preview.info.as_ref().and_then(|i| port(i, "port")))
        });
        let path = if self.preview.path.is_empty() { "/" } else { &self.preview.path };
        app.map_or_else(|| path.to_owned(), |p| format!("localhost:{p}{path}"))
    }

    pub fn read_preview(&mut self, id: &str) {
        if self.preview.task != id {
            self.preview = Preview { task: id.to_owned(), ..Preview::default() };
            self.run = None;
            self.aim();
        }
        self.on(id).cmd("terminal.run.info", json!({ "id": id }), For::Run(id.to_owned()));
    }

    pub fn run_info(&mut self, id: &str, r: Result<Value, String>) {
        if self.preview.task != id {
            return;
        }
        let v = match r {
            Ok(v) => v,
            Err(e) => {
                self.preview.info.get_or_insert(Value::Null);
                self.preview.wrong = e;
                return;
            }
        };
        self.preview.wrong.clear();
        if self.preview.cmd.text.is_empty() {
            self.preview.cmd = TextEdit::new(s(&v, "guess"));
        }
        let open = v.get("open").and_then(Value::as_bool) == Some(true);
        self.preview.info = Some(v);
        if open && self.run.as_ref().is_none_or(|t| t.ended) {
            let t = Term::new(Kind::Run, id, (100, 24));
            let key = t.key;
            self.run = Some(t);
            self.term_started(key, Ok(json!({ "started": false })));
        }
        self.follow_row(id);
        self.find_page();
    }

    /// The agent's own moves: the page it went to, the size it asked for, a reload.
    fn follow_row(&mut self, id: &str) {
        let row = self.task(id).map_or(Value::Null, row_of);
        let p = &mut self.preview;
        let (go, reload) = (count(&row, "go"), count(&row, "reload"));
        if go != p.go || p.want.is_empty() {
            p.go = go;
            let path = row.pointer("/preview/path").and_then(Value::as_str).unwrap_or_default();
            if !path.is_empty() {
                path.clone_into(&mut p.want);
                p.rev += 1;
            }
            let side = |k: &str| row.pointer(&format!("/preview/viewport/{k}")).and_then(Value::as_u64).unwrap_or(0);
            p.size = (side("width"), side("height"));
        }
        if reload != p.reload {
            p.reload = reload;
            p.rev += 1;
        }
    }

    /// The port its page comes through: the wisp's proxy, which is on the task's own computer.
    fn find_page(&mut self) {
        let id = self.preview.task.clone();
        let row = self.task(&id).map_or(Value::Null, row_of);
        let Some(proxy) = self.preview.info.as_ref().and_then(|i| port(i, "proxy")) else {
            self.preview.port = None;
            return self.aim();
        };
        if attached(&row).is_none() && self.run.as_ref().and_then(|r| address_in(&r.said)).is_none() {
            return;
        }
        if let Some(m) = self.machine_of(&id).map(str::to_owned) {
            self.link.cmd("machines.forward", json!({ "id": m, "port": proxy }), For::Forwarded(id));
        } else {
            self.preview.port = Some(proxy);
            self.aim();
        }
    }

    pub fn forwarded(&mut self, id: &str, r: Result<Value, String>) {
        if self.preview.task != id {
            return;
        }
        match r {
            Ok(v) => self.preview.port = port(&v, "port"),
            Err(e) => self.preview.wrong = e,
        }
        self.aim();
    }

    /// The app wrote something: once it says where it listens, its page can load.
    pub fn run_said(&mut self) {
        let Some(t) = &self.run else { return };
        if t.ended {
            self.preview.port = None;
            self.end_design();
            self.aim();
            let id = self.preview.task.clone();
            self.on(&id).cmd("terminal.run.info", json!({ "id": id }), For::Run(id));
        } else if self.preview.port.is_none()
            && let Some((_, path)) = address_in(&t.said)
        {
            if self.preview.want.is_empty() {
                self.preview.want = path;
            }
            self.find_page();
        }
    }

    pub fn run_app(&mut self, restart: bool) {
        let command = self.preview.cmd.text.trim().to_owned();
        if command.is_empty() {
            return;
        }
        let id = self.preview.task.clone();
        let t = Term::new(Kind::Run, &id, (100, 24));
        self.preview.port = None;
        self.preview.wrong.clear();
        self.on(&id).cmd(
            "terminal.run.start",
            json!({ "id": id, "command": command, "cols": 100, "rows": 24, "restart": restart }),
            For::Started(t.key),
        );
        self.run = Some(t);
        self.aim();
    }

    pub fn stop_app(&mut self) {
        let id = self.preview.task.clone();
        let row = self.task(&id).map_or(Value::Null, row_of);
        if attached(&row).is_some() {
            self.on(&id).cmd("terminal.preview.attach", json!({ "id": id, "port": 0 }), For::Other);
        } else {
            self.on(&id).cmd("terminal.close", json!({ "kind": "run", "id": id }), For::Other);
        }
    }

    /// Goes to what was typed over the page.
    pub fn go_to(&mut self) {
        let id = self.preview.task.clone();
        match typed(&self.preview.address.text) {
            None => self.say("The preview shows pages of this task's computer".to_owned()),
            Some((Some(p), path)) if !self.address().starts_with(&format!("localhost:{p}/")) => {
                self.on(&id).cmd("terminal.preview.attach", json!({ "id": id, "port": p, "path": path }), For::Other);
            }
            Some((_, path)) => {
                self.preview.want = path;
                self.preview.rev += 1;
                self.aim();
            }
        }
    }

    /// A page an answer names, beside the task: only one its own computer serves.
    pub fn show_page(&mut self, url: &str) -> bool {
        let id = self.draft_key().to_owned();
        let Some((port, path)) = address_in(url).filter(|_| self.task(&id).is_some() && crate::web::CAN) else { return false };
        self.on(&id).cmd("terminal.preview.attach", json!({ "id": id, "port": port, "path": path }), For::Other);
        self.show(Some(crate::panel::Tab::Preview));
        true
    }

    pub fn reload_page(&mut self) {
        self.stage("stage.go('reload')");
    }

    fn stage(&self, js: &str) {
        if let Some(w) = &self.web {
            w.call(js);
        }
    }

    /// Tells the stage what to show now. The web view is made the first time there's a page.
    pub fn aim(&mut self) {
        if self.preview.port.is_some() && self.web.is_none() && crate::web::CAN {
            self.web = Some(Web::new());
        }
        if self.preview.port.is_some() && self.preview.address.text.is_empty() {
            self.preview.path.clone_from(&self.preview.want);
            self.preview.address = TextEdit::new(self.address());
        }
        let p = &self.preview;
        let pins: Vec<Value> = self.notes().iter().map(|x| json!({ "n": x.n, "state": "sent", "kind": "element", "rect": x.on["rect"], "page": x.on["page"], "selector": x.on["selector"] })).collect();
        let to = json!({
            "url": self.page_url(),
            "rev": p.rev, "w": p.size.0, "h": p.size.1,
            "tool": p.pointing.then_some("pin"),
            "dark": self.dark,
            "pins": pins,
        });
        self.stage(&format!("window.stage && stage.set({to})"));
    }

    /// Where the page loads from here; empty while there's none.
    pub fn page_url(&self) -> String {
        let want = if self.preview.want.is_empty() { "/" } else { &self.preview.want };
        self.preview.port.map_or_else(String::new, |n| format!("http://localhost:{n}{want}"))
    }

    pub fn notes(&self) -> &[Pin] {
        self.pins.get(self.draft_key()).map_or(&[], Vec::as_slice)
    }

    pub fn point(&mut self) {
        if self.preview.pointing {
            self.end_design();
            return;
        }
        self.nav.before.get_or_insert((self.panel.tab, self.panel.w));
        self.nav.peek = false;
        self.preview.pointing = true;
        self.preview.words = false;
        self.aim();
    }

    /// Straight to pointing at the page, from the task's header.
    pub fn design(&mut self) {
        if self.designing() {
            self.end_design();
            return;
        }
        self.nav.before = Some((self.panel.tab, self.panel.w));
        self.show(Some(crate::panel::Tab::Preview));
        self.preview.pointing = false;
        self.point();
    }

    /// Pointing at the page: it has the window, so the list on the left steps aside.
    pub fn designing(&self) -> bool {
        self.preview.pointing && self.panel.tab == Some(crate::panel::Tab::Preview)
    }

    /// Everything where it was before pointing began.
    pub fn end_design(&mut self) {
        let was = self.nav.before.take();
        self.nav.peek = false;
        if !self.preview.pointing {
            return;
        }
        self.preview.pointing = false;
        self.aim();
        if let Some((tab, w)) = was {
            self.panel.w = w;
            if self.panel.tab != tab {
                self.show(tab);
            }
        }
    }

    pub fn unpin(&mut self, n: u64) {
        let key = self.draft_key().to_owned();
        if let Some(p) = self.pins.get_mut(&key) {
            p.retain(|x| x.n != n);
        }
        self.aim();
    }

    /// What the stage said: where the page is, and the notes made on it.
    pub fn poll_web(&mut self) -> bool {
        self.fill_web();
        let said = self.web.as_ref().map_or_else(Vec::new, Web::take);
        for m in &said {
            match s(m, "t") {
                "stage" => self.aim(),
                "ready" | "page" => {
                    s(m, "path").clone_into(&mut self.preview.path);
                    self.preview.address = TextEdit::new(self.address());
                }
                "tool" if s(m, "tool").is_empty() => {
                    self.end_design();
                }
                "note" => self.pin(m),
                "shot" => self.shot(m.get("ref").and_then(Value::as_u64).unwrap_or(0), s(m, "shot")),
                _ => {}
            }
        }
        !said.is_empty()
    }

    /// The page's place was drawn: the page goes in it.
    pub fn fill_web(&mut self) {
        let waker = self.waker.clone();
        if let Some(Err(e)) = self.web.as_mut().map(|w| w.fill(waker)) {
            self.preview.wrong = e;
            self.web = None;
        }
    }

    fn pin(&mut self, m: &Value) {
        let key = self.preview.task.clone();
        let mut on = m.clone();
        let shot = on.as_object_mut().and_then(|o| o.remove("shot")).and_then(|v| v.as_str().map(str::to_owned));
        let list = self.pins.entry(key).or_default();
        let n = list.iter().map(|p| p.n).max().unwrap_or(0) + 1;
        list.push(Pin { n, words: s(m, "note").to_owned(), on, shot: None });
        if let Some(d) = shot {
            self.shot(m.get("ref").and_then(Value::as_u64).unwrap_or(0), &d);
        }
        self.aim();
    }

    /// A note's picture goes up at once, so the message that carries it doesn't wait.
    fn shot(&self, at: u64, data: &str) {
        let task = &self.preview.task;
        let Some(p) = self.pins.get(task).into_iter().flatten().find(|p| p.on.get("ref").and_then(Value::as_u64) == Some(at)) else {
            return;
        };
        let Some(bytes) = data.strip_prefix("data:image/png;base64,").and_then(from_base64) else { return };
        self.on(task).upload(format!("design-{}.png", p.n), "image/png".to_owned(), Bytes::Here(bytes), For::Shot(task.clone(), p.n));
    }

    pub fn shot_up(&mut self, task: &str, n: u64, r: Result<Value, String>) {
        // a picture that couldn't go up is left out: the note says no screenshot then
        if let (Some(p), Ok(v)) = (self.pins.get_mut(task).and_then(|l| l.iter_mut().find(|p| p.n == n)), r) {
            p.shot = Some(json!({ "id": s(&v, "id"), "name": s(&v, "name"), "mime": s(&v, "mime"), "size": v["size"] }));
        }
    }

    /// The task's own page is where the panel looks now.
    pub fn sees_preview(&self) -> bool {
        self.panel.tab == Some(Tab::Preview) && matches!(&self.page, Page::Task(id) if *id == self.preview.task)
    }
}

fn from_base64(t: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(t.len() / 4 * 3);
    let (mut acc, mut bits) = (0_u32, 0_u32);
    for b in t.bytes().filter(|b| *b != b'=') {
        let v = match b {
            b'A'..=b'Z' => b - b'A',
            b'a'..=b'z' => b - b'a' + 26,
            b'0'..=b'9' => b - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push(u8::try_from((acc >> bits) & 0xff).ok()?);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_is_found_in_what_the_app_says() {
        assert_eq!(address_in("  Local:   http://localhost:\x1b[1m5173\x1b[22m/app"), Some((5173, "/app".into())));
        assert_eq!(address_in("see https://example.com:80/, on http://0.0.0.0:3000."), Some((3000, "/".into())));
        assert_eq!(address_in("nothing yet"), None);
        assert_eq!(typed("pricing?a=1"), Some((None, "/pricing?a=1".into())));
        assert_eq!(typed("localhost:8080/x"), Some((Some(8080), "/x".into())));
        assert_eq!(typed("https://example.com"), None);
    }

    #[test]
    fn a_note_is_written_as_the_web_app_writes_it_and_read_back() {
        let on = json!({ "tag": "h1", "text": "One price", "page": "/pricing", "selector": "main h1", "html": "<h1>One price</h1>", "viewport": { "width": 800, "height": 600 } });
        let p = Pin { n: 1, words: "Make it one line".into(), on, shot: Some(json!({})) };
        let t = with_notes(&[p], "localhost:5173", "and the rest");
        assert_eq!(
            t,
            "<design-notes app=\"localhost:5173\">\n1. On h1 \"One price\" at /pricing (selector: main h1), page 800×600, screenshot design-1.png:\nMake it one line\nHTML: <h1>One price</h1>\n</design-notes>\n\nand the rest"
        );
        assert_eq!(notes_in(&t), Some((vec![("1 One price".into(), "Make it one line".into())], "and the rest")));
        assert_eq!(notes_in("plain words"), None);
    }

    #[test]
    fn a_picture_is_read_from_its_text() {
        assert_eq!(from_base64("d2lzcA==").as_deref(), Some(&b"wisp"[..]));
        assert_eq!(from_base64("not*this"), None);
    }
}
