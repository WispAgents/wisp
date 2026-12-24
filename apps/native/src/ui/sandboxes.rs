//! Settings, Sandboxes: the ones there are, where they run, what each starts with and how they behave.

use rune::{El, PopupItem, PopupMenu, el, row};
use serde_json::{Value, json};
use wisp_view::model::s;

use super::desk::{instead, line, part};
use super::parts::note;
use super::trees::many;
use super::{Look, button, ic, icon_button};
use crate::icons;
use crate::settings::Part;
use crate::state::{App, Page};

impl App {
    pub fn ask_sandboxes(&mut self) {
        self.read("boxes", "sandbox.info", json!({}));
        self.read("dests", "sandbox.dest.list", json!({}));
        self.follow(crate::boxes::TOPIC, "boxes");
    }
}

pub fn view(app: &App, l: &Look) -> Vec<El> {
    let mut out = vec![there(app, l), places(app, l)];
    out.extend(super::boxes::gets(app, l));
    out
}

fn there(app: &App, l: &Look) -> El {
    let v = app.got("boxes");
    let mut rows: Vec<El> = v.get("sandboxes").and_then(Value::as_array).into_iter().flatten().map(|x| sandbox(app, x, l)).collect();
    if rows.is_empty() {
        let none = "None yet. Pick Sandbox under a prompt, and the task gets a computer of its own: nothing it does touches yours.";
        rows = instead(app, "boxes", none, l);
    }
    part("Your sandboxes", Vec::new(), rows, l).mt(12.0)
}

/// wisp Grid, then your own accounts once they're on.
fn places(app: &App, l: &Look) -> El {
    let (v, d) = (app.got("boxes"), app.got("dests"));
    let now = d.get("default").and_then(Value::as_str).unwrap_or_default();
    let signed = v.get("enabled") == Some(&Value::Bool(true));
    let n = |k: &str| v.get(k).and_then(Value::as_u64);
    let says = match (signed, n("used"), n("limit")) {
        (true, Some(a), Some(b)) => format!("{a} of {b} in use"),
        (true, ..) => "Ready".to_owned(),
        _ => "Sign in, and it makes them for you".to_owned(),
    };
    let right = if signed || v.is_null() {
        Vec::new()
    } else {
        vec![button("grid-in", "Sign in", false, l).on_press(|s: &mut App| s.go(Page::Settings(Part::Grid)))]
    };
    let mut rows = vec![line("grid", Some(ic(&icons::CLOUD, 20.0, l.t.mut_)), "wisp Grid", if v.is_null() { "" } else { &says }, right, l)];
    for x in d.get("destinations").and_then(Value::as_array).into_iter().flatten() {
        rows.push(destination(x, now, l));
    }
    rows.extend(super::settings::line_of(app, "sandbox.byoc", l));
    let own = d.get("on") == Some(&Value::Bool(true));
    let mut add = Vec::new();
    if own {
        rows.extend(super::settings::line_of(app, "sandbox.defaultDestination", l));
        add.push(button("add-dest", "Add a place", false, l).on_press(|s: &mut App| {
            s.card = Some(super::Card::Dest);
            s.read("providers", "sandbox.providers", json!({}));
        }));
    }
    part("Where they run", add, rows, l)
}

/// Whose a sandbox is, in words, and its task when it has one.
fn owner(app: &App, o: &Value) -> (String, String) {
    let task = s(o, "task").rsplit(':').next().unwrap_or_default().to_owned();
    let who = || app.member(s(o, "crew")).map_or_else(|| s(o, "crew").to_owned(), |m| s(m, "name").to_owned());
    let words = if !task.is_empty() {
        "A task's".to_owned()
    } else if o.get("pending").is_some() {
        "Starting".to_owned()
    } else if !s(o, "lead").is_empty() {
        format!("{}, a helper's", s(o, "member"))
    } else if !s(o, "job").is_empty() {
        format!("A job of {}'s", who())
    } else if !s(o, "crew").is_empty() {
        format!("{}'s own", who())
    } else if !s(o, "judges").is_empty() {
        "The judges of a goal".to_owned()
    } else {
        "Yours. It stays until you delete it".to_owned()
    };
    (words, task)
}

fn sandbox(app: &App, x: &Value, l: &Look) -> El {
    let id = s(x, "machine").to_owned();
    let elsewhere = x.get("elsewhere") == Some(&Value::Bool(true));
    let (whose, task) = owner(app, x.get("owner").unwrap_or(&Value::Null));
    // its own name is the task's, cut short: the task says it whole, and how it stands
    let on = app.task(&task);
    let name = on.map_or_else(|| s(x, "name").to_owned(), |t| s(t, "title").to_owned());
    let title = name.clone();
    let mut says = vec![match on {
        _ if elsewhere => "Made on another computer".to_owned(),
        Some(t) => format!("{} {}", crate::settings::capital(super::stands(t)), super::ago(wisp_view::model::updated(t))),
        None => whose,
    }];
    if !s(x, "destination").is_empty() {
        says.push(format!("on {}", s(x, "destination")));
    }
    let (c, state) = match s(x, "state") {
        "online" | "connected" | "running" => (l.t.fin, "On"),
        "waking" | "connecting" | "starting" => (l.t.run, "Waking"),
        "error" | "failed" | "unreachable" => (l.t.bad, "Can't connect"),
        _ => (l.t.mut_, "Asleep"),
    };
    let at = format!("box-{}", if elsewhere { s(x, "sandbox") } else { &id });
    let (at2, which) = (at.clone(), if elsewhere { json!({ "sandbox": x["sandbox"] }) } else { json!({ "machine": id }) });
    let has_task = on.is_some();
    let go = task.clone();
    let more = icon_button(&at, &icons::MORE, &format!("More for {name}"), l).on_press(move |_: &mut App, tx: &mut rune::Tx| {
        let mut m = PopupMenu::new();
        if has_task {
            m = m.item(PopupItem::new("open", "Open its task"));
        }
        if !elsewhere {
            m = m.item(PopupItem::new("codex", "Sign in to Codex there"));
        }
        let m = m.separator().item(PopupItem::new("rm", "Delete\u{2026}").destructive(true));
        let (id, task, name, which) = (id.clone(), task.clone(), name.clone(), which.clone());
        tx.popup_menu(m, at2.as_str(), move |s: &mut App, picked, _| match picked {
            Some("open") => s.go(Page::Task(task)),
            Some("codex") if s.far.contains_key(&id) => s.sign_in_on(&id, "codex"),
            Some("codex") => s.say("It isn't connected yet".to_owned()),
            Some("rm") => s.sure(
                &format!("Delete {name}?"),
                "Anything in it not yet brought back is lost, and this can't be undone.",
                "Delete",
                move |s| s.act("sandbox.drop", which.clone(), "Deleted", &["boxes", "machines"]),
            ),
            _ => {}
        });
    });
    let stands = row().gap(8.0).center_y().child(el().size(7.0, 7.0).radius(3.5).fill(c)).child(note(state, l));
    let r = line(&at, Some(ic(&icons::BOX, 20.0, l.t.mut_)), &title, &says.join(", "), vec![stands, more], l);
    if has_task { r.role("button").label(title).focusable(true).on_press(move |s: &mut App| s.go(Page::Task(go.clone()))) } else { r }
}

fn destination(x: &Value, now: &str, l: &Look) -> El {
    let name = s(x, "name").to_owned();
    let n = usize::try_from(x.get("active").and_then(Value::as_u64).unwrap_or(0)).unwrap_or(0);
    let ready = x.get("bootstrappedAt").and_then(Value::as_i64).is_some();
    let mut says = vec![s(x, "label").to_owned()];
    if name == now {
        says.push("new sandboxes go here".to_owned());
    }
    if n > 0 {
        says.push(many(n, "sandbox", "sandboxes"));
    }
    let mut right = Vec::new();
    if !ready {
        let me = name.clone();
        right.push(button("setup", "Set up", true, l).on_press(move |s: &mut App| {
            s.say("Setting it up".to_owned());
            s.act("sandbox.dest.setup", json!({ "name": me }), "It's ready", &["dests"]);
        }));
    }
    let (at, me, on) = (format!("dest-{name}"), name.clone(), name == now);
    let key = at.clone();
    right.push(icon_button(&key, &icons::MORE, &format!("More for {name}"), l).on_press(move |_: &mut App, tx: &mut rune::Tx| {
        let mut m = PopupMenu::new();
        if !on {
            m = m.item(PopupItem::new("use", "Send new sandboxes here"));
        }
        m = m
            .item(PopupItem::new("test", "Test it"))
            .item(PopupItem::new("fresh", "Bring its image up to date"))
            .separator()
            .item(PopupItem::new("rm", "Remove\u{2026}").destructive(true));
        let me = me.clone();
        tx.popup_menu(m, at.as_str(), move |s: &mut App, picked, _| {
            let of = json!({ "name": me });
            match picked {
                Some("use") => s.act("sandbox.default", of, "New sandboxes go there", &["dests"]),
                Some("test") => s.act("sandbox.dest.test", of, "It can make sandboxes", &["dests"]),
                Some("fresh") => s.act("sandbox.dest.refresh", of, "Up to date", &["dests"]),
                Some("rm") => {
                    let me = me.clone();
                    s.sure(
                        &format!("Remove {me}?"),
                        "wisp forgets it and its keys. Sandboxes still running there are deleted.",
                        "Remove",
                        move |s| {
                            s.act("sandbox.dest.remove", json!({ "name": me, "force": true }), "Removed", &["dests"]);
                        },
                    );
                }
                _ => {}
            }
        });
    }));
    line(&name, Some(ic(&icons::SHIELD, 20.0, l.t.mut_)), &name, &says.join(", "), right, l)
}
