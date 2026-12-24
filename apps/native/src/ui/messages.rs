//! Settings, Messages: the apps on your phone that wisp writes to, and that may write back.

use rune::{El, col, el, row, text};
use serde_json::{Value, json};
use wisp_view::model::s;

use super::desk::{act, line, part, quiet};
use super::parts::note;
use super::settings::switch;
use super::{Look, button, words};
use crate::desk::{Kind, Sheet, field};
use crate::state::App;
use crate::theme;

const AGAIN: [&str; 1] = ["phone-apps"];

/// A thing to type for an app: where it's kept, what it's called, a hint, and whether it's a secret.
type Ask = (&'static str, &'static str, &'static str, bool);

struct AppOf {
    id: &'static str,
    name: &'static str,
    what: &'static str,
    /// what to do first, in order
    steps: &'static [&'static str],
    asks: &'static [Ask],
    page: &'static str,
}

const APPS: [AppOf; 6] = [
    AppOf {
        id: "ntfy",
        name: "ntfy",
        what: "Notifications you answer with a tap",
        steps: &["Turn it on: wisp picks a long, random topic.", "Install the ntfy app and subscribe to that topic.", "Send a test."],
        asks: &[
            ("topic", "Topic", "wisp picks one", false),
            ("server", "Server", "https://ntfy.sh", false),
            ("token", "Access token", "Only for a protected topic", true),
        ],
        page: "https://ntfy.sh",
    },
    AppOf {
        id: "telegram",
        name: "Telegram",
        what: "A bot of your own that asks, tells and takes tasks",
        steps: &["Make a bot with @BotFather and paste its token here.", "Send your bot the code this shows. Only that chat gets linked."],
        asks: &[("token", "Bot token", "123456:ABC\u{2026}", true)],
        page: "https://t.me/BotFather",
    },
    AppOf {
        id: "slack",
        name: "Slack",
        what: "Start tasks and get answers in a channel or a message",
        steps: &[
            "At api.slack.com/apps, pick Create New App, From a manifest, and paste the one below.",
            "Install it, then paste its two tokens here. The app token needs the connections:write scope.",
            "Send the bot the code this shows.",
        ],
        asks: &[("appToken", "App token", "xapp-\u{2026}", true), ("botToken", "Bot token", "xoxb-\u{2026}", true)],
        page: "https://api.slack.com/apps",
    },
    AppOf {
        id: "discord",
        name: "Discord",
        what: "Start tasks and get answers in a message",
        steps: &[
            "Make an application in the Developer Portal.",
            "Open Bot, press Reset Token, and paste it here.",
            "Send the bot the code this shows.",
        ],
        asks: &[("token", "Bot token", "From Bot, Reset Token", true)],
        page: "https://discord.com/developers/applications",
    },
    AppOf {
        id: "github",
        name: "GitHub",
        what: "Comment /wisp on an issue or a pull request",
        steps: &[
            "Sign in to the gh command on this computer.",
            "Comment what you'd type here: /wisp fix the flaky test. Only your own comments count.",
        ],
        asks: &[],
        page: "",
    },
    AppOf {
        id: "email",
        name: "Email",
        what: "Mail a private address to start a task",
        steps: &["It works on a cloud computer: set it up there.", "Add the address you send from, then mail what you'd type here."],
        asks: &[("sender", "You send from", "you@example.com", false)],
        page: "",
    },
];

/// What an app tells you about without being asked.
const TELLS: [(&str, &str); 2] = [("asks", "Questions"), ("finished", "Finished tasks")];

impl App {
    pub fn ask_messages(&mut self) {
        self.follow("plugin:wisp.channels:phone", "phone-apps");
        self.follow("plugin:wisp.channels:remote", "phone-apps");
        self.read("phone-apps", "channels.status", json!({}));
        self.ask_declared("notification");
    }

    fn channel(&mut self, id: &str, with: Value, said: &str) {
        let mut a = with;
        a["transport"] = json!(id);
        self.act("channels.setup", a, said, &AGAIN);
    }

    fn channel_form(&mut self, a: &'static AppOf, v: &Value, tx: &mut rune::Tx) {
        let mut sheet = Sheet::new(&format!("Set up {}", a.name), "Save and turn on", move |s, v| {
            let mut out = json!({ "enabled": true, "secrets": {}, "settings": {} });
            for (k, _, _, secret) in a.asks {
                if let Some(x) = v.get(*k) {
                    out[if *secret { "secrets" } else { "settings" }][*k] = x.clone();
                }
            }
            s.channel(a.id, out, "Saved");
        });
        let saved: Vec<&str> = v.get("saved").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
        for (k, name, hint, secret) in a.asks {
            let had = v.pointer(&format!("/settings/{k}")).and_then(Value::as_str).unwrap_or_default();
            let hint = if saved.contains(k) { "Saved. Type a new one to replace it" } else { hint };
            sheet = sheet.with(field(k, name, if *secret { Kind::Secret } else { Kind::Line }).hint(hint).is(had));
        }
        self.open_sheet(sheet, tx);
    }

    fn sink_form(&mut self, tx: &mut rune::Tx) {
        let events = [("finished", "Finishes"), ("asks", "Asks"), ("failed", "Fails"), ("limit", "Hits its limit")];
        let mut sheet = Sheet::new("Tell another place", "Add", |s, v| {
            let on: Vec<&str> = v["on"].as_object().into_iter().flatten().filter(|x| x.1 == true).map(|x| x.0.as_str()).collect();
            let spec = json!({ "on": on, "to": v["to"], "projects": v.get("projects").cloned().unwrap_or_else(|| json!([])) });
            s.declare("notification", self::s(&v, "name"), &spec, "Added", &[]);
        })
        .note("It gets a request with the task as JSON, each time one does this.")
        .with(field("name", "Name", Kind::Line).must().hint("deploys"))
        .with(field("to", "Address", Kind::Line).must().hint("https://hooks.example.com/wisp"));
        for (id, name) in events {
            sheet = sheet.with(field(&format!("on.{id}"), &format!("When a task {}", name.to_lowercase()), Kind::Switch).on(id != "limit"));
        }
        self.open_sheet(sheet.with(field("projects", "Only for these projects", Kind::List).hint("One a line. Empty: every one")), tx);
    }
}

pub fn view(app: &App, l: &Look) -> Vec<El> {
    if let Some(say) = app.unread("phone-apps") {
        return vec![quiet(&say, l)];
    }
    let v = app.got("phone-apps");
    let of = |id: &str| v.get("channels").and_then(Value::as_array).and_then(|c| c.iter().find(|x| s(x, "transport") == id));
    let mut rows = Vec::new();
    for a in &APPS {
        if let Some(c) = of(a.id) {
            rows.push(one(app, a, c, l));
        }
    }
    let add = button("add-sink", "Add", false, l).on_press(|s: &mut App, tx: &mut rune::Tx| s.sink_form(tx));
    let mut sinks: Vec<El> = Vec::new();
    for x in app.got("res:notification").as_array().into_iter().flatten().filter(|x| !s(x, "name").starts_with("phone-")) {
        let name = s(x, "name").to_owned();
        let on: Vec<&str> = x.pointer("/spec/on").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
        let me = name.clone();
        sinks.push(line(
            &name,
            None,
            &name,
            &format!("{}: {}", x.pointer("/spec/to").and_then(Value::as_str).unwrap_or_default(), on.join(", ")),
            vec![act("rm", "Remove", l).on_press(move |s: &mut App| s.undeclare("notification", &me, "Removed", &[]))],
            l,
        ));
    }
    if sinks.is_empty() {
        sinks.push(quiet("Nowhere else. Add an address to be sent each finished task or question.", l));
    }
    vec![part("Apps on your phone", Vec::new(), rows, l).mt(12.0), part("Other places", vec![add], sinks, l)]
}

fn one(app: &App, a: &'static AppOf, c: &Value, l: &Look) -> El {
    let on = c.get("enabled") == Some(&Value::Bool(true));
    let state = s(c, "state");
    let (word, color) = match state {
        "connected" => ("Working", l.t.fin),
        "checking" => ("Checking", l.t.run),
        "linking" => ("Waiting for you to link it", l.t.ask),
        "failing" => ("Not working", l.t.bad),
        "incomplete" => ("Not set up", l.t.ask),
        _ => ("", l.t.mut_),
    };
    let who = s(c, "who");
    let says = if on && !who.is_empty() { format!("Linked to {who}") } else { a.what.to_owned() };
    let mut right = Vec::new();
    if on && !word.is_empty() {
        right.push(row().gap(8.0).center_y().child(el().size(7.0, 7.0).radius(3.5).fill(color)).child(note(word, l)));
    }
    let missing = c.get("missing").and_then(Value::as_array).is_some_and(|m| m.iter().any(|x| x != "topic"));
    let c2 = c.clone();
    right.push(switch(&format!("on-{}", a.id), a.name, on, l).on_press(move |s: &mut App, tx: &mut rune::Tx| {
        if !on && missing && !a.asks.is_empty() {
            s.channel_form(a, &c2, tx);
        } else {
            s.channel(a.id, json!({ "enabled": !on }), "");
        }
    }));
    let open = app.shown.as_deref() == Some(a.id);
    let head = line(a.id, None, a.name, &says, right, l).role("button").focusable(true).on_press(move |s: &mut App| {
        s.shown = if s.shown.as_deref() == Some(a.id) { None } else { Some(a.id.to_owned()) };
    });
    let mut out = col().key(format!("app-{}", a.id)).w_full().child(head);
    let bad = s(c, "error");
    if on && !bad.is_empty() {
        out = out.child(words("bad", bad.to_owned(), theme::row(), l.t.bad).selectable(true).pb(8.0));
    }
    if on && !s(c, "linkCode").is_empty() {
        out = out.child(link(a.id, s(c, "linkCode"), l));
    }
    if open {
        out = out.child(more(a, c, on, l));
    }
    out
}

/// The words to send the bot, which make this chat yours.
fn link(id: &str, code: &str, l: &Look) -> El {
    let say = if id == "telegram" { format!("/link {code}") } else { format!("link {code}") };
    let copy = say.clone();
    row()
        .key("link")
        .w_full()
        .pb(8.0)
        .gap(12.0)
        .center_y()
        .child(note("Send your bot", l))
        .child(text(say).font(theme::row_b().mono()).color(l.t.ink).selectable(true).nowrap())
        .child(act("copy", "Copy", l).on_press(move |s: &mut App, tx: &mut rune::Tx| s.copied(copy.clone(), "it", tx)))
}

fn more(a: &'static AppOf, c: &Value, on: bool, l: &Look) -> El {
    let mut out = col().key("more").w_full().pb(16.0).gap(8.0);
    for (i, x) in a.steps.iter().enumerate() {
        out = out.child(
            row()
                .key(format!("step-{i}"))
                .w_full()
                .gap(8.0)
                .items_start()
                .child(text(format!("{}", i + 1)).font(theme::row()).color(l.t.mut_).w(14.0))
                .child(text((*x).to_owned()).font(theme::row()).color(l.t.ink).wrap().grow(1.0).min_w(0.0)),
        );
    }
    if let Some(t) = c.pointer("/settings/topic").and_then(Value::as_str).filter(|t| on && !t.is_empty()) {
        let copy = t.to_owned();
        out = out.child(
            row()
                .key("topic")
                .gap(12.0)
                .center_y()
                .child(note("Topic", l))
                .child(text(t.to_owned()).font(theme::row().mono()).color(l.t.ink).selectable(true).truncate())
                .child(act("copy", "Copy", l).on_press(move |s: &mut App, tx: &mut rune::Tx| s.copied(copy.clone(), "the topic", tx))),
        );
    }
    if a.id == "ntfy" || a.id == "telegram" {
        let now: Vec<String> =
            c.get("notify").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
        for (k, name) in TELLS {
            let has = now.iter().any(|x| x == k);
            let now = now.clone();
            out = out.child(
                row()
                    .key(format!("tell-{k}"))
                    .w_full()
                    .h(l.tall(32.0))
                    .center_y()
                    .child(text(name).font(theme::row()).color(l.t.ink).grow(1.0))
                    .child(switch(&format!("tell-{}-{k}", a.id), name, has, l).on_press(move |s: &mut App| {
                        let list: Vec<&str> =
                            TELLS.iter().map(|t| t.0).filter(|t| if *t == k { !has } else { now.iter().any(|x| x == t) }).collect();
                        s.channel(a.id, json!({ "notify": list }), "");
                    })),
            );
        }
    }
    for (id, k, name) in
        [("telegram", "allowStart", "It may start tasks"), ("github", "publicReports", "Whole answers on public repositories")]
    {
        if id == a.id {
            let has = c.pointer(&format!("/settings/{k}")) == Some(&Value::Bool(true));
            out = out.child(
                row().key(k).w_full().h(32.0).center_y().child(text(name).font(theme::row()).color(l.t.ink).grow(1.0)).child(
                    switch(&format!("has-{k}"), name, has, l)
                        .on_press(move |s: &mut App| s.channel(id, json!({ "settings": { k: !has } }), "")),
                ),
            );
        }
    }
    if a.id == "email" && on {
        out = out.child(note("Only you should have it: whoever mails it gives your agents work.", l)).child(address(s(c, "who"), l));
    }
    let mut foot = row().key("does").w_full().gap(8.0).flex_wrap().mt(4.0);
    if !a.asks.is_empty() {
        let c = c.clone();
        foot = foot.child(button("fill", "Fill it in", false, l).on_press(move |s: &mut App, tx: &mut rune::Tx| s.channel_form(a, &c, tx)));
    }
    if on {
        foot = foot.child(button("test", "Send a test", false, l).on_press(move |s: &mut App| {
            s.act("channels.test", json!({ "channel": a.id }), "", &AGAIN);
        }));
    }
    if a.id == "slack" {
        foot = foot.child(button("manifest", "Copy the manifest", false, l).on_press(|s: &mut App| {
            s.act("channels.extra", json!({ "channel": "slack", "what": "manifest" }), "", &[]);
        }));
    }
    if c.get("linked").and_then(Value::as_u64).unwrap_or(0) > 0 {
        foot = foot.child(button("unlink", "Unlink", false, l).on_press(move |s: &mut App| {
            s.sure(&format!("Unlink {}?", a.name), "Whoever is linked stops counting, and a new code shows.", "Unlink", move |s| {
                s.channel(a.id, json!({ "unlink": true }), "Unlinked");
            });
        }));
    }
    if !a.page.is_empty() {
        foot = foot.child(act("page", "Open its page", l).on_press(move |_: &mut App, tx: &mut rune::Tx| {
            let _ = tx.open_url(a.page);
        }));
    }
    out.child(foot)
}

/// The address your mail to an agent goes to.
fn address(to: &str, l: &Look) -> El {
    let (to, copy) = (to.to_owned(), to.to_owned());
    row()
        .key("address")
        .w_full()
        .gap(8.0)
        .center_y()
        .child(text(to).font(theme::CODE).color(l.t.ink).grow(1.0).min_w(0.0).truncate())
        .child(
            button("copy-mail", "Copy", false, l).on_press(move |s: &mut App, tx: &mut rune::Tx| s.copied(copy.clone(), "the address", tx)),
        )
        .child(button("new-mail", "New address", false, l).on_press(|s: &mut App| {
            s.sure("Make a new address?", "Mail to the old one stops working at once.", "Make it", |s| {
                s.act("channels.rotate", json!({ "channel": "email" }), "Here's the new one", &AGAIN);
            });
        }))
}
