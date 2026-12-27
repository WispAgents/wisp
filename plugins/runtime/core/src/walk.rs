//! The `walk` block (ADR-0272): a few stops in the code, each with the lines it is about and what to say of them. The agent
//! names a file and lines; wisp reads them into the block when it's shown, so it reads the same once the file changes.
//! Sans-IO: the host reads the files and checks them.

use serde_json::{Value, json};

/// The stops of one walk: more is a report.
pub const MOST_STOPS: usize = 8;
/// Lines shown around the ones a stop is about.
const AROUND: u64 = 4;
/// The most lines one stop shows; stops of one file that fit in this many together share them, so only the light moves.
const MOST_LINES: u64 = 60;

/// The first and last line a stop is about: `[5, 8]`, `5` or `"5-8"`.
#[must_use]
pub fn lines(stop: &Value) -> Option<(u64, u64)> {
    let l = stop.get("lines").or_else(|| stop.get("line"))?;
    let num = |v: &Value| v.as_u64().or_else(|| v.as_str()?.trim().parse().ok());
    let two = |a: u64, b: u64| (a > 0 && b > 0).then_some((a.min(b), a.max(b)));
    match l {
        Value::Array(x) => two(num(x.first()?)?, num(x.last()?)?),
        Value::String(t) if t.contains('-') => {
            let (a, b) = t.split_once('-')?;
            two(a.trim().parse().ok()?, b.trim().parse().ok()?)
        }
        v => num(v).and_then(|n| two(n, n)),
    }
}

fn word<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or_default().trim()
}

fn stops(b: &Value) -> &[Value] {
    b.get("stops").and_then(Value::as_array).map_or(&[], Vec::as_slice)
}

/// The file a stop is in: its own, else the walk's.
fn file_of<'a>(b: &'a Value, stop: &'a Value) -> &'a str {
    if word(stop, "file").is_empty() { word(b, "file") } else { word(stop, "file") }
}

fn has_code(b: &Value, stop: &Value) -> bool {
    !word(stop, "code").is_empty()
        || (word(stop, "file").is_empty() || word(stop, "file") == word(b, "file")) && !word(b, "code").is_empty()
}

/// The files to read for `b`, each once: those of stops that came without their code.
#[must_use]
pub fn wanted(b: &Value) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    if word(b, "type") != "walk" {
        return out;
    }
    for s in stops(b).iter().take(MOST_STOPS).filter(|s| !has_code(b, s)) {
        let f = file_of(b, s);
        if !f.is_empty() && !out.iter().any(|x| x == f) {
            out.push(f.to_owned());
        }
    }
    out
}

/// Puts the lines of `file` (its whole `text`) on the stops that are in it.
pub fn fill(b: &mut Value, file: &str, text: &str) {
    let all: Vec<&str> = text.lines().collect();
    let last = all.len() as u64;
    let mine: Vec<(usize, (u64, u64))> = stops(b)
        .iter()
        .take(MOST_STOPS)
        .enumerate()
        .filter(|(_, s)| !has_code(b, s) && file_of(b, s) == file)
        .filter_map(|(i, s)| Some((i, lines(s).filter(|l| l.0 <= last)?)))
        .collect();
    let around = |(a, z): (u64, u64)| (a.saturating_sub(AROUND).max(1), z.saturating_add(AROUND).min(last));
    let whole = mine.iter().map(|m| m.1).reduce(|x, y| (x.0.min(y.0), x.1.max(y.1))).map(around);
    let shared = whole.filter(|(a, z)| z - a < MOST_LINES);
    for (i, at) in mine {
        let (a, z) = shared.unwrap_or_else(|| around(at));
        let z = z.min(a + MOST_LINES - 1);
        let from = usize::try_from(a - 1).unwrap_or(usize::MAX);
        let many = usize::try_from(z - a + 1).unwrap_or(0);
        let code: Vec<&str> = all.iter().skip(from).take(many).copied().collect();
        if let Some(o) = b.pointer_mut(&format!("/stops/{i}")).and_then(Value::as_object_mut) {
            o.insert("code".into(), json!(code.join("\n")));
            o.insert("line".into(), json!(a));
        }
    }
}

/// What's wrong with a walk, in words its agent can act on: no stops, or one with nothing to show.
#[must_use]
pub fn wrong(b: &Value) -> Option<String> {
    let all = stops(b);
    if all.is_empty() {
        return Some("A walk needs `stops`: [{ title, say, file, lines: [from, to] }].".to_owned());
    }
    if all.len() > MOST_STOPS {
        return Some(format!("A walk has at most {MOST_STOPS} stops: pick the ones that matter."));
    }
    let n = all.iter().position(|s| !has_code(b, s) || lines(s).is_none())?;
    let f = file_of(b, &all[n]);
    let of = if f.is_empty() { "it names no `file`".to_owned() } else { format!("those `lines` of {f} can't be read here") };
    Some(format!(
        "Stop {} has nothing to show: {of}. Give the file and lines as they are now, or the `code` itself with the `line` it starts at.",
        n + 1
    ))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn text(n: u64) -> String {
        (1..=n).flat_map(|i| [format!("l{i}"), "\n".to_owned()]).collect()
    }

    #[test]
    fn lines_are_two_one_or_said() {
        for (v, want) in [
            (json!({ "lines": [5, 8] }), Some((5, 8))),
            (json!({ "lines": [8, 5] }), Some((5, 8))),
            (json!({ "lines": 5 }), Some((5, 5))),
            (json!({ "lines": "5-8" }), Some((5, 8))),
            (json!({ "line": "7" }), Some((7, 7))),
            (json!({ "lines": [0, 2] }), None),
            (json!({}), None),
        ] {
            assert_eq!(lines(&v), want, "{v}");
        }
    }

    #[test]
    fn stops_close_together_share_their_lines_and_far_ones_have_their_own() {
        let mut b = json!({ "type": "walk", "file": "a.ts", "stops": [{ "lines": [10, 12] }, { "lines": 20 }] });
        assert_eq!(wanted(&b), ["a.ts"]);
        fill(&mut b, "a.ts", &text(100));
        assert_eq!((b["stops"][0]["line"].clone(), b["stops"][1]["line"].clone()), (json!(6), json!(6)));
        assert_eq!(b["stops"][0]["code"], b["stops"][1]["code"]);
        assert!(b["stops"][0]["code"].as_str().unwrap().ends_with("l24"));
        assert!(wrong(&b).is_none() && wanted(&b).is_empty());

        let mut b = json!({ "type": "walk", "stops": [{ "file": "a.ts", "lines": 2 }, { "file": "a.ts", "lines": [90, 400] }] });
        fill(&mut b, "a.ts", &text(100));
        assert_eq!((b["stops"][0]["line"].clone(), b["stops"][1]["line"].clone()), (json!(1), json!(86)));
        assert_eq!(b["stops"][1]["code"].as_str().unwrap().lines().count(), 15, "never past the end");
    }

    #[test]
    fn a_stop_with_nothing_to_show_is_said() {
        assert!(wrong(&json!({ "type": "walk" })).unwrap().contains("stops"));
        let mut b = json!({ "type": "walk", "file": "a.ts", "stops": [{ "lines": 2 }, { "lines": 900 }] });
        fill(&mut b, "a.ts", &text(100));
        assert!(wrong(&b).unwrap().starts_with("Stop 2 has nothing to show: those `lines` of a.ts"));
        let given = json!({ "type": "walk", "code": "x", "line": 3, "stops": [{ "lines": 3 }] });
        assert!(wrong(&given).is_none() && wanted(&given).is_empty());
        let many = json!({ "type": "walk", "code": "x", "stops": vec![json!({ "lines": 1 }); 9] });
        assert!(wrong(&many).unwrap().contains("at most 8"));
    }
}
