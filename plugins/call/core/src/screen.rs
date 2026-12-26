//! What the agent puts on the call's screen (ADR-0251): wisp's own blocks to look at, and links.

use serde_json::{Map, Value, json};

/// What may stand there: things to look at or open. A block that answers for the user (a question, a next step) may not:
/// the agent asks aloud, and a permission is pressed on its own card.
pub const KINDS: [&str; 22] = [
    "link",
    "task",
    "markdown",
    "image",
    "video",
    "map",
    "chart",
    "stats",
    "code",
    "terminal",
    "diff",
    "flow",
    "compare",
    "steps",
    "checklist",
    "files",
    "tree",
    "commits",
    "graph",
    "tests",
    "callout",
    "doc",
];
/// A screen glanced at while talking holds this many.
pub const MOST: usize = 6;

fn word<'a>(o: &'a Map<String, Value>, k: &str) -> &'a str {
    o.get(k).and_then(Value::as_str).unwrap_or_default().trim()
}

/// The site a link goes to: `google.com`. None for what isn't a web address.
fn site(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    // what stands before an @ isn't where it goes
    let host = host.rsplit('@').next().unwrap_or_default();
    (!host.is_empty() && !url.contains(char::is_whitespace)).then(|| host.strip_prefix("www.").unwrap_or(host))
}

/// The blocks of a `put_in_screen`, or what's wrong in words the agent can act on. An empty list clears the screen.
///
/// # Errors
/// When there are too many, or one isn't something to look at.
pub fn read(blocks: &Value) -> Result<Vec<Value>, String> {
    let list = match blocks {
        Value::Array(a) => a.clone(),
        Value::Object(_) => vec![blocks.clone()],
        // some models write the list as text
        Value::String(t) => match serde_json::from_str(t) {
            Ok(Value::Array(a)) => a,
            Ok(o @ Value::Object(_)) => vec![o],
            _ => return Err("`blocks` isn't valid JSON: give a list of blocks.".to_owned()),
        },
        _ => return Err("Give `blocks`, a list.".to_owned()),
    };
    if list.len() > MOST {
        return Err(format!("At most {MOST} at once: pick the ones that matter now."));
    }
    list.into_iter().map(one).collect()
}

fn one(b: Value) -> Result<Value, String> {
    let Value::Object(mut o) = b else { return Err("Each block is an object with a `type`.".to_owned()) };
    let kind = word(&o, "type").to_owned();
    if !KINDS.contains(&kind.as_str()) {
        return Err(format!("\"{kind}\" can't be put in the screen. Use one of: {}.", KINDS.join(", ")));
    }
    match kind.as_str() {
        "link" => {
            let url = word(&o, "url").to_owned();
            let Some(site) = site(&url) else { return Err("A link needs its whole `url`, starting with https://.".to_owned()) };
            let title = if word(&o, "title").is_empty() { site } else { word(&o, "title") }.to_owned();
            o.insert("url".to_owned(), json!(url));
            o.insert("title".to_owned(), json!(title));
        }
        "task" if word(&o, "id").is_empty() => return Err("A task needs its `id`: wisp_sessions finds it.".to_owned()),
        _ => {}
    }
    Ok(Value::Object(o))
}

/// What's kept of it in the call's own task, for every place that shows one: a link there is words that open.
#[must_use]
pub fn kept(b: &Value) -> Value {
    let word = |k: &str| b.get(k).and_then(Value::as_str).unwrap_or_default();
    if word("type") != "link" {
        return b.clone();
    }
    let title: String = word("title").chars().flat_map(|c| matches!(c, '[' | ']' | '\\').then_some('\\').into_iter().chain([c])).collect();
    let note = if word("note").is_empty() { String::new() } else { format!("\n{}", word("note")) };
    json!({ "type": "markdown", "text": format!("[{title}](<{}>){note}", word("url").replace(['<', '>'], "")) })
}
