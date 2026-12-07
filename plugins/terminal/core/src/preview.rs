//! Design mode's preview (ADR-0182), the decisions: which page size a word names, where an address the agent gives
//! points (a path of the app, or another local server), and the console the page's script reports through the proxy
//! (`/__wisp/log`), kept for the agent's `wisp_preview logs`. Pure: the host reads, writes and clocks.

use std::collections::VecDeque;

use serde_json::Value;
use wisp_terminal_api::Viewport;

/// Where the proxy serves Design mode's script (pins, areas, drawing, the console) in the app's own pages.
pub const DESIGN_PATH: &str = "/__wisp/design.js";
pub const DESIGN_JS: &str = include_str!("../assets/design.js");
/// Where that script reports the page's console, errors and failed requests (a POST of a JSON array).
pub const LOG_PATH: &str = "/__wisp/log";
/// A report bigger than this is refused (the page is the app's: it could send anything).
pub const LOG_MAX: usize = 256 * 1024;
/// How many console lines a preview keeps (the oldest go first).
pub const CONSOLE_KEEP: usize = 400;
/// One line's text is cut to this many characters.
const LINE_MAX: usize = 2000;

/// The page sizes the preview offers by name (what the stage's size menu shows, the same words).
pub const SIZES: [(&str, u32, u32); 4] = [("desktop", 1440, 900), ("laptop", 1280, 800), ("tablet", 768, 1024), ("phone", 390, 844)];

/// The size a word names: a preset, `full` (as big as the preview: `None`), or `<width>x<height>` (each 200 to 4000).
///
/// # Errors
/// A word that names no size, in words the agent can act on.
pub fn size_of(word: &str) -> Result<Option<Viewport>, String> {
    let w = word.trim().to_ascii_lowercase();
    if matches!(w.as_str(), "full" | "responsive" | "fit") {
        return Ok(None);
    }
    if let Some(&(_, width, height)) = SIZES.iter().find(|(n, ..)| *n == w) {
        return Ok(Some(Viewport { width, height }));
    }
    let dims = w.split_once(['x', '×', '*']).and_then(|(a, b)| Some((a.trim().parse::<u32>().ok()?, b.trim().parse::<u32>().ok()?)));
    match dims {
        Some((width, height)) if (200..=4000).contains(&width) && (200..=4000).contains(&height) => Ok(Some(Viewport { width, height })),
        _ => Err(format!("`{word}` isn't a size: say desktop, laptop, tablet, phone, full, or <width>x<height> (390x844).")),
    }
}

/// Where an address the agent gives points: a page of the app (`port: None`), or a page of another server on this
/// computer (`port`: show it through the preview, attached).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Target {
    pub path: String,
    pub port: Option<u16>,
}

/// `/pricing`, `pricing`, `?tab=2` → a path of the app; `http://localhost:5173/x` (or `127.0.0.1`, `[::1]`) → that server.
///
/// # Errors
/// Another computer's address (the preview shows this computer's servers only), or a port that isn't one.
pub fn target_of(given: &str) -> Result<Target, String> {
    let g = given.trim();
    let Some(rest) = g.strip_prefix("http://").or_else(|| g.strip_prefix("https://")) else {
        let path = if g.is_empty() || g.starts_with('/') { g.to_owned() } else { format!("/{g}") };
        return Ok(Target { path, port: None });
    };
    let (host, path) = rest.find(['/', '?', '#']).map_or((rest, "/"), |i| (&rest[..i], &rest[i..]));
    let (name, port) = host.rsplit_once(':').map_or((host, ""), |(n, p)| (n, p));
    if !matches!(name, "localhost" | "127.0.0.1" | "[::1]" | "0.0.0.0") {
        return Err(format!("The preview shows servers on this computer only (localhost): `{g}` is elsewhere."));
    }
    let port =
        if port.is_empty() { 80 } else { port.parse::<u16>().ok().filter(|p| *p > 0).ok_or_else(|| format!("`{port}` isn't a port."))? };
    let path = if path.starts_with('/') { path.to_owned() } else { format!("/{path}") };
    Ok(Target { path, port: Some(port) })
}

/// One line of the page's console as the agent reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    /// `error`, `warn`, `info`, `log`, `net` (a failed request) or `page` (a page loaded)
    pub level: String,
    pub text: String,
    /// the page it came from (its path)
    pub page: String,
}

impl Line {
    fn serious(&self) -> bool {
        matches!(self.level.as_str(), "error" | "net")
    }
}

/// The page's console, as its script reported it: the last [`CONSOLE_KEEP`] lines.
#[derive(Debug, Default)]
pub struct Console {
    lines: VecDeque<Line>,
}

fn cut(s: &str, n: usize) -> String {
    let one = s.replace('\r', "");
    if one.chars().count() <= n {
        return one;
    }
    let mut out: String = one.chars().take(n.saturating_sub(1)).collect();
    out.push('…');
    out
}

impl Console {
    /// A report from the page (`[{ level, text, page }]`), read defensively: what isn't a line is skipped, a level it
    /// doesn't know is `log`, each text cut. How many lines were kept.
    pub fn push_report(&mut self, body: &Value) -> usize {
        let Some(list) = body.as_array() else { return 0 };
        let mut n = 0;
        for v in list.iter().take(CONSOLE_KEEP) {
            let Some(text) = v.get("text").and_then(Value::as_str).filter(|t| !t.trim().is_empty()) else { continue };
            let level = match v.get("level").and_then(Value::as_str) {
                Some(l @ ("error" | "warn" | "info" | "log" | "net" | "page")) => l.to_owned(),
                // a page loaded anew (the script's first line): what the last one said is gone, as the agent fixed
                // and reloaded; the console starts again from this page, as a browser's does
                Some("load") => {
                    self.lines.clear();
                    "page".to_owned()
                }
                _ => "log".to_owned(),
            };
            let page = cut(v.get("page").and_then(Value::as_str).unwrap_or(""), 200);
            self.lines.push_back(Line { level, text: cut(text, LINE_MAX), page });
            n += 1;
            while self.lines.len() > CONSOLE_KEEP {
                self.lines.pop_front();
            }
        }
        n
    }

    /// How many errors and failed requests are kept now.
    #[must_use]
    pub fn serious(&self) -> usize {
        self.lines.iter().filter(|l| l.serious()).count()
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }

    /// The console for the agent: errors and failed requests only (`all`: every line), the newest `limit`, oldest
    /// first, each `[level] text (page)`.
    #[must_use]
    pub fn render(&self, all: bool, limit: usize) -> String {
        let picked: Vec<&Line> = self.lines.iter().filter(|l| all || l.serious() || l.level == "page").collect();
        let from = picked.len().saturating_sub(limit);
        let shown = picked.get(from..).unwrap_or_default();
        if shown.iter().all(|l| l.level == "page") && !all {
            return String::new();
        }
        shown
            .iter()
            .map(|l| if l.page.is_empty() { format!("[{}] {}", l.level, l.text) } else { format!("[{}] {} ({})", l.level, l.text, l.page) })
            .collect::<Vec<_>>()
            .join("\n")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_size_is_a_preset_full_or_width_by_height_within_reason() {
        assert_eq!(size_of("phone"), Ok(Some(Viewport { width: 390, height: 844 })));
        assert_eq!(size_of(" Desktop "), Ok(Some(Viewport { width: 1440, height: 900 })));
        assert_eq!(size_of("full"), Ok(None));
        assert_eq!(size_of("375x667"), Ok(Some(Viewport { width: 375, height: 667 })));
        assert_eq!(size_of("375×667"), Ok(Some(Viewport { width: 375, height: 667 })));
        assert!(size_of("10x10").is_err(), "too small to be a page");
        assert!(size_of("big").unwrap_err().contains("390x844"), "says what it takes");
    }

    #[test]
    fn an_address_is_a_path_of_the_app_or_another_local_server_never_another_computer() {
        assert_eq!(target_of("/pricing"), Ok(Target { path: "/pricing".into(), port: None }));
        assert_eq!(target_of("pricing?x=1"), Ok(Target { path: "/pricing?x=1".into(), port: None }));
        assert_eq!(target_of(""), Ok(Target { path: String::new(), port: None }));
        assert_eq!(target_of("http://localhost:5173/a/b?c#d"), Ok(Target { path: "/a/b?c#d".into(), port: Some(5173) }));
        assert_eq!(target_of("http://127.0.0.1:8080"), Ok(Target { path: "/".into(), port: Some(8080) }));
        assert_eq!(target_of("http://[::1]:3000/x"), Ok(Target { path: "/x".into(), port: Some(3000) }));
        assert!(target_of("https://example.com/x").unwrap_err().contains("this computer"));
        assert!(target_of("http://localhost:99999/").is_err());
    }

    #[test]
    fn the_console_keeps_what_the_page_reports_cut_and_bounded_and_the_agent_reads_errors_first() {
        let mut c = Console::default();
        let n = c.push_report(&json!([
            {"level": "page", "text": "Loaded /pricing", "page": "/pricing"},
            {"level": "log", "text": "hello", "page": "/pricing"},
            {"level": "error", "text": "TypeError: x is undefined", "page": "/pricing"},
            {"level": "net", "text": "GET /api/plans 500", "page": "/pricing"},
            {"level": "weird", "text": "kept as a log"},
            {"text": ""},
            "not a line",
        ]));
        assert_eq!(n, 5);
        assert_eq!(c.serious(), 2);
        let errs = c.render(false, 20);
        assert_eq!(
            errs,
            "[page] Loaded /pricing (/pricing)\n[error] TypeError: x is undefined (/pricing)\n[net] GET /api/plans 500 (/pricing)"
        );
        assert!(c.render(true, 20).contains("[log] kept as a log"));
        assert_eq!(c.render(true, 1), "[log] kept as a log", "the newest");
        // a page's flood: bounded, and each line cut
        let big = "x".repeat(5000);
        c.push_report(&Value::Array((0..1000).map(|_| json!({"level": "log", "text": big})).collect()));
        assert!(c.lines.len() <= CONSOLE_KEEP);
        assert!(c.lines.back().unwrap().text.chars().count() <= LINE_MAX);
        assert_eq!(c.push_report(&json!({"not": "a list"})), 0);
    }

    #[test]
    fn a_quiet_page_reads_as_nothing_wrong() {
        let mut c = Console::default();
        c.push_report(&json!([{"level": "page", "text": "Loaded /"}, {"level": "log", "text": "hi"}]));
        assert_eq!(c.render(false, 20), "", "only page loads: nothing to report");
    }

    #[test]
    fn a_page_loaded_anew_forgets_the_errors_of_the_one_before() {
        let mut c = Console::default();
        c.push_report(&json!([{"level": "load", "text": "Loaded /"}, {"level": "error", "text": "TypeError: boom"}]));
        assert_eq!(c.serious(), 1);
        // the agent fixed it and reloaded: the error is gone, the console starts at the new load
        c.push_report(&json!([{"level": "load", "text": "Loaded /", "page": "/"}, {"level": "log", "text": "fine"}]));
        assert_eq!(c.serious(), 0);
        assert_eq!(c.render(true, 20), "[page] Loaded / (/)\n[log] fine");
        // a single-page app's move (a page line) keeps what came before
        c.push_report(&json!([{"level": "error", "text": "late"}, {"level": "page", "text": "Showing /b"}]));
        assert_eq!(c.serious(), 1);
    }
}
