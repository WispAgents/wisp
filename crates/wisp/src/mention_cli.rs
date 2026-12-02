//! `wisp "@Ada add a subtract function"`: a launch that starts with crew members is a job for each of them, as New
//! task's `@Ada …` is in the app (crew-ui `home-job.ts`, F-comp-16). It started a task of your own with `@Ada` in its
//! words (QA 2026-12-02). Only names your crew has count: `@README.md summarize it` stays a task.

use serde_json::{Value, json};

use crate::args::Flags;

use crate::client::{CliError, Client, Result};

/// The `@name`s a prompt starts with (`@ada, @bo: …` too) and the words after them; None when it starts with none.
pub fn leading(prompt: &str) -> Option<(Vec<String>, String)> {
    let mut names = Vec::new();
    let mut rest = prompt.trim_start();
    while let Some(after) = rest.strip_prefix('@') {
        // `@@…` is the escape for a literal `@` (workflows QA round 22): never a member
        if after.starts_with('@') {
            break;
        }
        let end = after.find(|c: char| c.is_whitespace() || matches!(c, ',' | ':' | ';')).unwrap_or(after.len());
        let name = &after[..end];
        if name.is_empty() {
            break;
        }
        names.push(name.to_owned());
        rest = after[end..].trim_start_matches(|c: char| c.is_whitespace() || matches!(c, ',' | ':' | ';'));
    }
    (!names.is_empty()).then(|| (names, rest.trim().to_owned()))
}

/// The member a word names (`ada`, `Ada`, its id), from `crew.list`.
fn member<'a>(crew: &'a [Value], word: &str) -> Option<&'a Value> {
    let w = word.to_lowercase();
    crew.iter().find(|m| {
        ["handle", "name", "id"].iter().any(|k| m.get(*k).and_then(Value::as_str).is_some_and(|v| !v.is_empty() && v.to_lowercase() == w))
    })
}

/// What a launch addressed to members started, one `{id, title, member}` per job that has a task (a job queued behind
/// the member's `parallel` has none yet, and says so). None: not addressed to members, a task as usual.
pub async fn jobs(c: &Client, f: &Flags, prompt: &str) -> Result<Option<Vec<Value>>> {
    // what only a task of your own takes: several runs, a factory, a formula
    if f.compare.is_some() || !f.tries.is_empty() || f.factory.is_some() || !f.formula.is_empty() {
        return Ok(None);
    }
    let Some((names, words)) = leading(prompt) else { return Ok(None) };
    let Ok(crew) = c.cmd("crew.list", json!({})).await else { return Ok(None) };
    let crew = crew.as_array().cloned().unwrap_or_default();
    let Some(members) = names.iter().map(|n| member(&crew, n)).collect::<Option<Vec<_>>>() else { return Ok(None) };
    let who: Vec<&str> = members.iter().filter_map(|m| m.get("name").and_then(Value::as_str)).collect();
    if words.is_empty() {
        return Err(CliError::Usage(format!("what should {} do? wisp \"@{} <the job>\"", who.join(" and "), names.join(" @"))));
    }
    // one member: `--agent`/`--model`/`--effort`/`--mode` are this job's run, as New task's pill is
    let run = (members.len() == 1)
        .then(|| {
            let pick: serde_json::Map<String, Value> = [("agent", &f.agent), ("model", &f.model), ("effort", &f.effort), ("mode", &f.mode)]
                .into_iter()
                .filter_map(|(k, v)| v.as_ref().map(|v| (k.to_owned(), json!(v))))
                .collect();
            (!pick.is_empty()).then_some(Value::Object(pick))
        })
        .flatten();
    let mut made = Vec::new();
    for m in members {
        let mut a = json!({ "id": m["id"], "prompt": words });
        if let Some(r) = &run {
            a["run"] = r.clone();
            a["picked"] = json!(true);
        }
        let out = c.cmd("crew.assign", a).await?;
        let name = m.get("name").and_then(Value::as_str).unwrap_or_default();
        match out.pointer("/session/id").and_then(Value::as_str) {
            Some(id) => {
                made.push(json!({ "id": id, "title": out.pointer("/session/title").cloned().unwrap_or(Value::Null), "member": name }));
            }
            None => crate::say(&format!("  ◌ {name}'s job is queued behind their running ones (wisp crew get {name})")),
        }
    }
    Ok(Some(made))
}

/// `wisp reply <task> "@rev can you check this?"`: a reply that starts with members asks each of them in the task
/// (`crew.ask`), their answer under it, as the app's reply box does; it went to the task's own agent with `@rev` in the
/// words (QA 2026-12-02). The names of those asked; None when it doesn't start with members.
pub async fn ask(c: &Client, task: &str, text: &str) -> Result<Option<Vec<String>>> {
    let Some((names, words)) = leading(text) else { return Ok(None) };
    let Ok(crew) = c.cmd("crew.list", json!({})).await else { return Ok(None) };
    let crew = crew.as_array().cloned().unwrap_or_default();
    let Some(members) = names.iter().map(|n| member(&crew, n)).collect::<Option<Vec<_>>>() else { return Ok(None) };
    let who: Vec<String> = members.iter().filter_map(|m| m.get("name").and_then(Value::as_str).map(str::to_owned)).collect();
    if words.is_empty() {
        return Err(CliError::Usage(format!(
            "what should {} look at? wisp reply {task} \"@{} <your question>\"",
            who.join(" and "),
            names.join(" @")
        )));
    }
    for m in members {
        c.cmd("crew.ask", json!({ "sessionId": task, "id": m["id"], "text": words })).await?;
    }
    Ok(Some(who))
}

#[cfg(test)]
mod tests {
    use super::{leading, member};
    use serde_json::json;

    #[test]
    fn a_prompt_that_starts_with_names_is_addressed_to_them() {
        let l = |p: &str| leading(p).map(|(n, w)| (n.join(","), w));
        assert_eq!(l("@ada add tests"), Some(("ada".into(), "add tests".into())));
        assert_eq!(l("@ada, @Bo: review it"), Some(("ada,Bo".into(), "review it".into())));
        assert_eq!(l("  @ada"), Some(("ada".into(), String::new())));
        assert_eq!(l("fix it with @ada"), None, "named further in: a delegate, not the job's owner");
        assert_eq!(l("@@ada literal"), None, "@@ is a literal @");
        assert_eq!(l("@ nothing"), None);
    }

    #[test]
    fn a_member_is_found_by_handle_name_or_id_in_any_case() {
        let crew =
            [json!({ "id": "fea9", "name": "Rev", "handle": "rev" }), json!({ "id": "a810", "name": "Ada Lovelace", "handle": "ada" })];
        assert_eq!(member(&crew, "REV").map(|m| &m["id"]), Some(&json!("fea9")));
        assert_eq!(member(&crew, "ada").map(|m| &m["id"]), Some(&json!("a810")));
        assert_eq!(member(&crew, "a810").map(|m| &m["id"]), Some(&json!("a810")));
        assert!(member(&crew, "README.md").is_none());
    }
}
