//! `wisp pad [add <text> | run|done|open|said <number>] [--json]` (ADR-0278): this folder's Pad from a terminal. The
//! numbers are the ones the list shows. `said` prints a voice or meeting note whole (ADR-0299).
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

use serde_json::{Value, json};
use wisp_pad_api::{By, Done, Line, Said, Stage};
use wisp_pad_core::words::{self, Kind, kind};
use wisp_pad_core::{heard, outline, stand};

use crate::client::{CliError, Client, Result};
use crate::scripted::say;

/// Whether the words after `pad` are this command; any others are a verb of its group (`wisp pad list`).
pub fn is(words: &[String]) -> bool {
    match words.first().map(String::as_str) {
        None => true,
        Some("add") => words.len() > 1,
        Some("run" | "done" | "open" | "said") => words.len() == 2 && words[1].parse::<usize>().is_ok(),
        _ => false,
    }
}

/// The lines, the ones that can run numbered.
pub fn render(lines: &[Line], tasks: &BTreeMap<String, Value>) -> String {
    let mut out = String::new();
    for (i, l) in lines.iter().enumerate() {
        let (pad, n) = ("  ".repeat(l.depth.into()), i + 1);
        let text = words::bare(&l.text).replace('\n', &format!("\n      {pad}  "));
        let at = stand::of(l, l.task.as_ref().and_then(|t| tasks.get(t)));
        let _ = match kind(l) {
            Kind::Blank => Ok(()),
            Kind::Heading => writeln!(out, "{}{text}", if i > 0 { "\n" } else { "" }),
            Kind::Heard => l.heard.as_ref().map_or(Ok(()), |h| {
                let what = match h.stage {
                    Stage::Listening => "listening".to_owned(),
                    Stage::Reading => "being read".to_owned(),
                    Stage::Ready | Stage::Unread => heard::says(h),
                };
                let name = if text.trim().is_empty() { heard::name(h.hears).0 } else { &text };
                writeln!(out, "{n:>3}  {pad}▸ {name}  ({what})")?;
                if !h.about.is_empty() {
                    writeln!(out, "       {pad}{}", h.about.replace('\n', &format!("\n       {pad}")))?;
                }
                heard::open(h).try_for_each(|(_, t)| writeln!(out, "       {pad}○ {}", t.text))
            }),
            Kind::Note => writeln!(out, "{n:>3}  {pad}  {text}"),
            Kind::Do => {
                let mark = match at.stand {
                    stand::Stand::Open => "○",
                    stand::Stand::Working => "◐",
                    stand::Stand::Needs => "●",
                    stand::Stand::Done => "✓",
                };
                writeln!(out, "{n:>3}  {pad}{mark} {text}{}", if at.words.is_empty() { String::new() } else { format!("  ({})", at.words) })
            }
        };
    }
    if out.is_empty() { "Nothing on this project's Pad yet: wisp pad add \"text\"".to_owned() } else { out.trim_end().to_owned() }
}

/// The folder whose Pad this is: the nearest one up from here that has lines, else the repo's top, else this one.
pub fn here(all: &[Line], cwd: &Path) -> String {
    let has = |d: &&Path| all.iter().any(|l| Path::new(&l.project) == *d);
    let top = cwd.ancestors().find(has).or_else(|| cwd.ancestors().find(|d| d.join(".git").exists()));
    top.unwrap_or(cwd).to_string_lossy().into_owned()
}

pub async fn run(c: &Client, words: &[String], json_out: bool) -> Result<i32> {
    let got = c.cmd("pad.list", json!({})).await?;
    let mut lines: Vec<Line> = serde_json::from_value(got).map_err(|e| CliError::Usage(format!("pad: {e}")))?;
    let project = here(&lines, &std::env::current_dir().unwrap_or_default());
    if words.first().is_some_and(|w| w == "add") {
        let line = Line { project, text: words[1..].join(" ").replace("\\n", "\n"), ..Line::default() };
        c.cmd("pad.put", json!({ "lines": [line] })).await?;
        say("On your Pad.");
        return Ok(0);
    }
    lines.retain(|l| l.from.is_none() && l.project == project);
    outline::sort(&mut lines);
    let Some(verb) = words.first() else {
        if json_out {
            say(&json!(lines).to_string());
            return Ok(0);
        }
        let mut tasks = BTreeMap::new();
        for t in lines.iter().filter_map(|l| l.task.clone()) {
            if let Ok(v) = c.cmd("runtime.get", json!({ "id": t })).await {
                tasks.insert(t, v);
            }
        }
        say(&render(&lines, &tasks));
        return Ok(0);
    };
    let n = words.get(1).and_then(|w| w.parse::<usize>().ok()).unwrap_or(0);
    let Some(l) = n.checked_sub(1).and_then(|i| lines.get(i)) else {
        return Err(CliError::Usage(format!("no line {n} on this project's Pad (wisp pad lists them)")));
    };
    match verb.as_str() {
        "run" => {
            let ran = c.cmd("pad.run", json!({ "ids": [l.id] })).await?;
            say(&if json_out { ran.to_string() } else { started(&ran) });
        }
        "said" => {
            let Some(h) = &l.heard else {
                return Err(CliError::Usage(format!("line {n} was written, not spoken (wisp pad lists the notes with ▸)")));
            };
            let got = c.cmd("pad.said", json!({ "id": l.id })).await?;
            let said: Vec<Said> = serde_json::from_value(got.clone()).map_err(|e| CliError::Usage(format!("pad: {e}")))?;
            say(&if json_out { got.to_string() } else { heard::markdown(&l.text, h, &said).trim_end().to_owned() });
        }
        "done" => {
            c.cmd("pad.put", json!({ "lines": [Line { done: Some(Done { by: By::You, at: 0, pr: None }), ..l.clone() }] })).await?;
            say(&format!("Done: {}", words::title(&l.text)));
        }
        _ => say(l.task.as_deref().ok_or_else(|| CliError::Usage(format!("line {n} isn't a task yet (wisp pad run {n})")))?),
    }
    Ok(0)
}

fn started(ran: &Value) -> String {
    let ids: Vec<&str> = ran.as_array().into_iter().flatten().filter_map(|r| r.get("task")?.as_str()).collect();
    if ids.is_empty() { "Nothing left to start there.".to_owned() } else { format!("Started {}", ids.join(", ")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<String> {
        s.split_whitespace().map(str::to_owned).collect()
    }

    #[test]
    fn pad_is_a_command_only_when_its_words_are() {
        for yes in ["", "add fix the build", "run 3", "done 12", "open 1", "said 2"] {
            assert!(is(&w(yes)), "{yes}");
        }
        for no in ["the numbers with zeros", "run the tests", "add", "run 3 times", "said it loops"] {
            assert!(!is(&w(no)), "{no}");
        }
    }

    #[test]
    fn a_folder_inside_a_project_has_its_pad() {
        let l = |p: &str| Line { project: p.into(), ..Line::default() };
        assert_eq!(here(&[l("/code"), l("/code/app")], Path::new("/code/app/src")), "/code/app");
        assert_eq!(here(&[l("/code/app")], Path::new("/code/apple")), "/code/apple");
    }

    #[test]
    fn a_spoken_note_shows_what_it_came_to_and_what_is_left() {
        let todo = |text: &str, taken| json!({ "text": text, "who": "you", "at": 0, "taken": taken });
        let l: Line = serde_json::from_value(json!({ "id": "n", "project": "/p", "text": "Sign-in loops", "heard": {
            "hears": "meeting", "stage": "ready", "ms": 1_920_000, "about": "It loops on iPhone.",
            "todo": [todo("Fix the redirect", false), todo("Write a test", true)],
        }}))
        .unwrap();
        let out = render(&[l], &BTreeMap::new());
        assert_eq!(out, "  1  ▸ Sign-in loops  (Meeting note, 32 min)\n       It loops on iPhone.\n       ○ Fix the redirect");
    }

    #[test]
    fn the_list_says_the_number_each_command_takes() {
        let l = |text: &str, depth, task: Option<&str>| Line { text: text.into(), depth, task: task.map(str::to_owned), ..Line::default() };
        let lines = [l("# Soon", 0, None), l("**Fix** it", 0, None), l("a part", 1, Some("t"))];
        let tasks = BTreeMap::from([("t".to_owned(), json!({ "id": "t", "state": "running" }))]);
        let out = render(&lines, &tasks);
        assert!(out.starts_with("Soon\n  2  ○ "), "{out}");
        assert!(out.contains("\n  3    ◐ a part  ("), "{out}");
        assert!(render(&[], &BTreeMap::new()).contains("wisp pad add"));
    }
}
