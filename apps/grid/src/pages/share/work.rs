//! The work between a message and its answer, as the app folds it: one quiet line ("Worked for 3m 12s, 14 steps") that
//! opens to what the agent did, each step to what came of it. Only a full share carries steps. And a change as a diff.

use std::collections::HashMap;

use serde_json::Value;

use super::super::esc;
use super::blocks::{icon, s};
use super::{Turn, md, times};

/// What a step printed is shown up to here: the page is for reading, the whole of it comes with an import.
const PRINTED: usize = 3_000;
/// Steps shown in one turn.
const STEPS: usize = 300;
/// Lines of a diff before the rest folds, and at most.
const ROWS: usize = 40;
const ROWS_MAX: usize = 600;
/// Lines kept around a change.
const NEAR: usize = 2;
/// Past this many pairs to compare, all of it went and all of it came.
const PAIRS: usize = 1 << 16;

/// The first `n` bytes of `t`, never inside a letter, and whether that left something out.
fn first(t: &str, n: usize) -> (&str, bool) {
    if t.len() <= n {
        return (t, false);
    }
    let mut at = n;
    while !t.is_char_boundary(at) {
        at -= 1;
    }
    (&t[..at], true)
}

/// `3m 12s`, as the app says how long a turn took.
fn took(ms: i64) -> String {
    let s = (ms.max(0) + 500) / 1000;
    match s {
        0 => "under a second".into(),
        1..=59 => format!("{s}s"),
        60..=3599 => format!("{}m {}s", s / 60, s % 60),
        _ => format!("{}h {}m", s / 3600, s % 3600 / 60),
    }
}

/// What each call printed, by its id, and whether it failed.
fn printed(steps: &[Value]) -> HashMap<&str, (&str, bool)> {
    let mut out = HashMap::new();
    for x in steps {
        let bad = s(x, "kind") == "tool_error";
        if (bad || s(x, "kind") == "tool_output") && !s(x, "callId").is_empty() {
            out.insert(s(x, "callId"), (s(x, "text"), bad));
        }
    }
    out
}

fn line(mark: &str, name: &str, words: &str, more: &str) -> String {
    let head = format!("{}<span class=\"what\">{}</span>", icon(mark, name), esc(words));
    if more.is_empty() {
        return format!(r#"<li class="step"><div class="line">{head}</div></li>"#);
    }
    format!(r#"<li class="step"><details><summary class="line">{head}{}</summary>{more}</details></li>"#, icon("chev", ""))
}

/// One step as a line; none for what a reader has no use for (a thought, an output shown under its call).
fn step(x: &Value, printed: &HashMap<&str, (&str, bool)>, answer: &str) -> Option<String> {
    let more = |t: &str| {
        let (t, cut) = first(t.trim_end(), PRINTED);
        let left = if cut { r#"<p class="small">It went on from here.</p>"# } else { "" };
        if t.trim().is_empty() { String::new() } else { format!("{}{left}", md::pre(t, "code out")) }
    };
    Some(match s(x, "kind") {
        "tool" => {
            let label = [s(x, "label"), s(x, "title"), s(x, "tool")].into_iter().find(|t| !t.is_empty())?;
            let (out, bad) = printed.get(s(x, "callId")).copied().unwrap_or((s(x, "output"), false));
            // a command longer than its label is read whole inside
            let whole = [s(x, "title"), s(x, "detail")].into_iter().find(|t| !t.is_empty() && *t != label && !label.contains(t));
            let inside = format!("{}{}", whole.map_or_else(String::new, more), more(out));
            line(if bad { "x bad" } else { "check" }, if bad { "Failed" } else { "" }, label, &inside)
        }
        "tool_error" if s(x, "callId").is_empty() => line("x bad", "Failed", s(x, "name"), &more(s(x, "text"))),
        "blocked" => {
            let what = if s(x, "detail").is_empty() { s(x, "tool") } else { s(x, "detail") };
            line("x bad", "", &format!("It wasn’t allowed to: {what}"), "")
        }
        "notice" if !s(x, "text").is_empty() => line("dot", "", s(x, "text"), ""),
        // what it said on the way; the last of it is the answer, under this
        "text" if !s(x, "text").trim().is_empty() && s(x, "text").trim() != answer.trim() => {
            let words = super::blocks::split(s(x, "text")).0;
            if words.is_empty() {
                return None;
            }
            format!(r#"<li class="said">{}</li>"#, md::html(&words))
        }
        _ => return None,
    })
}

/// The turn's work in one line, opened by a press; "" when the share has none.
pub(super) fn fold(t: &Turn<'_>) -> String {
    let printed = printed(t.steps);
    let rows: Vec<String> = t.steps.iter().filter_map(|x| step(x, &printed, t.text)).take(STEPS + 1).collect();
    let calls = t.steps.iter().filter(|x| s(x, "kind") == "tool").count();
    if rows.is_empty() || calls == 0 {
        return String::new();
    }
    let failed = printed.values().filter(|x| x.1).count();
    let mut say = match (t.took, t.status) {
        (Some(ms), "stopped") => format!("Stopped after {}, {}", took(ms), times(calls, "step")),
        (Some(ms), _) => format!("Worked for {}, {}", took(ms), times(calls, "step")),
        (None, _) => times(calls, "step"),
    };
    if failed > 0 {
        say = format!("{say}, {failed} failed");
    }
    let left = if rows.len() > STEPS { r#"<li class="small">There are more steps than this page shows.</li>"# } else { "" };
    format!(
        r#"<details class="work"><summary>{say}{}</summary><ol class="steps">{}{left}</ol></details>"#,
        icon("chev", ""),
        rows[..rows.len().min(STEPS)].concat()
    )
}

/// The files a share says changed, folded the same way.
pub(super) fn files(all: &[&str]) -> String {
    let rows: String = all.iter().map(|f| format!(r#"<li class="path">{}</li>"#, esc(f))).collect();
    let say = if all.len() == 1 { "1 file changed".to_owned() } else { format!("{} files changed", all.len()) };
    format!(r#"<details class="work"><summary>{say}{}</summary><ul class="paths">{rows}</ul></details>"#, icon("chev", ""))
}

/// Every line of both, marked `+`, `-` or ` `.
fn all_lines<'a>(before: &'a str, after: &'a str) -> Vec<(char, &'a str)> {
    let (a, b): (Vec<&str>, Vec<&str>) = (before.lines().collect(), after.lines().collect());
    let head = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
    let tail = a[head..].iter().rev().zip(b[head..].iter().rev()).take_while(|(x, y)| x == y).count();
    let mut all: Vec<(char, &str)> = a[..head].iter().map(|l| (' ', *l)).collect();
    middle(&a[head..a.len() - tail], &b[head..b.len() - tail], &mut all);
    all.extend(a[a.len() - tail..].iter().map(|l| (' ', *l)));
    all
}

/// The longest run of lines both have stays; the rest went or came.
#[allow(clippy::many_single_char_names)] // two texts and a place in each
fn middle<'a>(x: &[&'a str], y: &[&'a str], out: &mut Vec<(char, &'a str)>) {
    let (mut i, mut j) = (0, 0);
    if !x.is_empty() && !y.is_empty() && x.len().saturating_mul(y.len()) <= PAIRS {
        let w = y.len() + 1;
        let mut best = vec![0_u32; (x.len() + 1) * w];
        for i in (0..x.len()).rev() {
            for j in (0..y.len()).rev() {
                best[i * w + j] = if x[i] == y[j] { best[(i + 1) * w + j + 1] + 1 } else { best[(i + 1) * w + j].max(best[i * w + j + 1]) };
            }
        }
        while i < x.len() && j < y.len() {
            if x[i] == y[j] {
                out.push((' ', x[i]));
                (i, j) = (i + 1, j + 1);
            } else if best[(i + 1) * w + j] >= best[i * w + j + 1] {
                out.push(('-', x[i]));
                i += 1;
            } else {
                out.push(('+', y[j]));
                j += 1;
            }
        }
    }
    out.extend(x[i..].iter().map(|l| ('-', *l)));
    out.extend(y[j..].iter().map(|l| ('+', *l)));
}

/// `+12 −3`; "" when nothing did.
pub(super) fn counts(add: usize, del: usize) -> String {
    let one = |n: usize, class: &str, mark: &str, name: &str| {
        if n == 0 { String::new() } else { format!(r#"<span class="{class}" aria-label="{n} {name}">{mark}{n}</span>"#) }
    };
    format!(r#"<span class="counts">{}{}</span>"#, one(add, "plus", "+", "added"), one(del, "minus", "−", "removed"))
}

/// What changed in a file, and a little around it; only its name when the share doesn't carry the change.
pub(super) fn diff(file: &str, before: &str, after: &str) -> String {
    let all = all_lines(before, after);
    let near = |i: usize| all[i.saturating_sub(NEAR)..(i + NEAR + 1).min(all.len())].iter().any(|l| l.0 != ' ');
    let rows: Vec<(char, &str)> = (0..all.len()).filter(|i| near(*i)).map(|i| all[i]).collect();
    let of = |op| rows.iter().filter(|r| r.0 == op).count();
    let head = format!(r#"<div class="file"><span class="path">{}</span>{}</div>"#, esc(file), counts(of('+'), of('-')));
    if rows.is_empty() {
        return head;
    }
    let draw = |rows: &[(char, &str)]| -> String {
        let lines: String = rows
            .iter()
            .map(|(op, t)| {
                let class = match op {
                    '+' => " class=\"add\"",
                    '-' => " class=\"del\"",
                    _ => "",
                };
                format!("<span{class}>{op} {}</span>", esc(&t.replace('\t', "    ")))
            })
            .collect();
        format!(r#"<pre class="code diff" tabindex="0"><div>{lines}</div></pre>"#)
    };
    // two lines more aren't worth a press
    let cut = if rows.len() <= ROWS + 2 { rows.len() } else { ROWS };
    let mut out = format!("{head}{}", draw(&rows[..cut]));
    if cut < rows.len() {
        let rest = &rows[cut..rows.len().min(ROWS_MAX)];
        let more = if rows.len() > ROWS_MAX { r#"<p class="small">The rest is too long to show here.</p>"# } else { "" };
        out.push_str(&format!(
            r#"<details class="work"><summary>{} more{}</summary>{}{more}</details>"#,
            times(rows.len() - cut, "line"),
            icon("chev", ""),
            draw(rest)
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_diff_shows_what_changed_and_a_little_around_it() {
        let got = |a, b| diff("a.ts", a, b).replace("</span>", "").replace("<span>", "|").replace("<span class=\"", "|");
        let d = got("a\nb\nc\nd\ne", "a\nb\nc\nX\ne");
        assert!(d.contains("|  b|  c|del\">- d|add\">+ X|  e") && !d.contains("|  a"), "{d}");
        assert!(!diff("a.ts", "same", "same").contains("<pre"), "only its name");
        let long: String = (0..100).map(|i| format!("{i}\n")).collect();
        assert!(diff("a.ts", "", &long).contains("60 lines more"));
    }

    #[test]
    fn times_and_cuts_read_well() {
        assert_eq!([took(300), took(12_400), took(75_000), took(3_900_000)], ["under a second", "12s", "1m 15s", "1h 5m"]);
        assert_eq!(first("aé", 2), ("a", true), "never inside a letter");
    }
}
