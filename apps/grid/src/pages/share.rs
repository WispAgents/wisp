//! A shared task at `<publicUrl>/s/<id>` as the conversation it was, in the app's calm look (ADR-0226): one column, the
//! sharer's messages on the right, the agent's answers as plain text on the left, the work between them behind one line.
//!
//! Drawn here from the signed bundle (`.wisp-task`), whole, and with no script: folds are `<details>`, the two small
//! menus are popovers. So the page may refuse every script ([`csp`]), shows before anything else loads, and still reads
//! with styles off. Every value goes through [`esc`]; nothing a sharer or an agent wrote is ever markup.
//!
//! What a bundle holds decides what shows: a `spec` only the ask, a `report` each message and its answer, a `full` one
//! the steps too. Bundles from before answers carried their own `prompt` read as they did: the ask, then the answers.

use std::sync::OnceLock;

use base64::Engine as _;
use serde_json::Value;
use sha2::Digest as _;

use super::hub::ShareCard;
use super::time::day;
use super::{ASSETS, PageCfg, PageUser, esc, initial_of};

mod blocks;
mod css;
mod md;
#[cfg(test)]
mod tests;
mod work;

use blocks::{icon, s};

/// One message and what came of it.
struct Turn<'a> {
    prompt: &'a str,
    /// what the message came with, when the bundle says
    source: &'a Value,
    /// sent by wisp itself (a goal's check), not by a person
    by_wisp: bool,
    /// `done` | `error` | `stopped` | `running` | `held`, "" in an old share
    status: &'a str,
    text: &'a str,
    blocks: &'a [Value],
    steps: &'a [Value],
    took: Option<i64>,
}

fn array<'a>(v: &'a Value, at: &str) -> &'a [Value] {
    v.pointer(at).and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// `1 step`, `14 steps`.
fn times(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

fn turns(v: &Value) -> Vec<Turn<'_>> {
    let full = array(v, "/history");
    let mut all: Vec<Turn<'_>> = if full.is_empty() {
        array(v, "/report/answers")
            .iter()
            .map(|a| Turn {
                prompt: s(a, "prompt"),
                source: &Value::Null,
                by_wisp: false,
                status: s(a, "status"),
                text: s(a, "text"),
                blocks: array(a, "/blocks"),
                steps: &[],
                took: None,
            })
            .collect()
    } else {
        full.iter()
            .map(|h| {
                let t = &h["turn"];
                let at = |k: &str| t.get(k).and_then(Value::as_i64).filter(|n| *n > 0);
                Turn {
                    prompt: s(t, "prompt"),
                    source: t,
                    by_wisp: matches!(s(t, "by"), "wisp" | "compact"),
                    status: s(t, "status"),
                    text: s(t, "text"),
                    blocks: array(t, "/presentation/blocks"),
                    steps: array(h, "/steps"),
                    took: at("endedAt").zip(at("startedAt")).map(|(end, from)| end - from).filter(|n| *n >= 0),
                }
            })
            .collect()
    };
    let ask = v.pointer("/spec/prompt").and_then(Value::as_str).unwrap_or_default();
    match all.first_mut() {
        Some(t) if t.prompt.is_empty() => t.prompt = ask,
        Some(_) => {}
        None if ask.is_empty() => {}
        None => {
            all.push(Turn { prompt: ask, source: &Value::Null, by_wisp: false, status: "", text: "", blocks: &[], steps: &[], took: None });
        }
    }
    all
}

/// A message's words: as typed, with a mention of a task or a crew member (`@[Name](wisp:id)`) as its name.
fn said(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    let mut from = 0;
    for (at, _) in t.match_indices("@[") {
        if at < from {
            continue;
        }
        if let Some((name, to)) = md::mention(t, at) {
            out.push_str(&esc(&t[from..at]));
            out.push('@');
            out.push_str(&esc(name));
            from = to;
        }
    }
    out.push_str(&esc(&t[from..]));
    out
}

/// The person's words, in their bubble. A very long message shows its start and a way to the rest, so what was asked
/// never hides the answer; the rest is on the page all along, for a search and a screen reader.
fn ask(t: &Turn<'_>, i: usize, from: &str) -> String {
    let words = t.prompt.trim();
    if words.is_empty() {
        return String::new();
    }
    if t.by_wisp {
        return format!(
            r#"<details class="work"><summary>wisp wrote to the agent{}</summary><p class="typed">{}</p></details>"#,
            icon("chev", ""),
            said(words)
        );
    }
    let lines: usize = words.lines().take(400).map(|l| l.chars().count().div_ceil(72).max(1)).sum();
    let more = if lines > 18 {
        format!(
            r#"<input type="checkbox" class="sr" id="all{i}"><label for="all{i}"><span class="off">Show all of it</span><span class="on">Show less</span></label>"#
        )
    } else {
        String::new()
    };
    let class = if more.is_empty() { "" } else { " long" };
    format!(
        r#"<div class="ask"><div class="bubble{class}"><h2 class="sr">{} asked</h2><p class="typed">{}</p>{more}</div>{}</div>"#,
        esc(from),
        said(words),
        blocks::came_with(t.source)
    )
}

/// How a turn that didn't finish ended, when its answer doesn't say.
fn ended(t: &Turn<'_>, answered: bool) -> &'static str {
    match t.status {
        "error" if !t.blocks.iter().any(|b| s(b, "type") == "hero") => r#"<p class="end bad">It stopped before it finished.</p>"#,
        "stopped" if !answered => r#"<p class="end">It was stopped here.</p>"#,
        "running" | "held" => r#"<p class="end">It was still working when this was shared.</p>"#,
        _ => "",
    }
}

fn turn(t: &Turn<'_>, i: usize, from: &str, agent: &str) -> String {
    let answer = blocks::answer(t.text, t.blocks);
    let ended = ended(t, !answer.is_empty());
    let work = work::fold(t);
    let answer = if answer.is_empty() && ended.is_empty() && work.is_empty() {
        String::new()
    } else {
        format!(r#"<div class="answer"><h2 class="sr">{} answered</h2>{work}{answer}{ended}</div>"#, esc(agent))
    };
    format!(r#"<section class="turn">{}{answer}</section>"#, ask(t, i, from))
}

/// `claude-opus-5-6` as people say it: `Opus 5.6`. Another maker's name for its model stays as it is.
fn model_name(id: &str) -> String {
    let Some(rest) = id.strip_prefix("claude-") else { return id.to_owned() };
    let rest = rest.split(['[', '@']).next().unwrap_or(rest);
    let (mut words, mut version) = (Vec::new(), Vec::new());
    for part in rest.split('-') {
        if part.bytes().all(|b| b.is_ascii_digit()) {
            // a date isn't a version
            if part.len() < 3 {
                version.push(part);
            }
        } else {
            let mut c = part.chars();
            words.push(c.next().map_or_else(String::new, |f| f.to_uppercase().collect::<String>() + c.as_str()));
        }
    }
    [words.join(" "), version.join(".")].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" ")
}

fn agent_name(id: &str) -> String {
    let known = match id {
        "claude" => "Claude Code",
        "codex" => "Codex",
        "opencode" => "opencode",
        "cursor" => "Cursor",
        "antigravity" => "Antigravity",
        "grok" => "Grok",
        "copilot" => "Copilot",
        "" => "The agent",
        _ => {
            let mut c = id.chars();
            return c.next().map_or_else(String::new, |f| f.to_uppercase().collect::<String>() + c.as_str());
        }
    };
    known.to_owned()
}

fn avatar(src: Option<&str>, name: &str) -> String {
    match src.filter(|x| origin(x).is_some()) {
        Some(src) => format!(r#"<span class="av"><img src="{}" alt="" referrerpolicy="no-referrer"></span>"#, esc(src)),
        None => format!(r#"<span class="av" aria-hidden="true">{}</span>"#, initial_of(name)),
    }
}

/// Where a picture comes from, when a page may load it: `https://avatars.example`.
fn origin(src: &str) -> Option<String> {
    let u = url::Url::parse(src).ok().filter(|u| u.scheme() == "https")?;
    Some(u.origin().ascii_serialization())
}

/// What the page may do: its own style and pictures, and the avatars on it. No script at all, so nothing a sharer or an
/// agent wrote could ever run, whatever was missed.
pub fn csp(avatars: &[Option<&str>]) -> String {
    static STYLE: OnceLock<String> = OnceLock::new();
    let style = STYLE.get_or_init(|| base64::engine::general_purpose::STANDARD.encode(sha2::Sha256::digest(css::CSS)));
    let from: String = avatars.iter().flatten().filter_map(|a| origin(a)).fold(String::new(), |all, o| format!("{all} {o}"));
    format!(
        "default-src 'none'; style-src 'sha256-{style}'; img-src 'self' data:{from}; form-action 'self'; base-uri 'none'; frame-ancestors 'none'"
    )
}

/// The page's frame: a slim header, then what it's for. `head` more of the head, `top` the title's place in the header.
struct Frame<'a> {
    title: &'a str,
    head: &'a str,
    top: &'a str,
    /// a button beside it, and what it opens
    act: &'a str,
    menu: &'a str,
    body: &'a str,
    /// what the page holds, for the link that skips to it
    holds: &'a str,
}

fn frame(cfg: &PageCfg, f: &Frame<'_>, viewer: Option<&PageUser>) -> String {
    // signed in to this grid, its pages stay a press away (QA round 6 #4)
    let (me, you) = viewer.map_or_else(Default::default, |u| {
        let av = avatar(u.avatar.as_deref(), u.name.as_deref().filter(|n| !n.is_empty()).unwrap_or(&u.handle));
        let name = esc(&u.handle);
        (
            format!(r#"<button type="button" class="me" popovertarget="you" aria-label="Your grid, signed in as {name}">{av}</button>"#),
            format!(
                r#"<div class="menu" id="you" popover><p class="small">Signed in as {name}</p><nav aria-label="Your grid"><a href="/">Home</a><a href="/teams">Teams</a><a href="/account">Account</a></nav></div>"#
            ),
        )
    });
    format!(
        r##"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover"><meta name="color-scheme" content="light dark">
<title>{title}</title><meta name="referrer" content="same-origin">{head}<link rel="icon" href="{ASSETS}/icon.svg"><style>{css}</style></head><body>
{icons}<a class="skip" href="#talk">Skip to the {holds}</a>
<header><a class="home" href="{url}/" aria-label="{name}"><img src="{ASSETS}/icon.svg" alt="" width="28" height="28"></a>{top}{act}{me}</header>
<main id="talk" tabindex="-1">{body}</main>
{menu}{you}</body></html>"##,
        title = esc(f.title),
        head = f.head,
        css = css::CSS,
        icons = css::ICONS,
        url = esc(&cfg.public_url),
        name = esc(&cfg.name),
        top = f.top,
        act = f.act,
        body = f.body,
        menu = f.menu,
        holds = f.holds,
    )
}

/// A page with one thing to say, or to ask (a locked link, one taken back): `body` in the middle.
pub(super) fn plain_page(cfg: &PageCfg, title: &str, body: &str, viewer: Option<&PageUser>) -> String {
    let body = format!(r#"<div class="alone">{body}</div>"#);
    let head = r#"<meta name="robots" content="noindex">"#;
    frame(
        cfg,
        &Frame {
            title: &format!("{title} · wisp"),
            head,
            top: r#"<span class="names"></span>"#,
            act: "",
            menu: "",
            body: &body,
            holds: "page",
        },
        viewer,
    )
}

/// The shared task as a conversation. `ways` is what the "Open in wisp" menu holds (hub.rs).
pub(super) fn task_page(cfg: &PageCfg, c: &ShareCard, v: &Value, ways: &str, viewer: Option<&PageUser>) -> String {
    let all = turns(v);
    let last = array(v, "/history").last().map_or(&Value::Null, |h| &h["turn"]);
    let needs = array(v, "/needs").iter().filter_map(Value::as_str).find_map(|n| n.strip_prefix("harness:"));
    let spec = &v["spec"];
    let known = [s(last, "agent"), needs.unwrap_or_default(), s(spec, "agent")].into_iter().find(|x| !x.is_empty()).unwrap_or_default();
    let agent = agent_name(known);
    let model = model_name([s(last, "model"), s(spec, "model")].into_iter().find(|x| !x.is_empty()).unwrap_or_default());
    let from = if c.from.is_empty() { "Someone" } else { &c.from };

    let mut talk: String = all.iter().enumerate().map(|(i, t)| turn(t, i, from, &agent)).collect();
    let summary = c.summary.trim();
    if !summary.is_empty() {
        talk.insert_str(0, &format!(r#"<p class="muted summary">{}</p>"#, esc(summary)));
    }
    let files: Vec<&str> = array(v, "/report/files").iter().filter_map(Value::as_str).collect();
    if !files.is_empty() && !all.iter().any(|t| blocks::lists_files(t.blocks)) {
        talk.push_str(&work::files(&files));
    }
    // only the ask went: say so, or the page looks cut off
    if array(v, "/history").is_empty() && array(v, "/report/answers").is_empty() {
        let has = if all.is_empty() {
            "Its setup is here, to run on your own code."
        } else {
            "Only the ask was shared, to run on your own code."
        };
        talk.push_str(&format!(r#"<p class="end">{has}</p>"#));
    }

    let when = v.get("createdAt").and_then(Value::as_i64).filter(|t| *t > 0).or(c.at).map(day).unwrap_or_default();
    let by = [if known.is_empty() { String::new() } else { agent }, model, when];
    shared_page(cfg, c, &by, &talk, "conversation", ways, viewer)
}

/// A share of another kind (a crew, a setup, a doc): the same page, `body` what it holds.
pub(super) fn kind_page(cfg: &PageCfg, c: &ShareCard, body: &str, ways: &str, viewer: Option<&PageUser>) -> String {
    let summary = c.summary.trim();
    let summary = if summary.is_empty() { String::new() } else { format!(r#"<p class="muted summary">{}</p>"#, esc(summary)) };
    let by = [format!("a {}", c.kind), c.at.map(day).unwrap_or_default()];
    shared_page(cfg, c, &by, &format!("{summary}{body}"), "page", ways, viewer)
}

/// Something written, read as the app shows it.
pub(super) fn written(text: &str) -> String {
    format!(r#"<div class="part">{}</div>"#, md::html(text))
}

/// A file's words as they are, in a box that scrolls sideways.
pub(super) fn code_box(text: &str) -> String {
    md::pre(text, "code")
}

/// A share under its title and who shared it, with the ways to open it. `by` is what else to say of it, "" for nothing.
fn shared_page(cfg: &PageCfg, c: &ShareCard, by: &[String], body: &str, holds: &str, ways: &str, viewer: Option<&PageUser>) -> String {
    let from = if c.from.is_empty() { "Someone" } else { &c.from };
    let by: String = by.iter().filter(|x| !x.is_empty()).map(|x| format!(", {}", esc(x))).collect();
    let top = format!(
        r#"<div class="names"><h1 title="{t}">{t}</h1><p class="by">{av}<span>Shared by <b>{f}</b>{by}</span></p></div>"#,
        t = esc(&c.title),
        av = avatar(c.avatar.as_deref(), from),
        f = esc(from),
    );
    let head = format!(
        r#"{}<meta property="og:title" content="{}"><meta property="og:description" content="A {} shared by {} with wisp">"#,
        // an unlisted link is for who was given it, not for a search engine
        if c.published { "" } else { r#"<meta name="robots" content="noindex">"# },
        esc(&c.title),
        esc(&c.kind),
        esc(from)
    );
    frame(
        cfg,
        &Frame {
            title: &format!("{} · wisp", c.title),
            head: &head,
            top: &top,
            act: r#"<button type="button" class="open" popovertarget="ways">Open in wisp</button>"#,
            menu: &format!(r#"<div class="menu" id="ways" popover>{ways}</div>"#),
            body,
            holds,
        },
        viewer,
    )
}
