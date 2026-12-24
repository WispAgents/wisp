//! What a task's first request held before its agent read a word of yours: its instructions, connectors and skills, and
//! how much of the model's window each took.

use rune::{El, col, row, text};
use serde_json::Value;
use wisp_view::model::s;

use super::desk::{act, card};
use super::{Look, words};
use crate::state::App;
use crate::theme;

pub fn n(v: &Value, k: &str) -> i64 {
    v.get(k).and_then(Value::as_f64).map_or(0, |x| {
        #[expect(clippy::cast_possible_truncation, reason = "tokens of one request")]
        let whole = x.round() as i64;
        whole
    })
}

fn list<'a>(c: &'a Value, k: &str) -> impl Iterator<Item = &'a Value> {
    c.get(k).and_then(Value::as_array).into_iter().flatten()
}

/// 823, 3.5k, 25.9k, 400k.
#[must_use]
pub fn short(t: i64) -> String {
    match t {
        0..1000 => t.to_string(),
        _ => format!("{}k", format!("{}.{}", t / 1000, (t % 1000) / 100).trim_end_matches(".0")),
    }
}

/// What the line under your message says: "25.9k tokens to start". Empty when nothing was kept.
#[must_use]
pub fn line(c: &Value) -> String {
    match (n(c, "total"), n(c, "estimate")) {
        (0, 0) if c.is_object() => "What it started with".to_owned(),
        (0, 0) => String::new(),
        (0, e) => format!("about {} tokens to start", short(e)),
        (t, _) => format!("{} tokens to start", short(t)),
    }
}

fn category(x: &Value) -> String {
    match s(x, "id") {
        "system" => "Its own instructions",
        "tools" => "Built-in tools",
        "mcp" => "Connector tools",
        "mcpInstructions" => "What connectors say",
        "files" => "Your instruction files",
        "skills" => "Skills",
        "agents" => "Agents",
        "message" => "Your message",
        _ => return s(x, "label").to_owned(),
    }
    .to_owned()
}

fn standing(st: &str) -> &'static str {
    match st {
        "needs-auth" => "needs a sign-in",
        "failed" => "couldn't start",
        "pending" => "was starting",
        _ => "",
    }
}

/// Rows as (name, aside, size).
type Lines = Vec<(String, String, String)>;

/// Each part of it: its name and its rows.
fn sections(c: &Value, cwd: &str) -> Vec<(&'static str, Lines)> {
    let took = |x: &Value| {
        let t = n(x, "tokens");
        if t == 0 {
            String::new()
        } else if x.get("approx").and_then(Value::as_bool) == Some(true) {
            format!("about {}", short(t))
        } else {
            short(t)
        }
    };
    let home = std::env::var("HOME").unwrap_or_default();
    let place = |p: &str| match p.strip_prefix(cwd).filter(|_| !cwd.is_empty()) {
        Some(x) => x.trim_start_matches('/').to_owned(),
        None if !home.is_empty() && p.starts_with(&home) => format!("~{}", &p[home.len()..]),
        None => p.to_owned(),
    };
    let files = list(c, "files").map(|f| {
        let kind = match s(f, "kind") {
            "memory" => "its memory",
            "user" => "yours, everywhere",
            "local" => "only on this computer",
            _ => "",
        };
        (place(if s(f, "path").is_empty() { s(f, "name") } else { s(f, "path") }), kind.to_owned(), took(f))
    });
    let mcp = list(c, "mcp").map(|m| {
        let tools =
            m.get("tools").and_then(Value::as_i64).map_or_else(String::new, |t| format!("{t} {}", if t == 1 { "tool" } else { "tools" }));
        (s(m, "name").to_owned(), standing(s(m, "status")).to_owned(), tools)
    });
    let named =
        |k: &'static str| list(c, k).map(move |x| (s(x, "name").to_owned(), s(x, "source").to_owned(), took(x))).collect::<Vec<_>>();
    let mut out =
        vec![("Instructions", files.collect()), ("Connectors", mcp.collect()), ("Skills", named("skills")), ("Agents", named("agents"))];
    let tools: Vec<&str> = list(c, "tools").filter_map(Value::as_str).collect();
    if !tools.is_empty() {
        out.push(("Built-in tools", vec![(tools.join(", "), String::new(), String::new())]));
    }
    out.retain(|(_, r): &(_, Vec<_>)| !r.is_empty());
    out
}

/// All of it as words, to paste somewhere.
fn whole(c: &Value, cwd: &str) -> String {
    let mut out = vec![line(c)];
    out.extend(list(c, "categories").map(|x| format!("{}: {}", category(x), short(n(x, "tokens")))));
    for (name, rows) in sections(c, cwd) {
        out.push(format!("\n{name}"));
        out.extend(rows.into_iter().map(|(a, b, c)| [a, b, c].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(", ")));
    }
    out.join("\n")
}

pub fn view(app: &App, l: &Look) -> El {
    let close = |s: &mut App| s.card = None;
    let id = app.draft_key();
    let cwd = app.task(id).map_or("", |t| s(t, "cwd")).to_owned();
    let Some(c) = app.started.as_ref().and_then(|t| app.turns.iter().find(|x| x.id == *t)).map(|t| &t.context) else {
        return card("What it started with", 560.0, super::desk::quiet("Nothing was kept of it.", l), close, l);
    };
    let (total, window) = (n(c, "total").max(n(c, "estimate")), n(c, "window"));
    let mut body = col().key("context").w_full().gap(2.0);
    let of = if window > 0 && total > 0 {
        format!("{}, {}% of the {} it can hold", line(c), (total * 100 / window).max(1), short(window))
    } else {
        line(c)
    };
    if total > 0 {
        body = body.child(words("total", format!("{of}."), theme::body(), l.t.ink).mb(8.0));
    }
    let one = |k: String, a: String, b: String, z: String| {
        row()
            .key(k)
            .w_full()
            .min_h(28.0)
            .gap(12.0)
            .center_y()
            .child(text(a).font(theme::row()).color(l.t.ink).shrink().min_w(0.0).max_lines(6).wrap())
            .child(text(b).font(theme::small()).color(l.t.mut_).grow(1.0).nowrap())
            .child(text(z).font(theme::row()).color(l.t.mut_).nowrap())
    };
    body = body.children(
        list(c, "categories")
            .filter(|x| n(x, "tokens") > 0)
            .map(|x| one(s(x, "id").to_owned(), category(x), String::new(), short(n(x, "tokens")))),
    );
    for (name, rows) in sections(c, &cwd) {
        body = body.child(text(name).key(name).font(theme::small_b()).color(l.t.mut_).mt(16.0).mb(2.0));
        body = body.children(rows.into_iter().enumerate().map(|(i, (a, b, z))| one(format!("{name}-{i}"), a, b, z)));
    }
    let later = n(c, "deferred");
    if later > 0 {
        let say = format!("{} more tokens of tools weren't sent: it looks for them when it needs one.", short(later));
        body = body.child(words("later", say, theme::small(), l.t.mut_).mt(16.0));
    }
    let all = whole(c, &cwd);
    body = body.child(row().w_full().mt(12.0).child(act("copy", "Copy it all", l).ml(-8.0).on_press(
        move |s: &mut App, tx: &mut rune::Tx| {
            s.copied(all.clone(), "what it started with", tx);
        },
    )));
    card("What it started with", 560.0, body, close, l)
}

#[cfg(test)]
mod tests {
    use super::{line, sections, short, whole};
    use serde_json::json;

    #[test]
    fn sizes_and_parts_read_as_words() {
        assert_eq!([short(823), short(3500), short(25_940), short(400_000)], ["823", "3.5k", "25.9k", "400k"]);
        let c = json!({ "estimate": 25940, "files": [{ "path": "/p/CLAUDE.md", "kind": "project", "tokens": 900, "approx": true }],
            "mcp": [{ "name": "linear", "status": "needs-auth", "tools": 1 }], "tools": ["Read", "Edit"] });
        assert_eq!(line(&c), "about 25.9k tokens to start");
        assert_eq!(line(&serde_json::Value::Null), "");
        let s = sections(&c, "/p");
        assert_eq!(s[0].1[0], ("CLAUDE.md".to_owned(), String::new(), "about 900".to_owned()));
        assert_eq!(s[1].1[0], ("linear".to_owned(), "needs a sign-in".to_owned(), "1 tool".to_owned()));
        assert!(whole(&c, "/p").ends_with("Built-in tools\nRead, Edit"));
    }
}
