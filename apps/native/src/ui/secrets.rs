//! Settings, Secrets: keys and tokens that settings and connectors read by name, kept here or in 1Password.

use rune::{El, el, row};
use serde_json::{Value, json};
use wisp_view::model::s;

use super::desk::{act, instead, line, part, quiet};
use super::parts::note;
use super::trees::many;
use super::{Look, button, ic, icon_button};
use crate::desk::{Kind, Sheet, field};
use crate::icons;
use crate::settings::Part;
use crate::state::{App, Page};

const SECRETS: [&str; 2] = ["secrets", "vaults"];

impl App {
    pub fn ask_secrets(&mut self) {
        self.read("secrets", "secrets.list", json!({}));
        self.read("vaults", "secrets.status", json!({}));
    }

    fn secret_form(&mut self, name: &str, tx: &mut rune::Tx) {
        let sheet = Sheet::new(if name.is_empty() { "Add a secret" } else { "Change a secret" }, "Save", |s, v| {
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

pub fn view(app: &App, l: &Look) -> Vec<El> {
    let mut out = vec![kept(app, l)];
    out.extend(vaults(app, l));
    out.extend(own(app).map(|says| {
        let go = act("to-connectors", "Connectors", l).on_press(|s: &mut App| s.go(Page::Settings(Part::Connectors)));
        part("Kept by wisp", vec![go], vec![quiet(&says, l)], l)
    }));
    out
}

/// wisp's own: a connector's sign-in, a computer's key. They're changed where they're used.
fn is_own(x: &Value) -> bool {
    let name = s(x, "name");
    s(x, "kind") == "wisp" || name.contains(':') || name.starts_with("machines.")
}

/// The keys wisp keeps for itself, in a sentence.
fn own(app: &App) -> Option<String> {
    let names: Vec<&str> = app.got("secrets").as_array()?.iter().filter(|x| is_own(x)).map(|x| s(x, "name")).collect();
    own_said(&names)
}

fn own_said(names: &[&str]) -> Option<String> {
    let (mut signs, mut machines, mut other) = (Vec::new(), 0, 0);
    for n in names {
        if let Some((c, _)) = n.strip_prefix("connector:").and_then(|r| r.split_once(':')) {
            let c = crate::settings::capital(c);
            if !signs.contains(&c) {
                signs.push(c);
            }
        } else if n.starts_with("machines.") {
            machines += 1;
        } else {
            other += 1;
        }
    }
    let mut parts = Vec::new();
    if !signs.is_empty() {
        parts.push(format!("your sign-in to {}", signs.join(", ")));
    }
    if machines > 0 {
        parts.push(many(machines, "computer's key", "computers' keys"));
    }
    if other > 0 {
        parts.push(many(other, "key of its own", "keys of its own"));
    }
    (!parts.is_empty()).then(|| format!("{}. Each is changed where it's used.", crate::settings::capital(&parts.join("; "))))
}

fn kept(app: &App, l: &Look) -> El {
    let add = button("add-secret", "Add a secret", false, l).on_press(|s: &mut App, tx: &mut rune::Tx| s.secret_form("", tx));
    let mut rows = Vec::new();
    for x in app.got("secrets").as_array().into_iter().flatten().filter(|x| !is_own(x)) {
        let name = s(x, "name").to_owned();
        let (a, b, says) = (
            name.clone(),
            name.clone(),
            if s(x, "kind") == "reference" { "From 1Password" } else { "Kept on this computer. Its value is never shown" },
        );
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
        rows =
            instead(app, "secrets", "None yet. Keep a key here once, not in a chat: connectors and settings read it as ${secret:NAME}.", l);
    }
    part("Your secrets", vec![add], rows, l).mt(12.0)
}

/// 1Password, and whether an agent may ask you for one of its items.
fn vaults(app: &App, l: &Look) -> Option<El> {
    let mut rows = Vec::new();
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
    (!rows.is_empty()).then(|| part("1Password, and agents that ask", Vec::new(), rows, l))
}

#[cfg(test)]
mod tests {
    #[test]
    fn what_wisp_keeps_for_itself_is_said_in_a_sentence() {
        let all = ["connector:linear:oauth", "connector:linear:client", "connector:notion:oauth", "machines.3f2a"];
        let says = super::own_said(&all).unwrap();
        assert_eq!(says, "Your sign-in to Linear, Notion; 1 computer's key. Each is changed where it's used.");
        assert_eq!(super::own_said(&[]), None);
    }
}
