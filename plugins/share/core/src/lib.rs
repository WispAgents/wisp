//! wisp-share-core: what a share takes out before it leaves (ADR-0027), without IO.
//!
//! - **Secrets**: API keys and tokens by their shapes (OpenAI/Anthropic `sk-…`, GitHub `ghp_…` /
//!   `github_pat_…`, Slack `xox…`, AWS `AKIA…`, Google `AIza…`, bearer tokens, private key blocks, and
//!   `password=…`-style assignments) → `<secret>`.
//! - **Env**: the values of the sharer's secret-looking environment variables (`*KEY*`, `*TOKEN*`,
//!   `*SECRET*`, `*PASSWORD*`, `*PASS`, `AUTH`, …: [`secret_name`]) → `<env:NAME>`.
//! - **Inline** ([`mask_inline`], terminal context): a secret typed in a command (`DB_PASSWORD=… npm run`,
//!   `--password …`, `mysql -p…`) → `<secret>`.
//! - **Paths**: the project folder → `<project>`, the home folder → `~`.
//! - **Others**: where the text refers to another task or a crew member the sharer didn't choose (a mention chip,
//!   `@[Title](wisp:<id>)` / `@[Name](crew:<id>)`, or the bare id) → `<task>` / `<crew>`. Their titles and names as
//!   words stay: a task titled "login" never blanks "fix the login bug" (QA round 12 #3).
//!
//! The same scrub serves `wisp history export`.

use std::sync::OnceLock;

use regex::Regex;

mod assign;
pub mod guest;
mod prepared;
pub use assign::{mask_inline, secret_name};
use serde_json::{Map, Value};
use wisp_share_api::{Bundle, Redaction};

/// What to take out besides the secret shapes.
#[derive(Debug, Clone, Default)]
pub struct Scrub {
    /// (name, value) of the sharer's secret-looking environment variables
    pub env: Vec<(String, String)>,
    pub project: String,
    pub home: String,
    /// other tasks' ids: a mention of one, or the id, → `<task>`
    pub tasks: Vec<String>,
    /// the ids of crew members the sharer didn't choose: a mention of one, or the id, → `<crew>`
    pub crew: Vec<String>,
}

fn mention() -> Option<&'static Regex> {
    static M: OnceLock<Option<Regex>> = OnceLock::new();
    M.get_or_init(|| Regex::new(r"@\[([^\]\n]{1,200})\]\((wisp|crew):([A-Za-z0-9_-]{4,64})\)").ok()).as_ref()
}

/// Environment variables whose values a share masks.
pub fn secret_env(vars: impl IntoIterator<Item = (String, String)>) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = vars.into_iter().filter(|(k, v)| v.len() >= 8 && secret_name(k)).collect();
    // longest first, so a value inside another is masked by the longer
    out.sort_by_key(|(_, v)| std::cmp::Reverse(v.len()));
    out
}

fn patterns() -> &'static [Regex] {
    static P: OnceLock<Vec<Regex>> = OnceLock::new();
    P.get_or_init(|| {
        [
            r"-----BEGIN [A-Z ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z ]*PRIVATE KEY-----",
            r"\bsk-(?:ant-|proj-)?[A-Za-z0-9_-]{20,}",
            r"\bgh[pousr]_[A-Za-z0-9]{30,}",
            r"\bgithub_pat_[A-Za-z0-9_]{30,}",
            // npm's access tokens: `npm_` and 36 (or more) letters and digits (audit H HS9)
            r"\bnpm_[A-Za-z0-9]{36,}\b",
            r"\bxox[abprs]-[A-Za-z0-9-]{10,}",
            r"\bAKIA[0-9A-Z]{16}\b",
            r"\bAIza[0-9A-Za-z_-]{35}",
            r"(?i)\bbearer\s+[A-Za-z0-9._~+/-]{20,}=*",
            // the name and what joins it stay (`X-Api-Key: <secret>`, `password=<secret>`; audit H HS9): group 1. A mask
            // already made isn't masked again (audit I IS7: `https://x-access-token:<secret>@host/path` lost its host and
            // path); a password with `@` in it is still all masked (the review)
            r#"(?i)(\b(?:api[_-]?key|(?:access[_-]?)?token|secret|password|passwd)\b\s*[:=]\s*["']?)[^\s"',;<][^\s"',;]{7,}"#,
        ]
        .iter()
        .filter_map(|p| Regex::new(p).ok())
        .collect()
    })
}

/// A secret shortened for the preview: its start and end only.
fn hint(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    if c.len() <= 8 {
        return "…".into();
    }
    format!("{}…{}", c[..4].iter().collect::<String>(), c[c.len() - 4..].iter().collect::<String>())
}

/// A character a file or folder name goes on with: after a match, it means the match was only the start of a longer
/// name (`/x/proj` in `/x/proj-old`); before one, that the match sits inside a longer path (`/mnt/x/proj`).
fn name_char(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, '-' | '_' | '~' | '+' | '@')
}

/// `from` matched as a whole path in `t` at `at`: nothing of a path before it, and after it a separator, the end, or
/// a character no name has (a `.` counts only when no name goes on after it: `proj.` ends a sentence, `proj.old`
/// is another folder).
fn whole_at(t: &str, at: usize, from: &str) -> bool {
    let before = t[..at].chars().next_back();
    if before.is_some_and(|c| name_char(c) || matches!(c, '/' | '\\' | '.')) {
        return false;
    }
    let mut rest = t[at + from.len()..].chars();
    match rest.next() {
        None | Some('/' | '\\') => true,
        Some('.') => !rest.next().is_some_and(|c| name_char(c) || c == '.'),
        Some(c) => !name_char(c),
    }
}

/// `t` with each whole-path occurrence of `from` as `to`; None when there's none.
fn replace_path(t: &str, from: &str, to: &str) -> Option<String> {
    let mut out = String::with_capacity(t.len());
    let mut done = 0;
    let mut any = false;
    for (at, _) in t.match_indices(from) {
        if at < done || !whole_at(t, at, from) {
            continue;
        }
        out.push_str(&t[done..at]);
        out.push_str(to);
        done = at + from.len();
        any = true;
    }
    any.then(|| {
        out.push_str(&t[done..]);
        out
    })
}

/// The ways the project and home folders are written, each with what it becomes, longest first (so the project goes
/// before the home it's in): as given, macOS's `/private` twin of `/tmp` and `/var`, the other separator (Windows),
/// and the project relative to home (`~/src/app`).
fn folder_forms(project: &str, home: &str) -> Vec<(String, &'static str)> {
    let trim = |p: &str| p.trim_end_matches(['/', '\\']).to_owned();
    let (project, home) = (trim(project), trim(home));
    let mut forms: Vec<(String, &'static str)> = Vec::new();
    let mut add = |p: String, to: &'static str| {
        let spellings = [p.clone(), p.replace('\\', "/"), p.replace('/', "\\")];
        for p in spellings {
            let twin = p
                .strip_prefix("/private")
                .filter(|r| r.starts_with("/tmp") || r.starts_with("/var"))
                .map(str::to_owned)
                .or_else(|| (p.starts_with("/tmp") || p.starts_with("/var")).then(|| format!("/private{p}")));
            for f in std::iter::once(p).chain(twin) {
                if f.len() > 1 && !forms.iter().any(|(g, _)| *g == f) {
                    forms.push((f, to));
                }
            }
        }
    };
    if !project.is_empty() {
        add(project.clone(), "<project>");
        // `~/Downloads/wisp`: the project as home-relative text writes it
        if !home.is_empty()
            && let Some(rel) = project.strip_prefix(home.as_str()).filter(|r| r.starts_with(['/', '\\']))
        {
            add(format!("~{rel}"), "<project>");
        }
    }
    if !home.is_empty() {
        add(home, "~");
    }
    forms.sort_by_key(|(f, _)| std::cmp::Reverse(f.len()));
    forms
}

/// `text` scrubbed, with what was taken out (`at` is where it is).
pub fn scrub_text(text: &str, s: &Scrub, at: &str, out: &mut Vec<Redaction>) -> String {
    scrub_with(text, s, &prepared::Prepared::of(s), at, out)
}

/// Every secret pattern as one set: a string none of them matches (most of a bundle) skips them in one pass.
fn any_secret() -> Option<&'static regex::RegexSet> {
    static S: OnceLock<Option<regex::RegexSet>> = OnceLock::new();
    S.get_or_init(|| regex::RegexSet::new(patterns().iter().map(Regex::as_str).chain(assign::shape_patterns())).ok()).as_ref()
}

/// Perf audit 2026-11-19 #8: a string is copied only when something in it is taken out, and the secret patterns are
/// run one by one only on a string the set says one of them matches (then exactly as before, each on what the last
/// left). A 2 MB task's full preview spent 64–82 ms here, almost all of it on strings with nothing to take out.
fn scrub_with(text: &str, s: &Scrub, p: &prepared::Prepared, at: &str, out: &mut Vec<Redaction>) -> String {
    use std::borrow::Cow;
    let mut t: Cow<'_, str> = Cow::Borrowed(text);
    if any_secret().is_none_or(|set| set.is_match(text)) {
        t = Cow::Owned(secrets(text, at, out));
    }
    for (name, v) in &s.env {
        if t.contains(v.as_str()) {
            let now = format!("<env:{name}>");
            t = Cow::Owned(t.replace(v.as_str(), &now));
            out.push(Redaction { kind: "env".into(), at: at.into(), was: hint(v), now });
        }
    }
    for (from, to) in &p.forms {
        if t.contains(from.as_str())
            && let Some(next) = replace_path(&t, from, to)
        {
            t = Cow::Owned(next);
            out.push(Redaction { kind: "path".into(), at: at.into(), was: from.clone(), now: (*to).into() });
        }
    }
    for ids in &p.ids {
        if !ids.touches(&t) {
            continue;
        }
        let mut went = Vec::new();
        t = Cow::Owned(ids.replace(&t, &mut went));
        out.extend(went.into_iter().map(|was| Redaction { kind: "name".into(), at: at.into(), was, now: ids.to.into() }));
    }
    t.into_owned()
}

/// The secret patterns, each on what the one before left.
fn secrets(text: &str, at: &str, out: &mut Vec<Redaction>) -> String {
    let mut t = text.to_owned();
    for re in patterns() {
        if re.is_match(&t) {
            let mut found = Vec::new();
            t = re
                .replace_all(&t, |c: &regex::Captures<'_>| {
                    // what was hidden, without the name that stays (`token=` of `token=<secret>`): the preview's hint
                    let kept = c.get(1).map_or("", |k| k.as_str());
                    found.push(c[0][kept.len()..].to_owned());
                    format!("{kept}<secret>")
                })
                .into_owned();
            out.extend(found.into_iter().map(|f| Redaction {
                kind: "secret".into(),
                at: at.into(),
                was: hint(&f),
                now: "<secret>".into(),
            }));
        }
    }
    // the shapes that keep their structure (`user:<secret>@host`, `"password":"<secret>"`, review r194 of GS4)
    let (shaped, found) = assign::mask_shapes(&t);
    out.extend(found.iter().map(|f| Redaction { kind: "secret".into(), at: at.into(), was: hint(f), now: "<secret>".into() }));
    shaped
}

/// Every string in `v` scrubbed (keys too, for paths).
pub fn scrub(v: &Value, s: &Scrub, at: &str, out: &mut Vec<Redaction>) -> Value {
    scrub_value(v, s, &prepared::Prepared::of(s), at, out)
}

fn scrub_value(v: &Value, s: &Scrub, p: &prepared::Prepared, at: &str, out: &mut Vec<Redaction>) -> Value {
    match v {
        Value::String(t) => Value::String(scrub_with(t, s, p, at, out)),
        Value::Array(a) => Value::Array(a.iter().enumerate().map(|(i, x)| scrub_value(x, s, p, &format!("{at}/{i}"), out)).collect()),
        Value::Object(o) => Value::Object(
            o.iter()
                .map(|(k, x)| (scrub_with(k, s, p, at, &mut Vec::new()), scrub_value(x, s, p, &format!("{at}/{k}"), out)))
                .collect::<Map<_, _>>(),
        ),
        other => other.clone(),
    }
}

/// The bytes a bundle's signature is over: its JSON without `sig`, keys sorted.
pub fn canonical(b: &Bundle) -> Vec<u8> {
    let mut v = serde_json::to_value(b).unwrap_or(Value::Null);
    if let Some(o) = v.as_object_mut() {
        o.remove("sig");
    }
    // serde_json's map is ordered by key: the text is canonical
    v.to_string().into_bytes()
}

/// How many redactions of each kind.
pub fn counts(r: &[Redaction]) -> Value {
    let mut m = Map::new();
    for x in r {
        let n = m.get(&x.kind).and_then(Value::as_u64).unwrap_or(0) + 1;
        m.insert(x.kind.clone(), Value::from(n));
    }
    Value::Object(m)
}

/// A file name from a title: `fix-the-login.wisp-task`.
pub fn slug(title: &str) -> String {
    let mut s = String::new();
    for c in title.chars() {
        if c.is_alphanumeric() {
            s.extend(c.to_lowercase());
        } else if !s.ends_with('-') && !s.is_empty() {
            s.push('-');
        }
        if s.len() >= 48 {
            break;
        }
    }
    let s = s.trim_end_matches('-');
    if s.is_empty() { "task".into() } else { s.to_owned() }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn secrets_env_paths_and_names_go() {
        let s = Scrub {
            env: secret_env([("MY_API_KEY".into(), "hunter2hunter2".into()), ("PATH".into(), "/usr/bin:/bin".into())]),
            project: "/Users/me/api".into(),
            home: "/Users/me".into(),
            tasks: vec!["01aa0000payroll0000000000000001".into()],
            ..Scrub::default()
        };
        let mut r = Vec::new();
        let v = json!({ "prompt": "use sk-ant-abcdefghijklmnopqrstuvwx and token=abcd1234efgh in /Users/me/api/src/a.ts, see ~/notes and /Users/me/x; key hunter2hunter2; like @[Payroll migration](wisp:01aa0000payroll0000000000000001)", "n": 3 });
        let got = scrub(&v, &s, "spec", &mut r);
        let p = got["prompt"].as_str().unwrap();
        assert_eq!(p, "use <secret> and token=<secret> in <project>/src/a.ts, see ~/notes and ~/x; key <env:MY_API_KEY>; like <task>");
        let kinds: Vec<&str> = r.iter().map(|x| x.kind.as_str()).collect();
        assert_eq!(kinds, ["secret", "secret", "env", "path", "path", "name"]);
        assert_eq!(r[0].was, "sk-a…uvwx", "the preview shows only its ends");
        assert_eq!(r[1].was, "abcd…efgh", "only what was hidden, not the name that stays (`token=`)");
        assert_eq!(counts(&r), json!({ "secret": 2, "env": 1, "path": 2, "name": 1 }));
        let key = "-----BEGIN OPENSSH PRIVATE KEY-----\nabc\n-----END OPENSSH PRIVATE KEY-----";
        assert_eq!(scrub_text(key, &Scrub::default(), "x", &mut Vec::new()), "<secret>");
        assert_eq!(slug("Fix the login: 401s!"), "fix-the-login-401s");
    }

    /// Audit I IS7 and its review: a value already masked isn't masked again (a URL's host and path stay), and a password
    /// with `@` in it is masked whole.
    #[test]
    fn a_mask_is_never_masked_again_and_an_at_sign_doesnt_end_a_password_audit_i_is7() {
        let s = Scrub::default();
        let t = |x: &str| scrub_text(x, &s, "x", &mut Vec::new());
        assert_eq!(t("password: P@ssw0rd123 ok"), "password: <secret> ok");
        assert_eq!(t("password: Sup3rS3cret@2024"), "password: <secret>");
        assert_eq!(t("https://x-access-token:<secret>@github.invalid/o/r.git"), "https://x-access-token:<secret>@github.invalid/o/r.git");
    }

    /// Review r194 of GS4: a share keeps the sharer's askpass and agent socket paths (they aren't secrets) and takes
    /// out a URL's credentials, a Basic header and a JSON password with their structure kept.
    #[test]
    fn a_share_keeps_paths_named_like_secrets_and_masks_credentials_in_place_review_r194() {
        let env = secret_env([
            ("GIT_ASKPASS".to_owned(), "/Applications/Code.app/askpass.sh".to_owned()),
            ("VSCODE_GIT_ASKPASS_MAIN".to_owned(), "/Applications/Code.app/askpass-main.js".to_owned()),
            ("SSH_AUTH_SOCK".to_owned(), "/private/tmp/com.apple.launchd.x/Listeners".to_owned()),
            ("GH_TOKEN".to_owned(), "gho_notashape12345".to_owned()),
        ]);
        assert_eq!(env.iter().map(|(k, _)| k.as_str()).collect::<Vec<_>>(), ["GH_TOKEN"]);
        let mut r = Vec::new();
        let t = r#"cloned https://ada:hunter2qa@git.x.dev/r.git; -H "Authorization: Basic YWRhOmh1bnRlcjI=" -d '{"password":"hunter2qa"}'"#;
        assert_eq!(
            scrub_text(t, &Scrub::default(), "x", &mut r),
            r#"cloned https://ada:<secret>@git.x.dev/r.git; -H "Authorization: Basic <secret>" -d '{"password":"<secret>"}'"#
        );
        assert_eq!(r.len(), 3, "{r:?}");
    }

    /// Audit H HS9: a header's name stayed cut off (`"X-<secret>"`), and npm's tokens weren't known by their shape.
    #[test]
    fn a_header_keeps_its_name_and_npm_tokens_go_by_shape_audit_h_hs9() {
        let mut r = Vec::new();
        assert_eq!(
            scrub_text(r#"curl -H "X-Api-Key: abcd1234efgh5678" https://x.dev"#, &Scrub::default(), "x", &mut r),
            r#"curl -H "X-Api-Key: <secret>" https://x.dev"#
        );
        assert_eq!(
            scrub_text("token is npm_Ab3dE5fG7hI9jK1lM3nO5pQ7rS9tU1vW3xY5z, ok", &Scrub::default(), "x", &mut r),
            "token is <secret>, ok"
        );
        assert_eq!(scrub_text("npm_install_flags", &Scrub::default(), "x", &mut r), "npm_install_flags");
    }

    /// QA round 12 #3: a task titled "login" made the shared prompt "fix the login bug" read "fix the <task> bug". Other
    /// tasks and crew members are taken out where they are referred to (a mention chip, an id), never as words.
    #[test]
    fn other_tasks_and_crew_go_where_they_are_named_never_as_words() {
        let login = "01ab0000000070008000000000000a11";
        let me = "01ab0000000070008000000000000b22";
        let ada = "crew0ada01";
        let s = Scrub { tasks: vec![login.into()], crew: vec![ada.into()], ..Scrub::default() };
        let mut r = Vec::new();
        // the QA example: the words stay, whatever other task is titled "login"
        assert_eq!(scrub_text("fix the login bug", &s, "report/answers/0/prompt", &mut r), "fix the login bug");
        assert!(r.is_empty(), "{r:?}");
        // a mention of that task, and its id, go; a mention of the shared task itself stays
        let t = format!("like @[login](wisp:{login}), see {login}, and @[this one](wisp:{me}); ask @[Ada](crew:{ada}) or Ada herself");
        let got = scrub_text(&t, &s, "spec/prompt", &mut r);
        assert_eq!(got, format!("like <task>, see <task>, and @[this one](wisp:{me}); ask <crew> or Ada herself"));
        let was: Vec<(&str, &str)> = r.iter().map(|x| (x.was.as_str(), x.now.as_str())).collect();
        assert_eq!(was, [("login", "<task>"), (login, "<task>"), ("Ada", "<crew>")], "the preview names what went");
        assert!(r.iter().all(|x| x.kind == "name"));
        // an id inside a longer word is someone else's text
        assert_eq!(scrub_text(&format!("x{login}y"), &s, "x", &mut Vec::new()), format!("x{login}y"));
    }

    /// QA round 15 (desktop #4, phone #3): the folders were replaced as plain text, so a sibling folder whose name starts
    /// with the project's path came out as `<project>-v2-dev-md/…`, and the project's `~/` form went out as it was. Each
    /// is taken out only as a whole path (followed by a separator, the end, or a character no name has), longest first.
    #[test]
    fn folders_go_only_as_whole_paths_in_any_of_their_forms() {
        let mac = Scrub { project: "/Users/mokh/Downloads/wisp".into(), home: "/Users/mokh".into(), ..Scrub::default() };
        let go = |s: &Scrub, text: &str| scrub_text(text, s, "x", &mut Vec::new());
        // desktop #4: the sibling checkout keeps its own name; only the home part of it goes
        assert_eq!(go(&mac, "/Users/mokh/Downloads/wisp-v2-dev-md/docs/dev.md"), "~/Downloads/wisp-v2-dev-md/docs/dev.md");
        assert_eq!(
            go(&mac, "Commit it in ~/Downloads/wisp-v2-dev-md and open a PR"),
            "Commit it in ~/Downloads/wisp-v2-dev-md and open a PR"
        );
        // the project in each of its forms, at the end of a sentence or in quotes too
        assert_eq!(go(&mac, "/Users/mokh/Downloads/wisp/docs/dev.md"), "<project>/docs/dev.md");
        assert_eq!(go(&mac, "see ~/Downloads/wisp/src and ~/Downloads/wisp."), "see <project>/src and <project>.");
        assert_eq!(
            go(&mac, "cd \"/Users/mokh/Downloads/wisp\" && ls /Users/mokh/Downloads/wisp.old"),
            "cd \"<project>\" && ls ~/Downloads/wisp.old"
        );
        // the home folder itself, and never a longer user name
        assert_eq!(go(&mac, "home is /Users/mokh, not /Users/mokhtar/x"), "home is ~, not /Users/mokhtar/x");
        // a path that only contains it is another folder
        assert_eq!(go(&mac, "/mnt/Users/mokh/Downloads/wisp/a"), "/mnt/Users/mokh/Downloads/wisp/a");
        // phone #3: macOS spells /tmp as /private/tmp either way
        let tmp = Scrub { project: "/private/tmp/qa15-proj".into(), home: "/Users/mokh".into(), ..Scrub::default() };
        assert_eq!(
            go(&tmp, "compare math.js with /private/tmp/qa15-proj-old/math.js"),
            "compare math.js with /private/tmp/qa15-proj-old/math.js"
        );
        assert_eq!(go(&tmp, "/private/tmp/qa15-proj/math.js and /tmp/qa15-proj/a.js"), "<project>/math.js and <project>/a.js");
        // Windows: either separator, the drive as written
        let win = Scrub { project: r"C:\Users\x\proj".into(), home: r"C:\Users\x".into(), ..Scrub::default() };
        assert_eq!(go(&win, r"C:\Users\x\proj\src\a.rs"), r"<project>\src\a.rs");
        assert_eq!(go(&win, r"C:\Users\x\proj-old\a.rs"), r"~\proj-old\a.rs");
        assert_eq!(go(&win, "C:/Users/x/proj/b.rs, then C:/Users/x/proj2"), "<project>/b.rs, then ~/proj2");
        // what the preview lists: each form that went, once a text
        let mut r = Vec::new();
        scrub_text("/Users/mokh/Downloads/wisp/a and /Users/mokh/Downloads/wisp-old and ~/Downloads/wisp", &mac, "spec/prompt", &mut r);
        let went: Vec<(&str, &str)> = r.iter().map(|x| (x.was.as_str(), x.now.as_str())).collect();
        assert_eq!(went, [("/Users/mokh/Downloads/wisp", "<project>"), ("~/Downloads/wisp", "<project>"), ("/Users/mokh", "~")]);
    }

    #[test]
    fn the_signature_is_over_everything_but_itself() {
        let mut b = Bundle { id: "b1".into(), title: "t".into(), ..Bundle::default() };
        let one = canonical(&b);
        b.sig = "x".into();
        assert_eq!(canonical(&b), one);
        b.title = "u".into();
        assert_ne!(canonical(&b), one);
    }
}
