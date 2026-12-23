//! A phone's computers over SSH: the phone's own side holds the tunnel (Apple's swift-nio-ssh, sshj on Android) and
//! starts wisp there; this says which computer, asks for a password when the phone's key isn't let in yet, and shows
//! the wisp at the tunnel's end.

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::desk::{Kind, Sheet, field};
use crate::here::Stage;
use crate::native;
use crate::net;
use crate::state::App;

/// Why one can't be opened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Why {
    /// the phone's key isn't let in: its password, once
    Password,
    Wrong,
    /// its key isn't the one this phone knows: the new one
    Key(String),
    /// in words
    Else(String),
}

/// The computer being opened, or that couldn't be.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Way {
    pub id: String,
    /// what it's at: "Starting wisp there"
    pub step: &'static str,
    pub why: Option<Why>,
}

/// The phone's words for a refused connect, as its Swift and Java say them.
#[must_use]
pub fn why(said: &str) -> Why {
    let m = said.strip_prefix("@@wisp fail ").and_then(|x| x.split_once(' ')).map_or(said, |x| x.1);
    for p in
        ["This computer\u{2019}s key changed: it is now ", "This computer\u{2019}s key isn\u{2019}t the one its QR code showed: it is now "]
    {
        if let Some(fp) = m.strip_prefix(p).and_then(|x| x.strip_suffix('.')) {
            return Why::Key(fp.to_owned());
        }
    }
    if m.starts_with("Authentication failed:") {
        return if m.contains("and the password") { Why::Wrong } else { Why::Password };
    }
    Why::Else(
        if m.starts_with("Couldn\u{2019}t resolve ") {
            "This phone can't find that address."
        } else if m.starts_with("Connection refused by ") {
            "It refused the connection. Is Remote Login (SSH) on there?"
        } else if m.starts_with("Timed out reaching ") || m.ends_with(" is unreachable from this phone.") {
            "It can't be reached from this phone. Are they on the same network?"
        } else {
            m
        }
        .to_owned(),
    )
}

/// `you@studio.local` or `you@studio.local:2222`, as it's kept.
pub fn typed(name: &str, address: &str) -> Result<Value, &'static str> {
    let a = address.trim();
    let Some((user, host)) = a.rsplit_once('@').filter(|(u, h)| !u.is_empty() && !h.is_empty()) else {
        return Err("Say who you are there too: you@studio.local");
    };
    let (host, port) = match host.rsplit_once(':') {
        Some((h, p)) if !h.contains(':') || h.ends_with(']') => {
            (h, p.parse::<u16>().ok().filter(|p| *p > 0).ok_or("That port isn't a number up to 65535.")?)
        }
        _ => (host, 22),
    };
    if a.contains(char::is_whitespace) || host.is_empty() {
        return Err("That isn't an address. Try you@studio.local");
    }
    let name = Some(name.trim()).filter(|n| !n.is_empty()).unwrap_or(host);
    let mut c = json!({ "kind": "ssh", "name": name, "target": if port == 22 { format!("{user}@{host}") } else { format!("{user}@{host}:{port}") } });
    if port != 22 {
        c["sshPort"] = port.into();
    }
    Ok(c)
}

/// The code a computer shows for SSH: `wisp+ssh://you@host:port?fp=SHA256:…&name=Studio`. One without its key's print
/// isn't taken.
#[must_use]
pub fn scanned(text: &str) -> Option<Value> {
    let (at, q) = text.trim().strip_prefix("wisp+ssh://")?.split_once('?')?;
    let get = |k: &str| q.split('&').find_map(|p| p.strip_prefix(k)).map(plain);
    let fp = get("fp=")?;
    let good =
        fp.strip_prefix("SHA256:").is_some_and(|x| x.len() == 43 && x.bytes().all(|b| b.is_ascii_alphanumeric() || b"+/".contains(&b)));
    let mut c = typed(&get("name=").unwrap_or_default(), &plain(at.trim_end_matches('/'))).ok().filter(|_| good)?;
    c["fingerprint"] = fp.into();
    Some(c)
}

/// Percent signs undone; a plus stays a plus.
fn plain(x: &str) -> String {
    let b = x.as_bytes();
    let (mut out, mut i) = (Vec::with_capacity(b.len()), 0);
    while i < b.len() {
        let two = (b[i] == b'%').then(|| x.get(i + 1..i + 3)).flatten().and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(two.unwrap_or(b[i]));
        i += if two.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[must_use]
pub fn is(c: &Value) -> bool {
    s(c, "kind") == "ssh"
}

/// The step a line of the tunnel means.
fn step(line: &str) -> &'static str {
    let w = line.strip_prefix("@@wisp ").unwrap_or(line);
    let w = w.strip_prefix("step ").unwrap_or(w);
    match w.split(' ').next().unwrap_or_default() {
        "node" | "node-install" | "install" | "download" => "Putting wisp there",
        "start" | "starting" | "wisp" | "ready" => "Starting wisp there",
        _ => "Signing in there",
    }
}

impl App {
    /// Opens one over SSH; `password` only when it was just typed: it's never kept.
    pub fn tunnel_open(&mut self, c: &Value, password: &str) {
        let id = s(c, "id").to_owned();
        self.pocket.way = Some(Way { id: id.clone(), step: "Finding it", why: None });
        // the iPhone keeps SSH off until it's used
        if cfg!(target_os = "ios") {
            native::tell("setSshEnabled", &json!({ "on": true }));
        }
        let mut a = json!({ "id": id });
        if !password.is_empty() {
            a["password"] = password.into();
        }
        self.phone("connect", &a, move |me, r| {
            // another was opened meanwhile
            if me.pocket.way.as_ref().is_none_or(|w| w.id != id) || me.pocket.on != id {
                return;
            }
            match r {
                Ok(v) => {
                    me.pocket.way = None;
                    let url = format!("http://127.0.0.1:{}", v.get("port").and_then(Value::as_u64).unwrap_or(0));
                    net::trust(&url, Some(s(&v, "token").to_owned()).filter(|t| !t.is_empty()));
                    // the same way in as before: the page stays, and its line comes back by itself
                    if me.here.url != url {
                        me.connect(&url);
                    }
                    me.link.try_now();
                    me.look_here();
                }
                Err(e) => {
                    if let Some(w) = &mut me.pocket.way {
                        w.why = Some(why(&e));
                    }
                    me.here.stage = Stage::Gone(String::new());
                }
            }
        });
    }

    /// The tunnel moved on, or fell. It comes back by itself; its port may be another one then.
    pub fn tunnel_said(&mut self, id: &str, state: &str, line: &str) {
        if self.pocket.on != id {
            return;
        }
        match &mut self.pocket.way {
            Some(w) if w.id == id => w.step = step(line),
            None if state == "ready" => {
                let c = self.pocket.current().cloned();
                if let Some(c) = c.filter(|_| self.conn != wisp_sync::client::State::Live) {
                    self.tunnel_open(&c, "");
                }
            }
            _ => {}
        }
    }

    /// Asks where it is, keeps it and opens it.
    pub fn tunnel_add(&mut self, tx: &mut rune::Tx) {
        let sheet = Sheet::new("A computer over SSH", "Connect", |a: &mut Self, v| match typed(s(&v, "name"), s(&v, "at")) {
            Ok(c) => {
                a.done_sheet();
                a.tunnel_keep(c, s(&v, "word"));
            }
            Err(why) => a.sheet_says(why.to_owned()),
        })
        .note("wisp starts there by itself. Your password is used once, to let this phone's key in, and isn't kept.")
        .with(field("at", "Its address", Kind::Address).hint("you@studio.local").must())
        .with(field("word", "Your password there", Kind::Secret))
        .with(field("name", "What to call it", Kind::Line).hint("Studio"));
        self.open_sheet(sheet, tx);
    }

    /// Keeps a computer over SSH (typed or scanned) and opens it. The same address is the same computer.
    pub fn tunnel_keep(&mut self, mut c: Value, password: &str) {
        let had = self.pocket.list.iter().find(|x| is(x) && s(x, "target") == s(&c, "target")).map(|x| s(x, "id").to_owned());
        c["id"] = had.unwrap_or_else(|| format!("ssh-{:x}", crate::state::now_ms())).into();
        if let Err(e) = native::ask("saveComputer", &json!({ "computer": c })) {
            return self.say(e);
        }
        self.pocket.again();
        self.pocket.open = false;
        s(&c, "id").clone_into(&mut self.pocket.on);
        self.pocket.keep();
        self.connect("");
        self.tunnel_open(&c, password);
    }

    pub fn tunnel_password(&mut self, c: &Value, tx: &mut rune::Tx) {
        let c = c.clone();
        let title = format!("Your password on {}", s(&c, "name"));
        let sheet = Sheet::new(&title, "Connect", move |a: &mut Self, v| {
            a.done_sheet();
            a.tunnel_open(&c, s(&v, "word"));
        })
        .note("It's used once, to let this phone's key in, and isn't kept.")
        .with(field("word", "Password", Kind::Secret).must());
        self.open_sheet(sheet, tx);
    }

    /// This phone's key, for someone who'd rather add it there than give a password.
    pub fn tunnel_key(&mut self) {
        self.phone("publicKey", &json!({ "id": self.pocket.on }), |a, r| match r {
            Ok(v) => {
                a.clip = Some(s(&v, "publicKey").to_owned());
                a.say("Copied. Add it to ~/.ssh/authorized_keys there, then try again.".to_owned());
            }
            Err(e) => a.say(e),
        });
    }

    /// The person looked at the new key and trusts it.
    pub fn tunnel_trust(&mut self, c: &Value, print: &str) {
        let c = c.clone();
        self.phone("trustHostKey", &json!({ "id": s(&c, "id"), "fingerprint": print }), move |a, r| match r {
            Ok(_) => a.tunnel_open(&c, ""),
            Err(e) => a.say(e),
        });
    }

    pub fn tunnel_forget(&mut self, id: &str) {
        crate::pocket::Pocket::forget(id);
        self.pocket.list.retain(|c| s(c, "id") != id);
        self.pocket.keep();
        self.left();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_says_what_to_do_about_it() {
        assert_eq!(why("Authentication failed: ada@x refused this phone\u{2019}s key."), Why::Password);
        assert_eq!(why("@@wisp fail ssh Authentication failed: ada@x refused this phone\u{2019}s key and the password."), Why::Wrong);
        assert_eq!(why("This computer\u{2019}s key changed: it is now SHA256:abc."), Why::Key("SHA256:abc".to_owned()));
        assert!(matches!(why("Connection refused by x:22"), Why::Else(w) if w.contains("Remote Login")));
        assert_eq!(why("Something new"), Why::Else("Something new".to_owned()));
    }

    #[test]
    fn an_address_says_who_and_where() {
        assert_eq!(typed("", "ada@studio.local"), Ok(json!({ "kind": "ssh", "name": "studio.local", "target": "ada@studio.local" })));
        assert_eq!(typed("Studio", " ada@studio:2222 ").unwrap_or_default()["target"], "ada@studio:2222");
        assert_eq!(typed("", "ada@[fe80::1]:22").unwrap_or_default()["target"], "ada@[fe80::1]");
        for bad in ["", "studio", "@x", "ada@", "ada@x:0", "ada@x:99999", "a da@x"] {
            assert!(typed("", bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_scanned_computer_brings_its_key_s_print() {
        let fp = "SHA256:abcdefghijklmnopqrstuvwxyz0123456789ABCDE+/";
        let c = scanned(&format!("wisp+ssh://ada@studio.local:2222?fp={fp}&name=Ada%27s%20Studio")).unwrap_or_default();
        assert_eq!((s(&c, "name"), s(&c, "target"), s(&c, "fingerprint")), ("Ada's Studio", "ada@studio.local:2222", fp));
        assert_eq!(scanned("wisp+ssh://ada@studio.local?name=x"), None);
        assert_eq!(scanned("wisp+ssh://ada@studio.local?fp=SHA256:short"), None);
    }
}
