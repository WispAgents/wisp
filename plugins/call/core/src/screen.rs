//! What the agent puts on the call's screen (ADR-0251): wisp's own blocks to look at, and links.

use serde_json::{Map, Value, json};

/// What may stand there: things to look at, open or pick from. A `question` is the call agent's own, asked aloud too
/// (ADR-0272); a permission, or what a helper asks, is pressed on its own card.
pub const KINDS: [&str; 25] = [
    "link",
    "task",
    "preview",
    "walk",
    "question",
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
    let all: Vec<Value> = list.into_iter().map(one).collect::<Result<_, _>>()?;
    if all.iter().filter(|b| b["type"] == "question").count() > 1 {
        return Err("One question at a time.".to_owned());
    }
    Ok(all)
}

/// How many ways there may be to pick from.
const WAYS: std::ops::RangeInclusive<usize> = 2..=4;

fn options(b: &Value) -> impl Iterator<Item = &str> {
    let all = b.get("options").and_then(Value::as_array).into_iter().flatten();
    all.map(|o| o.get("label").and_then(Value::as_str).unwrap_or_default().trim())
}

/// The choice labelled `option` as it's told to the agent: `2. Three plans`. None when it's no longer on the screen.
#[must_use]
pub fn picked(blocks: &[Value], option: &str) -> Option<String> {
    let qs = blocks.iter().filter(|b| b["type"] == "question");
    let i = qs.filter_map(|q| options(q).position(|l| l == option.trim())).next_back()?;
    Some(format!("{}. {}", i + 1, option.trim()))
}

/// What the walks among `blocks` say, stop after stop.
#[must_use]
pub fn tour(blocks: &[Value]) -> Vec<String> {
    let walks = blocks.iter().filter(|b| b["type"] == "walk");
    let stops = walks.flat_map(|b| b["stops"].as_array().into_iter().flatten());
    stops.filter_map(|s| s["say"].as_str()).map(str::trim).filter(|s| !s.is_empty()).map(str::to_owned).collect()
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
        "preview" if site(word(&o, "url")).is_none() => {
            return Err("A page needs its whole `url`: http://localhost:5173/pricing, or one starting with https://.".to_owned());
        }
        "question" => {
            let b = Value::Object(o);
            let mut seen: Vec<&str> = options(&b).collect();
            let all = seen.len();
            seen.sort_unstable();
            seen.dedup();
            if !WAYS.contains(&all) || seen.len() < all || seen.contains(&"") {
                return Err("A question needs 2 to 4 `options`, each with a `label` of its own.".to_owned());
            }
            return Ok(b);
        }
        "task" if word(&o, "id").is_empty() => return Err("A task needs its `id`: wisp_sessions finds it.".to_owned()),
        _ => {}
    }
    Ok(Value::Object(o))
}

/// What's kept of it in the call's own task, for every place that shows one: a link there is words that open, and a choice
/// is over, so it's what there was to pick from.
#[must_use]
pub fn kept(b: &Value) -> Vec<Value> {
    fn word<'a>(b: &'a Value, k: &str) -> &'a str {
        b.get(k).and_then(Value::as_str).unwrap_or_default()
    }
    let plain = |t: &str| {
        t.chars()
            .flat_map(|c| matches!(c, '[' | ']' | '\\' | '*' | '_' | '`' | '<').then_some('\\').into_iter().chain([c]))
            .collect::<String>()
    };
    match word(b, "type") {
        "link" => {
            let note = if word(b, "note").is_empty() { String::new() } else { format!("\n{}", word(b, "note")) };
            let title = plain(word(b, "title"));
            vec![json!({ "type": "markdown", "text": format!("[{title}](<{}>){note}", word(b, "url").replace(['<', '>'], "")) })]
        }
        "question" => {
            let ways: Vec<&Value> = b["options"].as_array().into_iter().flatten().collect();
            let mut text = format!("**{}**\n", plain(word(b, "question")));
            for (i, o) in ways.iter().enumerate() {
                let note = if word(o, "note").is_empty() { String::new() } else { format!(": {}", plain(word(o, "note"))) };
                text.extend(["\n", &(i + 1).to_string(), ". ", &plain(word(o, "label")), &note]);
            }
            let pic = |(i, o): (usize, &&Value)| {
                let mut p = o.as_object()?.clone();
                p.get("path")?;
                let caption = format!("{}. {}", i + 1, word(o, "label"));
                p.retain(|k, _| matches!(k.as_str(), "path" | "source" | "size"));
                p.extend([("type".to_owned(), json!("image")), ("caption".to_owned(), json!(caption))]);
                Some(Value::Object(p))
            };
            [json!({ "type": "markdown", "text": text })].into_iter().chain(ways.iter().enumerate().filter_map(pic)).collect()
        }
        _ => vec![b.clone()],
    }
}
