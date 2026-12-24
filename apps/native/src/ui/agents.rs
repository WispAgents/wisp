//! Settings, Agents: what's installed here, who it's signed in as, and what it needs from you.

use rune::{El, col, el, row, text, text_input};
use serde_json::Value;
use wisp_view::model::s;

use super::desk::{act, line, part, quiet};
use super::{Look, button, ic, icon_button, words};
use crate::icons;
use crate::state::App;
use crate::theme;

fn dot(c: rune::Color) -> El {
    el().size(7.0, 7.0).radius(3.5).fill(c)
}

/// A word for where it stands, its colour in front.
fn stand(word: &str, c: rune::Color, l: &Look) -> El {
    row().gap(8.0).center_y().child(dot(c)).child(text(word.to_owned()).font(theme::row()).color(l.t.mut_).nowrap())
}

pub fn view(app: &App, l: &Look) -> Vec<El> {
    if app.unread("agents").is_some() {
        return super::desk::instead(app, "agents", "", l);
    }
    let all: Vec<&Value> = app.got("agents").as_array().into_iter().flatten().collect();
    let here = |a: &Value| a.get("available") == Some(&Value::Bool(true)) || a.get("signedIn") == Some(&Value::Bool(false));
    let (mine, rest): (Vec<&Value>, Vec<&Value>) = all.into_iter().partition(|a| here(a));
    let mut rows = Vec::new();
    // the ones that speak ACP are below, with what's theirs
    let theirs =
        |a: &Value| app.got("acp").get("agents").and_then(Value::as_array).is_some_and(|x| x.iter().any(|x| s(x, "id") == s(a, "id")));
    for a in mine.into_iter().filter(|a| !theirs(a)) {
        rows.push(agent(app, a, l));
    }
    let old: Vec<String> = newer(app).map(|x| s(x, "agent").to_owned()).collect();
    let ask = app.rows.iter().find(|(k, _)| k.1 == "accounts.place").is_some_and(|(_, v)| v.get("ask") == Some(&Value::Bool(true)));
    if !rows.is_empty() {
        rows.push(super::settings::setting(
            "watch-ask",
            "Ask before running a changed agent",
            "When its program changed without an update, its next task waits until you trust it",
            super::settings::switch("watch-ask", "Ask before running a changed agent", ask, l)
                .on_press(move |s: &mut App| s.act("accounts.watch.ask", serde_json::json!({ "on": !ask }), "", &["accounts"])),
            l,
        ));
    }
    let all = (old.len() > 1)
        .then(|| act("update-all", &format!("Update all {}", old.len()), l).on_press(move |s: &mut App| s.update_agents(&old)));
    let look = act("recheck", "Look again", l).mr(-8.0).on_press(|s: &mut App| {
        s.say("Looking".to_owned());
        s.act("accounts.recheck", Value::Null, "Looked again", &["accounts", "agents"]);
    });
    if rows.is_empty() {
        rows.push(quiet("None yet. Install one below.", l));
    }
    let mut out = vec![part("On this computer", all.into_iter().chain([look]).collect(), rows, l).mt(12.0)];
    if !rest.is_empty() {
        out.push(part("Not installed", Vec::new(), rest.into_iter().map(|a| missing(a, l)).collect(), l));
    }
    let g = app.got("tools").get("gh");
    if let Some(g) = g {
        let (has, inn) = (g.get("installed") == Some(&Value::Bool(true)), g.get("signedIn").and_then(Value::as_bool));
        let (word, c) = match (has, inn) {
            (false, _) => ("Not installed", l.t.bad),
            (_, Some(false)) => ("Signed out", l.t.ask),
            _ => ("Ready", l.t.fin),
        };
        let tip = g.pointer("/setup/command").and_then(Value::as_str).unwrap_or("gh auth login").to_owned();
        let mut right = vec![stand(word, c, l)];
        if word != "Ready" {
            right.push(button("gh-copy", "Copy command", false, l).on_press(move |s: &mut App, tx: &mut rune::Tx| {
                s.copied(tip.clone(), "the command. Run it in a terminal", tx);
            }));
        }
        out.push(part(
            "Pull requests",
            Vec::new(),
            vec![line(
                "gh",
                Some(ic(&icons::BRANCH, 24.0, l.t.mut_)),
                "GitHub",
                "Pushes branches and opens pull requests, through the gh command",
                right,
                l,
            )],
            l,
        ));
    }
    out.extend(super::auto::view(app, l));
    out
}

/// The agents with a newer version out.
fn newer(app: &App) -> impl Iterator<Item = &Value> {
    app.got("accounts").as_array().into_iter().flatten().filter(|x| !s(x, "latest").is_empty())
}

fn agent(app: &App, a: &Value, l: &Look) -> El {
    let (id, name) = (s(a, "id").to_owned(), s(a, "name").to_owned());
    let logo = crate::logos::of(&id, &l.t).unwrap_or((&icons::CREW, l.t.mut_));
    let set = app.got("accounts").as_array().and_then(|x| x.iter().find(|x| s(x, "agent") == id));
    let accounts: Vec<&Value> = set.and_then(|x| x.get("accounts")).and_then(Value::as_array).into_iter().flatten().collect();
    let out =
        a.get("signedIn") == Some(&Value::Bool(false)) || accounts.iter().all(|x| s(x, "state") == "signedOut") && !accounts.is_empty();
    let bad = s(a, "error");
    let (word, c) = if a.get("checking") == Some(&Value::Bool(true)) {
        ("Checking", l.t.mut_)
    } else if out {
        ("Signed out", l.t.ask)
    } else if !bad.is_empty() {
        ("Not answering", l.t.bad)
    } else {
        ("Ready", l.t.fin)
    };
    let models = app.agents.iter().find(|x| x.id == id).map_or(0, |x| x.models.iter().filter(|m| !m.0.is_empty()).count());
    let mut says: Vec<String> = Vec::new();
    if !s(a, "version").is_empty() {
        says.push(format!("Version {}", s(a, "version")));
    }
    if let Some(v) = set.map(|x| s(x, "latest")).filter(|v| !v.is_empty()) {
        says.push(format!("{v} is out"));
    }
    if let [one] = accounts.as_slice() {
        says.push(who(one));
    }
    match models {
        0 => {}
        1 => says.push("1 model".to_owned()),
        n => says.push(format!("{n} models")),
    }
    if set.and_then(|x| x.get("hasKey")) == Some(&Value::Bool(false)) {
        says.push("Free models only".to_owned());
    }
    says.retain(|x| !x.is_empty());
    let says = if bad.is_empty() || out { says.join(", ") } else { bad.to_owned() };
    let mut right = vec![stand(word, c, l)];
    if out {
        let me = id.clone();
        right.push(button(&format!("in-{id}"), "Sign in", true, l).on_press(move |s: &mut App| s.sign_in(&me, "")));
    }
    let (me, called, at) = (id.clone(), name.clone(), format!("more-{id}"));
    right.push(
        icon_button(&at.clone(), &icons::MORE, &format!("More for {name}"), l)
            .on_press(move |s: &mut App, tx: &mut rune::Tx| s.agent_menu(&me, &called, &at, tx)),
    );
    let mut c = col().key(format!("of-{id}")).w_full().child(line(&id, Some(ic(logo.0, 24.0, logo.1)), &name, &says, right, l));
    if accounts.len() > 1 {
        for (i, x) in accounts.iter().enumerate() {
            c = c.child(account(&id, i, x, l));
        }
    }
    // its program isn't the one wisp ran before, and nothing says why
    if let Some(ch) = set.and_then(|x| x.pointer("/watch/changed")).filter(|x| s(x, "kind") == "warn") {
        let me = id.clone();
        let when = super::ago(ch.get("at").and_then(Value::as_i64).unwrap_or(0));
        c = c.child(
            row()
                .key("changed")
                .w_full()
                .pl(36.0)
                .pb(8.0)
                .gap(8.0)
                .center_y()
                .child(
                    text(format!(
                        "Its program changed {} without an update",
                        if when == "now" { "just now".to_owned() } else { format!("{when} ago") }
                    ))
                    .font(theme::row())
                    .color(l.t.ask)
                    .shrink()
                    .min_w(0.0)
                    .wrap(),
                )
                .child(act(&format!("trust-{id}"), "I trust it", l).on_press(move |s: &mut App| {
                    s.act("accounts.watch.trust", serde_json::json!({ "agent": me }), "Trusted", &["accounts"]);
                })),
        );
    }
    c
}

fn who(x: &Value) -> String {
    [s(x, "email"), s(x, "plan")].into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(", ")
}

fn account(agent: &str, i: usize, x: &Value, l: &Look) -> El {
    let (word, c) = match s(x, "state") {
        "limit" => ("At its limit", l.t.bad),
        "signedOut" => ("Signed out", l.t.ask),
        _ => (if i == 0 { "Used first" } else { "Next" }, if i == 0 { l.t.fin } else { l.t.line }),
    };
    let kind = if s(x, "kind") == "work" { "Work" } else { "Personal" };
    let says = [who(x), kind.to_owned()].into_iter().filter(|w| !w.is_empty()).collect::<Vec<_>>().join(", ");
    let me = agent.to_owned();
    let mut right = vec![stand(word, c, l)];
    if s(x, "state") == "signedOut" {
        let (me, id) = (me.clone(), crate::accounts::bare(s(x, "id")).to_owned());
        right.push(button("in", "Sign in", false, l).on_press(move |s: &mut App| s.sign_in(&me, &id)));
    }
    let (x2, at) = (x.clone(), format!("acct-{agent}-{i}"));
    right.push(
        icon_button(&at.clone(), &icons::MORE, "More for this account", l)
            .on_press(move |s: &mut App, tx: &mut rune::Tx| s.account_menu(&me, &x2, &at, tx)),
    );
    row().w_full().pl(36.0).child(line(&format!("{agent}-{i}"), None, s(x, "label"), &says, right, l).grow(1.0).min_w(0.0))
}

/// How to get an agent that isn't here: wisp installs it, or you run its maker's command.
fn get(a: &Value, l: &Look) -> Option<El> {
    let (id, name) = (s(a, "id").to_owned(), s(a, "name").to_owned());
    let command = a.pointer("/setup/command").and_then(Value::as_str).unwrap_or_default().to_owned();
    if id == "opencode" || command.starts_with("npm ") {
        return Some(button(&format!("get-{id}"), "Install", false, l).on_press(move |s: &mut App| s.install_agent(&id, &name)));
    }
    (!command.is_empty()).then(|| {
        button(&format!("get-{id}"), "Copy command", false, l).on_press(move |s: &mut App, tx: &mut rune::Tx| {
            s.copied(command.clone(), "the command. Run it in a terminal, then Look again", tx);
        })
    })
}

/// One in the prompt's list.
pub fn to_get(a: &Value, l: &Look) -> El {
    let logo = crate::logos::of(s(a, "id"), &l.t).unwrap_or((&icons::CREW, l.t.mut_));
    row()
        .key(s(a, "id").to_owned())
        .w_full()
        .min_h(44.0)
        .px(12.0)
        .gap(8.0)
        .center_y()
        .child(ic(logo.0, 20.0, logo.1))
        .child(text(s(a, "name").to_owned()).font(theme::row()).color(l.t.ink).grow(1.0).min_w(0.0).truncate())
        .children(get(a, l))
}

fn missing(a: &Value, l: &Look) -> El {
    let logo = crate::logos::of(s(a, "id"), &l.t).unwrap_or((&icons::CREW, l.t.mut_));
    let said = |k: &str| a.pointer(&format!("/setup/{k}")).and_then(Value::as_str).unwrap_or_default().to_owned();
    let (tip, url) = (said("tip"), said("url"));
    let mut right: Vec<El> = get(a, l).into_iter().collect();
    if !url.is_empty() {
        right.push(act("about", "About", l).mr(-8.0).on_press(move |_: &mut App, tx: &mut rune::Tx| {
            let _ = tx.open_url(&url);
        }));
    }
    line(s(a, "id"), Some(ic(logo.0, 24.0, logo.1).opacity(0.55)), s(a, "name"), &tip, right, l)
}

fn step(n: usize, what: &str, c: El, l: &Look) -> El {
    row()
        .w_full()
        .gap(12.0)
        .items_start()
        .child(
            el().size(24.0, 24.0)
                .radius(theme::round(12.0))
                .fill(l.t.up)
                .center()
                .shrink_by(0.0)
                .child(text(n.to_string()).font(theme::small_b()).color(l.t.ink)),
        )
        .child(col().grow(1.0).min_w(0.0).gap(8.0).child(words("step", what, theme::row(), l.t.ink)).child(c))
}

/// The sign-in of one agent, in two steps: its page, then the code.
pub fn login(app: &App, who: &crate::accounts::Login, l: &Look) -> El {
    let name = app.named(&who.0, "").0;
    let v = app.got("login");
    let (url, code) = (s(v, "url").to_owned(), s(v, "code").to_owned());
    let state = s(v, "state");
    let mut c = col().w_full().gap(16.0);
    match state {
        "done" => {
            c = c.child(
                row()
                    .gap(8.0)
                    .center_y()
                    .child(ic(&icons::CHECK, 16.0, l.t.fin))
                    .child(text("Signed in").font(theme::strong()).color(l.t.ink)),
            );
        }
        "failed" | "cancelled" => {
            let why = if s(v, "error").is_empty() { "The sign-in didn't finish." } else { s(v, "error") };
            c = c.child(words("why", why, theme::row(), l.t.bad).selectable(true));
        }
        _ if url.is_empty() => {
            c = c.child(
                row()
                    .gap(8.0)
                    .center_y()
                    .child(super::ring(13.0, l))
                    .child(text("Starting the sign-in").font(theme::row()).color(l.t.mut_)),
            );
        }
        _ => {
            let open = url.clone();
            let mut one = row().gap(8.0).child(button("login-open", "Open the sign-in page", true, l).on_press(
                move |_: &mut App, tx: &mut rune::Tx| {
                    let _ = tx.open_url(&open);
                },
            ));
            one = one.child(button("login-link", "Copy link", false, l).on_press(move |s: &mut App, tx: &mut rune::Tx| {
                s.copied(url.clone(), "the link", tx);
            }));
            c = c.child(step(1, &format!("Sign in to {name} in your browser."), one, l));
            if !code.is_empty() {
                let copy = code.clone();
                let b = row().gap(8.0).center_y().child(text(code).font(theme::title().mono()).color(l.t.ink).selectable(true)).child(
                    button("login-code-copy", "Copy", false, l)
                        .on_press(move |s: &mut App, tx: &mut rune::Tx| s.copied(copy.clone(), "the code", tx)),
                );
                c = c.child(step(2, "Enter this code there.", b, l));
            } else if v.get("needsInput") == Some(&Value::Bool(true)) {
                let empty = rune::TextEdit::new("");
                let e = app.typing.get("login-code").unwrap_or(&empty);
                let b = row()
                    .w_full()
                    .gap(8.0)
                    .center_y()
                    .child(
                        el().grow(1.0).min_w(0.0).h(l.tall(32.0)).px(12.0).center_y().radius(theme::round(8.0)).fill(l.t.up).child(
                            text_input(e, theme::row())
                                .single_line()
                                .key("login-in")
                                .label("The code")
                                .placeholder("Paste it here", l.t.mut_)
                                .color(l.t.ink)
                                .w_full()
                                .on_edit(|s: &mut App| s.typing.entry("login-code".to_owned()).or_insert_with(|| rune::TextEdit::new("")))
                                .on_submit(|s: &mut App, _: &mut rune::Tx| s.send_code()),
                        ),
                    )
                    .child(button("login-send", "Continue", true, l).on_press(|s: &mut App| s.send_code()));
                c = c.child(step(2, "Bring back the code it shows you.", b, l));
            }
            let wait = if v.get("checking") == Some(&Value::Bool(true)) { "Checking the code" } else { "Waiting for you there" };
            c = c.child(row().gap(8.0).center_y().child(super::ring(12.0, l)).child(text(wait).font(theme::row()).color(l.t.mut_)));
        }
    }
    let over = matches!(state, "done" | "failed" | "cancelled");
    let mut foot = row().w_full().justify_end().gap(8.0);
    if over && state != "done" {
        let (a, b) = who.clone();
        foot = foot.child(button("login-again", "Try again", false, l).on_press(move |s: &mut App| s.sign_in(&a, &b)));
    }
    foot = foot.child(button("login-end", if over { "Done" } else { "Cancel" }, state == "done", l).on_press(App::end_login));
    super::desk::card(&format!("Sign in to {name}"), 460.0, col().w_full().gap(20.0).child(c).child(foot), App::end_login, l)
}

/// The providers an agent takes a key for.
pub fn keys(app: &App, of: &(String, String), l: &Look) -> El {
    let v = app.got("keys");
    let (agent, name) = of.clone();
    let mut c = col().w_full().gap(4.0);
    if let Some(say) = app.unread("keys") {
        c = c.child(quiet(&say, l));
    }
    let list: Vec<&Value> = v.get("providers").and_then(Value::as_array).into_iter().flatten().collect();
    if app.unread("keys").is_none() && list.is_empty() {
        c = c.child(quiet(&format!("{name} takes no key here. Sign in instead."), l));
    }
    for p in list {
        let set = p.get("set") == Some(&Value::Bool(true));
        let (a, id, called) = (agent.clone(), s(p, "id").to_owned(), s(p, "name").to_owned());
        let mut right = vec![{
            let (a, id, called) = (a.clone(), id.clone(), called.clone());
            button(&format!("key-{id}"), if set { "Replace" } else { "Add key" }, false, l)
                .on_press(move |s: &mut App, tx: &mut rune::Tx| s.set_key(&a, &id, &called, tx))
        }];
        if set {
            let (b, i) = (a.clone(), id.clone());
            right.insert(
                0,
                act("test", "Test", l).on_press(move |s: &mut App| {
                    s.act("accounts.keys.test", serde_json::json!({ "agent": b, "provider": i }), "The key works", &[]);
                }),
            );
            right.push(icon_button("off", &icons::X, "Remove the key", l).on_press(move |s: &mut App| {
                s.act("accounts.keys.remove", serde_json::json!({ "agent": a, "provider": id }), "Key removed", &["keys"]);
            }));
        }
        c = c.child(line(&called, None, &called, if set { "A key is saved" } else { "No key yet" }, right, l));
    }
    let url = s(v, "url").to_owned();
    if !url.is_empty() {
        c = c.child(act("where", "Get a key", l).ml(-8.0).on_press(move |_: &mut App, tx: &mut rune::Tx| {
            let _ = tx.open_url(&url);
        }));
    }
    let c =
        c.child(row().w_full().justify_end().mt(8.0).child(button("keys-end", "Done", false, l).on_press(|s: &mut App| s.keys_of = None)));
    super::desk::card(&format!("{name} keys"), 520.0, c, |s| s.keys_of = None, l)
}
