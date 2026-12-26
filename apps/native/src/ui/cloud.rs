//! Settings, wisp Grid: your account, this computer on it, what you shared, and keys for scripts.

use rune::{El, PopupItem, PopupMenu, col, el, row, text};
use serde_json::{Value, json};
use wisp_view::model::s;

use super::desk::{act, first_act, line, part};
use super::parts::note;
use super::settings::switch;
use super::trees::many;
use super::{Look, button, ic, icon_button, words, wrong};
use crate::desk::{Kind, Sheet, field};
use crate::icons;
use crate::settings::Part;
use crate::state::{App, Page, now_ms};
use crate::theme;

const AGAIN: [&str; 4] = ["grid", "shares", "grid-keys", "guests"];
const HOME: &str = "https://grid.trywisp.dev";

/// Whose cloud computer an address is: `ada` for `https://ada.grid.example` on `https://grid.example`.
fn whose<'a>(url: &'a str, home: &str) -> Option<&'a str> {
    let at = crate::here::short(url).split('/').next()?;
    at.strip_suffix(crate::here::short(home))?.strip_suffix('.').filter(|w| !w.is_empty())
}

impl App {
    pub fn ask_grid(&mut self) {
        self.follow("plugin:wisp.grid-client:cloud", "grid");
        self.follow("plugin:wisp.grid-client:account", "grid");
        for (k, cmd) in [
            ("grid", "grid-client.status"),
            ("shares", "grid-client.shares"),
            ("grid-keys", "grid-client.keys"),
            ("guests", "grid-client.guests"),
            ("teams", "grid-client.teams"),
        ] {
            self.read(k, cmd, if k == "teams" { json!({ "op": "list" }) } else { json!({}) });
        }
    }

    /// Whose wisp this is: the sidebar says it.
    pub fn ask_account(&mut self) {
        self.follow("plugin:wisp.grid-client:account", "grid");
        self.read("grid", "grid-client.status", json!({}));
    }

    /// The grid this wisp runs on, when it's a cloud computer: its page, and whose the computer is.
    #[must_use]
    pub fn on_cloud(&self) -> Option<(&str, &str)> {
        let home = s(self.got("grid"), "home");
        (!home.is_empty()).then(|| (home, whose(&self.here.url, home).unwrap_or("wisp Cloud")))
    }

    /// Your account, from the sidebar's foot: sign in, or go to another one, or out.
    pub fn grid_menu(&mut self, tx: &mut rune::Tx) {
        // a cloud computer is on its grid already: the account and your other computers are on the grid's own page
        if let Some(home) = self.on_cloud().map(|g| g.0.to_owned()) {
            let m =
                PopupMenu::new().item(PopupItem::new("computers", "Your computers")).item(PopupItem::new("page", "Account and sharing"));
            return tx.popup_menu(m, "go-account", move |x: &mut Self, picked, tx| match picked {
                Some("computers") => drop(tx.open_url(&format!("{home}/"))),
                Some("page") => x.go(Page::Settings(Part::Grid)),
                _ => {}
            });
        }
        let v = self.got("grid").clone();
        if v.get("signedIn") != Some(&Value::Bool(true)) {
            self.drawer = false;
            return self.grid_in(tx);
        }
        let all: Vec<Value> = v.get("accounts").and_then(Value::as_array).cloned().unwrap_or_default();
        let mut m = PopupMenu::new();
        for (i, a) in all.iter().enumerate() {
            let on = a.get("current") == Some(&Value::Bool(true));
            m = m.item(PopupItem::new(format!("to-{i}"), format!("{} on {}", s(a, "handle"), host(s(a, "grid")))).checked(on));
        }
        m = m.separator().item(PopupItem::new("add", "Add an account\u{2026}")).item(PopupItem::new("page", "Account and sharing"));
        m = m.separator().item(PopupItem::new("out", "Sign out\u{2026}"));
        tx.popup_menu(m, "go-account", move |x: &mut Self, picked, tx| match picked {
            Some("add") => x.grid_in(tx),
            Some("page") => x.go(Page::Settings(Part::Grid)),
            Some("out") => {
                if let Some(a) = all.iter().find(|a| a.get("current") == Some(&Value::Bool(true))) {
                    x.sign_out(a);
                }
            }
            Some(to) => {
                let a = to.strip_prefix("to-").and_then(|i| i.parse::<usize>().ok()).and_then(|i| all.get(i));
                if let Some(a) = a.filter(|a| a.get("current") != Some(&Value::Bool(true))) {
                    x.act("grid-client.accountSwitch", json!({ "key": s(a, "key") }), &format!("Now {}", s(a, "handle")), &AGAIN);
                }
            }
            None => {}
        });
    }

    fn sign_out(&mut self, a: &Value) {
        let key = s(a, "key").to_owned();
        let note = "Its tasks stay on the grid: sign in again to see them. Its cloud computer leaves this list.";
        self.sure(&format!("Sign out of {} on {}?", s(a, "handle"), host(s(a, "grid"))), note, "Sign out", move |s| {
            s.act("grid-client.accountRemove", json!({ "key": key }), "Signed out", &AGAIN);
        });
    }

    fn grid_in(&mut self, tx: &mut rune::Tx) {
        let sheet = Sheet::new("Sign in to a wisp Grid", "Continue", |s, v| {
            s.act("grid-client.signin", json!({ "grid": v["grid"], "addComputer": v["computer"] }), "", &[]);
        })
        .note("Your tasks go on when this computer sleeps, and you open them from any browser or your phone.")
        .with(field("grid", "Its address", Kind::Line).must().is(HOME))
        .with(field("computer", "Reach this computer through it too", Kind::Switch).on(true));
        self.open_sheet(sheet, tx);
    }

    /// The grid's page is where you say yes; this waits for it.
    pub fn grid_began(&mut self, v: &Value) {
        let id = s(v, "id").to_owned();
        self.visit = Some(s(v, "verifyUrl").to_owned()).filter(|u| !u.is_empty());
        self.card = Some(super::Card::Grid);
        // from the sidebar's foot this is any page, and only Settings hears how the sign-in goes
        self.follow("plugin:wisp.grid-client:cloud", "grid");
        self.read("grid-in", "grid-client.signinStatus", json!({ "id": id }));
    }

    pub fn end_grid(&mut self) {
        self.card = None;
        if !matches!(s(self.got("grid-in"), "state"), "done" | "failed" | "denied" | "expired" | "cancelled") {
            let id = s(self.got("grid-in"), "id").to_owned();
            if !id.is_empty() {
                self.act("grid-client.signinCancel", json!({ "id": id }), "", &[]);
            }
        }
        self.reads.remove("grid-in");
        self.reread(&AGAIN.map(str::to_owned));
    }
}

/// The code to say yes to in the browser.
pub fn waiting(app: &App, l: &Look) -> El {
    let v = app.got("grid-in");
    let state = s(v, "state");
    let mut c = col().w_full().gap(16.0);
    c = match state {
        "done" => c.child(
            row()
                .gap(8.0)
                .center_y()
                .child(ic(&icons::CHECK, 16.0, l.t.fin))
                .child(text(format!("Signed in as {}", s(v, "handle"))).font(theme::strong()).color(l.t.ink)),
        ),
        "failed" | "denied" | "expired" | "cancelled" => {
            c.child(wrong("why", if s(v, "error").is_empty() { "The sign-in didn't finish." } else { s(v, "error") }, l))
        }
        _ => {
            let url = s(v, "verifyUrl").to_owned();
            c.child(words("say", "Say yes on the page that opened. It shows this code:", theme::row(), l.t.ink))
                .child(text(s(v, "userCode").to_owned()).key("code").font(theme::title().mono()).color(l.t.ink).selectable(true))
                .child(
                    row()
                        .gap(8.0)
                        .center_y()
                        .child(note("Waiting for you there", l))
                        .child(act("page", "Open the page again", l).on_press(move |s: &mut App| s.visit = Some(url.clone()))),
                )
        }
    };
    let over = matches!(state, "done" | "failed" | "denied" | "expired" | "cancelled");
    let foot = row()
        .w_full()
        .justify_end()
        .child(button("grid-end", if over { "Done" } else { "Cancel" }, state == "done", l).on_press(App::end_grid));
    super::desk::card("Sign in to wisp Grid", 420.0, c.child(foot), App::end_grid, l)
}

pub fn view(app: &App, l: &Look) -> Vec<El> {
    if let Some(say) = app.unread("grid") {
        return vec![super::desk::unread(app, "grid", &say, l)];
    }
    let v = app.got("grid");
    if v.get("signedIn") != Some(&Value::Bool(true)) {
        return vec![
            words(
                "lede",
                "A wisp of your own on a server. Tasks go on when this computer sleeps, and you open them from any browser or your phone. Run one yourself, use your team's, or a hosted one.",
                theme::body(),
                l.t.mut_,
            )
            .mt(12.0),
            row().mt(16.0).child(button("grid-in", "Sign in", true, l).on_press(|s: &mut App, tx: &mut rune::Tx| s.grid_in(tx))),
        ];
    }
    let accounts: Vec<&Value> = v.get("accounts").and_then(Value::as_array).into_iter().flatten().collect();
    let add = button("grid-add", "Add an account", false, l).on_press(|s: &mut App, tx: &mut rune::Tx| s.grid_in(tx));
    let mut rows: Vec<El> = accounts.iter().map(|a| account(a, l)).collect();
    rows.push(here(v, l));
    let mut out = vec![part("Signed in", vec![add], rows, l).mt(12.0)];
    let teams: Vec<El> = list(app.got("teams"), "teams")
        .into_iter()
        .map(|t| {
            let n = t.get("members").and_then(Value::as_array).map_or(0, Vec::len);
            let says = [s(t, "role").to_owned(), if n > 0 { many(n, "person", "people") } else { String::new() }];
            line(
                s(t, "slug"),
                None,
                s(t, "name"),
                &says.into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", "),
                Vec::new(),
                l,
            )
        })
        .collect();
    if !teams.is_empty() {
        out.push(part("Teams", Vec::new(), teams, l));
    }
    out.push(shares(app, l));
    out.push(keys(app, l));
    out
}

fn list<'a>(v: &'a Value, k: &str) -> Vec<&'a Value> {
    v.as_array().or_else(|| v.get(k).and_then(Value::as_array)).into_iter().flatten().collect()
}

fn host(url: &str) -> &str {
    url.trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/')
}

fn account(a: &Value, l: &Look) -> El {
    let (key, who, at) = (s(a, "key").to_owned(), s(a, "handle").to_owned(), host(s(a, "grid")).to_owned());
    let on = a.get("current") == Some(&Value::Bool(true));
    let mut right = Vec::new();
    if on {
        right.push(row().gap(8.0).center_y().child(el().size(7.0, 7.0).radius(3.5).fill(l.t.fin)).child(note("In use", l)));
    } else {
        let k = key.clone();
        right.push(
            button("use", "Use this one", false, l)
                .on_press(move |s: &mut App| s.act("grid-client.accountSwitch", json!({ "key": k }), "", &AGAIN)),
        );
    }
    let me = a.clone();
    right.push(act("out", "Sign out", l).on_press(move |s: &mut App| s.sign_out(&me)));
    line(s(a, "key"), Some(ic(&icons::CLOUD, 20.0, l.t.mut_)), &who, &at, right, l)
}

fn here(v: &Value, l: &Look) -> El {
    let c = &v["computer"];
    let on = c.get("on") == Some(&Value::Bool(true));
    let url = s(c, "url").to_owned();
    let says = match (on, s(c, "state")) {
        (false, _) => "Off. Turn it on to reach it from anywhere".to_owned(),
        (_, "online" | "on" | "connected") => host(&url).to_owned(),
        (_, "gone") => "Taken off the grid. Turn it off and on to add it again".to_owned(),
        (_, "connecting") => "Connecting".to_owned(),
        _ if !s(c, "error").is_empty() => s(c, "error").to_owned(),
        _ => "Trying again".to_owned(),
    };
    let mut right = Vec::new();
    if on && !url.is_empty() {
        right.push(
            first_act("copy", "Copy its address", 2, &says, l)
                .on_press(move |s: &mut App, tx: &mut rune::Tx| s.copied(url.clone(), "its address", tx)),
        );
    }
    right.push(switch("grid-here", "This computer on the grid", on, l).on_press(move |s: &mut App| {
        s.act("grid-client.computer", json!({ "on": !on }), if on { "Off the grid" } else { "On its way" }, &AGAIN);
    }));
    line("here", Some(ic(&icons::PC, 20.0, l.t.mut_)), "This computer", &says, right, l)
}

fn shares(app: &App, l: &Look) -> El {
    let live =
        |x: &Value| x.get("revoked") != Some(&Value::Bool(true)) && x.get("expiresAt").and_then(Value::as_i64).is_none_or(|t| t > now_ms());
    let mut all = list(app.got("shares"), "shares");
    all.sort_by_key(|x| (!live(x), std::cmp::Reverse(x.get("updatedAt").and_then(Value::as_i64))));
    let mut rows: Vec<El> = Vec::new();
    for x in all {
        let id = s(x, "id").to_owned();
        let kind = match s(x, "kind") {
            "task" => "Task",
            "setup" => "Setup",
            "app" => "App",
            "plugin" => "Plugin",
            "report" => "Report",
            _ => "Something you kept",
        };
        let who = match x.pointer("/access/kind").and_then(Value::as_str) {
            Some("password") => "with a password".to_owned(),
            Some("people") => {
                format!("for {}", many(x.pointer("/access/people").and_then(Value::as_array).map_or(0, Vec::len), "person", "people"))
            }
            Some("team" | "teams") => "for your team".to_owned(),
            _ => "for anyone with the link".to_owned(),
        };
        let n = usize::try_from(x.get("views").and_then(Value::as_u64).unwrap_or(0)).unwrap_or(0);
        let on = live(x);
        let says = if on { format!("{kind}, {who}, {}", many(n, "view", "views")) } else { format!("{kind}. Its link no longer opens") };
        let mut right = Vec::new();
        if on {
            let (a, b, me, title) = (s(x, "url").to_owned(), s(x, "url").to_owned(), id.clone(), s(x, "title").to_owned());
            right.push(
                first_act("copy", "Copy link", 3, &says, l)
                    .on_press(move |s: &mut App, tx: &mut rune::Tx| s.copied(a.clone(), "the link", tx)),
            );
            right.push(act("open", "Open", l).on_press(move |s: &mut App| s.visit = Some(b.clone())));
            right.push(icon_button("stop", &icons::X, "Stop sharing", l).on_press(move |s: &mut App| {
                let me = me.clone();
                s.sure(&format!("Stop sharing {title}?"), "Its link stops opening for everyone.", "Stop sharing", move |s| {
                    s.act("grid-client.revoke", json!({ "id": me }), "Stopped", &["shares"]);
                });
            }));
        }
        rows.push(line(&id, None, s(x, "title"), &says, right, l));
    }
    if rows.is_empty() {
        rows.push(super::desk::unread(
            app,
            "shares",
            &app.unread("shares").unwrap_or_else(|| "Nothing. Share a task or something you kept, and it's here.".to_owned()),
            l,
        ));
    }
    part("Shared by you", Vec::new(), rows, l)
}

fn keys(app: &App, l: &Look) -> El {
    let make = button("grid-key", "Make one", false, l).on_press(|s: &mut App, tx: &mut rune::Tx| {
        let sheet = Sheet::new("A key for a script", "Make it", |s, v| s.act("grid-client.keysCreate", v, "", &["grid-keys"]))
            .note("It lets a script do what you can do in your cloud wisp. Make one per script, so you can stop one alone.")
            .with(field("name", "What it's for", Kind::Line).must().hint("nightly report"));
        s.open_sheet(sheet, tx);
    });
    let mut rows = Vec::new();
    for x in list(app.got("grid-keys"), "keys") {
        let (id, name) = (s(x, "id").to_owned(), s(x, "name").to_owned());
        let used =
            x.get("lastUsedAt").and_then(Value::as_i64).map_or_else(|| "never used".to_owned(), |t| format!("used {}", super::ago(t)));
        let ask = name.clone();
        rows.push(line(
            &id.clone(),
            None,
            &name,
            &format!("{}, {used}", s(x, "hint")),
            vec![icon_button("off", &icons::X, "Take it back", l).on_press(move |s: &mut App| {
                let id = id.clone();
                s.sure(&format!("Take back {ask}?"), "What uses it stops working at once.", "Take back", move |s| {
                    s.act("grid-client.keysRevoke", json!({ "id": id }), "Taken back", &["grid-keys"]);
                });
            })],
            l,
        ));
    }
    if rows.is_empty() {
        rows.push(super::desk::unread(app, "grid-keys", &app.unread("grid-keys").unwrap_or_else(|| "None yet.".to_owned()), l));
    }
    part("Keys for scripts", vec![make], rows, l)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::link::{Link, News};
    use crate::state::{App, Page};

    /// An account signed in to from the sidebar's foot, on a page that isn't Settings: the dialog said "Waiting for you
    /// there" until it was closed.
    #[test]
    fn a_grid_sign_in_hears_its_end_on_any_page() {
        let mut a = App::with(Link::offline());
        a.grid_began(&json!({ "id": "f1", "state": "waiting" }));
        a.read_came("grid-in", Ok(json!({ "id": "f1", "state": "waiting" })));
        assert!(!a.reads["grid-in"].busy);
        a.hear(vec![News::Snapshot("plugin:wisp.grid-client:cloud".to_owned(), Vec::new())]);
        assert!(a.reads["grid-in"].busy, "how it goes is asked again");
    }

    #[test]
    fn whose_wisp_it_is_is_heard_after_a_page_change() {
        let mut a = App::with(Link::offline());
        a.ask_account();
        a.read_came("grid", Ok(json!({ "signedIn": false })));
        a.go(Page::Crew);
        a.hear(vec![News::Snapshot("plugin:wisp.grid-client:account".to_owned(), Vec::new())]);
        assert!(a.reads["grid"].busy);
    }

    #[test]
    fn a_cloud_computer_says_whose_it_is() {
        assert_eq!(super::whose("https://ada.grid.example/", "https://grid.example"), Some("ada"));
        assert_eq!(super::whose("http://ada.wisp.localhost:4960", "http://wisp.localhost:4960"), Some("ada"));
        assert_eq!(super::whose("https://grid.example", "https://grid.example"), None);
        assert_eq!(super::whose("http://127.0.0.1:4897", "https://grid.example"), None);
    }
}
