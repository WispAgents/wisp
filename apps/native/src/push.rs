//! A phone's notes. It posts them itself while the app is there to hear (`notice.rs`); with the app closed the iPhone
//! gets them through the grid's relay (ADR-0180), which only passes on what the computer sealed to this phone's own key.
//! Android has its service instead, which keeps the app going while a task is still to be heard from (ADR-0178).

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::link::{For, Then};
use crate::native;
use crate::net::{self, Ask, Full};
use crate::notice::asking;
use crate::state::App;

/// What a phone keeps of its pairings: `{grid, handle, apns, publicKey, paired: {computer: id}}`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Push {
    grid: String,
    handle: String,
    token: String,
    key: String,
    paired: std::collections::BTreeMap<String, String>,
}

impl Push {
    fn load() -> Self {
        let v: Value = crate::sys::kept("push", file()).and_then(|b| serde_json::from_str(&b).ok()).unwrap_or_default();
        let of = |k: &str| s(&v, k).to_owned();
        let paired = v.get("paired").and_then(Value::as_object).into_iter().flatten();
        let paired = paired.filter_map(|(k, x)| Some((k.clone(), x.as_str()?.to_owned()))).collect();
        Self { grid: of("grid"), handle: of("handle"), token: of("apns"), key: of("publicKey"), paired }
    }

    fn keep(&self) {
        let v = json!({ "grid": self.grid, "handle": self.handle, "apns": self.token, "publicKey": self.key, "paired": self.paired });
        crate::sys::keep("push", file(), &v.to_string());
    }

    /// The relay already has this very phone: nothing to say to it again.
    fn has(&self, grid: &str, token: &str, key: &str) -> bool {
        !self.handle.is_empty() && self.grid == grid && self.token == token && self.key == key
    }

    /// What the relay answered. A new handle or key and every computer pairs again: the old pairing seals to a key this
    /// phone no longer has.
    fn took(self, grid: &str, handle: &str, token: &str, key: &str) -> Self {
        let same = self.grid == grid && self.handle == handle && self.key == key;
        let paired = if same { self.paired } else { std::collections::BTreeMap::new() };
        Self { grid: grid.into(), handle: handle.into(), token: token.into(), key: key.into(), paired }
    }
}

fn file() -> Option<std::path::PathBuf> {
    crate::here::kept_in().map(|f| f.with_file_name("push.json"))
}

/// What the phone holds the app with while tasks are still to be heard from: its note's two lines.
fn held(n: usize, on: &str) -> (String, &'static str) {
    if n == 0 {
        return (String::new(), "");
    }
    let what = if n == 1 { "1 task".to_owned() } else { format!("{n} tasks") };
    (
        format!("Watching {what} on {on}"),
        if n == 1 { "You hear when it finishes or needs you" } else { "You hear when one finishes or needs you" },
    )
}

impl App {
    /// The first task started on this phone asks for notes, once: a no stays a no.
    pub fn ask_notes(&mut self) {
        if !native::here() || crate::sys::kept("asked-notes", file().map(|f| f.with_file_name("asked-notes"))).is_some() {
            return;
        }
        crate::sys::keep("asked-notes", file().map(|f| f.with_file_name("asked-notes")), "1");
        self.phone("requestPermissions", &json!({}), |a, r| {
            if r.is_ok_and(|v| s(&v, "display") == "granted") {
                if !a.notify {
                    a.link.cmd("settings.set", json!({ "key": "settings.notify", "value": "on" }), For::Other);
                }
                a.pair_push();
            }
        });
    }

    /// Has the computer this phone is on tell it when a task needs you, app open or not. Again each time it's reached:
    /// one that dropped the phone gets it back.
    pub fn pair_push(&mut self) {
        let on = self.pocket.on.clone();
        if !native::here() || !cfg!(target_os = "ios") || !self.notify || on.is_empty() || self.pocket.paired_now.contains(&on) {
            return;
        }
        self.phone("pushToken", &json!({}), move |a, r| {
            // not allowed yet, or refused: nothing registers and nothing is said
            let Ok(v) = r else { return };
            let (token, key) = (s(&v, "token").to_owned(), s(&v, "publicKey").to_owned());
            if token.is_empty() || key.is_empty() {
                return;
            }
            // the relay only takes a phone's own sign-in
            let account = a.pocket.accounts.iter().find_map(|x| Some((s(x, "grid").to_owned(), crate::sealed::get(s(x, "key"))?)));
            let Some((grid, auth)) = account else { return };
            let had = Push::load();
            if had.has(&grid, &token, &key) {
                return a.pair_with(&had, on);
            }
            let mut ask = json!({ "platform": "ios", "token": token });
            if had.grid == grid && !had.handle.is_empty() {
                ask["handle"] = had.handle.clone().into();
            }
            let hand = a.pocket_hand();
            net::ask(
                Ask::json(format!("{grid}/api/push/register"), &ask).with("authorization", format!("Bearer {auth}")).within(20),
                move |r| {
                    let handle =
                        r.filter(Full::fine).as_ref().and_then(Full::json).map_or_else(String::new, |b| s(&b, "handle").to_owned());
                    if handle.is_empty() {
                        return;
                    }
                    hand(Box::new(move |a: &mut App| {
                        let now = had.took(&grid, &handle, &token, &key);
                        now.keep();
                        a.pair_with(&now, on);
                    }));
                },
            );
        });
    }

    fn pair_with(&mut self, p: &Push, on: String) {
        // another computer is shown by now: that one pairs when it's reached
        if self.pocket.on != on {
            return;
        }
        let args = json!({ "handle": p.handle, "publicKey": p.key, "platform": "ios", "device": "iPhone", "relay": p.grid });
        self.link.cmd(
            "push.pair",
            args,
            For::Then(Then::new(move |a: &mut App, r| {
                // an older wisp without it tells this phone nothing with the app closed
                let Ok(v) = r else { return };
                let mut p = Push::load();
                p.paired.insert(on.clone(), s(&v, "id").to_owned());
                p.keep();
                a.pocket.paired_now.insert(on);
            })),
        );
    }

    /// Notes were turned off: this computer forgets the phone.
    pub fn unpair_push(&mut self) {
        if !native::here() {
            return;
        }
        let on = self.pocket.on.clone();
        self.pocket.paired_now.remove(&on);
        let Some(id) = Push::load().paired.get(&on).cloned() else { return };
        self.link.cmd(
            "push.unpair",
            json!({ "id": id }),
            For::Then(Then::new(move |_: &mut App, r| {
                if r.is_ok() {
                    let mut p = Push::load();
                    p.paired.remove(&on);
                    p.keep();
                }
            })),
        );
    }

    /// Tells the phone how many tasks are still to be heard from, when that changed.
    pub fn hold_phone(&mut self) {
        if !native::here() {
            return;
        }
        let n = if self.notify { self.tasks.rows.values().filter(|t| s(t, "state") == "running" || asking(t)).count() } else { 0 };
        let (title, text) = held(n, &self.home_name());
        if title != self.pocket.held {
            native::tell("watchTasks", &json!({ "title": title, "text": text }));
            self.pocket.held = title;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_key_pairs_every_computer_again_and_a_new_token_none() {
        let p = Push::default().took("g", "h", "t", "k");
        let p = Push { paired: [("mac".to_owned(), "1".to_owned())].into(), ..p };
        assert!(p.has("g", "t", "k") && !p.has("g", "t2", "k") && !p.has("g2", "t", "k"));
        assert_eq!(p.clone().took("g", "h", "t2", "k").paired.len(), 1);
        assert!(p.clone().took("g", "h", "t", "k2").paired.is_empty());
        assert!(p.took("g", "h2", "t", "k").paired.is_empty());
        assert!(!Push::default().has("", "", ""), "one that never registered has nothing");
    }

    #[test]
    fn the_phone_says_what_it_waits_for() {
        assert_eq!(held(0, "Studio").0, "");
        assert_eq!(held(1, "Studio").0, "Watching 1 task on Studio");
        assert_eq!(held(3, "Studio").0, "Watching 3 tasks on Studio");
    }
}
