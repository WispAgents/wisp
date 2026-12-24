//! Settings, Connectors: the tools your agents can use, and the secrets they and their settings read by name.

use rune::{El, PopupItem, PopupMenu, col, el, row};
use serde_json::{Map, Value, json};
use wisp_view::model::s;

use super::desk::{act, line, part, quiet};
use super::parts::note;
use super::trees::many;
use super::{Look, button, ic, icon_button};
use crate::desk::{Kind, Sheet, field};
use crate::icons;
use crate::state::App;

const AGAIN: [&str; 1] = ["connectors"];
const SECRETS: [&str; 2] = ["secrets", "vaults"];

/// Ones many people start from: their name, what they give, and where they are.
const START: [(&str, &str, &str); 6] = [
    ("linear", "Issues and projects", "https://mcp.linear.app/mcp"),
    ("notion", "Pages and databases", "https://mcp.notion.com/mcp"),
    ("sentry", "Errors and traces", "https://mcp.sentry.dev/mcp"),
    ("github", "Issues, code and pull requests", "https://api.githubcopilot.com/mcp/"),
    ("figma", "Designs", "https://mcp.figma.com/mcp"),
    ("context7", "Up-to-date library docs", "https://mcp.context7.com/mcp"),
];

fn with_id(id: &str, mut body: Value) -> Value {
    body["id"] = json!(id);
    body
}

/// "KEY=value" lines as a map. A line without `=` is an error's words.
pub fn pairs(list: &Value) -> Result<Value, String> {
    let mut m = Map::new();
    for l in list.as_array().into_iter().flatten().filter_map(Value::as_str) {
        let (k, v) =
            l.split_once('=').or_else(|| l.split_once(": ")).ok_or_else(|| format!("{l} needs a = between its name and its value"))?;
        m.insert(k.trim().to_owned(), json!(v.trim()));
    }
    Ok(Value::Object(m))
}

/// A command line as its program and arguments; quotes keep words together.
pub fn split(line: &str) -> Vec<String> {
    let (mut out, mut now, mut q, mut any) = (Vec::new(), String::new(), None, false);
    for c in line.chars() {
        match (q, c) {
            (Some(a), b) if a == b => q = None,
            (None, '"' | '\'') => {
                q = Some(c);
                any = true;
            }
            (None, ' ' | '\t') => {
                if any || !now.is_empty() {
                    out.push(std::mem::take(&mut now));
                    any = false;
                }
            }
            _ => now.push(c),
        }
    }
    if any || !now.is_empty() {
        out.push(now);
    }
    out
}

impl App {
    pub fn ask_connectors(&mut self) {
        self.follow("plugin:wisp.connectors:list", "connectors");
        self.read("connectors", "connectors.list", json!({}));
        self.read("secrets", "secrets.list", json!({}));
        self.read("vaults", "secrets.status", json!({}));
    }

    /// Adds one, or changes the one given.
    pub fn connector_form(&mut self, old: Option<&Value>, start: Option<(&str, &str)>, tx: &mut rune::Tx) {
        let none = Value::Null;
        let v = old.unwrap_or(&none);
        let id = s(v, "id").to_owned();
        let remote = if old.is_some() { s(v, "transport") == "remote" } else { true };
        let line: Vec<String> = std::iter::once(s(v, "command").to_owned())
            .chain(v.get("args").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(quoted))
            .filter(|x| !x.is_empty())
            .collect();
        let had = |k: &str| -> String {
            let l: Vec<&str> = v.get(k).and_then(Value::as_array).into_iter().flatten().map(|x| s(x, "key")).collect();
            if l.is_empty() {
                "NAME=value, one per line".to_owned()
            } else {
                format!("Saved: {}. Type NAME=value to change one", l.join(", "))
            }
        };
        let title = if id.is_empty() { "Add a connector".to_owned() } else { format!("Edit {}", s(v, "name")) };
        let sheet = Sheet::new(&title, if id.is_empty() { "Add" } else { "Save" }, move |s, v| {
            let mut body = json!({ "name": v["name"], "transport": v["transport"] });
            if self::s(&v, "transport") == "remote" {
                body["url"] = v["url"].clone();
            } else {
                let mut words = split(self::s(&v, "line")).into_iter();
                body["command"] = json!(words.next().unwrap_or_default());
                body["args"] = json!(words.collect::<Vec<_>>());
            }
            for k in ["env", "headers"] {
                match pairs(&v[k]) {
                    Ok(m) if m.as_object().is_some_and(|m| !m.is_empty()) => body[k] = m,
                    Ok(_) => {}
                    Err(e) => {
                        if let Some(x) = &mut s.sheet {
                            x.bad = e;
                        }
                        return;
                    }
                }
            }
            if id.is_empty() {
                s.act("connectors.add", body, "Added", &AGAIN);
            } else {
                s.act("connectors.update", with_id(&id, body), "Saved", &AGAIN);
            }
        })
        .with(field("name", "Name", Kind::Line).hint("How agents see it, like linear").must().is(start.map_or(s(v, "name"), |x| x.0)))
        .with(
            field(
                "transport",
                "Where it is",
                Kind::Pick(vec![("remote".to_owned(), "At an address".to_owned()), ("local".to_owned(), "A command here".to_owned())]),
            )
            .is(if remote { "remote" } else { "local" }),
        )
        .with(
            field("url", "Address", Kind::Line)
                .hint("https://")
                .must()
                .when("transport", &["remote"])
                .is(start.map_or(s(v, "url"), |x| x.1)),
        )
        .with(
            field("line", "Command", Kind::Line)
                .hint("npx -y @modelcontextprotocol/server-postgres")
                .must()
                .when("transport", &["local"])
                .is(&line.join(" ")),
        )
        .with(field("headers", "Headers", Kind::List).hint(&had("headers")).when("transport", &["remote"]))
        .with(field("env", "What it's given", Kind::List).hint(&had("env")).when("transport", &["local"]));
        self.open_sheet(sheet, tx);
    }

    fn secret_form(&mut self, name: &str, tx: &mut rune::Tx) {
        let sheet = Sheet::new(if name.is_empty() { "Keep a secret" } else { "Change a secret" }, "Save", |s, v| {
            if self::s(&v, "how") == "vault" && self::s(&v, "ref").is_empty() {
                s.pick_secret(crate::vault::To::Keep(self::s(&v, "name").to_owned()));
            } else if self::s(&v, "how") == "vault" {
                s.act("secrets.setRef", json!({ "name": v["name"], "reference": v["ref"] }), "Saved", &SECRETS);
            } else {
                s.act("secrets.set", json!({ "name": v["name"], "value": v["value"] }), "Saved", &SECRETS);
            }
        })
        .note("It stays in a file only you can read. Settings and connectors name it as ${secret:NAME}.")
        .with(field("name", "Name", Kind::Line).hint("DEPLOY_TOKEN").must().is(name))
        .with(
            field(
                "how",
                "Its value",
                Kind::Pick(vec![("typed".to_owned(), "Type it".to_owned()), ("vault".to_owned(), "From 1Password".to_owned())]),
            )
            .is("typed"),
        )
        .with(field("value", "Value", Kind::Secret).must().when("how", &["typed"]))
        .with(field("ref", "Where it is", Kind::Line).hint("Leave it empty to pick it, or op://vault/item/field").when("how", &["vault"]));
        self.open_sheet(sheet, tx);
    }
}

fn quoted(x: &str) -> String {
    if x.contains(' ') { format!("\"{x}\"") } else { x.to_owned() }
}

pub fn view(app: &App, l: &Look) -> Vec<El> {
    if let Some(say) = app.unread("connectors") {
        return vec![quiet(&say, l)];
    }
    let v = app.got("connectors");
    let all = |k: &str| -> Vec<&Value> { v.get(k).and_then(Value::as_array).into_iter().flatten().collect() };
    let mine = all("connectors");
    let add = button("add-connector", "Add", false, l).on_press(|s: &mut App, tx: &mut rune::Tx| s.connector_form(None, None, tx));
    let rows = if mine.is_empty() {
        vec![quiet("None yet. A connector gives your agents tools: your issues, your docs, a database.", l)]
    } else {
        mine.iter().map(|c| connector(c, l)).collect()
    };
    let mut out = vec![part("For every agent", vec![add], rows, l).mt(12.0)];
    let found = all("found");
    if !found.is_empty() {
        let names: Vec<String> = found.iter().map(|f| s(f, "name").to_owned()).collect();
        let every = act("take-all", "Add all", l).mr(-8.0).on_press(move |s: &mut App| {
            s.act("connectors.import", json!({ "names": names }), "Added", &AGAIN);
        });
        out.push(part("Your agents already have these", vec![every], found.into_iter().map(|f| there(f, l)).collect(), l));
    }
    let start: Vec<El> = START
        .iter()
        .filter(|x| !mine.iter().any(|m| s(m, "url") == x.2 || s(m, "name") == x.0))
        .map(|(name, what, url)| {
            line(
                name,
                None,
                &if *name == "github" { "GitHub".to_owned() } else { crate::settings::capital(name) },
                what,
                vec![
                    button("add", "Add", false, l)
                        .on_press(move |s: &mut App, tx: &mut rune::Tx| s.connector_form(None, Some((name, url)), tx)),
                ],
                l,
            )
        })
        .collect();
    if !start.is_empty() {
        out.push(part("Start from one of these", Vec::new(), start, l));
    }
    out.push(secrets(app, l));
    out
}

/// A connector's error, without what only its library would say.
fn why(e: &str) -> String {
    if e.contains("error sending request") {
        return "Nothing answers at that address.".to_owned();
    }
    e.strip_prefix("Http").map_or_else(|| e.to_owned(), |x| format!("http{x}"))
}

fn connector(c: &Value, l: &Look) -> El {
    let (id, name) = (s(c, "id").to_owned(), s(c, "name").to_owned());
    let on = c.get("enabled") == Some(&Value::Bool(true));
    let t = c.get("test").filter(|t| t.is_object());
    let auth = t.is_some_and(|t| t.get("auth") == Some(&Value::Bool(true)));
    let (word, color) = match t {
        _ if !on => ("Off".to_owned(), l.t.mut_),
        _ if c.get("testing") == Some(&Value::Bool(true)) => ("Checking".to_owned(), l.t.run),
        Some(_) if auth => ("Needs you to sign in".to_owned(), l.t.ask),
        Some(t) if t.get("ok") == Some(&Value::Bool(true)) => {
            (many(usize::try_from(t.get("count").and_then(Value::as_u64).unwrap_or(0)).unwrap_or(0), "tool", "tools"), l.t.fin)
        }
        Some(_) if s(c, "transport") == "remote" => ("Can't be reached".to_owned(), l.t.bad),
        Some(_) => ("Didn't start".to_owned(), l.t.bad),
        None => ("Not checked yet".to_owned(), l.t.mut_),
    };
    let says = if s(c, "transport") == "remote" {
        s(c, "url").to_owned()
    } else {
        std::iter::once(s(c, "command"))
            .chain(c.get("args").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let mut right = vec![row().gap(8.0).center_y().child(el().size(7.0, 7.0).radius(3.5).fill(color)).child(note(&word, l))];
    if auth && on {
        let me = id.clone();
        right.push(button("in", "Sign in", true, l).on_press(move |s: &mut App| s.connector_in(&me)));
    }
    let (at, c2) = (format!("conn-{id}"), c.clone());
    let key = at.clone();
    right.push(
        icon_button(&key, &icons::MORE, &format!("More for {name}"), l)
            .on_press(move |_: &mut App, tx: &mut rune::Tx| connector_menu(&c2, &at, tx)),
    );
    let mut out = col().key(format!("of-{id}")).w_full().child(line(&id, None, &name, &says, right, l));
    if let Some(e) = t.filter(|_| on && !auth).map(|t| s(t, "error")).filter(|e| !e.is_empty()) {
        out = out.child(super::words("why", why(e), crate::theme::row(), l.t.bad).selectable(true).max_lines(4).pb(8.0));
    }
    let cant: Vec<&str> = c.get("cantReach").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
    if !cant.is_empty() {
        out = out.child(note(&format!("{} can't reach it", cant.join(" and ")), l).pb(8.0));
    }
    out
}

impl App {
    pub fn connector_in(&mut self, id: &str) {
        self.say("Opening its sign-in page".to_owned());
        let origin = self.here.url.trim_end_matches('/').to_owned();
        self.act("connectors.signin", json!({ "id": id, "origin": origin }), "", &AGAIN);
    }
}

fn there(f: &Value, l: &Look) -> El {
    let name = s(f, "name").to_owned();
    let from: Vec<&str> = f.get("from").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
    let (a, b) = (name.clone(), name.clone());
    line(
        &name,
        None,
        &name,
        &format!("In {}", from.join(" and ")),
        vec![
            act("no", "Hide", l)
                .on_press(move |s: &mut App| s.act("connectors.import", json!({ "names": [], "dismiss": [a] }), "", &AGAIN)),
            button("take", "Add", false, l)
                .on_press(move |s: &mut App| s.act("connectors.import", json!({ "names": [b] }), "Added", &AGAIN)),
        ],
        l,
    )
}

fn secrets(app: &App, l: &Look) -> El {
    let add = button("add-secret", "Keep one", false, l).on_press(|s: &mut App, tx: &mut rune::Tx| s.secret_form("", tx));
    let mut rows = Vec::new();
    // a connector's or an agent's own keys are looked after where it is
    for x in app
        .got("secrets")
        .as_array()
        .into_iter()
        .flatten()
        .filter(|x| !s(x, "name").contains(':') && !s(x, "name").starts_with("machines."))
    {
        let name = s(x, "name").to_owned();
        let (a, b, says) =
            (name.clone(), name.clone(), if s(x, "kind") == "reference" { "From 1Password" } else { "Its value is never shown" });
        let copy = format!("${{secret:{name}}}");
        rows.push(line(
            &name,
            None,
            &name,
            says,
            vec![
                act("copy", "Copy its reference", l)
                    .on_press(move |s: &mut App, tx: &mut rune::Tx| s.copied(copy.clone(), "how settings name it", tx)),
                act("set", "Change", l).on_press(move |s: &mut App, tx: &mut rune::Tx| s.secret_form(&a, tx)),
                icon_button("off", &icons::X, "Remove it", l).on_press(move |s: &mut App| {
                    let b = b.clone();
                    s.sure(&format!("Remove {b}?"), "Anything that names it stops working.", "Remove", move |s| {
                        s.act("secrets.remove", json!({ "name": b }), "Removed", &SECRETS);
                    });
                }),
            ],
            l,
        ));
    }
    if rows.is_empty() {
        rows.push(quiet("None kept.", l));
    }
    for p in app.got("vaults").get("providers").and_then(Value::as_array).into_iter().flatten().filter(|p| s(p, "state") != "off") {
        let (word, c) = match s(p, "state") {
            "ok" | "ready" => ("Ready", l.t.fin),
            "locked" => ("Locked", l.t.ask),
            "missing" => ("Not installed", l.t.mut_),
            "waiting" => ("Waiting for you in its app", l.t.ask),
            "failing" => ("Not answering", l.t.bad),
            _ => ("Not signed in", l.t.ask),
        };
        let mut right = vec![row().gap(8.0).center_y().child(el().size(7.0, 7.0).radius(3.5).fill(c)).child(note(word, l))];
        let url = s(p, "installUrl").to_owned();
        if !url.is_empty() && word == "Not installed" {
            right.push(act("get", "Get it", l).on_press(move |_: &mut App, tx: &mut rune::Tx| {
                let _ = tx.open_url(&url);
            }));
        }
        let (id, has) = (s(p, "id").to_owned(), p.get("hasToken") == Some(&Value::Bool(true)));
        if has {
            right.push(act("untoken", "Forget its token", l).on_press(move |s: &mut App| {
                s.act("secrets.token", json!({ "provider": id }), "Forgotten", &SECRETS);
            }));
        } else {
            right.push(act("token", "Use a token", l).on_press(move |s: &mut App, tx: &mut rune::Tx| {
                let id = id.clone();
                let sheet = Sheet::new("Connect with a token", "Save", move |s, v| {
                    s.act("secrets.token", json!({ "provider": id, "token": self::s(&v, "token") }), "Saved", &SECRETS);
                });
                let sheet = sheet.note(
                    "A 1Password service account, for a computer without the 1Password app. The token stays in a file only you can read.",
                );
                s.open_sheet(sheet.with(field("token", "Its token", Kind::Secret).hint("ops_\u{2026}").must()), tx);
            }));
        }
        let says = match (s(p, "message"), s(p, "account")) {
            ("", "") if has => "With a token",
            ("", a) => a,
            (m, _) => m,
        };
        rows.push(line(s(p, "id"), Some(ic(&icons::SHIELD, 20.0, l.t.mut_)), s(p, "label"), says, right, l));
    }
    rows.extend(super::settings::line_of(app, "secrets.enabled", l));
    part("Secrets", vec![add], rows, l)
}

fn connector_menu(c: &Value, at: &str, tx: &mut rune::Tx) {
    let (id, name) = (s(c, "id").to_owned(), s(c, "name").to_owned());
    let on = c.get("enabled") == Some(&Value::Bool(true));
    let mut m = PopupMenu::new().item(PopupItem::new("test", "Check it again")).item(PopupItem::new("edit", "Edit\u{2026}"));
    if s(c, "transport") == "remote" {
        m = if c.get("signedIn").is_some_and(Value::is_object) {
            m.item(PopupItem::new("out", "Sign out"))
        } else {
            m.item(PopupItem::new("in", "Sign in"))
        };
    }
    m = m
        .item(PopupItem::new("on", if on { "Turn it off" } else { "Turn it on" }))
        .separator()
        .item(PopupItem::new("rm", "Remove\u{2026}").destructive(true));
    let c = c.clone();
    tx.popup_menu(m, at, move |s: &mut App, picked, tx| match picked {
        Some("test") => s.act("connectors.test", json!({ "id": id }), "", &AGAIN),
        Some("edit") => s.connector_form(Some(&c), None, tx),
        Some("in") => s.connector_in(&id),
        Some("out") => s.act("connectors.signout", json!({ "id": id }), "Signed out", &AGAIN),
        Some("on") => s.act("connectors.update", json!({ "id": id, "enabled": !on }), "", &AGAIN),
        Some("rm") => {
            let id = id.clone();
            s.sure(
                &format!("Remove {name}?"),
                "Agents lose its tools from their next message, and its saved keys go.",
                "Remove",
                move |s| {
                    s.act("connectors.remove", json!({ "id": id }), "Removed", &AGAIN);
                },
            );
        }
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{pairs, split};

    #[test]
    fn a_command_is_its_words_and_quotes_keep_them_together() {
        assert_eq!(split(r#"npx -y "my server" --dir '/a b'  "" "#), ["npx", "-y", "my server", "--dir", "/a b", ""]);
        assert_eq!(split("   "), [] as [std::string::String; 0]);
    }

    #[test]
    fn names_and_values_come_in_lines() {
        assert_eq!(pairs(&json!(["A=1=2", "Authorization: Bearer x"])), Ok(json!({ "A": "1=2", "Authorization": "Bearer x" })));
        assert!(pairs(&json!(["nothing"])).is_err());
    }
}
