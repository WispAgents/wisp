//! The rich blocks of an answer, drawn as the app draws them in a conversation (apps/native/src/ui/blocks.rs): headings,
//! lists, a test run, diffs, numbers, code. Everything is escaped. What only works on the sharer's computer (a page it
//! served, a button that writes to the agent, another of their tasks) is left out; a picture kept there is named by its
//! caption, never by its path.

use serde_json::Value;

use super::super::esc;
use super::{md, times, work};

const FENCE: &str = "```wisp";
/// Blocks inside blocks (an app's fallback).
const DEEP: u8 = 3;

pub(super) fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or_default()
}

fn list<'a>(v: &'a Value, k: &str) -> impl Iterator<Item = &'a Value> {
    v.get(k).and_then(Value::as_array).into_iter().flatten()
}

/// The answer's own words, and the JSON bodies of its wisp blocks. An unclosed block (a cut-off answer) is dropped
/// from its fence to the end, so half a JSON object never shows.
pub(super) fn split(text: &str) -> (String, Vec<&str>) {
    let mut prose = String::new();
    let mut bodies = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find(FENCE) {
        prose.push_str(&rest[..at]);
        let after = &rest[at + FENCE.len()..];
        // the fence that closes it starts a line: one inside a JSON string doesn't
        let Some(end) = after.find("\n```").map(|e| e + 1).or_else(|| after.find("```")) else {
            rest = "";
            break;
        };
        bodies.push(after[..end].trim());
        rest = &after[end + 3..];
    }
    prose.push_str(rest);
    (prose.trim().to_owned(), bodies)
}

/// One of the page's line icons; `name` says it to who can't see it, "" when the words beside it do.
pub(super) fn icon(which: &str, name: &str) -> String {
    let id = which.split(' ').next().unwrap_or(which);
    let said = if name.is_empty() { r#"aria-hidden="true""#.to_owned() } else { format!(r#"role="img" aria-label="{name}""#) };
    format!(r##"<svg class="i {which}" {said}><use href="#{id}"/></svg>"##)
}

/// How a line of a list stands, all as wide so the words line up.
pub(super) fn disc(at: &str) -> String {
    let (class, mark, name) = match at {
        "done" => ("done", "check", "Done"),
        "failed" => ("failed", "x", "Failed"),
        "skipped" => ("skipped", "", "Skipped"),
        "now" => ("now", "", "Being done"),
        _ => ("left", "", "To do"),
    };
    let mark = if mark.is_empty() { String::new() } else { icon(mark, "") };
    format!(r#"<span class="disc {class}" role="img" aria-label="{name}">{mark}</span>"#)
}

fn stood(x: &Value) -> &'static str {
    match s(x, "status") {
        "failed" => "failed",
        "skipped" => "skipped",
        "running" | "doing" | "in_progress" => "now",
        // a step a turn lists is one it took, unless it says otherwise
        "" if x.get("done").is_none() && !s(x, "title").is_empty() => "done",
        st if x.get("done").and_then(Value::as_bool).unwrap_or(st == "done") => "done",
        _ => "open",
    }
}

fn p(class: &str, t: &str) -> String {
    match (t.trim(), class) {
        ("", _) => String::new(),
        (t, "") => format!("<p>{}</p>", esc(t)),
        (t, _) => format!(r#"<p class="{class}">{}</p>"#, esc(t)),
    }
}

fn n(v: &Value, k: &str) -> usize {
    v.get(k).and_then(Value::as_u64).and_then(|n| usize::try_from(n).ok()).unwrap_or(0)
}

/// A value as its agent wrote it.
fn shown(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => "–".to_owned(),
        Some(Value::String(t)) => t.clone(),
        Some(v) => v.to_string(),
    }
}

fn file(x: &Value) -> String {
    let (mark, class, name) = match s(x, "change") {
        "added" => ("A", "plus", "Added"),
        "deleted" => ("D", "minus", "Deleted"),
        "renamed" => ("R", "", "Renamed"),
        "modified" => ("M", "", "Changed"),
        _ => ("", "", ""),
    };
    let mark =
        if mark.is_empty() { String::new() } else { format!(r#"<span class="mark {class}" role="img" aria-label="{name}">{mark}</span>"#) };
    let note = if s(x, "note").is_empty() { String::new() } else { format!(r#"<span class="small">{}</span>"#, esc(s(x, "note"))) };
    format!(r#"<li>{mark}<span><span class="path">{}</span> {note}</span></li>"#, esc(s(x, "path")))
}

/// A checklist, or the steps a turn says it took. While something is left, what's done steps back.
fn steps(b: &Value) -> String {
    let left = list(b, "items").any(|x| matches!(stood(x), "open" | "now"));
    let all = list(b, "items").count();
    let done = list(b, "items").filter(|x| stood(x) == "done").count();
    let of = if all > 2 && left { format!(r#" <span class="count">{done} of {all}</span>"#) } else { String::new() };
    let title = s(b, "title");
    let head = if title.is_empty() { String::new() } else { format!("<p class=\"title\">{}{of}</p>", esc(title)) };
    let rows: String = list(b, "items")
        .map(|x| {
            let at = stood(x);
            let label = if s(x, "text").is_empty() { s(x, "title") } else { s(x, "text") };
            let quiet = if at == "skipped" || at == "done" && left { " class=\"quiet\"" } else { "" };
            let detail = if s(x, "detail").is_empty() {
                String::new()
            } else {
                format!(r#"<span class="small under">{}</span>"#, esc(s(x, "detail")))
            };
            format!("<li{quiet}>{}<div>{}{detail}</div></li>", disc(at), esc(label))
        })
        .collect();
    format!(r#"{head}<ul class="todo-list">{rows}</ul>"#)
}

fn tests(b: &Value) -> String {
    let (fail, skip) = (n(b, "failed"), n(b, "skipped"));
    let mut say = format!("{} passed", n(b, "passed"));
    if fail > 0 {
        say = format!("{say}, {fail} failed");
    }
    if skip > 0 {
        say = format!("{say}, {skip} skipped");
    }
    let mark = if fail > 0 { "x bad" } else { "check good" };
    let failures: String = list(b, "failures")
        .map(|x| {
            let out = if s(x, "message").is_empty() {
                String::new()
            } else {
                format!(r#"<pre class="why" tabindex="0">{}</pre>"#, esc(s(x, "message")))
            };
            format!("<li>{}{out}{}</li>", p("title", s(x, "name")), p("path muted", s(x, "file")))
        })
        .collect();
    let failures = if failures.is_empty() { failures } else { format!(r#"<ul class="fails">{failures}</ul>"#) };
    format!(r#"<div class="ran">{}<span>{say}</span> <code class="cmd">{}</code></div>{failures}"#, icon(mark, ""), esc(s(b, "command")))
}

/// A picture the share carries itself. One by its path stays on the sharer's computer: its caption says what it was.
fn picture(b: &Value, what: &str) -> String {
    let src = [s(b, "src"), s(b, "path")].into_iter().find(|x| x.starts_with("data:image/")).unwrap_or_default();
    let own = ["png", "jpeg", "gif", "webp"]
        .iter()
        .any(|k| src.strip_prefix("data:image/").is_some_and(|r| r.starts_with(&format!("{k};base64,"))))
        && src.split_once(',').is_some_and(|x| x.1.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'=')));
    let caption = s(b, "caption");
    if own && what == "picture" {
        let alt = if caption.is_empty() { "A picture from the answer" } else { caption };
        return format!(r#"<figure><img src="{src}" alt="{}" loading="lazy">{}</figure>"#, esc(alt), p("small", caption));
    }
    let name = if caption.is_empty() { format!("A {what}") } else { caption.to_owned() };
    format!(
        r#"<div class="away">{}<div>{}<span class="small under">This {what} isn’t part of the shared page</span></div></div>"#,
        icon("pic", ""),
        esc(&name)
    )
}

/// One bar an item, against the largest, its number beside it.
fn chart(b: &Value) -> String {
    let num = |x: &Value| x.get("value").and_then(|v| v.as_f64().or_else(|| v.as_str()?.trim().parse().ok())).unwrap_or(0.0).abs();
    let most = list(b, "items").map(num).fold(0.0_f64, f64::max);
    let rows: String = list(b, "items")
        .map(|x| {
            let part = if most > 0.0 { (num(x) / most * 100.0).max(0.4) } else { 0.4 };
            let unit = if s(b, "unit").is_empty() { String::new() } else { format!(" {}", s(b, "unit")) };
            format!(
                r#"<li><span class="name">{}</span><svg class="bar" aria-hidden="true"><rect width="{part:.1}%" height="100%" rx="4"/></svg><span class="n">{}</span></li>"#,
                esc(s(x, "label")),
                esc(&format!("{}{unit}", shown(x.get("value"))))
            )
        })
        .collect();
    format!(r#"<ul class="chart">{rows}</ul>"#)
}

fn stats(b: &Value) -> String {
    let rows: String = list(b, "items")
        .map(|x| {
            let tone = match s(x, "tone") {
                "good" => " good",
                "bad" => " bad",
                _ => "",
            };
            let unit = if s(x, "unit").is_empty() { String::new() } else { format!(" {}", s(x, "unit")) };
            format!(
                r#"<li><span class="big{tone}">{}</span> <span class="small">{}</span><span class="small under">{}</span></li>"#,
                esc(&format!("{}{unit}", shown(x.get("value")))),
                esc(s(x, "delta")),
                esc(s(x, "label"))
            )
        })
        .collect();
    format!(r#"<ul class="stats">{rows}</ul>"#)
}

/// Where things go, one step a line.
fn flow(b: &Value) -> String {
    let nodes: Vec<(&str, &str)> =
        list(b, "nodes").map(|x| (s(x, "id"), if s(x, "label").is_empty() { s(x, "id") } else { s(x, "label") })).take(200).collect();
    let name = |id: &str| nodes.iter().find(|x| x.0 == id).map_or_else(|| id.to_owned(), |x| x.1.to_owned());
    let mut ways: Vec<(String, String, String)> = list(b, "edges")
        .filter_map(Value::as_array)
        .take(200)
        .map(|e| {
            let at = |i: usize| e.get(i).and_then(Value::as_str).unwrap_or_default();
            (name(at(0)), name(at(1)), at(2).to_owned())
        })
        .collect();
    if ways.is_empty() {
        ways = nodes.windows(2).map(|w| (w[0].1.to_owned(), w[1].1.to_owned(), String::new())).collect();
    }
    let rows: String = ways
        .iter()
        .map(|(a, z, why)| format!(r#"<li>{} {} {} <span class="muted">{}</span></li>"#, esc(a), icon("chev", "to"), esc(z), esc(why)))
        .collect();
    format!(r#"<ul class="flow">{rows}</ul>"#)
}

fn commits<'a>(all: impl Iterator<Item = &'a Value>) -> String {
    let rows: String = all
        .map(|x| {
            let hash: String = s(x, "hash").chars().take(8).collect();
            let on =
                if s(x, "branch").is_empty() { String::new() } else { format!(r#" <span class="muted">{}</span>"#, esc(s(x, "branch"))) };
            let (a, d) = (n(x, "additions"), n(x, "deletions"));
            let counts = if a + d == 0 { String::new() } else { work::counts(a, d) };
            format!(r#"<li><code class="hash">{}</code><span class="msg">{}{on}</span>{counts}</li>"#, esc(&hash), esc(s(x, "message")))
        })
        .collect();
    format!(r#"<ul class="commits">{rows}</ul>"#)
}

fn graph(b: &Value) -> String {
    let into = [s(b, "into"), s(b, "base")].into_iter().find(|x| !x.is_empty()).unwrap_or_default();
    let head = list(b, "commits").map(|c| s(c, "branch")).find(|x| !x.is_empty() && *x != into).unwrap_or_default();
    let say = match s(b, "merge") {
        "conflict" => format!("{head} conflicts with {into}"),
        "ready" => format!("{head} merges into {into} cleanly"),
        "merged" => format!("{head} is in {into}"),
        "blocked" => format!("{head} can’t go into {into} yet"),
        "pending" => format!("{head} is waiting to go into {into}"),
        _ => String::new(),
    };
    let say = if head.is_empty() || into.is_empty() { String::new() } else { say };
    let clash: String = list(b, "conflicts")
        .map(|x| format!("{}{}{}", p("path", s(x, "file")), p("small", s(x, "detail")), p("", s(x, "resolution"))))
        .collect();
    format!("{}{}{}{clash}", p("", &say), p("muted", s(b, "summary")), commits(list(b, "commits")))
}

fn compare(b: &Value) -> String {
    let side = |k: &str, name: &str| {
        let x = b.get(k).unwrap_or(&Value::Null);
        let name = if s(x, "label").is_empty() { name } else { s(x, "label") };
        let rows: String = list(x, "items").filter_map(Value::as_str).map(|t| format!("<li>{}</li>", esc(t))).collect();
        if !s(x, "path").is_empty() {
            return format!("<div>{}{}</div>", p("small", name), picture(x, "picture"));
        }
        format!("<div>{}<ul>{rows}</ul></div>", p("small", name))
    };
    format!(r#"<div class="sides">{}{}</div>"#, side("before", "Before"), side("after", "After"))
}

/// Stops in the code, one under the other: what's said of each, and its lines.
fn walk(b: &Value) -> String {
    list(b, "stops")
        .map(|x| {
            let of = |k| if s(x, k).is_empty() { s(b, k) } else { s(x, k) };
            let code = if of("code").is_empty() { String::new() } else { md::pre(of("code").trim_end(), "code") };
            format!("{}{}{}{code}", p("title", s(x, "title")), p("", s(x, "say")), p("path muted", of("file")))
        })
        .collect()
}

fn places(b: &Value) -> String {
    let rows: String = list(b, "places")
        .map(|x| {
            let name = [s(x, "name"), s(x, "address")].into_iter().find(|t| !t.is_empty()).unwrap_or_default();
            let at = [s(x, "address"), name].into_iter().find(|t| !t.is_empty()).unwrap_or_default();
            let under: Vec<&str> = [s(x, "address"), s(x, "note")].into_iter().filter(|t| !t.is_empty() && *t != name).collect();
            format!(
                r#"<li><a href="https://www.google.com/maps/search/?api=1&#38;query={}" target="_blank" rel="noopener noreferrer">{}</a><span class="small under">{}</span></li>"#,
                crate::http::encode_component(at),
                esc(name),
                esc(&under.join(", "))
            )
        })
        .collect();
    format!(r#"<ul class="places">{rows}</ul>"#)
}

/// One block; "" for one a public page doesn't show.
fn one(b: &Value, depth: u8) -> String {
    let title = || p("title", s(b, "title"));
    match s(b, "type") {
        "hero" => format!("{}{}", p("head", s(b, "title")), p("", s(b, "summary"))),
        "markdown" => md::html(s(b, "text")),
        "callout" => {
            let tone = match s(b, "tone") {
                "danger" => "bad",
                "warn" => "warn",
                "success" => "good",
                _ => "",
            };
            format!(
                r#"{}<div class="callout"><span class="dot {tone}"></span><div class="row">{}</div></div>"#,
                title(),
                md::html(s(b, "text"))
            )
        }
        "checklist" | "steps" => steps(b),
        "tests" => tests(b),
        "files" | "tree" => format!(r#"{}<ul class="files">{}</ul>"#, title(), list(b, "items").map(file).collect::<String>()),
        "image" => picture(b, "picture"),
        "video" => picture(b, "video"),
        "question" => {
            let ways: Vec<&str> = list(b, "options").map(|o| s(o, "label")).filter(|x| !x.is_empty()).collect();
            format!("{}{}", p("strong", s(b, "question")), p("muted", &ways.join(", ")))
        }
        "stats" => format!("{}{}", title(), stats(b)),
        "chart" => format!("{}{}", title(), chart(b)),
        "code" => format!("{}{}{}", p("title", s(b, "caption")), p("path muted", s(b, "file")), md::pre(s(b, "code").trim_end(), "code")),
        "terminal" => {
            let cmd = if s(b, "command").is_empty() { String::new() } else { format!("$ {}\n", s(b, "command")) };
            format!("{}{}", title(), md::pre(format!("{cmd}{}", s(b, "output")).trim_end(), "code"))
        }
        "diff" => format!("{}{}", p("", s(b, "caption")), work::diff(s(b, "file"), s(b, "before"), s(b, "after"))),
        "commits" => format!("{}{}", title(), commits(list(b, "items"))),
        "graph" => format!("{}{}", title(), graph(b)),
        "compare" => format!("{}{}", title(), compare(b)),
        "walk" => format!("{}{}", title(), walk(b)),
        "flow" => format!("{}{}", title(), flow(b)),
        "map" => format!("{}{}", title(), places(b)),
        "doc" if !s(b, "text").is_empty() => format!("{}{}", title(), md::html(s(b, "text"))),
        "blocked" => {
            let rows: String = list(b, "items")
                .map(|x| {
                    let what = if s(x, "detail").is_empty() { s(x, "tool") } else { s(x, "detail") };
                    format!(r#"<li><span class="path">{}</span><span class="small under">{}</span></li>"#, esc(what), esc(s(x, "why")))
                })
                .collect();
            format!(r#"<p class="title">It wasn’t allowed to</p><ul class="places">{rows}</ul>"#)
        }
        "app" if depth < DEEP => list(b, "fallback").map(|x| one(x, depth + 1)).collect(),
        _ => String::new(),
    }
}

fn squeezed(t: &str) -> String {
    t.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// An answer: its words, then what its blocks say. It carries its blocks parsed (`blocks`) and also as the fenced text
/// they came from: the parsed ones win, the fenced copy is only for an answer without them (a share from before they
/// were kept). The same block, or the same words as a block's, are never said twice (QA round 7 #2).
pub(super) fn answer(text: &str, blocks: &[Value]) -> String {
    let (prose, bodies) = split(text);
    let fenced: Vec<Value> = if blocks.is_empty() {
        bodies
            .iter()
            .filter_map(|b| serde_json::from_str::<Value>(b).ok())
            .filter_map(|mut v| v.get_mut("blocks").map(Value::take))
            .filter_map(|v| if let Value::Array(a) = v { Some(a) } else { None })
            .flatten()
            .collect()
    } else {
        Vec::new()
    };
    let all: Vec<&Value> = blocks.iter().chain(&fenced).collect();
    let words = squeezed(&prose);
    let told = |b: &&Value| match s(b, "type") {
        "markdown" => squeezed(s(b, "text")).contains(&words),
        "hero" => squeezed(s(b, "summary")) == words,
        _ => false,
    };
    let mut out = String::new();
    if !words.is_empty() && !all.iter().any(told) {
        out.push_str(&format!(r#"<div class="part">{}</div>"#, md::html(&prose)));
    }
    let mut seen = std::collections::HashSet::new();
    for b in all.into_iter().filter(|b| seen.insert(b.to_string())) {
        let drawn = one(b, 0);
        if !drawn.is_empty() {
            out.push_str(&format!(r#"<div class="part">{drawn}</div>"#));
        }
    }
    out
}

/// Whether any of the answer's blocks lists the files it changed.
pub(super) fn lists_files(blocks: &[Value]) -> bool {
    blocks.iter().any(|b| matches!(s(b, "type"), "files" | "tree"))
}

/// What a message came with, by name.
pub(super) fn came_with(t: &Value) -> String {
    let names: Vec<&str> = list(t, "attachments").map(|a| s(a, "name")).filter(|x| !x.is_empty()).collect();
    if names.is_empty() { String::new() } else { p("small with", &format!("With {}: {}", times(names.len(), "file"), names.join(", "))) }
}
