//! wisp.secrets' pure logic (ADR-0190): which names a request may use, what a value must be to be kept out of the
//! transcript, `op`'s JSON read into labels and references (its values dropped as they're read), `op`'s errors in
//! words, redaction of a task's values in a line, and the agent tool's definition and answers.

use serde_json::{Value, json};
use wisp_secrets_api::{Field, Item, Vault};

/// A value shorter than this can't be hidden in a transcript without hiding other text with it: refused.
pub const MIN_LEN: usize = 8;
/// The most a value may be (a key, a certificate): 64 KiB.
pub const MAX_LEN: usize = 64 * 1024;
/// What a hidden value reads as.
pub fn mask(name: &str) -> String {
    format!("[secret {name}]")
}

/// Names a process is shaped by: an agent can't ask for them (they'd change how its process runs, not give it a key).
const RESERVED: &[&str] = &[
    "PATH",
    "HOME",
    "USER",
    "LOGNAME",
    "SHELL",
    "TMPDIR",
    "TMP",
    "TEMP",
    "LANG",
    "PWD",
    "TERM",
    "NODE_OPTIONS",
    "PYTHONPATH",
    "PYTHONHOME",
    "RUBYOPT",
    "PERL5OPT",
    "BASH_ENV",
    "ENV",
    "IFS",
    "PROMPT_COMMAND",
    "SSH_AUTH_SOCK",
    "GIT_DIR",
    "EDITOR",
];
const RESERVED_PREFIX: &[&str] = &["LD_", "DYLD_", "WISP_", "LC_", "GIT_CONFIG", "OP_", "CLAUDE_", "CODEX_", "MCP_"];

/// Whether an agent may ask for `name`: an environment variable's name (`^[A-Z_][A-Z0-9_]{0,63}$`) that doesn't shape
/// a process. Err: why not, in words the agent reads.
pub fn name_ok(name: &str) -> Result<(), String> {
    let well_formed = !name.is_empty()
        && name.len() <= 64
        && name.bytes().enumerate().all(|(i, b)| b == b'_' || b.is_ascii_uppercase() || (i > 0 && b.is_ascii_digit()));
    if !well_formed {
        return Err(format!(
            "`{name}` isn't an environment variable name: use capitals, digits and _ (STRIPE_API_KEY), at most 64, not starting with a digit"
        ));
    }
    if RESERVED.contains(&name) || RESERVED_PREFIX.iter().any(|p| name.starts_with(p)) {
        return Err(format!("`{name}` shapes how a process runs, so it can't be asked for: name the key itself (VERCEL_TOKEN)"));
    }
    Ok(())
}

/// Whether a value can be given: long enough to hide, short enough to keep. Err: why not, for the card.
pub fn value_ok(value: &str) -> Result<(), String> {
    if value.chars().count() < MIN_LEN {
        return Err(format!("A value under {MIN_LEN} characters can't be kept out of the transcript: it would hide other text too."));
    }
    if value.len() > MAX_LEN {
        return Err("That value is over 64 KB.".into());
    }
    Ok(())
}

/// Whether `key` is a secret a person named (`wisp secret set NAME`, Settings → Secrets' *Add secret*): letters,
/// digits, `_` and `-`, at most 64, as `resources.secretSet` checks it. Anything else in secrets.json is wisp's own (a
/// connector's sign-in `connector:linear:oauth`, a machine's key `machines.3f2a`): listed read-only, never set or
/// removed from here.
pub fn user_name(key: &str) -> bool {
    !key.is_empty() && key.len() <= 64 && key.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// The scheme of a vault reference (`op` for `op://Work/Vercel/credential`): `<scheme>://` then a vault, an item and a
/// field (a section between them allowed), none empty. 1Password's names may hold spaces (`op://Work/Sentry CI/token`);
/// a line break or space at either end may not. None: a value, not a reference.
pub fn reference_scheme(raw: &str) -> Option<&str> {
    let (scheme, rest) = raw.split_once("://")?;
    let scheme_ok = !scheme.is_empty() && scheme.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    let parts: Vec<&str> = rest.split('/').collect();
    let path_ok = (3..=4).contains(&parts.len()) && parts.iter().all(|p| !p.trim().is_empty());
    (scheme_ok && path_ok && raw.trim() == raw && !raw.contains(['\n', '\r'])).then_some(scheme)
}

/// The secrets.json key of a value given to task `task` for variable `name` (in the `secrets` namespace).
pub fn request_key(task: &str, name: &str) -> String {
    format!("request:{task}:{name}")
}

/// The task and variable of a [`request_key`].
pub fn parse_request_key(key: &str) -> Option<(&str, &str)> {
    let rest = key.strip_prefix("request:")?;
    rest.rsplit_once(':').filter(|(t, n)| !t.is_empty() && !n.is_empty())
}

/// The secrets.json key of a provider's service-account token.
pub fn token_key(provider: &str) -> String {
    format!("token:{provider}")
}

/// `line` with each value hidden: the value as written, and as a JSON string carries it (`"`, `\`, newlines and
/// control characters escaped), since the harnesses' stream formats are JSON lines. None: nothing to hide.
pub fn hide(line: &str, values: &[(String, String)]) -> Option<String> {
    let mut out: Option<String> = None;
    for (name, value) in values {
        if value.chars().count() < MIN_LEN {
            continue;
        }
        let escaped = serde_json::to_string(value).ok().map(|s| s[1..s.len() - 1].to_owned());
        for form in std::iter::once(value.as_str()).chain(escaped.as_deref().filter(|e| *e != value)) {
            let cur = out.as_deref().unwrap_or(line);
            if cur.contains(form) {
                out = Some(cur.replace(form, &mask(name)));
            }
        }
    }
    out
}

/// `op whoami --format json`: the account's address and whether it's a service account.
pub fn whoami(text: &str) -> (String, bool) {
    let v: Value = serde_json::from_str(text.trim()).unwrap_or(Value::Null);
    let url = v.get("url").and_then(Value::as_str).unwrap_or_default();
    let host = url.trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/').to_owned();
    (host, v.get("user_type").and_then(Value::as_str) == Some("SERVICE_ACCOUNT"))
}

pub fn vaults(text: &str) -> Vec<Vault> {
    let v: Value = serde_json::from_str(text.trim()).unwrap_or(Value::Null);
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| Some(Vault { id: x.get("id")?.as_str()?.to_owned(), name: x.get("name")?.as_str()?.to_owned() }))
                .collect()
        })
        .unwrap_or_default()
}

pub fn items(text: &str) -> Vec<Item> {
    let v: Value = serde_json::from_str(text.trim()).unwrap_or(Value::Null);
    let mut out: Vec<Item> = v
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|x| {
                    Some(Item {
                        id: x.get("id")?.as_str()?.to_owned(),
                        title: x.get("title")?.as_str()?.to_owned(),
                        vault: x.pointer("/vault/name").and_then(Value::as_str).unwrap_or_default().to_owned(),
                        category: x.get("category").and_then(Value::as_str).unwrap_or_default().to_owned(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    out.sort_by_key(|i| i.title.to_lowercase());
    out
}

/// `op item get --format json`'s fields as labels and references. `op` answers with each field's value too: it is
/// dropped here, as the JSON is read, and never kept, logged or sent on.
pub fn fields(text: &str) -> Vec<Field> {
    let v: Value = serde_json::from_str(text.trim()).unwrap_or(Value::Null);
    v.get("fields")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|f| {
                    let reference = f.get("reference")?.as_str()?.to_owned();
                    // a field with nothing in it (an empty notes field) isn't one to give
                    if f.get("value").is_none_or(|v| v.as_str().is_some_and(str::is_empty)) {
                        return None;
                    }
                    Some(Field {
                        id: f.get("id").and_then(Value::as_str).unwrap_or_default().to_owned(),
                        label: f.get("label").and_then(Value::as_str).unwrap_or_default().to_owned(),
                        reference,
                        concealed: f.get("type").and_then(Value::as_str) == Some("CONCEALED"),
                    })
                })
                .collect()
        })
        .unwrap_or_default()
}

/// What `op` said on stderr, as a state (`locked` or `failing`) and its message without the log prefix.
pub fn op_error(stderr: &str) -> (&'static str, String) {
    let line = stderr.lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or_default();
    // `[ERROR] 2026/12/06 12:00:00 account is not signed in`
    let msg = line.strip_prefix("[ERROR]").map_or(line, |r| r.trim_start().splitn(3, ' ').nth(2).unwrap_or(r)).trim().to_owned();
    let low = msg.to_lowercase();
    let state = if low.contains("not signed in")
        || low.contains("locked")
        || low.contains("session expired")
        || low.contains("authorization prompt dismissed")
    {
        "locked"
    } else {
        "failing"
    };
    (state, if msg.is_empty() { "1Password's CLI failed without saying why".into() } else { msg })
}

/// The agent's tool, as `tools/list` shows it (golden: `tests/goldens/tool.json`).
pub fn tool_def() -> Value {
    json!({
        "name": wisp_secrets_api::TOOL,
        "description": "Ask the user for a secret this task needs (an API key, a token, a password), by its environment variable name and why. The user types it or picks it from their vault on a private card; it never appears in the chat, your reports or shares, and you never see it here. When given, it's in a file you read inside a command (export NAME=$(cat <file>)) and, from your next turn, in your environment as $NAME. Never print it, echo it or write it into a file in the repo. Waits for the user's answer (up to 30 minutes).",
        "inputSchema": {
            "type": "object",
            "properties": {
                "name": { "type": "string", "description": "The environment variable to put it in: capitals, digits and _ (VERCEL_TOKEN)." },
                "reason": { "type": "string", "description": "Why the task needs it, in one sentence the user reads on the card." }
            },
            "required": ["name", "reason"]
        }
    })
}

/// What the agent reads back: provided (where it is), declined, or gone (never a value).
pub fn tool_answer(state: &str, name: &str, file: &str) -> String {
    match state {
        wisp_secrets_api::state::PROVIDED => format!(
            "Provided. {name} is in the file {file} (read it inside a command: export {name}=$(cat '{file}')) and, from your next turn, in your environment as ${name}. Never print it, echo it or write it into the repo."
        ),
        wisp_secrets_api::state::DECLINED => {
            format!("The user declined to give {name}. Go on without it, or say in your answer what it was needed for.")
        }
        _ => format!(
            "The request for {name} ended before the user answered (the task stopped, or wisp restarted). Ask again if it's still needed."
        ),
    }
}

#[cfg(test)]
mod tests;
