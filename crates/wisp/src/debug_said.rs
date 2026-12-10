//! What the debugging reads (ADR-0202) print for a person: `workflows why | inspect | timeline | test | replay | diff |
//! export`, `factory why`, `crew explain`. Their results are nested (a step's reasons, what each read got); the generic
//! table showed three scalar columns of them and none of the reasons (a real run: `why` printed `node state attempts`).
//! Pure: the command and its result in, the lines out; `--json` prints the result as it is.
use std::fmt::Write as _;

use serde_json::Value;

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or_default()
}

fn list<'a>(v: &'a Value, k: &str) -> impl Iterator<Item = &'a Value> {
    v.get(k).and_then(Value::as_array).into_iter().flatten()
}

fn strs<'a>(v: &'a Value, k: &str) -> Vec<&'a str> {
    list(v, k).filter_map(Value::as_str).collect()
}

/// A value in one line, cut to `n` characters.
fn one_line(v: &Value, n: usize) -> String {
    let t = match v {
        Value::String(t) => t.clone(),
        Value::Null => "nothing".to_owned(),
        Value::Object(o) if o.len() == 1 && o.get("text").is_some_and(Value::is_string) => s(v, "text").to_owned(),
        other => other.to_string(),
    };
    let t = t.split_whitespace().collect::<Vec<_>>().join(" ");
    if t.chars().count() > n { format!("{}…", t.chars().take(n).collect::<String>()) } else { t }
}

fn secs(ms: Option<i64>) -> String {
    ms.map_or_else(|| "-".to_owned(), |m| if m < 1000 { format!("{m}ms") } else { format!("{}.{}s", m / 1000, m % 1000 / 100) })
}

/// The run's head line: `bugfix · run 01a… · done`.
fn head(out: &mut String, v: &Value) {
    let (w, id, state) = (s(v, "workflow"), s(v, "id"), s(v, "state"));
    if !w.is_empty() || !id.is_empty() {
        let _ = writeln!(out, "  {w} · run {id} · {state}");
    }
}

/// One `${{ }}` read: what it gave, and why each path in it was empty (unless a reason above said it: `said`).
fn read(out: &mut String, r: &Value, pad: &str, said: &[&str]) {
    let got =
        r.get("error").map_or_else(|| one_line(r.get("value").unwrap_or(&Value::Null), 100), |e| format!("error: {}", one_line(e, 100)));
    let _ = writeln!(out, "{pad}{} {} → {got}", s(r, "field"), s(r, "expr"));
    for p in list(r, "paths") {
        if let Some(e) = p.get("empty").and_then(Value::as_str).filter(|e| !said.iter().any(|x| x.contains(e))) {
            let _ = writeln!(out, "{pad}  {} is empty: {e}", s(p, "path"));
        }
    }
}

fn why(v: &Value) -> String {
    let mut out = String::new();
    head(&mut out, v);
    for l in strs(v, "summary") {
        let _ = writeln!(out, "  · {l}");
    }
    for w in strs(v, "warnings") {
        let _ = writeln!(out, "  ! {w}");
    }
    let one = v.get("summary").is_none();
    for st in list(v, "steps") {
        let state = s(st, "state");
        let _ = writeln!(out, "\n  {}", s(st, "summary"));
        // the run: the reasons of what didn't end done; one step: all of them
        if one || state != "done" {
            let reasons = strs(st, "reasons");
            for r in reasons.iter().skip(usize::from(matches!(state, "skipped" | "failed"))) {
                let _ = writeln!(out, "    {r}");
            }
            for r in list(st, "reads") {
                read(&mut out, r, "    read ", &reasons);
            }
        }
        if one {
            let before = strs(st, "before");
            if !before.is_empty() {
                let _ = writeln!(out, "    before: {}", before.join(", "));
            }
            if !s(st, "task").is_empty() {
                let _ = writeln!(out, "    task: {}", s(st, "task"));
            }
        }
    }
    out.trim_end().to_owned()
}

fn inspect(v: &Value) -> String {
    let mut out = String::new();
    head(&mut out, v);
    for st in list(v, "steps") {
        let tries = st["attempts"].as_u64().unwrap_or(0);
        let _ = writeln!(
            out,
            "\n  {} · {} · {tries} {} · ${:.3}",
            s(st, "node"),
            s(st, "state"),
            if tries == 1 { "try" } else { "tries" },
            st["cost"].as_f64().unwrap_or(0.0)
        );
        if !s(st, "why").is_empty() {
            let _ = writeln!(out, "    why: {}", s(st, "why"));
        }
        if !s(st, "task").is_empty() {
            let _ = writeln!(out, "    task: {}", s(st, "task"));
        }
        for h in list(st, "held") {
            let _ = writeln!(out, "    held: {}", s(h, "why"));
        }
        for t in list(st, "tries") {
            if t.get("prompt").is_some() {
                let who = [s(t, "agent"), s(t, "model"), s(t, "effort"), s(t, "mode")]
                    .iter()
                    .filter(|x| !x.is_empty())
                    .copied()
                    .collect::<Vec<_>>()
                    .join(" ");
                let _ = writeln!(out, "    try {} on {who}", t["attempt"]);
                let _ = writeln!(out, "      sent: {}", one_line(&t["prompt"], 400));
                for r in list(t, "reads") {
                    read(&mut out, r, "      read ", &[]);
                }
            }
            if let Some(e) = t.get("ended") {
                let src = s(e, "source");
                let from = if src.is_empty() { String::new() } else { format!(" (from its {src})") };
                let _ = writeln!(out, "      ended {}{from}: {}", s(e, "state"), one_line(e.get("output").unwrap_or(&Value::Null), 300));
                let missing = strs(e, "missing");
                if !missing.is_empty() {
                    let _ = writeln!(out, "      its output schema wanted: {}", missing.join(", "));
                }
            } else if let Some(ev) = t.get("event") {
                let _ = writeln!(out, "    {}: {}", one_line(ev, 20), s(t, "why"));
            }
        }
        if let Some(n) = st.get("note").and_then(Value::as_str) {
            let _ = writeln!(out, "    {n}");
        }
        let readers: Vec<String> = list(st, "readBy")
            .map(|r| {
                let empty = r.get("empty").and_then(Value::as_str).map(|e| format!(" (empty: {e})")).unwrap_or_default();
                format!("{} ({} {}){empty}", s(r, "node"), s(r, "field"), s(r, "path"))
            })
            .collect();
        if !readers.is_empty() {
            let _ = writeln!(out, "    read by: {}", readers.join("; "));
        }
    }
    out.trim_end().to_owned()
}

fn timeline(v: &Value) -> String {
    let mut out = String::new();
    head(&mut out, v);
    let _ = writeln!(
        out,
        "  {} in all, {} of it waiting · ${:.3}",
        secs(v["totalMs"].as_i64()),
        secs(v["waitMs"].as_i64()),
        v["cost"].as_f64().unwrap_or(0.0)
    );
    let path = strs(v, "criticalPath");
    if !path.is_empty() {
        let _ = writeln!(out, "  critical path: {}", path.join(" → "));
    }
    for (k, label) in [("slowest", "slowest"), ("costliest", "costliest"), ("waitedLongest", "waited longest")] {
        if !s(v, k).is_empty() {
            let _ = writeln!(out, "  {label}: {}", s(v, k));
        }
    }
    let _ = writeln!(out, "\n  {:<22} {:<8} {:>8} {:>8} {:>8}", "step", "state", "waited", "worked", "cost");
    for st in list(v, "steps") {
        let mark = if st["critical"] == Value::Bool(true) { "*" } else { " " };
        let _ = writeln!(
            out,
            " {mark}{:<22} {:<8} {:>8} {:>8} {:>8}",
            s(st, "id"),
            s(st, "state"),
            secs(st["waitMs"].as_i64()),
            secs(st["workMs"].as_i64()),
            format!("${:.3}", st["cost"].as_f64().unwrap_or(0.0))
        );
    }
    out.push_str("  (* on the critical path)");
    out
}

fn tests(v: &Value) -> String {
    let mut out = String::new();
    for t in list(v, "tests") {
        let ok = t["ok"] == Value::Bool(true);
        let _ = writeln!(out, "  {} {}", if ok { "✓" } else { "✗" }, s(t, "name"));
        let _ = writeln!(out, "      {}", strs(t, "path").join(" · "));
        for f in strs(t, "failures") {
            let _ = writeln!(out, "      ✗ {f}");
        }
        let assumed = strs(t, "assumed");
        if !assumed.is_empty() {
            let _ = writeln!(out, "      given no output (assumed done): {}", assumed.join(", "));
        }
    }
    for w in strs(v, "warnings") {
        let _ = writeln!(out, "  ! {w}");
    }
    let _ = write!(out, "  {} passed, {} failed", v["passed"], v["failed"]);
    out
}

fn lines(v: &Value, k: &str, mark: &str) -> String {
    let mut out = String::new();
    head(&mut out, v);
    for l in strs(v, k) {
        let _ = writeln!(out, "  {mark} {l}");
    }
    out.trim_end().to_owned()
}

fn diff(v: &Value) -> String {
    let mut out = format!("  {} → {}\n", s(v, "a"), s(v, "b"));
    for l in strs(v, "summary").into_iter().chain(strs(v, "workflow")).chain(strs(v, "stepChanges")) {
        let _ = writeln!(out, "  · {l}");
    }
    out.trim_end().to_owned()
}

fn factory(v: &Value) -> String {
    let mut out = format!(
        "  {} · {} · round {} of {} · ${:.2}\n",
        s(v, "factory"),
        s(v, "state"),
        v["round"],
        v["max"],
        v["cost"].as_f64().unwrap_or(0.0)
    );
    for l in strs(v, "summary") {
        let _ = writeln!(out, "  · {l}");
    }
    for r in list(v, "rounds") {
        let _ = writeln!(out, "\n  round {}", r["round"]);
        for l in strs(r, "lines") {
            let _ = writeln!(out, "    {l}");
        }
    }
    out.trim_end().to_owned()
}

fn crew(v: &Value) -> String {
    let mut out = String::new();
    for l in strs(v, "summary") {
        let _ = writeln!(out, "  · {l}");
    }
    let job = &v["job"];
    for k in ["harness", "model", "effort", "mode"] {
        let x = &job[k];
        let _ = writeln!(out, "  {k:<8} {:<16} ← {}", x["value"].as_str().unwrap_or("-"), s(x, "from"));
    }
    let fb = strs(job, "fallbacks");
    if !fb.is_empty() {
        let _ = writeln!(out, "  fallbacks {}", fb.join(" → "));
    }
    let _ = writeln!(out, "  on       {}", s(job, "on"));
    let _ = writeln!(out, "  folder   {}", s(job, "folder"));
    let runs = &v["runs"];
    let _ = writeln!(out, "  jobs     {} running of {} at once, {} queued", runs["live"], runs["limit"], runs["queued"]);
    let c = &v["checkins"];
    match c.get("schedule").and_then(Value::as_str) {
        Some(sch) => {
            let _ = writeln!(out, "  checkins {sch} ({} so far)", c["done"]);
        }
        None => {
            let _ = writeln!(out, "  checkins {}", s(c, "why"));
        }
    }
    for w in list(v, "wakes") {
        let cond = if s(w, "if").is_empty() { String::new() } else { format!(" if {}", s(w, "if")) };
        let _ = writeln!(out, "  wakes on {}{cond}", s(w, "on"));
    }
    for (k, label) in [("team", "team"), ("kit", "kit")] {
        let x = strs(v, k);
        if !x.is_empty() {
            let _ = writeln!(out, "  {label:<8} {}", x.join(", "));
        }
    }
    let note = s(v, "note").trim();
    if !note.is_empty() {
        let _ = writeln!(out, "\n  the note its agent reads first:");
        for l in note.lines().take(12) {
            let _ = writeln!(out, "    {l}");
        }
        if note.lines().count() > 12 {
            let _ = writeln!(out, "    … ({} lines in all; --json has it whole)", note.lines().count());
        }
    }
    out.trim_end().to_owned()
}

/// The lines for `id`'s result, if it's one of the debugging reads.
pub fn said(id: &str, out: &Value) -> Option<String> {
    Some(match id {
        "workflows.why" => why(out),
        "workflows.inspect" => inspect(out),
        "workflows.timeline" => timeline(out),
        "workflows.test" => tests(out),
        "workflows.replay" => lines(out, "changes", "·"),
        "workflows.diff" => diff(out),
        // a file: as JSON, so `> run.json` keeps it
        "workflows.export" => serde_json::to_string_pretty(out).unwrap_or_default(),
        "factory.why" => factory(out),
        "crew.explain" => crew(out),
        _ => return None,
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn why_prints_each_reason_and_what_each_read_got() {
        let v = json!({
            "id": "R1", "workflow": "bugfix", "state": "done",
            "summary": ["skipped: fix (foreach gave no items)"],
            "warnings": ["fix's foreach reads tasks.find.output.failures, but find has no output schema"],
            "steps": [
                { "node": "find", "state": "done", "summary": "find: done", "reasons": ["its output came from its answer text"] },
                { "node": "fix", "state": "skipped", "summary": "fix: skipped: foreach gave no items",
                  "reasons": ["foreach gave no items", "find has no output schema"],
                  "reads": [{ "field": "foreach", "expr": "${{ tasks.find.output.failures }}", "value": null,
                              "paths": [{ "path": "tasks.find.output.failures", "empty": "tasks.find.output has no failures (it has text)" }] }] }
            ]
        });
        let t = said("workflows.why", &v).unwrap();
        assert!(t.contains("bugfix · run R1 · done"), "{t}");
        assert!(t.contains("! fix's foreach reads"), "{t}");
        assert!(t.contains("    find has no output schema"), "{t}");
        assert!(!t.contains("    foreach gave no items\n"), "the first reason is on the summary line: {t}");
        assert!(t.contains("read foreach ${{ tasks.find.output.failures }} → nothing"), "{t}");
        assert!(!t.contains("its output came from"), "a done step's reasons stay out of the run's why: {t}");
        assert_eq!(said("workflows.list", &v), None);
    }
}
