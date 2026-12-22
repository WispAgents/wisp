//! The coding agents on this computer: their accounts, sign-in, keys, and updates.

use rune::{PopupItem, PopupMenu, Tx};
use serde_json::{Value, json};
use wisp_view::model::s;

use crate::desk::{Kind, Sheet, field};
use crate::state::App;

const AGAIN: [&str; 2] = ["accounts", "agents"];

/// The sign-in under way: its agent and account.
pub type Login = (String, String);

/// An account as the commands take it: the first one has no name.
#[must_use]
pub fn bare(id: &str) -> &str {
    if id == "default" { "" } else { id }
}

fn args(agent: &str, account: &str) -> Value {
    if account.is_empty() { json!({ "agent": agent }) } else { json!({ "agent": agent, "account": account }) }
}

impl App {
    /// An agent as the wisp found it, installed or not.
    pub fn agent_here(&self, id: &str) -> &Value {
        self.got("agents").as_array().and_then(|l| l.iter().find(|a| s(a, "id") == id)).unwrap_or(&Value::Null)
    }

    pub fn ask_agents(&mut self) {
        self.read("agents", "runtime.agents", json!({}));
        self.read("accounts", "accounts.harnesses", Value::Null);
        self.read("tools", "git.tools", Value::Null);
    }

    /// The wisp whose agent signs in.
    #[must_use]
    pub fn login_link(&self) -> &crate::link::Link {
        self.far.get(&self.login_on).map_or(&self.link, |f| &f.link)
    }

    /// An agent on another computer signs in there.
    pub fn sign_in_on(&mut self, machine: &str, agent: &str) {
        machine.clone_into(&mut self.login_on);
        self.login_link().watch("plugin:wisp.accounts:harnesses".to_owned(), true);
        self.begin_login(agent, "");
    }

    pub fn sign_in(&mut self, agent: &str, account: &str) {
        self.login_on.clear();
        self.begin_login(agent, account);
    }

    fn begin_login(&mut self, agent: &str, account: &str) {
        self.login = Some((agent.to_owned(), account.to_owned()));
        self.follow("plugin:wisp.accounts:harnesses", "login");
        self.reads.remove("login");
        self.act("accounts.login.start", args(agent, account), "", &[]);
    }

    /// The sign-in answered: from now on its own page says where it is.
    pub fn login_began(&mut self) {
        if let Some((a, c)) = self.login.clone() {
            self.read("login", "accounts.login", args(&a, &c));
        }
    }

    pub fn end_login(&mut self) {
        let Some((a, c)) = self.login.take() else { return };
        if !matches!(s(self.got("login"), "state"), "done" | "failed" | "cancelled") {
            self.act("accounts.login.cancel", args(&a, &c), "", &[]);
        }
        self.reread(&AGAIN.map(str::to_owned));
        self.link.cmd("runtime.agents", json!({}), crate::link::For::Agents);
    }

    /// The code the page gave, taken back to the agent.
    pub fn send_code(&mut self) {
        let Some((a, c)) = self.login.clone() else { return };
        let code = self.typing.remove("login-code").map_or_default(|e| e.text.trim().to_owned());
        if code.is_empty() {
            return;
        }
        let mut x = args(&a, &c);
        x["code"] = json!(code);
        self.act("accounts.login.input", x, "", &["login"]);
    }

    pub fn install_agent(&mut self, id: &str, name: &str) {
        self.say(format!("Installing {name}"));
        self.act("accounts.install", json!({ "agent": id }), &format!("{name} is installed"), &AGAIN);
    }

    pub fn update_agents(&mut self, all: &[String]) {
        self.say(format!("Updating {} agents", all.len()));
        for id in all {
            let name = self.named(id, "").0;
            self.act("accounts.upgrade", json!({ "agent": id }), &format!("{name} is up to date"), &AGAIN);
        }
    }

    pub fn agent_menu(&mut self, id: &str, name: &str, at: &str, tx: &mut Tx) {
        let (me, name) = (id.to_owned(), name.to_owned());
        let several = self.got("accounts").as_array().is_some_and(|l| l.iter().any(|a| s(a, "agent") == id));
        let mut m = PopupMenu::new().item(PopupItem::new("update", "Update it"));
        if several {
            m = m.item(PopupItem::new("add", "Add another account\u{2026}"));
        }
        m = m.item(PopupItem::new("keys", "API keys\u{2026}"));
        if several {
            m = m.separator().item(PopupItem::new("in", "Sign in again")).item(PopupItem::new("out", "Sign out\u{2026}").destructive(true));
        }
        tx.popup_menu(m, at, move |s: &mut Self, picked, tx| match picked {
            Some("update") => {
                s.say(format!("Updating {name}"));
                s.act("accounts.upgrade", json!({ "agent": me }), &format!("{name} is up to date"), &AGAIN);
            }
            Some("add") => s.add_account(&me, &name, tx),
            Some("keys") => {
                s.keys_of = Some((me.clone(), name.clone()));
                s.read("keys", "accounts.keys", json!({ "agent": me }));
            }
            Some("in") => s.sign_in(&me, ""),
            Some("out") => s.ask_sign_out(&me, "", &name),
            _ => {}
        });
    }

    fn ask_sign_out(&mut self, agent: &str, account: &str, name: &str) {
        let (a, c) = (agent.to_owned(), account.to_owned());
        self.sure(&format!("Sign out of {name}?"), "Tasks can't run on it until you sign in again.", "Sign out", move |s| {
            s.act("accounts.logout", args(&a, &c), "Signed out", &AGAIN);
        });
    }

    fn add_account(&mut self, agent: &str, name: &str, tx: &mut Tx) {
        let me = agent.to_owned();
        let sheet = Sheet::new(&format!("Another {name} account"), "Add and sign in", move |s, v| {
            let label = self::s(&v, "label").to_owned();
            let id: String = label
                .to_lowercase()
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
                .collect::<String>()
                .trim_matches('-')
                .to_owned();
            let id = if id.is_empty() { "second".to_owned() } else { id };
            s.adding = Some((me.clone(), id.clone()));
            s.act("accounts.add", json!({ "agent": me, "id": id, "label": label, "kind": v["kind"] }), "", &AGAIN);
        })
        .note("Its own sign-in, plan and limits. Tasks use the first account, and move on to the next at its limit.")
        .with(field("label", "Name", Kind::Line).hint("Work").must())
        .with(field("kind", "What it's for", Kind::Pick(kinds())).is("work"));
        self.open_sheet(sheet, tx);
    }

    pub fn account_menu(&mut self, agent: &str, a: &Value, at: &str, tx: &mut Tx) {
        let (me, id, label) = (agent.to_owned(), bare(s(a, "id")).to_owned(), s(a, "label").to_owned());
        let kind = s(a, "kind").to_owned();
        let mut m = PopupMenu::new().item(PopupItem::new("edit", "Edit\u{2026}"));
        if a.get("default") != Some(&Value::Bool(true)) {
            m = m.item(PopupItem::new("up", "Use it before the one above"));
        }
        m = m.item(PopupItem::new("in", "Sign in again")).separator().item(PopupItem::new("out", "Sign out\u{2026}").destructive(true));
        if !id.is_empty() {
            m = m.item(PopupItem::new("remove", "Remove\u{2026}").destructive(true));
        }
        tx.popup_menu(m, at, move |s: &mut Self, picked, tx| {
            let with = |k: &str, v: Value| {
                let mut x = args(&me, &id);
                x[k] = v;
                x
            };
            match picked {
                Some("up") => s.act("accounts.update", with("move", json!("up")), "Moved up", &AGAIN),
                Some("in") => s.sign_in(&me, &id),
                Some("out") => s.ask_sign_out(&me, &id, &label),
                Some("edit") => {
                    let (me, id) = (me.clone(), id.clone());
                    let sheet = Sheet::new("Edit account", "Save", move |s, v| {
                        let mut x = args(&me, &id);
                        (x["label"], x["kind"]) = (v["label"].clone(), v["kind"].clone());
                        s.act("accounts.update", x, "Saved", &AGAIN);
                    })
                    .with(field("label", "Name", Kind::Line).is(&label).must())
                    .with(field("kind", "What it's for", Kind::Pick(kinds())).is(&kind));
                    s.open_sheet(sheet, tx);
                }
                Some("remove") => {
                    let x = args(&me, &id);
                    s.sure(&format!("Remove {label}?"), "wisp signs it out and forgets it.", "Remove", move |s| {
                        s.act("accounts.remove", x.clone(), "Removed", &AGAIN);
                    });
                }
                _ => {}
            }
        });
    }

    pub fn set_key(&mut self, agent: &str, provider: &str, name: &str, tx: &mut Tx) {
        let (a, p) = (agent.to_owned(), provider.to_owned());
        self.keys_of = None;
        let sheet = Sheet::new(&format!("{name} key"), "Save", move |s, v| {
            s.act("accounts.keys.set", json!({ "agent": a, "provider": p, "key": v["key"] }), "Key saved", &AGAIN);
        })
        .note("It goes in the agent's own file, never in wisp's database.")
        .with(field("key", "Key", Kind::Secret).must());
        self.open_sheet(sheet, tx);
    }
}

fn kinds() -> Vec<(String, String)> {
    [("personal", "Personal"), ("work", "Work")].map(|x| (x.0.to_owned(), x.1.to_owned())).to_vec()
}
