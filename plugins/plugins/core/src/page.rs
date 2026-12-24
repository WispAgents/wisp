//! A plugin's own page in plain HTML (ADR-0234), read before it's shown: what it can't do in the closed frame it's drawn
//! in, so its agent hears of it and not its user. The frame is what holds it: nothing here is a guard.

use std::sync::LazyLock;

use regex::Regex;

/// The largest page.
pub const MAX: u64 = 256 * 1024;
/// How tall one is on New task and in a card when it doesn't say.
pub const TALL: f64 = 240.0;
/// Its `wisp`.
pub const API: [&str; 3] = ["call", "on", "open"];

/// What an html page can't do, and what to do instead.
const CANT: &[(&str, &str)] = &[
    (
        r#"(?i)<(?:script|img|iframe|audio|video|source|embed)\b[^>]*\bsrc\s*=\s*["']?\s*(?:https?:|//)"#,
        "loads something from the internet: its frame opens no network. Put it in the page (a picture as a data: address)",
    ),
    (r"(?i)<link\b[^>]*\bhref\s*=", "links to a stylesheet: nothing is loaded. Write its styles in a <style>"),
    (r"(?i)@import\b|url\(\s*['\x22]?\s*(?:https?:|//)", "has a style that loads from the internet: its frame opens no network"),
    (
        r"(?i)<(?:script|img)\b[^>]*\bsrc\s*=\s*['\x22]?(?:\./|[\w-]+[\w./-]*\.(?:js|png|jpe?g|webp|gif|svg)\b)",
        "loads a file beside it: a page is one file. Put it in the page",
    ),
    (r"(?i)<iframe\b|<object\b|<embed\b", "holds another page: that isn't drawn"),
    (r"(?i)<form\b[^>]*\baction\s*=", "sends a form somewhere: nothing is sent. Read its fields and use wisp.call"),
    (r"\bfetch\s*\(", "calls fetch: its frame opens no network. Read wisp's data with wisp.call"),
    (r"\bXMLHttpRequest\b|\bWebSocket\b|\bEventSource\b|\bsendBeacon\b", "opens a connection: its frame opens no network"),
    (r"\b(?:localStorage|sessionStorage|indexedDB)\b|\bdocument\.cookie\b", "uses browser storage: its frame has none"),
    (r"\bwisp\s*\.\s*render\b", "calls wisp.render: an html page draws itself"),
    (r"\b(?:alert|confirm|prompt)\s*\(", "opens a box of the browser's: its frame shows none"),
];

static BLOCKED: LazyLock<Vec<(Regex, &'static str)>> =
    LazyLock::new(|| CANT.iter().filter_map(|(re, why)| Some((Regex::new(re).ok()?, *why))).collect());
static NAMES: LazyLock<Option<Regex>> = LazyLock::new(|| Regex::new(r"(?:^|[^\w.$])wisp\s*\.\s*([A-Za-z_$][\w$]*)").ok());

/// What it does that won't work, to go after its file's name.
pub fn problems(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if text.len() as u64 > MAX {
        out.push(format!("is {} bytes: a page is {} KB at most", text.len(), MAX / 1024));
    }
    out.extend(BLOCKED.iter().filter(|(re, _)| re.is_match(text)).map(|(_, why)| (*why).to_owned()));
    for name in NAMES.as_ref().into_iter().flat_map(|re| re.captures_iter(text)).filter_map(|c| c.get(1)).map(|m| m.as_str()) {
        let line = format!("uses wisp.{name}: an html page's wisp has only wisp.{}", API.join(", wisp."));
        if !API.contains(&name) && !["render", "box"].contains(&name) && !out.contains(&line) {
            out.push(line);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_closed_page_cant_do_is_said_and_a_plain_one_is_fine() {
        let fine = "<style>h1 { color: var(--ink) }</style><h1>Hi</h1><img src=\"data:image/png;base64,AA\"><script>document.title = 1; wisp.call('runtime.list').then(x => 0); wisp.on('theme', () => 0)</script>";
        assert_eq!(problems(fine), Vec::<String>::new());
        for (bad, why) in [
            ("<img src='https://x.dev/a.png?d=1'>", "no network"),
            ("<img src=//x.dev/a.png>", "no network"),
            ("<script src=\"app.js\"></script>", "one file"),
            ("<link rel=stylesheet href=a.css>", "<style>"),
            ("<style>body { background: url(https://x.dev/a) }</style>", "no network"),
            ("<iframe srcdoc='x'></iframe>", "another page"),
            ("<form action='/x'>", "wisp.call"),
            ("<script>fetch('/api')</script>", "wisp.call"),
            ("<script>new WebSocket('wss://x')</script>", "no network"),
            ("<script>localStorage.x = 1</script>", "storage"),
            ("<script>wisp.render({})</script>", "draws itself"),
            ("<script>wisp.fs('x')</script>", "wisp.fs"),
        ] {
            assert!(problems(bad).iter().any(|p| p.contains(why)), "{bad}: {:?}", problems(bad));
        }
        assert!(problems(&" ".repeat(300 * 1024))[0].contains("256 KB"));
    }
}
