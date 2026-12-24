//! Settings, Agents, further down: how Auto picks, agents that speak the Agent Client Protocol, and wisp for Chrome.

use rune::{El, PopupItem, PopupMenu, col, el, row, text, text_input};
use serde_json::{Value, json};
use wisp_view::model::s;

use super::desk::{act, line, part, quiet};
use super::parts::note;
use super::settings::{segments, setting, switch};
use super::{Look, button, ic, icon_button, words};
use crate::desk::{Kind, Sheet, field};
use crate::icons;
use crate::state::App;
use crate::theme;

const AUTO: [&str; 1] = ["auto"];
const ACP: [&str; 3] = ["acp", "registry", "agents"];
const STORE: &str = "https://chromewebstore.google.com/detail/wisp-for-chrome/pnminmohebafbidjhichmlomijbphckd";

/// Browsers paired with the wisp, or asking to be.
pub const ASKING: &str = "plugin:wisp.browser:pairs";
/// How long a browser waits for its answer.
const ASKS: i64 = 10 * 60_000;

fn asks(p: &Value, now: i64) -> bool {
    s(p, "state") == "pending" && now - p.get("created_at").or_else(|| p.get("createdAt")).and_then(Value::as_i64).unwrap_or(now) < ASKS
}

/// A browser that wants to start tasks, wherever you are when it asks.
pub fn asking(app: &App, l: &Look) -> Vec<El> {
    let now = crate::state::now_ms();
    let mut out: Vec<El> = Vec::new();
    for (_, p) in app.rows.iter().filter(|(k, v)| k.0 == ASKING && asks(v, now)) {
        let (a, b) = (s(p, "id").to_owned(), s(p, "id").to_owned());
        let name = if s(p, "name").is_empty() { "A browser" } else { s(p, "name") };
        out.push(
            col()
                .key(format!("asks-{a}"))
                .w_full()
                .mt(24.0)
                .px(16.0)
                .py(16.0)
                .gap(6.0)
                .radius(theme::round(12.0))
                .fill(l.t.up)
                .child(text(format!("{name} wants to start tasks here")).font(theme::strong()).color(l.t.ink).wrap().w_full())
                .child(words("code", format!("Allow it only if it shows the code {}", s(p, "code")), theme::row(), l.t.mut_))
                .child(
                    row()
                        .mt(6.0)
                        .gap(8.0)
                        .child(
                            button("allow", "Allow", true, l)
                                .on_press(move |s: &mut App| s.act("browser.allow", json!({ "id": a }), "It may start tasks", &["pairs"])),
                        )
                        .child(
                            button("deny", "Don't", false, l)
                                .fill(l.t.line)
                                .on_press(move |s: &mut App| s.act("browser.deny", json!({ "id": b }), "", &["pairs"])),
                        ),
                ),
        );
    }
    out
}

impl App {
    pub fn ask_auto(&mut self) {
        self.follow("plugin:wisp.router:view", "auto");
        self.read("auto", "router.view", json!({}));
        self.follow("plugin:wisp.acp:agents", "acp");
        self.read("acp", "acp.list", json!({}));
        self.follow(ASKING, "pairs");
        self.read("pairs", "browser.pairs", json!({}));
    }

    pub fn auto_set(&mut self, patch: Value) {
        self.act("router.set", patch, "", &AUTO);
    }

    fn acp_command(&mut self, tx: &mut rune::Tx) {
        let sheet = Sheet::new("Add an agent by its command", "Add", |s, v| {
            let env = super::connect::pairs(&v["env"]).ok().and_then(|m| m.as_object().cloned()).unwrap_or_default();
            let env: Vec<Value> = env.into_iter().map(|(k, x)| json!({ "key": k, "value": x, "secret": true })).collect();
            s.act("acp.add", json!({ "name": v["name"], "command": v["command"], "env": env }), "Added. Trying it", &ACP);
        })
        .note("Any program that speaks the Agent Client Protocol on its input and output.")
        .with(field("name", "Name", Kind::Line).must().hint("My agent"))
        .with(field("command", "Command", Kind::Line).must().hint("my-agent --acp"))
        .with(field("env", "What it's given", Kind::List).hint("NAME=value, one per line. Kept as secrets"));
        self.open_sheet(sheet, tx);
    }

    /// An agent's own way to sign in, asking for a key where it needs one.
    fn acp_in(&mut self, id: &str, name: &str, m: &Value, tx: &mut rune::Tx) {
        let (id, method) = (id.to_owned(), s(m, "id").to_owned());
        let vars: Vec<&Value> = m.get("vars").and_then(Value::as_array).into_iter().flatten().collect();
        if vars.is_empty() {
            self.say("Starting its sign-in".to_owned());
            return self.act("acp.signIn", json!({ "id": id, "method": method, "values": [] }), "", &ACP);
        }
        let keys: Vec<(String, bool)> =
            vars.iter().map(|v| (s(v, "name").to_owned(), v.get("secret") != Some(&Value::Bool(false)))).collect();
        let mut sheet = Sheet::new(&format!("Sign in to {name}"), "Sign in", move |s, v| {
            let values: Vec<Value> =
                keys.iter().filter_map(|(k, secret)| Some(json!({ "key": k, "value": v.get(k)?, "secret": secret }))).collect();
            s.act("acp.signIn", json!({ "id": id, "method": method, "values": values }), "", &ACP);
        })
        .note(s(m, "description"));
        for v in vars {
            let label = if s(v, "label").is_empty() { s(v, "name") } else { s(v, "label") };
            let f = field(s(v, "name"), label, if v.get("secret") == Some(&Value::Bool(false)) { Kind::Line } else { Kind::Secret });
            sheet = sheet.with(if v.get("optional") == Some(&Value::Bool(true)) { f } else { f.must() });
        }
        self.open_sheet(sheet, tx);
    }
}

pub fn view(app: &App, l: &Look) -> Vec<El> {
    let mut out = Vec::new();
    if app.conf("runtime.auto") == true {
        out.push(auto(app, l));
    }
    if app.got("acp").get("on") == Some(&Value::Bool(true)) {
        out.push(acp(app, l));
    }
    if app.conf("browser.enabled") == true {
        out.push(chrome(app, l));
    }
    out
}

fn yes(v: &Value, k: &str) -> bool {
    v.get(k) == Some(&Value::Bool(true))
}

fn auto(app: &App, l: &Look) -> El {
    let v = app.got("auto");
    if let Some(say) = app.unread("auto") {
        return part("How Auto picks", Vec::new(), vec![quiet(&say, l)], l);
    }
    let set = &v["settings"];
    let pair = |x: &[(&str, &str)]| -> Vec<(String, String)> { x.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect() };
    let mut rows = vec![
        setting(
            "goal",
            "It goes for",
            v.pointer(&format!("/goals/{}/hint", s(v, "goal"))).and_then(Value::as_str).unwrap_or_default(),
            segments(
                "goal",
                &pair(&[("cheap", "Cheap"), ("balanced", "Balanced"), ("best", "Best")]),
                s(v, "goal"),
                l,
                |s: &mut App, x: &str| {
                    s.auto_set(json!({ "goal": x }));
                },
            ),
            l,
        ),
        setting(
            "scout",
            "Look around first",
            "A cheap model finds where to start and tells the agent",
            segments(
                "scout",
                &pair(&[("off", "Never"), ("big", "Bigger tasks"), ("all", "Every task")]),
                s(set, "scout"),
                l,
                |s: &mut App, x: &str| {
                    s.auto_set(json!({ "scout": x }));
                },
            ),
            l,
        ),
    ];
    for (k, name, says) in [
        ("habits", "Learn from your picks", "It starts from what you pick yourself for each kind of task"),
        ("explore", "Try new models", "A new one gets a few small tasks before it's relied on"),
        ("escalate", "Hand over when it fails", "The task runs again on a stronger pick, beside the first"),
        ("best2", "Best of two", "With Best, two work side by side and the better one is marked"),
    ] {
        let on = yes(set, k);
        rows.push(setting(
            k,
            name,
            says,
            switch(&format!("auto-{k}"), name, on, l).on_press(move |s: &mut App| s.auto_set(json!({ k: !on }))),
            l,
        ));
    }
    rows.push(models(app, v, l));
    let tests: Vec<El> = v.get("projects").and_then(Value::as_array).into_iter().flatten().map(|p| test_of(app, p, l)).collect();
    if !tests.is_empty() {
        rows.push(text("The tests it runs after").font(theme::small_b()).color(l.t.mut_).mt(20.0).mb(2.0));
        rows.extend(tests);
    }
    rows.push(act("auto-reset", "Forget what it learned", l).ml(-8.0).mt(8.0).self_start().on_press(|s: &mut App| {
        s.sure("Forget what Auto learned from your tasks?", "It starts again from public benchmarks.", "Forget", |s| {
            s.act("router.reset", json!({}), "Forgotten", &AUTO);
        });
    }));
    part("How Auto picks", Vec::new(), rows, l)
}

/// Each model it may use, how likely it is to do the job, and whether you'd rather or never.
fn models(app: &App, v: &Value, l: &Look) -> El {
    let arms: Vec<&Value> = v.get("arms").and_then(Value::as_array).into_iter().flatten().collect();
    let mut c = col().key("arms").w_full().mt(16.0).child(text("Models").font(theme::small_b()).color(l.t.mut_).mb(2.0));
    let mut seen: Vec<String> = Vec::new();
    for a in arms {
        let rule = format!("{}:{}", s(a, "agent"), s(a, "model"));
        if seen.contains(&rule) {
            continue;
        }
        seen.push(rule.clone());
        let n = |k: &str| a.get(k).and_then(Value::as_f64).unwrap_or(0.0);
        let mut says = vec![format!("{:.0}% likely to work", n("chance") * 100.0)];
        if n("usd") > 0.0 {
            says.push(format!("about {}", super::spend::money(n("usd"), false)));
        }
        if n("minutes") > 0.0 {
            says.push(format!("{:.0} min", n("minutes").max(1.0)));
        }
        if n("n") > 0.0 {
            says.push(format!("{:.0} of your tasks", n("n")));
        }
        let now = if yes(a, "blocked") {
            "never"
        } else if yes(a, "preferred") {
            "prefer"
        } else {
            ""
        };
        let opts = [("never", "Never"), ("", "When it fits"), ("prefer", "Prefer")].map(|(a, b)| (a.to_owned(), b.to_owned()));
        let of = |k: &str| -> Vec<String> {
            let l = v.pointer(&format!("/settings/{k}")).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
            l.filter(|x| x.contains('@') || !(**x == *rule || x.starts_with(&format!("{rule}:")))).map(str::to_owned).collect()
        };
        let (blocked, prefer, key) = (of("blocked"), of("prefer"), format!("arm-{rule}"));
        let logo = crate::logos::of(s(a, "agent"), &l.t).unwrap_or((&icons::CREW, l.t.mut_));
        let pick = super::settings::chooses(&key, opts.to_vec(), now, l, move |s: &mut App, x: &str| {
            let (mut b, mut p) = (blocked.clone(), prefer.clone());
            match x {
                "never" => b.push(rule.clone()),
                "prefer" => p.push(rule.clone()),
                _ => {}
            }
            s.auto_set(json!({ "blocked": b, "prefer": p }));
        });
        c = c.child(line(&key, Some(ic(logo.0, 20.0, logo.1)), &s(a, "label").replace(" \u{b7} ", ", "), &says.join(", "), vec![pick], l));
    }
    let _ = app;
    c
}

fn test_of(app: &App, p: &Value, l: &Look) -> El {
    let (id, now) = (s(p, "id").to_owned(), s(p, "testCommand").to_owned());
    let key = format!("test {id}");
    let done = |id: String, key: String| {
        move |s: &mut App| {
            let Some(e) = s.typing.remove(&key) else { return };
            s.act("runtime.projectTest", json!({ "name": id, "testCommand": e.text.trim() }), "Saved", &AUTO);
        }
    };
    let right = if let Some(e) = app.typing.get(&key) {
        let k = key.clone();
        let (a, b) = (done(id.clone(), key.clone()), done(id.clone(), key.clone()));
        row()
            .gap(6.0)
            .child(
                el().w(260.0).h(l.tall(32.0)).px(12.0).center_y().radius(theme::round(8.0)).fill(l.t.up).child(
                    text_input(e, theme::row())
                        .single_line()
                        .key(format!("in-{key}"))
                        .label("Its test command")
                        .placeholder("npm test, or off", l.t.mut_)
                        .color(l.t.ink)
                        .w_full()
                        .on_edit_opt(move |s: &mut App| s.typing.get_mut(&k))
                        .on_submit(move |s: &mut App, _: &mut rune::Tx| a(s)),
                ),
            )
            .child(button("save", "Save", true, l).on_press(move |s: &mut App| b(s)))
    } else {
        let v = now.clone();
        act("change", if now.is_empty() { "What wisp finds" } else { &now }, l).on_press(move |s: &mut App, tx: &mut rune::Tx| {
            s.typing.insert(key.clone(), rune::TextEdit::new(v.clone()));
            tx.focus_when_shown(format!("in-{key}"), true);
        })
    };
    setting(&format!("test-{id}"), s(p, "name"), "", right, l).min_h(40.0).py(4.0)
}

fn acp(app: &App, l: &Look) -> El {
    let rows: Vec<El> = app.got("acp").get("agents").and_then(Value::as_array).into_iter().flatten().map(|a| theirs(app, a, l)).collect();
    let rows =
        if rows.is_empty() { vec![quiet("None added. There are dozens: Gemini CLI, Goose, Qwen Code, Amp and more.", l)] } else { rows };
    let more = button("acp-more", "Add one", false, l).on_press(|s: &mut App| {
        s.card = Some(super::Card::Registry);
        s.pop_q = rune::TextEdit::new("");
        s.read("registry", "acp.registry", json!({}));
    });
    part("Other agents", vec![more], rows, l)
}

fn theirs(app: &App, a: &Value, l: &Look) -> El {
    let (id, name) = (s(a, "id").to_owned(), s(a, "name").to_owned());
    let t = a.get("test").filter(|t| t.is_object());
    let on = yes(a, "enabled");
    let sign = a.get("signing").filter(|x| yes(x, "live"));
    let (word, c) = match t {
        _ if !on => ("Off", l.t.mut_),
        _ if yes(a, "testing") => ("Trying it", l.t.run),
        _ if sign.is_some() => ("Signing in", l.t.run),
        Some(t) if yes(t, "signedOut") => ("Signed out", l.t.ask),
        Some(t) if yes(t, "ok") => ("Ready", l.t.fin),
        Some(_) => ("Didn't start", l.t.bad),
        None => ("Not tried yet", l.t.mut_),
    };
    let methods: Vec<Value> = t.and_then(|t| t.get("methods")).and_then(Value::as_array).cloned().unwrap_or_default();
    let mut right = vec![row().gap(8.0).center_y().child(el().size(7.0, 7.0).radius(3.5).fill(c)).child(note(word, l))];
    let out = t.is_some_and(|t| yes(t, "signedOut")) && sign.is_none();
    if out && !methods.is_empty() {
        let (me, n, m) = (id.clone(), name.clone(), methods.clone());
        let key = format!("acp-in-{id}");
        let at = key.clone();
        right.push(button(&key, "Sign in", true, l).on_press(move |s: &mut App, tx: &mut rune::Tx| {
            if let [one] = m.as_slice() {
                return s.acp_in(&me, &n, one, tx);
            }
            let menu =
                m.iter().enumerate().fold(PopupMenu::new(), |p, (i, x)| p.item(PopupItem::new(format!("m-{i}"), s_or(x, "name", "id"))));
            let (me, n, m) = (me.clone(), n.clone(), m.clone());
            tx.popup_menu(menu, at.as_str(), move |s: &mut App, picked, tx| {
                if let Some(x) = picked.and_then(|p| p.strip_prefix("m-")).and_then(|i| i.parse::<usize>().ok()).and_then(|i| m.get(i)) {
                    s.acp_in(&me, &n, x, tx);
                }
            });
        }));
    }
    let (at, me, n, cmd, site) = (format!("acp-{id}"), id.clone(), name.clone(), s(a, "line").to_owned(), s(a, "website").to_owned());
    let key = at.clone();
    right.push(icon_button(&key, &icons::MORE, &format!("More for {name}"), l).on_press(move |_: &mut App, tx: &mut rune::Tx| {
        let mut m = PopupMenu::new()
            .item(PopupItem::new("test", "Try it again"))
            .item(PopupItem::new("edit", "Edit\u{2026}"))
            .item(PopupItem::new("on", if on { "Turn it off" } else { "Turn it on" }));
        if !site.is_empty() {
            m = m.item(PopupItem::new("site", "Open its page"));
        }
        m = m.separator().item(PopupItem::new("rm", "Remove\u{2026}").destructive(true));
        let (me, n, cmd, site) = (me.clone(), n.clone(), cmd.clone(), site.clone());
        tx.popup_menu(m, at.as_str(), move |s: &mut App, picked, tx| match picked {
            Some("test") => s.act("acp.test", json!({ "id": me }), "", &ACP),
            Some("on") => s.act("acp.update", json!({ "id": me, "enabled": !on }), "", &ACP),
            Some("site") => s.visit = Some(site.clone()),
            Some("edit") => {
                let me = me.clone();
                let sheet = Sheet::new(&format!("Edit {n}"), "Save", move |s, v| {
                    s.act("acp.update", json!({ "id": me, "name": v["name"], "command": v["command"] }), "Saved", &ACP);
                })
                .with(field("name", "Name", Kind::Line).must().is(&n))
                .with(field("command", "Command", Kind::Line).must().is(&cmd));
                s.open_sheet(sheet, tx);
            }
            Some("rm") => {
                let me = me.clone();
                s.sure(&format!("Remove {n}?"), "wisp forgets it and its keys. The program itself stays.", "Remove", move |s| {
                    s.act("acp.remove", json!({ "id": me }), "Removed", &ACP);
                });
            }
            _ => {}
        });
    }));
    let logo = crate::logos::of(&id, &l.t).unwrap_or((&icons::CREW, l.t.mut_));
    let mut out = col().key(format!("of-{id}")).w_full().child(line(&id, Some(ic(logo.0, 24.0, logo.1)), &name, s(a, "line"), right, l));
    if let Some(g) = a.get("signing").filter(|g| g.is_object()) {
        out = out.child(signing(app, &id, g, l));
    } else if let Some(e) = t.map(|t| s(t, "error")).filter(|e| on && !e.is_empty()) {
        out = out.child(words("why", e.to_owned(), theme::row(), l.t.bad).selectable(true).max_lines(4).pl(36.0).pb(8.0));
    }
    out
}

fn s_or(x: &Value, a: &str, b: &str) -> String {
    if s(x, a).is_empty() { s(x, b).to_owned() } else { s(x, a).to_owned() }
}

/// An agent's sign-in under way: its page, its code, and a place for one it gives you.
fn signing(app: &App, id: &str, g: &Value, l: &Look) -> El {
    let mut c = col().key("signing").w_full().pl(36.0).pb(12.0).gap(8.0);
    let bad = s(g, "error");
    if !bad.is_empty() {
        c = c.child(words("bad", bad.to_owned(), theme::row(), l.t.bad).selectable(true));
    }
    if !yes(g, "live") {
        return c;
    }
    let mut r = row().gap(8.0).center_y();
    let link = s(g, "link").to_owned();
    if link.is_empty() {
        r = r.child(super::ring(12.0, l)).child(note("Waiting for it", l));
    } else {
        r = r.child(button("page", "Open the sign-in page", true, l).on_press(move |s: &mut App| s.visit = Some(link.clone())));
    }
    if !s(g, "code").is_empty() {
        r = r.child(note("Its code", l)).child(text(s(g, "code").to_owned()).font(theme::strong().mono()).color(l.t.ink).selectable(true));
    }
    let me = id.to_owned();
    c = c.child(r.child(act("cancel", "Cancel", l).on_press(move |s: &mut App| s.act("acp.signInCancel", json!({ "id": me }), "", &ACP))));
    if yes(g, "input") {
        let key = format!("acp code {id}");
        let none = rune::TextEdit::new("");
        let e = app.typing.get(&key).unwrap_or(&none);
        let (k, me) = (key.clone(), id.to_owned());
        c = c.child(
            el().w(300.0).h(l.tall(32.0)).px(12.0).center_y().radius(theme::round(8.0)).fill(l.t.up).child(
                text_input(e, theme::row())
                    .single_line()
                    .key(format!("in-{key}"))
                    .label("The code it gave you")
                    .placeholder("Paste the code it gave you", l.t.mut_)
                    .color(l.t.ink)
                    .w_full()
                    .on_edit(move |s: &mut App| s.typing.entry(k.clone()).or_insert_with(|| rune::TextEdit::new("")))
                    .on_submit(move |s: &mut App, _: &mut rune::Tx| {
                        let words = s.typing.remove(&key).map_or_default(|e| e.text.clone());
                        s.act("acp.signInInput", json!({ "id": me, "text": words }), "", &ACP);
                    }),
            ),
        );
    }
    c
}

/// Every agent the protocol's own list has for this computer.
pub fn registry(app: &App, l: &Look) -> El {
    let q = app.pop_q.text.trim().to_lowercase();
    let mut c = col().key("registry").w_full();
    if let Some(say) = app.unread("registry") {
        c = c.child(quiet(&say, l));
    }
    let v = app.got("registry");
    for e in v.get("entries").and_then(Value::as_array).into_iter().flatten() {
        if !q.is_empty() && !format!("{} {}", s(e, "name"), s(e, "description")).to_lowercase().contains(&q) {
            continue;
        }
        let (id, name) = (s(e, "id").to_owned(), s(e, "name").to_owned());
        let has = e.get("added").and_then(Value::as_str).is_some();
        let right = if has {
            note("Added", l)
        } else {
            let id = id.clone();
            button("add", "Add", false, l)
                .on_press(move |s: &mut App| s.act("acp.add", json!({ "registry": id, "env": [] }), &format!("{name} is added"), &ACP))
        };
        c = c.child(line(&id, None, s(e, "name"), s(e, "description"), vec![right], l).shrink_by(0.0));
    }
    if let Some(e) = v.get("error").and_then(Value::as_str) {
        c = c.child(quiet(e, l));
    }
    let find = el().w_full().h(l.tall(32.0)).px(12.0).center_y().radius(theme::round(8.0)).fill(l.t.up).shrink_by(0.0).child(
        text_input(&app.pop_q, theme::row())
            .single_line()
            .key("registry-q")
            .label("Search agents")
            .placeholder("Search", l.t.mut_)
            .color(l.t.ink)
            .w_full()
            .on_edit(|s: &mut App| &mut s.pop_q),
    );
    let foot = row()
        .w_full()
        .gap(8.0)
        .center_y()
        .shrink_by(0.0)
        .child(act("own", "Add one by its command", l).ml(-8.0).on_press(|s: &mut App, tx: &mut rune::Tx| {
            s.card = None;
            s.acp_command(tx);
        }))
        .child(el().grow(1.0))
        .child(button("registry-end", "Done", false, l).on_press(|s: &mut App| s.card = None));
    let list = col()
        .key("found")
        .w_full()
        .h((l.height - 330.0).clamp(160.0, 420.0))
        .px(12.0)
        .mx(-12.0)
        .scroll(rune::ScrollSpec::default())
        .child(c);
    super::desk::card("Other agents", 560.0, col().w_full().gap(12.0).child(find).child(list).child(foot), |s| s.card = None, l)
}

fn chrome(app: &App, l: &Look) -> El {
    let mut rows = Vec::new();
    for p in app.got("pairs").get("pairs").and_then(Value::as_array).into_iter().flatten() {
        let id = s(p, "id").to_owned();
        let asks = asks(p, crate::state::now_ms());
        if !asks && !matches!(s(p, "state"), "paired" | "allowed") {
            continue;
        }
        let used = p.get("last_used").or_else(|| p.get("lastUsed")).and_then(Value::as_i64).filter(|t| *t > 0);
        let says = if asks {
            format!("It wants to start tasks. Allow it only if Chrome shows {}", s(p, "code"))
        } else {
            used.map_or_else(|| "Not used yet".to_owned(), |t| format!("Used {}", super::ago(t)))
        };
        let (a, b, c) = (id.clone(), id.clone(), id.clone());
        let right = if asks {
            vec![
                act("no", "Don't", l).on_press(move |s: &mut App| s.act("browser.deny", json!({ "id": a }), "", &["pairs"])),
                button("yes", "Allow", true, l)
                    .on_press(move |s: &mut App| s.act("browser.allow", json!({ "id": b }), "It may start tasks", &["pairs"])),
            ]
        } else {
            vec![icon_button("off", &icons::X, "Remove it", l).on_press(move |s: &mut App| {
                s.act("browser.revoke", json!({ "id": c }), "It can't start tasks any more", &["pairs"]);
            })]
        };
        rows.push(line(&id, None, s(p, "name"), &says, right, l));
    }
    if rows.is_empty() {
        rows.push(quiet("No browser paired yet: press the wisp icon in Chrome.", l));
    }
    let get = act("store", "Get it for Chrome", l).mr(-8.0).on_press(|s: &mut App| s.visit = Some(STORE.to_owned()));
    part("wisp for Chrome", vec![get], rows, l)
}
