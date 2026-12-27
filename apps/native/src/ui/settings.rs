//! Settings: what they're about beside one part of them, each changed where it stands.

use rune::{El, col, el, row, text, text_input};
use serde_json::{Value, json};
use wisp_view::model::s;

use super::{Look, button, header, ic, words};
use crate::desk::{Kind, Sheet, field};
use crate::icons;
use crate::settings::{PARTS, Part, about, choice, group, name_of, needs, unset};
use crate::state::{App, Page};
use crate::theme;

/// A choice with more names than fit on a line opens as a list.
const IN_A_ROW: usize = 34;

pub fn view(app: &App, part: Part, l: &Look) -> El {
    let q = app.setting_q.text.trim().to_lowercase();
    let body = if q.is_empty() { one_part(app, part, l) } else { found(app, &q, l) };
    let title = if q.is_empty() { name_of(part) } else { "Settings" };
    let inner = col().w_full().child(words("line", title, theme::title(), l.t.ink).mb(6.0)).children(body);
    let pad = if snug(l) { 16.0 } else { 24.0 };
    let page = col().key(format!("part-{title}")).grow(1.0).min_w(0.0).h_full().scroll(rune::ScrollSpec::default()).child(
        row()
            .w_full()
            .justify_center()
            .child(inner.w_full().max_w(super::COLUMN + pad * 2.0).px(pad).pt(if l.phone { 8.0 } else { 24.0 }).pb(48.0)),
    );
    let foot = if part == Part::Past && q.is_empty() { super::olds::foot(app, l) } else { None };
    let page = col().grow(1.0).min_w(0.0).h_full().child(page.min_h(0.0)).children(foot.map(|f| {
        let wide = f.w_full().max_w(super::COLUMN + pad * 2.0).px(pad).pt(12.0).pb(20.0);
        row().key("foot").w_full().shrink_by(0.0).justify_center().child(wide)
    }));
    let bar = header(None, None, Vec::new(), l);
    if snug(l) {
        return col().w_full().h_full().child(bar).child(chooser(app, part, l)).child(page);
    }
    col().w_full().h_full().child(bar).child(row().w_full().grow(1.0).min_h(0.0).child(index(app, part, l)).child(page))
}

/// No room for the parts beside the page: a phone, a tablet held upright, a narrow window.
fn snug(l: &Look) -> bool {
    l.phone || l.width - l.side < 760.0
}

/// A phone has no keyboard, so no keys to change. A tablet may have one.
fn has_keys(l: &Look) -> bool {
    !(l.phone && l.finger)
}

/// No room beside the page: the open part's name is over it, for the list of them, and the search beside it.
fn chooser(app: &App, part: Part, l: &Look) -> El {
    let keys = has_keys(l);
    let name = row()
        .key("parts")
        .role("button")
        .label(format!("{}. Choose another part", name_of(part)))
        .focusable(true)
        .h(l.tall(32.0))
        .px(12.0)
        .gap(8.0)
        .center_y()
        .shrink_by(0.0)
        .radius(theme::round(8.0))
        .fill(l.t.up)
        .hover_fill(l.t.hov)
        .child(text(name_of(part)).font(theme::row_b()).color(l.t.ink).nowrap())
        .child(ic(&icons::CHEV, 12.0, l.t.mut_))
        .on_press(move |_: &mut App, tx: &mut rune::Tx| {
            let mut m = rune::PopupMenu::new();
            for (i, g) in PARTS.iter().enumerate() {
                if i > 0 {
                    m = m.separator();
                }
                for (p, name) in g.iter().filter(|x| keys || x.0 != Part::Keys) {
                    m = m.item(rune::PopupItem::new(*name, *name).checked(*p == part));
                }
            }
            tx.popup_menu(m, "parts", |s: &mut App, picked, _| {
                if let Some((p, _)) = PARTS.iter().flat_map(|g| g.iter()).find(|x| Some(x.1) == picked) {
                    s.setting_q = rune::TextEdit::new("");
                    s.go(Page::Settings(*p));
                }
            });
        });
    row().key("choose").w_full().px(16.0).py(4.0).gap(8.0).center_y().shrink_by(0.0).child(name).child(seek(app, l).grow(1.0).min_w(0.0))
}

/// What finds a setting by its words.
fn seek(app: &App, l: &Look) -> El {
    row()
        .key("setting-search")
        .w_full()
        .h(l.tall(32.0))
        .px(12.0)
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .fill(l.t.up)
        .shrink_by(0.0)
        .child(ic(&icons::SEARCH, 16.0, l.t.mut_))
        .child(
            text_input(&app.setting_q, theme::row())
                .single_line()
                .key("setting-q")
                .py(2.0)
                .label("Search settings")
                .placeholder("Search", l.t.mut_)
                .color(l.t.ink)
                .grow(1.0)
                .min_w(0.0)
                .on_edit(|s: &mut App| &mut s.setting_q),
        )
}

fn index(app: &App, part: Part, l: &Look) -> El {
    let searching = !app.setting_q.text.trim().is_empty();
    let mut c = col().key("index").w(212.0).shrink_by(0.0).h_full().pl(24.0).pr(8.0).pt(24.0).pb(20.0).scroll(rune::ScrollSpec::default());
    c = c.child(seek(app, l).mb(8.0));
    for (i, g) in PARTS.iter().enumerate() {
        let mut list = col().key(format!("g-{i}")).w_full().mb(12.0).shrink_by(0.0);
        for (p, name) in *g {
            let (p, on) = (*p, *p == part && !searching);
            let mut r = row()
                .key(format!("part-{name}"))
                .role("tab")
                .checked(on)
                .label(*name)
                .focusable(true)
                .w_full()
                .h(l.tall(32.0))
                .px(12.0)
                .center_y()
                .radius(theme::round(8.0))
                .my(1.0)
                .hover_fill(l.t.up)
                .gap(8.0)
                .child(ic(mark(p), 16.0, if on { l.t.ink } else { l.t.mut_ }))
                .child(
                    text(*name).font(if on { theme::row_b() } else { theme::row() }).color(if on { l.t.ink } else { l.t.mut_ }).truncate(),
                );
            if on {
                r = r.fill(l.t.up);
            }
            list = list.child(r.on_press(move |s: &mut App| {
                s.setting_q = rune::TextEdit::new("");
                s.go(Page::Settings(p));
            }));
        }
        c = c.child(list);
    }
    c
}

fn mark(p: Part) -> &'static rune::Icon {
    match p {
        Part::General => &icons::GEAR,
        Part::Look => &icons::PAINT,
        Part::Answers => &icons::ANSWER,
        Part::Calls => &icons::CALL,
        Part::Notifications => &icons::BELL,
        Part::Privacy => &icons::LOCK,
        Part::Agents => &icons::SPARK,
        Part::Usage => &icons::GAUGE,
        Part::Memory => &icons::BULB,
        Part::Tasks => &icons::LIST,
        Part::Past => &icons::CLOCK,
        Part::Pulls => &icons::BRANCH,
        Part::Worktrees => &icons::TREE,
        Part::Computers => &icons::PC,
        Part::Sandboxes => &icons::BOX,
        Part::Grid => &icons::CLOUD,
        Part::Connectors => &icons::PLUG,
        Part::Secrets => &icons::KEY,
        Part::Messages => &icons::MAIL,
        Part::Plugins => &icons::PIECE,
        Part::Setup => &icons::FILE,
        Part::Keys => &icons::KEYS,
    }
}

/// What a part's own page has besides wisp's settings, for the search to find.
const OWN: [(Part, &str, &str); 16] = [
    (Part::Look, "Light or dark", "Or as the system is"),
    (Part::Look, "Theme", "Colours, appearance: GitHub, Dracula, Tokyo Night, Catppuccin, Gruvbox, Glass, Horizon, Fern"),
    (Part::Look, "Text size", "Larger or smaller words, zoom"),
    (Part::General, "Check spelling", "As you write"),
    (Part::General, "Dictate into the prompt", "The microphone, your voice"),
    (Part::General, "Updates", "The version this is, and what's out"),
    (Part::Privacy, "Anonymous usage", "Statistics and errors sent to the people who make wisp: telemetry"),
    (Part::Agents, "Agents and accounts", "Signing in, keys, models, other agents"),
    (Part::Usage, "Usage", "What tasks cost, prices, limits"),
    (Part::Past, "Past sessions", "Import your history with Claude Code, Codex and other agents, and bring it in here"),
    (Part::Computers, "Computers", "Other computers, your phone"),
    (Part::Sandboxes, "Sandboxes", "The ones there are, their variables, Docker or your own cloud"),
    (Part::Secrets, "Secrets", "API keys, tokens and passwords, environment variables, 1Password"),
    (Part::Plugins, "Plugins", "Yours, and what wisp is made of"),
    (Part::Setup, "Setup file", "wisp.yml, export and apply"),
    (Part::Keys, "Keys", "Keyboard shortcuts, yours to change"),
];

fn found(app: &App, q: &str, l: &Look) -> Vec<El> {
    let mut rows: Vec<(Part, El)> = Vec::new();
    for x in &app.settings {
        let Some((p, name, says)) = about(x).filter(|_| shows(app, x)) else { continue };
        let all = format!("{name} {says} {}", name_of(p)).to_lowercase();
        if q.split(' ').all(|w| all.contains(w)) {
            rows.push((p, one(app, x, l)));
        }
    }
    for (p, name, says) in OWN.into_iter().filter(|x| has_keys(l) || x.0 != Part::Keys) {
        let all = format!("{name} {says} {}", name_of(p)).to_lowercase();
        if q.split(' ').all(|w| all.contains(w)) {
            let go = button(&format!("to-{name}"), "Show", false, l).on_press(move |s: &mut App| {
                s.setting_q = rune::TextEdit::new("");
                s.go(Page::Settings(p));
            });
            rows.push((p, setting(name, name, says, go, l)));
        }
    }
    rows.sort_by_key(|x| x.0 as u8);
    if rows.is_empty() {
        return vec![super::desk::quiet("No setting by those words", l)];
    }
    let mut out: Vec<El> = Vec::new();
    let mut at = None;
    for (p, r) in rows {
        if at != Some(p) {
            at = Some(p);
            out.push(text(name_of(p)).font(theme::small_b()).color(l.t.mut_).mt(24.0).mb(2.0));
        }
        out.push(r);
    }
    out
}

/// The settings of a group, as its lines; none of it here: nothing.
#[must_use]
pub fn group_of(app: &App, name: &str, l: &Look) -> Option<El> {
    let mut list: Vec<(usize, &Value)> =
        app.settings.iter().map(|x| (group(s(x, "key")), x)).filter(|(g, x)| g.1 == name && shows(app, x)).map(|(g, x)| (g.2, x)).collect();
    list.sort_by_key(|x| x.0);
    let mut lines: Vec<El> = Vec::new();
    for (_, x) in list {
        lines.push(one(app, x, l));
        if s(x, "key") == "voice.cloud" {
            lines.extend(cloud_key(app, l));
        }
    }
    (!lines.is_empty()).then(|| super::desk::part(name, Vec::new(), lines, l))
}

/// The key of the service that hears you.
fn cloud_key(app: &App, l: &Look) -> Option<El> {
    let c = app.got("voice").get("cloud")?;
    let (name, secret) = (s(c, "name").to_owned(), s(c, "secret").to_owned());
    let has = c.get("key").and_then(Value::as_bool) == Some(true);
    let says = match s(c, "trouble") {
        "" if has => String::new(),
        "" => "Until there is one, this computer hears you".to_owned(),
        t => format!("{t}. This computer hears you until it works"),
    };
    let go = button("cloud-key", if has { "Change" } else { "Add" }, false, l).on_press(move |a: &mut App, tx: &mut rune::Tx| {
        let secret = secret.clone();
        let sheet = Sheet::new(&format!("{name} key"), "Save", move |a, v| {
            a.act("secrets.set", json!({ "name": secret, "value": s(&v, "value") }), "Saved", &["voice", "secrets"]);
        })
        .note(format!("From your account at {name}. It stays in a file only you can read, and goes to {name} only."))
        .with(field("value", "Key", Kind::Secret).must());
        a.open_sheet(sheet, tx);
    });
    Some(setting("cloud-key", &format!("Your {} key", s(c, "name")), &says, go, l))
}

/// One setting beside what it's about.
#[must_use]
pub fn line_of(app: &App, key: &str, l: &Look) -> Option<El> {
    app.settings.iter().find(|x| s(x, "key") == key).map(|x| one(app, x, l))
}

/// It's a line here, and what it hangs on is on.
fn shows(app: &App, x: &Value) -> bool {
    // an editor and a terminal open where the files are
    let elsewhere = ["settings.editor", "terminal.terminal", "terminal.command"];
    about(x).is_some()
        && (app.is_local() || !elsewhere.contains(&s(x, "key")))
        && needs(s(x, "key")).is_none_or(|(k, v)| {
            let now = app.conf(k);
            now.as_str().map_or_else(|| now.as_bool() == Some(v == "true"), |t| t == v)
        })
}

/// Groups a part's own page puts where they belong.
const PLACED: [&str; 5] = ["New tasks", "Cleaning up", "Learning", "Limits", "When this computer is busy"];

/// The part's own page and its settings, a group after a group.
fn one_part(app: &App, part: Part, l: &Look) -> Vec<El> {
    let mut rows = super::parts::view(app, part, l);
    let mut names: Vec<(usize, &str)> = app
        .settings
        .iter()
        .filter(|x| about(x).is_some_and(|a| a.0 == part))
        .map(|x| group(s(x, "key")))
        .filter(|g| g.1 != "Beside its own" && !PLACED.contains(&g.1))
        .map(|g| (g.0, g.1))
        .collect();
    names.sort_unstable();
    names.dedup();
    let first = rows.is_empty();
    for (i, (_, name)) in names.into_iter().enumerate() {
        rows.extend(group_of(app, name, l).map(|g| if first && i == 0 { g.mt(12.0) } else { g }));
    }
    rows.extend(super::parts::after(app, part, l));
    if app.settings.is_empty() && rows.is_empty() {
        rows.push(super::desk::quiet("One moment", l));
    }
    rows
}

/// A name, what it does under it, and what changes it at the end.
#[must_use]
pub fn setting(key: &str, name: &str, says: &str, control: El, l: &Look) -> El {
    let mut words = col().grow(1.0).min_w(0.0).child(text(name.to_owned()).font(theme::row_b()).color(l.t.ink).wrap().w_full());
    if !says.is_empty() {
        words = words.child(text(says.to_owned()).font(theme::row()).color(l.t.mut_).wrap().w_full());
    }
    row().key(format!("row-{key}")).w_full().min_h(56.0).py(8.0).gap(24.0).center_y().child(words).child(control.shrink_by(0.0))
}

/// One of a few, side by side.
pub fn segments(key: &str, list: &[(String, String)], now: &str, l: &Look, pick: impl Fn(&mut App, &str) + Clone + 'static) -> El {
    // side by side they'd leave the words beside them no room
    let wide: usize = list.iter().map(|x| x.1.chars().count() * 7 + 24).sum();
    #[allow(clippy::cast_precision_loss)] // a few hundred
    if l.phone && wide as f32 > l.width * 0.45 {
        return chooses(key, list.to_vec(), now, l, pick);
    }
    let mut r = row().key(format!("set-{key}")).role("radiogroup").padding(2.0).gap(2.0).radius(theme::round(8.0)).fill(l.t.up);
    for (v, name) in list {
        let (on, v2, pick) = (*v == now, v.clone(), pick.clone());
        let mut b = el()
            .key(format!("set-{key}-{v}"))
            .role("radio")
            .checked(on)
            .label(name.clone())
            .focusable(true)
            .h(l.tall(28.0))
            .min_w(l.tall(0.0))
            .px(12.0)
            .center()
            .radius(theme::round(8.0))
            .child(text(name.clone()).font(theme::small_b()).color(if on { l.t.ink } else { l.t.mut_ }).nowrap());
        if on {
            b = b.fill(if l.t.dark { l.t.line } else { l.t.bg });
        }
        r = r.child(b.on_press(move |s: &mut App| pick(s, &v2)));
    }
    r
}

/// What something is now, on a button that opens the rest.
pub fn shown(key: &str, mark: Option<(&'static rune::Icon, rune::Color)>, says: String, l: &Look) -> El {
    row()
        .key(key.to_owned())
        .role("button")
        .label(says.clone())
        .focusable(true)
        .h(l.tall(32.0))
        .pl(if mark.is_some() { 8.0 } else { 12.0 })
        .pr(8.0)
        .gap(8.0)
        .center_y()
        .radius(theme::round(8.0))
        .fill(l.t.up)
        .hover_fill(l.t.hov)
        .max_w(if mark.is_some() { 300.0 } else { 260.0 })
        .children(mark.map(|m| ic(m.0, 16.0, m.1).shrink_by(0.0)))
        .child(text(says).font(theme::row()).color(l.t.ink).truncate().shrink().min_w(0.0))
        .child(ic(&icons::CHEV, 12.0, l.t.mut_).rotate(std::f32::consts::FRAC_PI_2))
}

/// One of many: what it is now, and a list of the rest.
pub fn chooses(key: &str, list: Vec<(String, String)>, now: &str, l: &Look, pick: impl Fn(&mut App, &str) + Clone + 'static) -> El {
    let shown = list.iter().find(|x| x.0 == now).map_or_else(|| "Not set".to_owned(), |x| x.1.clone());
    let (k, now) = (format!("set-{key}"), now.to_owned());
    let open = k.clone();
    self::shown(&k, None, shown, l).on_press(move |_: &mut App, tx: &mut rune::Tx| {
        let mut m = rune::PopupMenu::new();
        for (v, name) in &list {
            m = m.item(rune::PopupItem::new(format!("v-{v}"), name.clone()).checked(*v == now));
        }
        let pick = pick.clone();
        tx.popup_menu(m, open.as_str(), move |s: &mut App, picked, _| {
            if let Some(v) = picked.and_then(|p| p.strip_prefix("v-")) {
                pick(s, v);
            }
        });
    })
}

fn one(app: &App, x: &Value, l: &Look) -> El {
    let key = s(x, "key").to_owned();
    let Some((_, name, says)) = about(x) else { return el() };
    let d = x.get("decl").unwrap_or(&Value::Null);
    let now = x.get("value").unwrap_or(&Value::Null);
    let ty = s(d, "type");
    let k = key.clone();
    if let Some((list, now)) = app.list_for(&key, now) {
        let int = ty == "int";
        return setting(
            &key,
            &name,
            &says,
            chooses(&key, list, &now, l, move |s: &mut App, v: &str| {
                s.set(&k, &if int { json!(v.parse::<i64>().unwrap_or_default()) } else { json!(v) });
            }),
            l,
        );
    }
    let control = match ty {
        _ if key == wisp_call_api::VOICE => {
            super::voices::choose(app, &key, crate::voices::all(), app.usual_voice().id, l, |s: &mut App, v: &str| s.pick_voice(v))
        }
        "bool" => {
            let on = now.as_bool() == Some(true);
            switch(&format!("set-{key}"), &name, on, l).on_press(move |s: &mut App| s.set(&k, &json!(!on)))
        }
        "enum" => {
            let vals: Vec<&str> = d.get("values").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
            let now = now.as_str().unwrap_or_else(|| unset(&key));
            if vals.len() == 2 && vals.contains(&"on") && vals.contains(&"off") {
                let on = now == "on";
                switch(&format!("set-{key}"), &name, on, l).on_press(move |s: &mut App| s.set(&k, &json!(if on { "off" } else { "on" })))
            } else {
                let named = |v: &str| app.agents.iter().find(|a| a.id == v).map_or_else(|| choice(&key, v), |a| a.name.clone());
                let list: Vec<(String, String)> = vals.iter().map(|v| ((*v).to_owned(), named(v))).collect();
                let long = list.iter().map(|x| x.1.chars().count() + 3).sum::<usize>() > IN_A_ROW || snug(l);
                let set = move |s: &mut App, v: &str| s.set(&k, &json!(v));
                if long { chooses(&key, list, now, l, set) } else { segments(&key, &list, now, l, set) }
            }
        }
        _ if d.get("secret") == Some(&Value::Bool(true)) => text("Kept secret").font(theme::row()).color(l.t.mut_),
        "json" => text(if now.as_array().is_some_and(|a| !a.is_empty()) || now.as_object().is_some_and(|o| !o.is_empty()) {
            "Set"
        } else {
            "None"
        })
        .font(theme::row())
        .color(l.t.mut_),
        _ => typed(app, &key, &name, now, ty != "string", l),
    };
    setting(&key, &name, &says, control, l)
}

/// What an empty one means.
fn empty(key: &str) -> &'static str {
    match key {
        "settings.timeZone" => "This computer's",
        "git.cloneDir" => "Beside your others",
        "terminal.command" => "Write it",
        _ => "Not set",
    }
}

/// A value you type: it's saved with Return or its button, never by leaving.
fn typed(app: &App, key: &str, name: &str, now: &Value, number: bool, l: &Look) -> El {
    let shown = now.as_str().map_or_else(|| if now.is_null() { String::new() } else { now.to_string() }, str::to_owned);
    let Some(e) = app.typing.get(key) else {
        let (k, v) = (key.to_owned(), shown.clone());
        let none = shown.is_empty();
        return row()
            .key(format!("set-{key}"))
            .role("button")
            .label(format!("{name}: {}", if none { empty(key) } else { shown.as_str() }))
            .focusable(true)
            .min_w(l.tall(0.0))
            .max_w(260.0)
            .h(l.tall(32.0))
            .px(12.0)
            .center_y()
            .radius(theme::round(8.0))
            .fill(l.t.up)
            .hover_fill(l.t.hov)
            .child(
                text(if none { empty(key).to_owned() } else { shown })
                    .font(theme::row())
                    .color(if none { l.t.mut_ } else { l.t.ink })
                    .truncate(),
            )
            .on_press(move |s: &mut App, tx: &mut rune::Tx| {
                s.typing.insert(k.clone(), rune::TextEdit::new(v.clone()));
                tx.focus_when_shown(format!("in-{k}"), true);
            });
    };
    let (a, b, c) = (key.to_owned(), key.to_owned(), key.to_owned());
    row()
        .key(format!("set-{key}"))
        .gap(6.0)
        .center_y()
        .child(
            el().w(190.0).h(l.tall(32.0)).px(12.0).center_y().radius(theme::round(8.0)).fill(l.t.up).child(
                text_input(e, theme::row())
                    .single_line()
                    .key(format!("in-{key}"))
                    .label(name.to_owned())
                    .color(l.t.ink)
                    .w_full()
                    .on_edit_opt(move |s: &mut App| s.typing.get_mut(&a))
                    .on_submit(move |s: &mut App, _: &mut rune::Tx| s.set_typed(&b, number)),
            ),
        )
        .child(button(&format!("save-{key}"), "Save", true, l).on_press(move |s: &mut App| s.set_typed(&c, number)))
}

#[must_use]
pub fn switch(key: &str, name: &str, on: bool, l: &Look) -> El {
    let look = row()
        .w(40.0)
        .h(24.0)
        .px(4.0)
        .center_y()
        .radius(theme::round(12.0))
        .fill(if on { l.t.fin } else { l.t.line })
        .child(el().w(if on { 16.0 } else { 0.0 }))
        .child(el().size(18.0, 18.0).radius(9.0).fill(if on { l.t.bg } else { l.t.mut_ }));
    // a finger gets more to press than it sees
    row()
        .key(key.to_owned())
        .role("switch")
        .label(name.to_owned())
        .checked(on)
        .focusable(true)
        .h(l.tall(24.0))
        .min_w(l.tall(40.0))
        .center_y()
        .radius(theme::round(12.0))
        .child(look)
}
