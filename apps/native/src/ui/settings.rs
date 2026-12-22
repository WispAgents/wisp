//! Every setting this wisp has, by what it's about, each changed where it stands.

use rune::{El, col, el, row, text, text_input};
use serde_json::{Value, json};
use wisp_view::model::s;

use super::lists::page;
use super::{Look, button};
use crate::link::For;
use crate::state::App;
use crate::theme;

/// The plugins' names as people say them; one not here is its own name.
fn about(owner: &str) -> String {
    let id = owner.strip_prefix("wisp.").unwrap_or(owner);
    let known = [
        ("runtime", "Tasks and agents"),
        ("settings", "wisp"),
        ("budget", "Usage and limits"),
        ("worktrees", "Worktrees"),
        ("machine", "This computer"),
        ("sandbox", "Sandboxes"),
        ("terminal", "Terminal and preview"),
        ("ship", "Pull requests"),
        ("channels", "Messages from outside"),
        ("grid-client", "wisp Grid"),
        ("acp", "Other agents"),
    ];
    known.iter().find(|k| k.0 == id).map_or_else(|| capital(&id.replace('-', " ")), |k| k.1.to_owned())
}

/// "Name: what it does" as its two halves, without the notes wisp's own developers keep in brackets.
fn halves(title: &str) -> (String, String) {
    let mut t = title.to_owned();
    let mut from = 0;
    while let Some(a) = t[from..].find('(').map(|i| i + from) {
        let Some(b) = t[a..].find(')').map(|i| i + a) else { break };
        if t[a..b].contains("ADR-") || t[a..b].contains("the owner") {
            t.replace_range(t[..a].trim_end().len()..=b, "");
            from = a.saturating_sub(1).min(t.len());
            while !t.is_char_boundary(from) {
                from -= 1;
            }
        } else {
            from = b;
        }
    }
    let (name, says) = t.split_once(": ").filter(|(a, _)| a.len() < 60).unwrap_or((&t, ""));
    (name.to_owned(), capital(says))
}

fn capital(x: &str) -> String {
    let mut c = x.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

impl App {
    pub fn set(&mut self, key: &str, value: &Value) {
        for x in self.settings.iter_mut().filter(|x| s(x, "key") == key) {
            x["value"] = value.clone();
        }
        self.typing.remove(key);
        self.link.cmd("settings.set", json!({ "key": key, "value": value }), For::Settings);
    }

    /// Takes what was typed for a setting: a number stays a number.
    fn set_typed(&mut self, key: &str, number: bool) {
        let Some(t) = self.typing.get(key).map(|e| e.text.trim().to_owned()) else { return };
        let v =
            if number { t.parse::<i64>().map(|n| json!(n)).or_else(|_| t.parse::<f64>().map(|n| json!(n))).ok() } else { Some(json!(t)) };
        match v {
            Some(v) => self.set(key, &v),
            None => self.say(format!("{t} isn't a number")),
        }
    }
}

pub fn view(app: &App, l: &Look) -> El {
    let q = app.setting_q.text.trim().to_lowercase();
    let mut groups: Vec<(String, Vec<&Value>)> = Vec::new();
    for x in &app.settings {
        let name = about(s(x, "owner"));
        let title = x.pointer("/decl/title").and_then(Value::as_str).unwrap_or_default();
        if !q.is_empty() && !q.split(' ').all(|w| title.to_lowercase().contains(w) || name.to_lowercase().contains(w)) {
            continue;
        }
        match groups.iter_mut().find(|g| g.0 == name) {
            Some(g) => g.1.push(x),
            None => groups.push((name, vec![x])),
        }
    }
    groups.sort_by_key(|g| (std::cmp::Reverse(g.1.len()), g.0.clone()));
    let mut rows = vec![
        super::home::section("The wisp this window shows", vec![super::here::field(app, l)], l).mt(0.0).mb(24.0),
        el().key("setting-search").w_full().px(14.0).py(9.0).radius(10.0).fill(l.t.up).child(
            text_input(&app.setting_q, theme::ROW)
                .single_line()
                .key("setting-q")
                .label("Search settings")
                .placeholder("Search settings", l.t.mut_)
                .color(l.t.ink)
                .w_full()
                .on_edit(|s: &mut App| &mut s.setting_q),
        ),
    ];
    for (name, list) in &groups {
        rows.push(super::home::section(name, list.iter().map(|x| one(app, x, l)).collect(), l));
    }
    if groups.is_empty() && !app.settings.is_empty() {
        rows.push(text("No setting by those words").font(theme::ROW).color(l.t.mut_).mt(20.0));
    }
    page("settings", "Settings", &format!("For the wisp at {}", crate::here::short(&app.here.url)), rows, l)
}

fn one(app: &App, x: &Value, l: &Look) -> El {
    let key = s(x, "key").to_owned();
    let d = x.get("decl").unwrap_or(&Value::Null);
    let (name, says) = halves(s(d, "title"));
    let name = name.as_str();
    let now = x.get("value").unwrap_or(&Value::Null);
    let ty = s(d, "type");
    let k = key.clone();
    let control = match ty {
        "bool" => {
            let on = now.as_bool() == Some(true);
            switch(&format!("set-{key}"), name, on, l).on_press(move |s: &mut App| s.set(&k, &json!(!on)))
        }
        "enum" => {
            let mut r = row().gap(4.0).flex_wrap().justify_end().max_w(300.0);
            for v in d.get("values").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
                let (k, v2) = (key.clone(), v.to_owned());
                let on = now.as_str() == Some(v);
                let word = if v.is_empty() { "default" } else { v };
                r = r.child(
                    text(word.to_owned())
                        .key(format!("set-{key}-{v}"))
                        .role("radio")
                        .focusable(true)
                        .font(theme::SMALL_B)
                        .color(if on { l.t.bg } else { l.t.mut_ })
                        .px(10.0)
                        .py(5.0)
                        .radius(7.0)
                        .fill(if on { l.t.ink } else { l.t.up })
                        .on_press(move |s: &mut App| s.set(&k, &json!(v2))),
                );
            }
            r
        }
        _ if d.get("secret") == Some(&Value::Bool(true)) => text("Kept secret").font(theme::ROW).color(l.t.mut_),
        "json" => text(if now.as_array().is_some_and(|a| !a.is_empty()) || now.as_object().is_some_and(|o| !o.is_empty()) {
            "Set"
        } else {
            "None"
        })
        .font(theme::ROW)
        .color(l.t.mut_),
        _ => typed(app, &key, name, now, ty != "string", l),
    };
    let mut words = col().grow(1.0).min_w(0.0).child(text(name.to_owned()).font(theme::ROW).color(l.t.ink).wrap().w_full());
    if !says.is_empty() {
        words = words.child(text(says).font(theme::SMALL).color(l.t.mut_).wrap().w_full());
    }
    row().key(format!("row-{key}")).w_full().py(11.0).gap(24.0).items_start().child(words).child(control.shrink_by(0.0))
}

/// A value you type: it's saved with Return or its button, never by leaving.
fn typed(app: &App, key: &str, name: &str, now: &Value, number: bool, l: &Look) -> El {
    let shown = now.as_str().map_or_else(|| if now.is_null() { String::new() } else { now.to_string() }, str::to_owned);
    let Some(e) = app.typing.get(key) else {
        let (k, v) = (key.to_owned(), shown.clone());
        let word = if shown.is_empty() { "Not set".to_owned() } else { shown };
        return row()
            .key(format!("set-{key}"))
            .role("button")
            .label(format!("Change {name}"))
            .focusable(true)
            .max_w(240.0)
            .px(12.0)
            .py(6.0)
            .radius(8.0)
            .fill(l.t.up)
            .hover_fill(l.t.hov)
            .child(text(word).font(theme::ROW).color(l.t.ink).truncate())
            .on_press(move |s: &mut App, tx: &mut rune::Tx| {
                s.typing.insert(k.clone(), rune::TextEdit::new(v.clone()));
                tx.focus_when_shown(format!("in-{k}"), true);
            });
    };
    let (a, b, c) = (key.to_owned(), key.to_owned(), key.to_owned());
    row()
        .gap(6.0)
        .center_y()
        .child(
            el().w(180.0).px(12.0).py(6.0).radius(8.0).fill(l.t.up).child(
                text_input(e, theme::ROW)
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

/// On or off.
fn switch(key: &str, name: &str, on: bool, l: &Look) -> El {
    row()
        .key(key.to_owned())
        .role("switch")
        .label(name.to_owned())
        .focusable(true)
        .w(38.0)
        .h(22.0)
        .px(3.0)
        .center_y()
        .radius(11.0)
        .fill(if on { l.t.fin } else { l.t.line })
        .child(el().w(if on { 16.0 } else { 0.0 }))
        .child(el().size(16.0, 16.0).radius(8.0).fill(if on { l.t.bg } else { l.t.mut_ }))
}

#[cfg(test)]
mod tests {
    use super::{about, halves};

    #[test]
    fn a_setting_reads_as_a_name_and_what_it_does() {
        let is = |t: &str, a: &str, b: &str| assert_eq!(halves(t), (a.to_owned(), b.to_owned()));
        is("Tool caches: show the caches your tools make", "Tool caches", "Show the caches your tools make");
        is("Event sinks", "Event sinks", "");
        is("The browser agents drive (ADR-0128): their own (or none)", "The browser agents drive", "Their own (or none)");
        is("Auto: é picks (ADR-1). Off (the owner, 2026): one (ADR", "Auto", "É picks. Off: one (ADR");
        assert_eq!(about("wisp.ship"), "Pull requests");
        assert_eq!(about("wisp.caches"), "Caches");
    }
}
