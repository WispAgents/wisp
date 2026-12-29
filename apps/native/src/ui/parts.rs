//! The parts of Settings that are more than switches: the things they look after, over their options.

use rune::{El, row, text};
use serde_json::{Value, json};
use wisp_view::model::s;

use super::desk::part;
use super::settings::setting;
use super::{Look, button};
use crate::desk::{Kind, Sheet, field};
use crate::settings::Part;
use crate::state::App;
use crate::theme;

pub fn view(app: &App, p: Part, l: &Look) -> Vec<El> {
    match p {
        Part::General => general(app, l),
        Part::Look => super::looks::view(app, l),
        Part::Agents => super::agents::view(app, l),
        Part::Usage => super::spend::view(app, l),
        Part::Memory => super::memory::view(app, l),
        Part::Past => super::olds::view(app, l),
        Part::Worktrees => super::trees::view(app, l),
        Part::Computers => super::computers::view(app, l),
        Part::Sandboxes => super::sandboxes::view(app, l),
        Part::Grid => super::cloud::view(app, l),
        Part::Connectors => super::connect::view(app, l),
        Part::Secrets => super::secrets::view(app, l),
        Part::Messages => super::messages::view(app, l),
        Part::Plugins => super::plugins::view(app, l),
        Part::Privacy => vec![super::plugins::sends(app, l).mt(12.0)],
        Part::Setup => super::setup::view(app, l),
        Part::Keys => keys(app, l),
        Part::Calls => no_calls(app, l),
        Part::Answers | Part::Notifications | Part::Tasks | Part::Pulls => Vec::new(),
    }
}

/// Why there's nothing to set: a cloud computer has no calls (`BOX_OFF`), nor has an older wisp.
fn no_calls(app: &App, l: &Look) -> Vec<El> {
    if app.settings.is_empty() || app.settings.iter().any(|x| s(x, "key") == "call.on") {
        return Vec::new();
    }
    if app.unread("grid").is_some() {
        return super::desk::instead(app, "grid", "", l);
    }
    let say = if app.on_cloud().is_some() {
        "Calls don\u{2019}t work on wisp Cloud. The agent\u{2019}s voice runs on a computer of yours: open that one to call an agent."
    } else {
        "This wisp has no calls. Update it, or turn its call plugin on in Plugins."
    };
    vec![super::desk::quiet(say, l).mt(12.0)]
}

/// What a part ends with.
pub fn after(app: &App, p: Part, l: &Look) -> Vec<El> {
    if p == Part::General { updates(app, l) } else { Vec::new() }
}

impl App {
    /// The choices of a setting whose list this computer has, and the one it's on.
    #[must_use]
    pub fn list_for(&self, key: &str, now: &Value) -> Option<(Vec<(String, String)>, String)> {
        let mut list: Vec<(String, String)> = match key {
            "settings.editor" => crate::menus::EDITORS.iter().map(|(a, b, _)| ((*a).to_owned(), (*b).to_owned())).collect(),
            "terminal.terminal" => {
                let have = self.got("terminals").get("terminals").and_then(Value::as_array)?;
                have.iter()
                    .map(|t| {
                        let name = match s(t, "id") {
                            "auto" => "The one you use",
                            "wisp" => "Here, in wisp",
                            "custom" => "A command of yours",
                            _ => s(t, "label"),
                        };
                        (s(t, "id").to_owned(), name.trim_end_matches(".app").to_owned())
                    })
                    .collect()
            }
            "channels.project" => std::iter::once((String::new(), "The last one you used".to_owned()))
                .chain(self.projects().list.iter().map(|p| (p.path.clone(), p.id.clone())))
                .collect(),
            "sandbox.defaultDestination" => std::iter::once((String::new(), "wisp Grid".to_owned()))
                .chain(self.got("dests").get("destinations").and_then(Value::as_array).into_iter().flatten().map(|d| {
                    let n = s(d, "name");
                    (n.to_owned(), n.to_owned())
                }))
                .collect(),
            // each agent's own, by name: two may have one of the same name
            "call.model" => std::iter::once((String::new(), "Picked for you".to_owned()))
                .chain(
                    self.agents
                        .iter()
                        .filter(|a| !a.out)
                        .flat_map(|a| a.models.iter().filter(|m| !m.0.is_empty()).map(|m| (m.0.clone(), format!("{}, {}", a.name, m.1)))),
                )
                .collect(),
            "runtime.keepRunningMax" => {
                let advised = self.settings.iter().find(|x| s(x, "key") == key)?.pointer("/decl/default").and_then(Value::as_u64);
                [1, 2, 3, 4, 5, 6, 8, 12, 16]
                    .iter()
                    .map(|n| (n.to_string(), if Some(*n) == advised { format!("{n}, recommended") } else { n.to_string() }))
                    .collect()
            }
            "runtime.keepRunningFor" => [5, 10, 20, 30, 60, 0].iter().map(|n: &u64| (n.to_string(), idle(*n))).collect(),
            _ => return None,
        };
        if let Some(n) = now.as_u64() {
            let now = n.to_string();
            if !list.iter().any(|x| x.0 == now) {
                list.push((now.clone(), if key == "runtime.keepRunningFor" { idle(n) } else { now.clone() }));
            }
            return Some((list, now));
        }
        let now = now.as_str().unwrap_or(if key == "settings.editor" { "vscode" } else { "" }).to_owned();
        if !list.iter().any(|x| x.0 == now) {
            list.push((now.clone(), now.clone()));
        }
        Some((list, now))
    }

    pub fn ask_part(&mut self, p: Part) {
        match p {
            Part::General => {
                self.follow("plugin:wisp.update:state", "update");
                self.read("update", "update.view", json!({}));
                self.read("terminals", "terminal.apps", json!({}));
            }
            Part::Agents => {
                self.follow("plugin:wisp.accounts:harnesses", "accounts");
                self.follow(crate::desk::HARNESSES, "agents");
                self.ask_agents();
                self.ask_auto();
            }
            Part::Usage => self.ask_spend(),
            Part::Computers => self.ask_computers(),
            Part::Past => self.ask_olds(),
            Part::Memory => {
                self.follow("plugin:wisp.learn:view", "learn");
                self.read("learn", "learn.view", json!({}));
            }
            Part::Worktrees => {
                self.follow("plugin:wisp.worktrees:worktrees", "trees");
                self.read("trees", "worktrees.viewLast", json!({}));
                // looks at the disk again, for what came since: the last look stands until it's back
                self.act("worktrees.view", json!({}), "", &["trees"]);
            }
            Part::Sandboxes => self.ask_sandboxes(),
            Part::Grid => self.ask_grid(),
            Part::Connectors => self.ask_connectors(),
            Part::Secrets => self.ask_secrets(),
            Part::Messages => self.ask_messages(),
            Part::Plugins => self.ask_plugins(),
            Part::Privacy => self.follow("plugin:wisp.telemetry:state", "stats"),
            Part::Setup => {
                self.read("setup-kinds", "resources.kinds", json!({}));
                self.read("setup", "resources.export", json!({}));
            }
            Part::Calls => self.read("voice", "voice.status", json!({})),
            Part::Look | Part::Answers | Part::Notifications | Part::Tasks | Part::Pulls | Part::Keys => {}
        }
    }

    /// A note to the people who make wisp.
    pub fn feedback(&mut self, bug: bool, tx: &mut rune::Tx) {
        let about = match &self.page {
            crate::state::Page::Task(id) => Some(id.clone()),
            _ => None,
        };
        let kinds = [("idea", "An idea"), ("bug", "A bug")].map(|(a, b)| (a.to_owned(), b.to_owned())).to_vec();
        let mut sheet = Sheet::new("Tell us", "Send", move |s, v| {
            let mut a = json!({ "text": v["text"], "source": "dialog" });
            if self::s(&v, "kind") == "bug" {
                a["kind"] = json!("bug");
            }
            if let Some(id) = about.as_ref().filter(|_| v["with"] == true) {
                a["sessionId"] = json!(id);
            }
            s.act("telemetry.feedback", a, "Sent. Thank you", &[]);
        })
        .note("It goes to the people who make wisp.")
        .with(field("kind", "What it is", Kind::Pick(kinds)).is(if bug { "bug" } else { "idea" }))
        .with(field("text", "What happened, or what you wish it did", Kind::Area).must());
        if matches!(self.page, crate::state::Page::Task(_)) {
            sheet = sheet.with(field("with", "Say which task it's about", Kind::Switch).hint("Its id only, never what's in it"));
        }
        self.open_sheet(sheet, tx);
    }
}

fn idle(minutes: u64) -> String {
    match minutes {
        0 => "Never".to_owned(),
        1 => "1 minute".to_owned(),
        n => format!("{n} minutes"),
    }
}

/// Every key, and pressing a new one for it.
fn keys(app: &App, l: &Look) -> Vec<El> {
    use crate::keys::{FIXED, KNOWN, key_of, shown};
    let one = |id: &str, name: &str, under: &str, own: &str, now: &str| {
        let taking = app.taking.as_deref() == Some(id);
        let (it, back, first) = (id.to_owned(), id.to_owned(), own.to_owned());
        let cap = row()
            .key(format!("key-{id}"))
            .role("button")
            .label(format!("{name}, {}. Change the key", if taking { "Press a key".to_owned() } else { shown(now) }))
            .focusable(true)
            .min_w(l.tall(38.0))
            .h(l.tall(28.0))
            .px(12.0)
            .center()
            .radius(theme::round(8.0))
            .fill(if taking { l.t.ink } else { l.t.up })
            .child(
                text(if taking { "Press a key".to_owned() } else { shown(now) })
                    .font(theme::small_b())
                    .color(if taking { l.t.bg } else { l.t.ink })
                    .nowrap(),
            )
            .on_press(move |s: &mut App| s.taking = if s.taking.as_ref() == Some(&it) { None } else { Some(it.clone()) });
        let cap = if taking { cap } else { cap.hover_fill(l.t.hov) };
        let mut right = row().gap(6.0).center_y();
        if now != own {
            right = right.child(super::desk::act("back", "Undo", l).on_press(move |s: &mut App| s.bind(&back, &first)));
        }
        setting(id, name, under, right.child(cap), l).min_h(44.0).py(4.0)
    };
    let known = |k: &crate::keys::Known| one(k.id, k.name, "", k.key, key_of(&app.keys, k));
    let theirs: Vec<El> = app.acts().iter().map(|a| one(&a.id, &a.title, &a.from, &a.own, &a.key)).collect();
    let fixed = FIXED.iter().map(|(name, key)| {
        row()
            .key((*name).to_owned())
            .w_full()
            .h(32.0)
            .center_y()
            .child(text(*name).font(theme::row()).color(l.t.ink).grow(1.0).truncate())
            .child(note(key, l))
    });
    let mut out = vec![
        part("Anywhere", Vec::new(), KNOWN.iter().filter(|k| !k.task).map(known).collect(), l).mt(12.0),
        part("With a task open", Vec::new(), KNOWN.iter().filter(|k| k.task).map(known).collect(), l),
        part("Always the same", Vec::new(), fixed.collect(), l),
    ];
    if !theirs.is_empty() {
        out.insert(2, part("From your plugins", Vec::new(), theirs, l));
    }
    out
}

fn general(app: &App, l: &Look) -> Vec<El> {
    let spells = super::settings::switch("spells", "Check spelling", app.spells, l).on_press(|s: &mut App| {
        s.spells = !s.spells;
        s.keep();
    });
    let mut rows = Vec::new();
    // a phone's keyboard and a browser do it themselves
    if !crate::native::here() {
        rows.push(setting(
            "spells",
            "Check spelling",
            if l.finger { "As you write. Hold a word for others" } else { "As you write. A right click on a word offers others" },
            spells,
            l,
        ));
    }
    rows.push(part("Dictation", Vec::new(), dictation(app, l), l));
    rows
}

/// The microphone in the prompt box, and who cleans what it hears.
fn dictation(app: &App, l: &Look) -> Vec<El> {
    let on = super::settings::switch("mic-on", "Dictate into the prompt", app.mic, l).on_press(|s: &mut App| {
        s.mic = !s.mic;
        s.voice = None;
        s.keep();
    });
    let mut v =
        vec![setting("dictate", "Dictate into the prompt", "Your words are heard on the computer wisp runs on, nowhere else", on, l)];
    if app.mic {
        let now = crate::goes::cleaner(&app.cleans);
        let who = super::settings::shown("set-cleans", super::picker::face_of(&now.agent, l), app.run_named(&now, crate::goes::NOBODY), l)
            .on_press(|s: &mut App, tx: &mut rune::Tx| s.open_for(crate::goes::Goes::Cleans, crate::state::Pop::Agent, tx));
        v.push(setting("cleaner", "Cleaned up by", "Once you stop, takes out what you took back and fixes misheard names", who, l));
    }
    v
}

/// What this wisp is on and what's out, and which wisp this is.
fn updates(app: &App, l: &Look) -> Vec<El> {
    let u = app.got("update");
    let (now, new) = (s(u, "current"), s(u, "latest"));
    let (says, act) = match (s(u, "status"), u.get("available") == Some(&Value::Bool(true))) {
        ("installing", _) => ("Installing".to_owned(), None),
        (_, true) => (format!("Version {new} is out. This is {now}"), Some("Update")),
        // a cloud computer has no updates of its own
        _ if now.is_empty() && app.on_cloud().is_some() => ("wisp Cloud keeps it up to date".to_owned(), None),
        _ if now.is_empty() => ("One moment".to_owned(), None),
        _ => (format!("Version {now}, the newest"), Some("Look again")),
    };
    let bad = s(u, "error");
    let says = if bad.is_empty() { says } else { format!("{says}. {bad}") };
    let update = act.map_or_else(
        || text(""),
        |name| {
            button("update", name, false, l)
                .on_press(move |s: &mut App| if name == "Update" { s.update() } else { s.act("update.check", json!({}), "", &["update"]) })
        },
    );
    let phone = app.pocket.newer.as_ref().map(|_| {
        let open = button("newer-get", &format!("Open {}", crate::newer::STORE), false, l).on_press(App::get_newer);
        setting("newer", "The app on this phone", "Update available", open, l)
    });
    let lines = std::iter::once(setting("version", "wisp", &says, update, l))
        .chain(phone)
        .chain(super::settings::line_of(app, "update.updateChannel", l))
        .collect();
    let mut all = vec![part("Updates", Vec::new(), lines, l)];
    // a page shows the wisp it came from, and a phone has its list of computers
    if cfg!(any(desk, test)) {
        all.push(part("The wisp this window shows", Vec::new(), vec![super::here::field(app, l)], l).mb(6.0));
    }
    all
}

/// A switch that runs a command: it moves as it's pressed.
pub fn flips(app: &App, key: &str, name: &str, on: bool, cmd: &'static str, again: &'static [&'static str], l: &Look) -> El {
    let to = |on: bool| json!({ "on": on });
    let on = app.stands_at(cmd, to, on);
    super::settings::switch(key, name, on, l).on_press(move |s: &mut App| s.act(cmd, to(!on), "", again))
}

/// What this control runs, once: it's dimmed and takes no second press until that's answered.
pub fn runs(app: &App, b: El, id: &str, cmd: &'static str, args: Value, said: &'static str) -> El {
    if app.is_going(cmd, &args) {
        return b.opacity(0.5);
    }
    let id = id.to_owned();
    b.on_press(move |s: &mut App| s.press(&id, cmd, args.clone(), said))
}

/// Something small and muted at the end of a line.
#[must_use]
pub fn note(words: &str, l: &Look) -> El {
    text(words.to_owned()).font(theme::row()).color(l.t.mut_).nowrap()
}
