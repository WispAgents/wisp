//! What a factory did, round by round: each stage as it ended, and what sent it back.

use rune::{El, col, text};
use serde_json::Value;

use super::{Look, words};
use crate::state::App;
use crate::theme;

/// What the wisp keeps under this name.
pub const READ: &str = "rounds";

/// One line of its record, in words: what happened, and what it said.
fn told(line: &str) -> (String, String) {
    let (at, what) = line.split_once(": ").unwrap_or((line, ""));
    let what = crate::plain::plain(what);
    let (stage, how) = at.split_once(' ').unwrap_or((at, ""));
    if stage == "loop" {
        return ("Went back to fix it".to_owned(), String::new());
    }
    let name = match stage {
        "spec" => "The spec",
        "build" => "The build",
        "checks" => "The checks",
        "review" => "The review",
        "ship" => "Shipping",
        "run" => "All of it",
        x => return (crate::settings::capital(&format!("{x} {how}")), what),
    };
    let how = match (stage, how) {
        (_, "answered") => return ("You asked for a change".to_owned(), what),
        (_, "asking" | "waiting") => "waited for you",
        ("checks", "done") => "passed",
        ("review", "done") => "approved it",
        (_, "done") => "finished",
        ("review", "failed") if what.contains("didn't say whether") => "gave no verdict",
        ("review", "failed") => "asked for changes",
        (_, "failed") => "failed",
        ("checks", "skipped" | "said") => "were skipped",
        (_, "skipped") => "was skipped",
        (_, "started" | "running") => "started",
        (_, x) => x,
    };
    // "the reviewer: the reviewer didn't say": once is enough
    let why = super::home::first_line(&what);
    let why = why.split_once(": ").filter(|(who, x)| x.starts_with(who)).map_or(why.clone(), |x| x.1.to_owned());
    (format!("{name} {how}"), crate::settings::capital(&why))
}

pub fn view(app: &App, l: &Look) -> El {
    let close = |s: &mut App| s.card = None;
    if let Some(say) = app.unread(READ) {
        return super::desk::card("What it did", 600.0, super::desk::unread(app, READ, &say, l), close, l);
    }
    let v = app.got(READ);
    let mut c = col().key("rounds").w_full().gap(16.0);
    for r in v.get("rounds").and_then(Value::as_array).into_iter().flatten() {
        let n = r.get("round").and_then(Value::as_i64).unwrap_or(0);
        let lines = r.get("lines").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str);
        let lines = lines.enumerate().map(|(i, x)| {
            let (what, why) = told(&app.plainly(x));
            let e = col().key(format!("l{i}")).w_full().gap(1.0).child(words("what", what, theme::row(), l.t.ink));
            if why.is_empty() { e } else { e.child(words("why", why, theme::row(), l.t.mut_).selectable(true)) }
        });
        c = c.child(
            col()
                .key(format!("round-{n}"))
                .w_full()
                .gap(8.0)
                .child(text(format!("Round {n}")).font(theme::small_b()).color(l.t.mut_))
                .children(lines.collect::<Vec<_>>()),
        );
    }
    let cost = v.get("cost").and_then(Value::as_f64).filter(|c| *c >= 0.005);
    if let Some(n) = cost {
        c = c.child(words("cost", format!("It cost ${n:.2}"), theme::row(), l.t.mut_));
    }
    super::desk::card("What it did", 600.0, c, close, l)
}

#[cfg(test)]
mod tests {
    use super::told;

    #[test]
    fn a_factorys_record_reads_as_sentences() {
        assert_eq!(told("build done: All done."), ("The build finished".to_owned(), "All done.".to_owned()));
        assert_eq!(told("review asking").0, "The review waited for you");
        assert_eq!(told("spec answered: make it one line"), ("You asked for a change".to_owned(), "make it one line".to_owned()));
        let back = told("loop back: the review asked for changes: back to build for round 2");
        assert_eq!(back, ("Went back to fix it".to_owned(), String::new()));
        assert_eq!(told("deploy done").0, "Deploy done");
    }
}
