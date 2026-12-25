//! Reading an agent's answer back (v1 `server/protocol.js` `parsePresentation`): the last fenced `wisp`
//! block's JSON, forgiving the slips models make (trailing commas, smart quotes, a stray quote in a
//! terminal output, a lost closing brace), and plain markdown when there is none.
//!
//! It runs on every finished turn, so it does v1's work and no more: one pass to find the openers, a
//! bracket match per opener, and the slower salvage only when the JSON is broken.

use serde_json::{Map, Value};

use super::js;

/// Bumped when the parser changes: a stored presentation from an older one is rebuilt lazily.
pub const PARSER_VERSION: u32 = 2;

// Only the opener is matched. The closing fence can't be: the JSON itself often contains ``` (a
// markdown block with a code sample), and a lazy match would cut it there.
const OPEN: &str = "```wisp";
const FENCE: &str = "```";
pub(crate) const EMPTY: &str = "_The agent finished without a message._";

/// An answer, read.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Parsed {
    /// every block is an object with a string `type`
    pub blocks: Vec<Value>,
    /// prose ahead of the wisp block
    pub notes: Option<String>,
    /// the block's top-level topic, trimmed (names the task when no hero does)
    pub topic: Option<String>,
    /// the block's top-level tags normalised (the words the user finds the task by); empty when none
    pub tags: Vec<String>,
    /// the block's top-level status (done, partial, blocked, info): how the answer ended when no hero says so
    pub status: Option<String>,
    /// the agent ignored or broke the protocol: `blocks` is its answer as one markdown block
    pub fallback: bool,
}

/// v1's `parsePresentation(text)`.
pub fn parse(text: &str) -> Parsed {
    let opens = openers_or_bare(text);
    for &(at, body) in opens.iter().rev() {
        if let Some(p) = from_block(text, at, read_json(&text[body..])) {
            return p;
        }
    }
    // The agent ignored (or broke) the protocol: its answer as plain markdown, with any broken wisp
    // payload kept verbatim in a fence rather than half-rendered as prose.
    let md = match opens.last() {
        Some(&(at, body)) => {
            let prose = js::trim(&text[..at]);
            let raw = strip_close(&text[body..]);
            js::trim(&format!("{prose}\n\n`````json\n{raw}\n`````")).to_owned()
        }
        None => js::trim(text).to_owned(),
    };
    Parsed { fallback: true, blocks: vec![markdown(if md.is_empty() { EMPTY.to_owned() } else { md })], ..Parsed::default() }
}

/// Chat mode parser: prose outside ` ```wisp ` blocks stays visible as markdown in reading order, and any valid
/// inline ` ```wisp ` blocks are spliced in place. Plain markdown with no blocks is normal (`fallback: false`).
pub fn parse_chat(text: &str) -> Parsed {
    let opens = openers_or_bare(text);
    if opens.is_empty() {
        let md = js::trim(text).to_owned();
        return Parsed { blocks: vec![markdown(if md.is_empty() { EMPTY.to_owned() } else { md })], ..Parsed::default() };
    }
    let mut blocks: Vec<Value> = Vec::new();
    let mut topic: Option<String> = None;
    let mut tags: Vec<String> = Vec::new();
    let mut status: Option<String> = None;
    let mut cursor = 0_usize;
    for &(at, body) in &opens {
        if at < cursor {
            continue;
        }
        let Some(Inline { blocks: list, topic: block_topic, tags: block_tags, status: block_status, after: next }) =
            read_inline_block(text, body)
        else {
            continue;
        };
        let before = js::trim(&text[cursor..at]);
        if !before.is_empty() {
            blocks.push(markdown(before.to_owned()));
        }
        if topic.is_none() {
            topic = block_topic;
        }
        if tags.is_empty() {
            tags = block_tags;
        }
        // the last block that says how the answer ended has the final word
        if block_status.is_some() {
            status = block_status;
        }
        blocks.extend(list);
        cursor = next;
    }
    if blocks.is_empty() {
        let md = js::trim(text).to_owned();
        return Parsed { blocks: vec![markdown(if md.is_empty() { EMPTY.to_owned() } else { md })], ..Parsed::default() };
    }
    let tail = js::trim(&text[cursor..]);
    if !tail.is_empty() {
        blocks.push(markdown(tail.to_owned()));
    }
    Parsed { blocks, topic, tags, status, notes: None, fallback: false }
}

/// One inline ` ```wisp ` block, read.
struct Inline {
    blocks: Vec<Value>,
    topic: Option<String>,
    tags: Vec<String>,
    status: Option<String>,
    /// the byte index just past its closing fence
    after: usize,
}

/// A wisp block's top-level `topic`, trimmed; None when it is missing or blank.
fn top_topic(json: &Value) -> Option<String> {
    json.as_object()?.get("topic").and_then(Value::as_str).map(js::trim).filter(|t| !t.is_empty()).map(str::to_owned)
}

/// A wisp block's top-level `tags`, normalised as `wisp_tag`'s are.
fn top_tags(json: &Value) -> Vec<String> {
    json.get("tags").map(crate::tags::normalize).unwrap_or_default()
}

/// The statuses a hero (and a block's top-level `status`) may say.
pub const STATUSES: [&str; 4] = ["done", "partial", "blocked", "info"];

/// A wisp block's top-level `status`, when it is one of [`STATUSES`].
fn top_status(json: &Value) -> Option<String> {
    let s = js::trim(json.as_object()?.get("status")?.as_str()?).to_lowercase();
    STATUSES.contains(&s.as_str()).then_some(s)
}

/// Parses one inline ` ```wisp ` block starting at `body`: its valid block objects, its topic and status, and where
/// it ends.
fn read_inline_block(text: &str, body: usize) -> Option<Inline> {
    let src = &text[body..];
    let (json, json_len) = if let Some(end) = json_end(src)
        && let Some(v) = try_json(&src[..end]).filter(|v| js::truthy(Some(v)))
    {
        (v, end)
    } else if let Some(fence) = src.find(FENCE)
        && let Some(v) = try_json(&src[..fence]).filter(|v| js::truthy(Some(v)))
    {
        (v, fence)
    } else {
        return None;
    };
    let (topic, tags, status) = (top_topic(&json), top_tags(&json), top_status(&json));
    let list = match json {
        Value::Array(a) => a,
        Value::Object(mut o) => match o.remove("blocks") {
            Some(Value::Array(a)) => a,
            _ => Vec::new(),
        },
        _ => return None,
    };
    let valid: Vec<Value> = list.into_iter().filter(|b| b.get("type").is_some_and(Value::is_string)).collect();
    if valid.is_empty() && topic.is_none() && status.is_none() {
        return None;
    }
    // The closing fence is the one right after the JSON (only whitespace between, nothing after it on its line). A
    // block left unclosed keeps the prose after it: searching on for any ``` would swallow it up to the next fence.
    let after = match src[json_len..].trim_start().strip_prefix(FENCE) {
        Some(line) if line.split('\n').next().is_some_and(|l| l.trim_matches([' ', '\t', '\r']).is_empty()) => {
            let past = text.len() - line.len();
            line.find('\n').map_or(text.len(), |nl| past + nl + 1)
        }
        _ => body + json_len,
    };
    Some(Inline { blocks: valid, topic, tags, status, after })
}

/// The first `hero` block.
pub fn hero_of(blocks: &[Value]) -> Option<&Value> {
    blocks.iter().find(|b| b.get("type").and_then(Value::as_str) == Some("hero"))
}

/// Where the JSON value at the start of `src` ends (bracket matching that respects strings and
/// escapes): the byte index just past its closing bracket. None when `src` doesn't start with `{` or
/// `[` (after whitespace) or the brackets never close.
pub fn json_end(src: &str) -> Option<usize> {
    let start = js::skip_ws(src, 0);
    let bytes = src.as_bytes();
    if !matches!(bytes.get(start), Some(b'{' | b'[')) {
        return None;
    }
    let mut depth = 0_usize;
    let mut in_str = false;
    let mut i = start;
    while let Some(&c) = bytes.get(i) {
        if in_str {
            match c {
                b'\\' => i += 1,
                b'"' => in_str = false,
                _ => {}
            }
        } else {
            match c {
                b'"' => in_str = true,
                b'{' | b'[' => depth += 1,
                b'}' | b']' => {
                    depth -= 1;
                    if depth == 0 {
                        return Some(i + 1);
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    None
}

/// The ```` ```wisp…\n ```` openers, in order: (where the fence starts, where its body starts).
fn openers(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(p) = text[from..].find(OPEN).map(|p| from + p) {
        let Some(nl) = text[p + OPEN.len()..].find('\n') else {
            break;
        };
        let body = p + OPEN.len() + nl + 1;
        out.push((p, body));
        from = body;
    }
    out
}

/// The fenced openers, or when there are none the bare payloads: a model that forgets the ```` ```wisp ```` fence (a
/// small one often does) writes `{"topic":…,"blocks":[…]}` as a paragraph of its own, which would show as raw JSON.
fn openers_or_bare(text: &str) -> Vec<(usize, usize)> {
    let fenced = openers(text);
    if fenced.is_empty() { bare(text) } else { fenced }
}

/// Unfenced wisp payloads: a line that starts with `{` whose JSON object has a `blocks` array with at least one
/// typed block. Anything else (a JSON sample in prose, a config) stays prose. Each is (start, start): no fence line.
fn bare(text: &str) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut at = 0;
    while at < text.len() {
        let next = text[at..].find('\n').map_or(text.len(), |nl| at + nl + 1);
        if text[at..].starts_with('{')
            && let Some(len) = json_end(&text[at..])
            && try_json(&text[at..at + len]).is_some_and(|v| is_payload(&v))
        {
            out.push((at, at));
            at = text[at + len..].find('\n').map_or(text.len(), |nl| at + len + nl + 1);
            continue;
        }
        at = next;
    }
    out
}

fn is_payload(v: &Value) -> bool {
    v.get("blocks").and_then(Value::as_array).is_some_and(|a| a.iter().any(|b| b.get("type").is_some_and(Value::is_string)))
}

/// The answer from one opener's JSON, or None to try the opener before it.
fn from_block(text: &str, at: usize, json: Option<Value>) -> Option<Parsed> {
    let json = json?;
    // A top-level topic names the task when no hero does (runner finishTurn).
    let (topic, tags, status) = (top_topic(&json), top_tags(&json), top_status(&json));
    let extra = js::trim(&text[..at]);
    let blocks = match json {
        Value::Array(a) => Some(Some(a)),
        Value::Object(mut o) => o.remove("blocks").map(|b| match b {
            Value::Array(a) => Some(a),
            _ => None,
        }),
        _ => None,
    };
    match blocks {
        Some(Some(list)) if !list.is_empty() => Some(show_notes(Parsed {
            blocks: list.into_iter().filter(|b| b.get("type").is_some_and(Value::is_string)).collect(),
            notes: (!extra.is_empty()).then(|| extra.to_owned()),
            topic,
            tags,
            status,
            fallback: false,
        })),
        // A quick answer: plain text, then a wisp block with only its topic. The text is the answer, as
        // it is (not a slip, so no fallback), and the block shows nothing.
        None | Some(Some(_)) if topic.is_some() || status.is_some() => {
            let text = if extra.is_empty() { EMPTY } else { extra };
            Some(Parsed { blocks: vec![markdown(text.to_owned())], topic, tags, status, ..Parsed::default() })
        }
        _ => None,
    }
}

/// Blocks that ask or point onward but say nothing themselves (v1 protocol.js ASKS).
const ASKS: [&str; 4] = ["question", "actions", "next", "blocked"];

/// v1 `showNotes` (2587a74a): the answer written as prose, then a block that only asks or offers what's next. The prose
/// is the answer, so it's shown first as a markdown block rather than hidden in the notes.
fn show_notes(mut p: Parsed) -> Parsed {
    let asks_only =
        !p.blocks.is_empty() && p.blocks.iter().all(|b| b.get("type").and_then(Value::as_str).is_some_and(|t| ASKS.contains(&t)));
    if asks_only && let Some(notes) = p.notes.take() {
        p.blocks.insert(0, markdown(notes));
    }
    p
}

fn markdown(text: String) -> Value {
    let mut m = Map::new();
    m.insert("type".to_owned(), Value::String("markdown".to_owned()));
    m.insert("text".to_owned(), Value::String(text));
    Value::Object(m)
}

/// v1's `raw.replace(/\n?```\s*$/, '')`: the closing fence (and the newline before it) off the end.
fn strip_close(raw: &str) -> &str {
    match js::trim_end(raw).strip_suffix(FENCE) {
        Some(rest) => rest.strip_suffix('\n').unwrap_or(rest),
        None => raw,
    }
}

// The JSON value at the start of `src` (the body after a ```wisp opener). First its end by bracket
// matching, respecting strings; if that fails (a stray unescaped quote), every ``` after it as the
// closing fence; then block by block. None is v1's falsy result.
fn read_json(src: &str) -> Option<Value> {
    if let Some(end) = json_end(src)
        && let Some(json) = try_json(&src[..end]).filter(|v| js::truthy(Some(v)))
    {
        return Some(json);
    }
    let mut at = src.find(FENCE);
    while let Some(i) = at {
        if let Some(json) = try_json(&src[..i]).filter(|v| js::truthy(Some(v))) {
            return Some(json);
        }
        at = src[i + 3..].find(FENCE).map(|k| i + 3 + k);
    }
    salvage_blocks(src)
}

// Last resort: the blocks array one element at a time, so one malformed block (an unescaped quote in a
// terminal output) costs that block rather than the whole answer.
fn salvage_blocks(src: &str) -> Option<Value> {
    let mut i = salvage_start(src)?;
    let mut blocks = Vec::new();
    let mut bad = 0_usize;
    while i < src.len() {
        i = src[i..].char_indices().find(|&(_, c)| c != ',' && !js::is_ws(c)).map_or(src.len(), |(k, _)| i + k);
        if !src[i..].starts_with('{') {
            break;
        }
        let Some(len) = json_end(&src[i..]) else {
            // The last block is missing closing braces (a common slip after a long string): close it.
            match close_braces(&src[i..]) {
                Some(fixed) => blocks.push(fixed),
                None => bad += 1,
            }
            break;
        };
        // A bracket count that ends early on a `]` usually means a block lost a closing brace.
        let piece = &src[i..i + len];
        match try_json(piece).filter(|v| js::truthy(Some(v))).or_else(|| close_braces(piece)) {
            Some(block @ (Value::Object(_) | Value::Array(_))) => blocks.push(block),
            _ => bad += 1,
        }
        i += len;
    }
    if blocks.is_empty() {
        return None;
    }
    if bad > 0 {
        let mut m = Map::new();
        m.insert("type".to_owned(), Value::String("callout".to_owned()));
        m.insert("tone".to_owned(), Value::String("warn".to_owned()));
        m.insert("title".to_owned(), Value::String(format!("{bad} block{} skipped", if bad > 1 { "s" } else { "" })));
        m.insert("text".to_owned(), Value::String("Part of the agent's answer was malformed JSON and could not be shown.".to_owned()));
        blocks.push(Value::Object(m));
    }
    Some(Value::Array(blocks))
}

/// v1's `/^\s*(\{\s*"blocks"\s*:\s*)?\[/`: where the first block would start.
fn salvage_start(src: &str) -> Option<usize> {
    let s = js::skip_ws(src, 0);
    let rest = &src[s..];
    if rest.starts_with('[') {
        return Some(s + 1);
    }
    if !rest.starts_with('{') {
        return None;
    }
    let j = js::skip_ws(src, s + 1);
    if !src[j..].starts_with("\"blocks\"") {
        return None;
    }
    let j = js::skip_ws(src, j + "\"blocks\"".len());
    if !src[j..].starts_with(':') {
        return None;
    }
    let j = js::skip_ws(src, j + 1);
    src[j..].starts_with('[').then_some(j + 1)
}

// A block whose closing braces went missing at the end of the answer: cut it at each of its last few
// `}` and add up to three more until it parses. None when that doesn't help.
fn close_braces(src: &str) -> Option<Value> {
    let body = js::trim_end(src.find(FENCE).map_or(src, |p| &src[..p]));
    let mut cut = body.len();
    let mut attempt = String::with_capacity(body.len() + 3);
    for _ in 0..6 {
        if cut == 0 {
            break;
        }
        cut = body[..cut].rfind('}')?;
        attempt.clear();
        attempt.push_str(&body[..=cut]);
        for _ in 1..=3 {
            attempt.push('}');
            if let Some(json) = try_json(&attempt)
                && json.get("type").is_some_and(Value::is_string)
            {
                return Some(json);
            }
        }
    }
    None
}

fn try_json(src: &str) -> Option<Value> {
    if let Ok(v) = serde_json::from_str(src) {
        return Some(v);
    }
    // Common LLM slips: trailing commas, smart quotes.
    serde_json::from_str(&relaxed(src)?).ok()
}

/// v1's `src.replace(/,\s*([}\]])/g, '$1').replace(/[“”]/g, '"')`, or None when it changes nothing.
fn relaxed(src: &str) -> Option<String> {
    let trailing_comma = |at: usize| matches!(src.as_bytes()[js::skip_ws(src, at + 1)..].first(), Some(b'}' | b']'));
    let dirty = src.contains(['“', '”']) || src.match_indices(',').any(|(i, _)| trailing_comma(i));
    if !dirty {
        return None;
    }
    let mut out = String::with_capacity(src.len());
    let mut chars = src.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            ',' if trailing_comma(i) => {
                // drop the comma and the whitespace after it; the bracket is copied next
                let next = js::skip_ws(src, i + 1);
                while chars.as_str().len() > src.len() - next {
                    chars.next();
                }
            }
            '“' | '”' => out.push('"'),
            c => out.push(c),
        }
    }
    Some(out)
}
