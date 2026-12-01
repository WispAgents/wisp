//! Cursor became Grok Build (2026-11-30): an auto-update repoints `cursor-agent` (and `agent`) at Grok's binary, which
//! answers `--version` with `grok 2.0.5` and opens `--help` with "Grok Build TUI". The Cursor CLIs it replaced stay in
//! `~/.local/share/cursor-agent/versions/<date>-<hash>/`. These read the banners only: Grok's stream shapes aren't
//! Cursor's and aren't parsed here.

use wisp_harness_kit::Re;

/// Cursor's own version: `2026.11.13-eacade1`.
static CURSOR_VERSION: Re = Re::new(r"^\d{4}\.\d{1,2}\.\d{1,2}-[0-9a-f]+$");
/// Grok's: `grok 1.0.92 (b06756fd6256) [alpha]`, `grok 2.0.5`.
static GROK_VERSION: Re = Re::new(r"(?i)^grok\s+v?\d");

/// What `<bin> --version` printed: the Cursor CLI's date-and-hash version.
pub fn is_cursor_version(line: &str) -> bool {
    CURSOR_VERSION.is_match(line.trim())
}

/// What `<bin> --version` printed: Grok's version, so the program is Grok Build, whatever its name.
pub fn is_grok_version(line: &str) -> bool {
    GROK_VERSION.is_match(line.trim())
}

/// What `<bin> --help` printed: Grok Build's banner ("Grok Build TUI").
pub fn is_grok_help(out: &str) -> bool {
    out.to_lowercase().contains("grok build")
}

/// Where the Cursor CLIs an update left behind live, under `home`.
pub fn versions_dir(home: &str) -> String {
    format!("{}/.local/share/cursor-agent/versions", home.trim_end_matches('/'))
}

/// The Cursor CLIs kept in [`versions_dir`] to try, newest first (their names sort by date): only Cursor-shaped names, at
/// most `max`, each as its `cursor-agent` path. A name may come as a bare name or a full path.
pub fn kept_candidates(home: &str, names: &[String], max: usize) -> Vec<String> {
    let dir = versions_dir(home);
    let mut v: Vec<&str> =
        names.iter().map(|n| n.trim_end_matches('/').rsplit('/').next().unwrap_or_default()).filter(|n| is_cursor_version(n)).collect();
    v.sort_unstable_by(|a, b| b.cmp(a));
    v.dedup();
    v.into_iter().take(max).map(|n| format!("{dir}/{n}/cursor-agent")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Banners captured on 2026-12-01: `cursor-agent` 2026.11.13 and Grok Build's `grok` 1.0.92 (the binary the update
    /// points `cursor-agent` at), plus the public report's `grok 2.0.5`.
    #[test]
    fn it_tells_the_cursor_cli_from_grok_build_by_its_banners() {
        let cursor_v = include_str!("../tests/cli/cursor-version.txt");
        let cursor_h = include_str!("../tests/cli/cursor-help.txt");
        let grok_v = include_str!("../tests/cli/grok-build-version.txt");
        let grok_h = include_str!("../tests/cli/grok-build-help.txt");
        assert!(is_cursor_version(cursor_v) && !is_grok_version(cursor_v));
        assert!(is_grok_version(grok_v) && !is_cursor_version(grok_v));
        assert!(is_grok_version("grok 2.0.5\n"));
        assert!(is_grok_help(grok_h) && !is_grok_help(cursor_h));
        assert!(!is_grok_version("") && !is_cursor_version("") && !is_grok_help(""));
    }

    #[test]
    fn kept_clis_are_newest_first_and_cursor_shaped_only() {
        let names: Vec<String> =
            ["2026.10.01-e373342", "2026.11.13-eacade1", "grok-2.0.5", "/h/x/2026.10.22-27dcf5f/", ".DS_Store"].map(str::to_owned).to_vec();
        assert_eq!(
            kept_candidates("/h/", &names, 2),
            [
                "/h/.local/share/cursor-agent/versions/2026.11.13-eacade1/cursor-agent",
                "/h/.local/share/cursor-agent/versions/2026.10.22-27dcf5f/cursor-agent"
            ]
        );
        assert_eq!(kept_candidates("/h", &[], 3), Vec::<String>::new());
    }
}
