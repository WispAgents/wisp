//! A phone in the Preview tab instead of the task's app (ADR-0188): an iOS Simulator, an emulator or a phone on a
//! cable, live. The wisp does the work (`devices.*`); this keeps which one each task shows, sends what you do on it one
//! at a time, and makes the notes on it by the names its own screen gives things.

use std::collections::{BTreeMap, VecDeque};

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::member::all as list;

use crate::ax;
use crate::desk::{Kind, Sheet, field};
use crate::feed::Feed;
use crate::link::{For, Then};
use crate::panel::Tab;
use crate::pins::Pin;
use crate::state::{App, Page};
use crate::web::Web;

const SHOWN: &str = include_str!("../assets/device.html");
const CLOSED: &str =
    "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data: blob:; connect-src 'self' tauri:";
const PUSH: &str =
    "{\n  \"aps\": {\n    \"alert\": { \"title\": \"Test\", \"body\": \"A test push from wisp\" },\n    \"sound\": \"default\"\n  }\n}";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Booting,
    Opening,
    Live,
    Failed,
}

#[derive(Default)]
pub struct Devices {
    /// `devices.list`'s answer
    pub list: Option<Value>,
    pub busy: bool,
    pub bad: String,
    /// the one each task shows; none: its app
    at: BTreeMap<String, String>,
    seen: BTreeMap<String, i64>,
    pub live: Option<Live>,
    apps: Vec<(String, String)>,
}

pub struct Live {
    pub id: String,
    task: String,
    pub phase: Phase,
    pub why: String,
    pub android: bool,
    turn: i64,
    codec: String,
    size: (f64, f64),
    path: String,
    pub web: Option<Web>,
    feed: Option<Feed>,
    rev: u64,
    tries: u32,
    /// what its screen holds, read as soon as something is marked
    tree: Value,
    waits: VecDeque<Value>,
    sending: bool,
}

/// Puts one more thing done on the screen behind the rest. A drag's place takes over the one still waiting, and typed
/// letters go together.
fn queue(q: &mut VecDeque<Value>, a: Value) {
    if let Some(last) = q.back_mut() {
        let same = |x: &Value, k: &str, v: &str| s(x, k) == v;
        if same(&a, "phase", "move") && same(last, "phase", "move") {
            *last = a;
            return;
        }
        if same(&a, "kind", "text") && same(last, "kind", "text") {
            last["value"] = json!(format!("{}{}", s(last, "value"), s(&a, "value")));
            return;
        }
    }
    q.push_back(a);
}

fn shown(t: &Value) -> Option<(&str, i64)> {
    let d = t.pointer("/ext/wisp.devices").or_else(|| t.pointer("/plugins/wisp.devices"))?;
    Some((s(d, "id"), d.get("seq").and_then(Value::as_i64).unwrap_or(0)))
}

/// The next turn of a simulator, and what it's called.
fn turned(now: i64) -> (i64, &'static str) {
    match now {
        0 => (90, "landscape_left"),
        90 => (180, "portrait_upside_down"),
        180 => (-90, "landscape_right"),
        _ => (0, "portrait"),
    }
}

impl App {
    /// Whether phones can be shown for this task: switched on, and the task works on this computer.
    #[must_use]
    pub fn can_devices(&self, task: &str) -> bool {
        self.conf("devices.on").as_bool() == Some(true) && self.is_here(task) && self.task(task).is_some()
    }

    /// The phone the open task shows, if not its app.
    #[must_use]
    pub fn device_of(&self, task: &str) -> Option<&str> {
        self.devices.at.get(task).map(String::as_str).filter(|_| self.can_devices(task))
    }

    #[must_use]
    pub fn device_on(&self) -> bool {
        self.device_of(&self.preview.task).is_some()
    }

    #[must_use]
    pub fn device_named(&self, id: &str) -> Option<&Value> {
        list(self.devices.list.as_ref()?, "devices").iter().find(|d| s(d, "id") == id)
    }

    /// `iPhone 17 · iOS 27.2`
    fn device_where(&self, id: &str) -> String {
        self.device_named(id).map_or_else(|| "The device".to_owned(), |d| format!("{} · {}", s(d, "name"), s(d, "os")))
    }

    pub fn read_devices(&mut self) {
        if self.devices.busy {
            return;
        }
        self.devices.busy = true;
        self.link.cmd(
            "devices.list",
            json!({}),
            For::Then(Then::new(|me, r| {
                me.devices.busy = false;
                match r {
                    Ok(v) => (me.devices.list, me.devices.bad) = (Some(v), String::new()),
                    Err(e) => me.devices.bad = e,
                }
            })),
        );
    }

    /// A pick here goes on the task too: your other windows and the agent see it.
    pub fn pick_device(&mut self, id: &str) {
        let task = self.preview.task.clone();
        self.set_device(&task, id);
        self.link.cmd("devices.show", json!({ "session": task, "id": id }), For::Quiet);
    }

    fn set_device(&mut self, task: &str, id: &str) {
        if id.is_empty() {
            self.devices.at.remove(task);
        } else {
            self.devices.at.insert(task.to_owned(), id.to_owned());
        }
        self.devices.live = None;
    }

    /// A pick made elsewhere, or by the agent (`wisp_device show`): followed once each. True: it was.
    fn look_device(&mut self) -> bool {
        let Page::Task(task) = self.page.clone() else { return false };
        let Some(t) = self.task(&task) else { return false };
        // a task that never showed one counts from none: the first time is news too
        let (id, seq) = shown(t).map_or((String::new(), 0), |(a, b)| (a.to_owned(), b));
        let was = self.devices.seen.insert(task.clone(), seq);
        if was == Some(seq) || self.devices.at.get(&task).map_or("", String::as_str) == id {
            return false;
        }
        // one picked before this window opened is only taken up, never brought to the front
        let new = was.is_some() && !id.is_empty();
        self.set_device(&task, &id);
        if new && self.can_devices(&task) && !self.designing() && matches!(self.panel.tab, None | Some(Tab::Preview | Tab::Notes)) {
            self.show(Some(Tab::Preview));
        }
        true
    }

    /// Keeps the screen what it should be: started when it's looked at, ended when it isn't. True: something to draw.
    pub fn poll_device(&mut self) -> bool {
        let new = self.look_device();
        let task = self.preview.task.clone();
        let wanted = self.device_of(&task).filter(|_| self.sees_preview()).map(str::to_owned);
        let Some(id) = wanted else { return self.devices.live.take().is_some() || new };
        if self.devices.live.as_ref().is_none_or(|x| x.id != id || x.task != task) {
            self.open_device(&id);
            return true;
        }
        let waker = self.waker.clone();
        let Some(x) = &mut self.devices.live else { return false };
        if let Some(Err(e)) = x.web.as_mut().map(|w| w.fill(waker)) {
            (x.phase, x.why, x.web) = (Phase::Failed, e, None);
            return true;
        }
        if let Some(why) = x.feed.as_ref().and_then(Feed::over) {
            self.device_ended(&why);
            return true;
        }
        let said = x.web.as_ref().map_or_else(Vec::new, Web::take);
        for m in &said {
            self.device_said(m);
        }
        !said.is_empty() || new
    }

    /// Starts it if it's off, then its live screen.
    pub fn open_device(&mut self, id: &str) {
        let off = self.device_named(id).map(|d| s(d, "power") != "booted");
        self.devices.live = Some(Live {
            id: id.to_owned(),
            task: self.preview.task.clone(),
            phase: if off == Some(true) { Phase::Booting } else { Phase::Opening },
            why: String::new(),
            android: !id.starts_with("ios:"),
            turn: 0,
            codec: String::new(),
            size: (0.0, 0.0),
            path: String::new(),
            web: None,
            feed: None,
            rev: 0,
            tries: 0,
            tree: Value::Null,
            waits: VecDeque::new(),
            sending: false,
        });
        self.devices.apps.clear();
        if off.is_none() {
            // which ones are on isn't known yet: that comes first
            self.link.cmd(
                "devices.list",
                json!({}),
                self.device_then(id, |me, v| {
                    me.devices.list = Some(v);
                    let id = me.devices.live.as_ref().map_or_default(|x| x.id.clone());
                    me.open_device(&id);
                }),
            );
            if self.devices.list.is_none() {
                return;
            }
        }
        if off == Some(true) {
            self.link.cmd(
                "devices.boot",
                json!({ "id": id }),
                self.device_then(id, |me, _| {
                    me.read_devices();
                    me.show_device();
                }),
            );
        } else {
            self.show_device();
        }
    }

    /// What to do with an answer about the phone that's shown, unless another one is by then.
    fn device_then(&self, id: &str, f: impl FnOnce(&mut Self, Value) + Send + 'static) -> For {
        let (id, task) = (id.to_owned(), self.preview.task.clone());
        For::Then(Then::new(move |me, r| {
            let Some(x) = me.devices.live.as_mut().filter(|x| x.id == id && x.task == task) else { return };
            match r {
                Ok(v) => f(me, v),
                Err(e) => (x.phase, x.why) = (Phase::Failed, e),
            }
        }))
    }

    fn show_device(&mut self) {
        let Some(x) = &mut self.devices.live else { return };
        x.phase = Phase::Opening;
        let id = x.id.clone();
        self.link.cmd(
            "devices.open",
            json!({ "id": id }),
            self.device_then(&id, |me, v| {
                let Some(x) = &mut me.devices.live else { return };
                let n = |k: &str| v.get(k).and_then(Value::as_f64).unwrap_or(0.0);
                x.size = (n("width"), n("height"));
                x.turn = v.get("turn").and_then(Value::as_i64).unwrap_or(0);
                s(&v, "codec").clone_into(&mut x.codec);
                s(&v, "stream").clone_into(&mut x.path);
                if crate::web::CAN {
                    x.phase = Phase::Live;
                    me.pour_device();
                } else {
                    (x.phase, x.why) = (Phase::Failed, "A device's screen can't be shown inside the app on this computer.".to_owned());
                }
            }),
        );
    }

    /// The stream, from its start.
    fn pour_device(&mut self) {
        let (link, waker) = (self.link.at(), self.waker.clone());
        let Some(x) = &mut self.devices.live else { return };
        let feed = Feed::open(format!("{link}{}", x.path), x.codec != "h264", move || {
            if let Some(w) = &waker {
                w();
            }
        });
        x.rev += 1;
        match &mut x.web {
            Some(w) => w.feed(&feed),
            None => x.web = Some(Web::page(SHOWN.to_owned(), CLOSED.to_owned()).fed(&feed)),
        }
        x.feed = Some(feed);
        self.aim_device();
    }

    /// It ended by itself: again a few times, then why.
    fn device_ended(&mut self, why: &str) {
        let Some(x) = &mut self.devices.live else { return };
        x.tries += 1;
        if x.tries <= 3 {
            self.pour_device();
        } else {
            x.why = if why.is_empty() { "The screen stopped coming.".to_owned() } else { crate::plain::plain(why) };
            (x.phase, x.feed) = (Phase::Failed, None);
        }
    }

    /// Tells the screen's page what to show and what's marked on it.
    pub fn aim_device(&self) {
        let Some(x) = &self.devices.live else { return };
        let Some(w) = &x.web else { return };
        let to = json!({
            "rev": x.rev, "codec": x.codec, "w": x.size.0, "h": x.size.1, "turn": x.turn, "dark": self.dark_now.get(),
            "name": self.device_named(&x.id).map_or("Device", |d| s(d, "name")),
            "tool": self.preview.pointing.then_some(if self.preview.tool == crate::preview::Tool::Area { "area" } else { "pin" }),
            "pins": self.marks(&x.task, &x.id), "next": self.next_note(&x.task),
        });
        w.call(&format!("window.dev && dev.set({to})"));
    }

    pub fn device_shot(&self) {
        if let Some(w) = self.devices.live.as_ref().and_then(|x| x.web.as_ref()) {
            w.call("dev.shot()");
        }
    }

    fn device_said(&mut self, m: &Value) {
        let n = |k: &str| m.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        let Some(x) = &mut self.devices.live else { return };
        match s(m, "t") {
            "stage" => self.aim_device(),
            "size" => x.size = (n("w"), n("h")),
            "drawn" => x.tries = 0,
            "again" => self.device_ended(s(m, "why")),
            "cannot" => (x.phase, x.why) = (Phase::Failed, "This system can't show an Android screen.".to_owned()),
            "tool" => self.end_design(),
            "touch" => self.device_does(json!({ "kind": "touch", "phase": s(m, "phase"), "x": n("x"), "y": n("y") })),
            "scroll" => self.device_does(json!({ "kind": "scroll", "dx": n("dx"), "dy": n("dy"), "x": n("x"), "y": n("y") })),
            "key" => self.device_does(json!({ "kind": "key", "value": s(m, "value") })),
            "text" => self.device_does(json!({ "kind": "text", "value": s(m, "value") })),
            // what's under the mark is read while its words are typed
            "look" => {
                x.tree = Value::Null;
                let id = x.id.clone();
                self.link.cmd(
                    "devices.ui",
                    json!({ "id": id }),
                    For::Then(Then::new(move |me, r| {
                        if let Some(x) = me.devices.live.as_mut().filter(|x| x.id == id) {
                            x.tree = r.unwrap_or_else(|_| json!([]));
                        }
                    })),
                );
            }
            "mark" => self.device_pin(m),
            _ => {}
        }
    }

    fn device_pin(&mut self, m: &Value) {
        let Some(x) = &self.devices.live else { return };
        let (id, task, tree) = (x.id.clone(), x.task.clone(), x.tree.clone());
        let mut on = ax::note(m, &tree, x.android, self.device_named(&id).map_or("", |d| s(d, "name")));
        on["page"] = json!(self.device_where(&id));
        on["device"] = json!(id);
        on["at"] = json!({ "x": m["x"], "y": m["y"], "w": m["w"], "h": m["h"] });
        let n = self.next_note(&task);
        self.pins.entry(task.clone()).or_default().push(Pin { n, words: s(m, "note").to_owned(), on, shot: None, sent: None });
        self.picture(&task, n, s(m, "shot"));
        self.aim_device();
    }

    /// One touch, key or turn of the wheel: they go one after another, in the order they were made.
    fn device_does(&mut self, mut a: Value) {
        let Some(x) = &mut self.devices.live else { return };
        a["id"] = json!(x.id);
        queue(&mut x.waits, a);
        self.device_next();
    }

    fn device_next(&mut self) {
        let Some(x) = &mut self.devices.live else { return };
        if x.sending {
            return;
        }
        let Some(a) = x.waits.pop_front() else { return };
        x.sending = true;
        let id = x.id.clone();
        self.link.cmd(
            "devices.input",
            a,
            For::Then(Then::new(move |me, r| {
                if let Some(x) = me.devices.live.as_mut().filter(|x| x.id == id) {
                    x.sending = false;
                    if r.is_err() {
                        // the rest was meant for the screen as it would have been
                        x.waits.clear();
                    }
                    me.device_next();
                }
                if let Err(e) = r {
                    me.say(e);
                }
            })),
        );
    }

    /// Home, Back, a turn, light or dark.
    pub fn device_control(&mut self, action: &str, value: &str) {
        let Some(x) = &self.devices.live else { return };
        let mut a = json!({ "id": x.id, "action": action });
        if !value.is_empty() {
            a["value"] = json!(value);
        }
        self.link.cmd(
            "devices.control",
            a,
            For::Then(Then::new(|me, r| {
                if let Err(e) = r {
                    me.say(e);
                }
            })),
        );
    }

    /// Android turns itself and sends the turned screen; a simulator's picture stays upright, so it's turned here.
    pub fn turn_device(&mut self) {
        let Some(x) = &mut self.devices.live else { return };
        if x.android {
            return self.device_control("rotate", "");
        }
        let (deg, name) = turned(x.turn);
        x.turn = deg;
        self.device_control("rotate", name);
        self.aim_device();
    }

    /// What needs words: a place, a push, a permission, a link.
    pub fn device_ask(&mut self, what: &str, tx: &mut rune::Tx) {
        let Some(x) = &self.devices.live else { return };
        let (id, android) = (x.id.clone(), x.android);
        if (what == "permission" || (what == "push" && !android)) && self.devices.apps.is_empty() {
            let what = what.to_owned();
            self.link.cmd(
                "devices.apps",
                json!({ "id": id }),
                For::Then(Then::new(move |me, r| match r {
                    Ok(v) => {
                        me.devices.apps =
                            v.as_array().into_iter().flatten().map(|a| (s(a, "id").to_owned(), s(a, "name").to_owned())).collect();
                        if me.devices.apps.is_empty() {
                            me.say("No app is installed on it yet".to_owned());
                        } else {
                            me.sheet = me.device_sheet(&what, android);
                        }
                    }
                    Err(e) => me.say(e),
                })),
            );
            return;
        }
        if let Some(sh) = self.device_sheet(what, android) {
            self.open_sheet(sh, tx);
        }
    }

    fn device_sheet(&self, what: &str, android: bool) -> Option<Sheet> {
        let id = self.devices.live.as_ref()?.id.clone();
        let send = move |action: &'static str, value: Option<&'static str>, said: &'static str| {
            let id = id.clone();
            move |me: &mut App, v: Value| {
                let mut a = json!({ "id": id, "action": action, "value": value.map_or_else(|| s(&v, "value").to_owned(), str::to_owned) });
                for k in ["app", "service"] {
                    if !s(&v, k).is_empty() {
                        a[k] = v[k].clone();
                    }
                }
                me.act("devices.control", a, said, &[]);
            }
        };
        let first = self.devices.apps.first().map_or("", |a| a.0.as_str());
        let app = || field("app", "App", Kind::Pick(self.devices.apps.clone())).is(first).must();
        Some(match what {
            "location" => {
                let clear = send("location", Some(""), "Location cleared");
                Sheet::new("Set the location", "Set", send("location", None, "Location set"))
                    .with(
                        field("value", "Latitude, longitude", Kind::Line)
                            .hint(if android { "46.5197, 6.6323 (an emulator only)" } else { "46.5197, 6.6323" })
                            .is("46.5197, 6.6323")
                            .must(),
                    )
                    .also("Clear it", move |me| clear(me, Value::Null))
            }
            "push" => {
                let sh = Sheet::new("Send a test push", "Send", send("push", None, "Push sent"));
                let sh = if android { sh.note("It comes as a notification with this title and text.") } else { sh.with(app()) };
                sh.with(field("value", "Payload", Kind::Area).is(PUSH).must())
            }
            "permission" => {
                let names = [
                    ("photos", "Photos"),
                    ("location", "Location"),
                    ("camera", "Camera"),
                    ("microphone", "Microphone"),
                    ("contacts", "Contacts"),
                    ("calendar", "Calendar"),
                    ("reminders", "Reminders"),
                    ("media-library", "Media library"),
                    ("motion", "Motion"),
                    ("notifications", "Notifications"),
                    ("all", "All of them"),
                ];
                let names = names.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect();
                let (grant, revoke) = (send("permission", Some("grant"), "Granted"), send("permission", Some("revoke"), "Taken back"));
                Sheet::new("Permission", "Save", move |me, v| if s(&v, "gets") == "no" { revoke(me, v) } else { grant(me, v) })
                    .with(app())
                    .with(field("service", "To use", Kind::Pick(names)).is("photos").must())
                    .with(
                        field("gets", "Access", Kind::Pick(vec![("yes".into(), "Allow".into()), ("no".into(), "Deny".into())]))
                            .is("yes")
                            .must(),
                    )
            }
            "url" => Sheet::new("Open a link on it", "Open", send("url", None, "Opened"))
                .with(field("value", "Link", Kind::Line).hint("https://… or your app's own, myapp://…").is("https://").must()),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drag_keeps_its_last_place_and_letters_go_together() {
        let mut q = VecDeque::new();
        let touch = |p: &str, x: f64| json!({ "kind": "touch", "phase": p, "x": x });
        for a in [touch("begin", 0.1), touch("move", 0.2), touch("move", 0.3), touch("end", 0.3)] {
            queue(&mut q, a);
        }
        for t in ["h", "i"] {
            queue(&mut q, json!({ "kind": "text", "value": t }));
        }
        queue(&mut q, json!({ "kind": "key", "value": "Enter" }));
        queue(&mut q, json!({ "kind": "text", "value": "!" }));
        let said: Vec<String> = q
            .iter()
            .map(|a| format!("{}{}{}", s(a, "phase"), s(a, "value"), a.get("x").map_or(String::new(), ToString::to_string)))
            .collect();
        assert_eq!(said, ["begin0.1", "move0.3", "end0.3", "hi", "Enter", "!"]);
    }

    #[test]
    fn four_turns_are_a_whole_one() {
        let mut at = 0;
        let names: Vec<&str> = (0..4)
            .map(|_| {
                let (d, n) = turned(at);
                at = d;
                n
            })
            .collect();
        assert_eq!((at, names), (0, vec!["landscape_left", "portrait_upside_down", "landscape_right", "portrait"]));
    }
}
