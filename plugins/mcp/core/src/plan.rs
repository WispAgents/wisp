//! What each tool of a task's agent does, decided without IO: which owner command it runs with which
//! arguments (v1's route bodies, mcp-ask.js), or which of the waits this server owns it is. The session
//! is always the caller's, written over whatever the arguments say (a token is one session's).

use serde_json::{Map, Value, json};
use wisp_mcp_api::{SessionInfo, owners};

use crate::rpc::truthy;
use crate::{McpError, words};

type Args = Map<String, Value>;

/// One of `AskUserQuestion`'s questions, as a card shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Question {
    pub question: String,
    /// what each option means, and that several may be picked
    pub context: Option<String>,
    pub options: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AgentAction {
    /// one owner command: its `{ text }` is the answer, its `{ error }` the refusal
    Owner { command: &'static str, args: Value },
    /// `ask_user`: a question shown to the user, waited on
    Ask { question: String, context: Option<String>, options: Vec<String> },
    /// `approve`: the owner decides at once or opens a prompt to wait on
    Approve { args: Value, input: Value },
    /// `approve` for Claude Code's own `AskUserQuestion`: the questions, shown one after the other as `ask_user`'s are
    Questions { input: Value, questions: Vec<Question> },
    /// a change to the user's setup (`wisp_connector_add`, `wisp_crew_add`/`_edit`/`_remove`, `runtime_projectAdd`):
    /// a card the user answers (ADR-0113, `runtime.setup.ask`), waited on; the write runs only on their Allow
    Setup { command: &'static str, args: Value },
    /// `wisp_connector_signin`: the owner answers, or opens a card to wait on
    ConnectorSignin { args: Value },
    /// `wisp_launch`, then with `wait` the first task's report
    Launch { args: Value, wait: bool, wait_ms: i64 },
    /// `wisp_task` action `wait`
    TaskWait { task: String, wait_ms: i64 },
    /// `delegate`; `wait`: collect the reports before answering
    Delegate { args: Value, wait: bool },
    /// `subagent_results`
    Results { args: Value, wait: bool },
}

fn with_session(mut a: Args, session: &str) -> Value {
    a.insert("session".into(), Value::String(session.to_owned()));
    Value::Object(a)
}

/// The fields v1 put in a query string: those given, not empty.
fn query(a: &Args, keys: &[&str], session: &str) -> Value {
    let mut out: Args = keys
        .iter()
        .filter_map(|k| a.get(*k).filter(|v| !v.is_null() && v.as_str() != Some("")).map(|v| ((*k).to_owned(), v.clone())))
        .collect();
    out.insert("session".into(), Value::String(session.to_owned()));
    Value::Object(out)
}

fn text(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(v) => v.to_string(),
    }
}

fn owner(command: &'static str, args: Value) -> AgentAction {
    AgentAction::Owner { command, args }
}

/// The action for a built-in tool, or `None` when there is no such tool (the dispatcher already
/// refused what isn't offered).
pub fn agent_action(name: &str, a: Args, session: &str, info: &SessionInfo) -> Result<Option<AgentAction>, McpError> {
    let s = session;
    let action = match name {
        "ask_user" => ask(&a)?,
        "resume_later" => owner(owners::LATER_SCHEDULE, with_session(a, s)),
        "wisp_tag" => owner(owners::TAG, json!({ "session": s, "tags": a.get("tags") })),
        "wisp_pr" => owner(
            owners::PR,
            json!({
                "session": s, "pr": a.get("pr"), "remove": a.get("remove").is_some_and(truthy),
                "wait": a.get("wait").is_some_and(truthy),
            }),
        ),
        "wisp_run" => owner(
            owners::RUN,
            json!({
                "session": s, "run": a.get("run"), "repo": text(a.get("repo")), "workflow": text(a.get("workflow")),
                "branch": text(a.get("branch")), "wake": a.get("wake").map(truthy), "remove": a.get("remove").is_some_and(truthy),
            }),
        ),
        "wisp_preview" => owner(
            owners::PREVIEW,
            json!({
                "session": s, "action": text(a.get("action")), "path": text(a.get("path")), "note": text(a.get("note")),
                "size": text(a.get("size")), "command": text(a.get("command")), "level": text(a.get("level")),
                "port": a.get("port").and_then(Value::as_u64).filter(|p| *p > 0 && *p <= 65535),
            }),
        ),
        "wisp_device" => owner(
            owners::DEVICE,
            json!({
                "session": s, "action": text(a.get("action")), "device": text(a.get("device")), "label": text(a.get("label")),
                "value": text(a.get("value")), "app": text(a.get("app")), "service": text(a.get("service")),
                "x": a.get("x").and_then(Value::as_f64), "y": a.get("y").and_then(Value::as_f64),
                "x2": a.get("x2").and_then(Value::as_f64), "y2": a.get("y2").and_then(Value::as_f64),
                "ms": a.get("ms").and_then(Value::as_u64),
            }),
        ),
        "wisp_watch" => owner(owners::WATCH, with_session(a, s)),
        "wisp_save" => owner(owners::STUFF_SAVE, with_session(a, s)),
        "wisp_stuff" => owner(owners::STUFF_LIST, query(&a, &["id", "query", "kind", "limit"], s)),
        "wisp_blocks" => owner(owners::BLOCKS, json!({ "session": s, "types": a.get("types") })),
        "wisp_stats" => owner(owners::STATS, query(&a, &["days", "agent", "project"], s)),
        "wisp_sessions" => owner(owners::SESSIONS, query(&a, &a.keys().map(String::as_str).collect::<Vec<_>>(), s)),
        "wisp_session" => session_read(&a, s)?,
        "wisp_crew" => {
            owner(owners::CREW_LIST, if a.get("member").is_some_and(truthy) { query(&a, &["member"], s) } else { json!({ "session": s }) })
        }
        "wisp_crew_add" => setup(owners::CREW_ADD, with_session(a, s)),
        "wisp_crew_edit" => setup(owners::CREW_EDIT, with_session(a, s)),
        "wisp_crew_kit" => owner(owners::CREW_KIT, with_session(a, s)),
        "wisp_crew_remove" => setup(owners::CREW_REMOVE, with_session(a, s)),
        "wisp_connectors" => owner(owners::CONNECTORS_LIST, json!({ "session": s })),
        "wisp_connector_add" => connector_add(a, s),
        "wisp_connector_signin" => AgentAction::ConnectorSignin { args: with_session(a, s) },
        "wisp_available" => owner(owners::AVAILABLE, json!({ "session": s })),
        "wisp_launch" => launch(a, s),
        "wisp_task" if a.get("action").and_then(Value::as_str) == Some("wait") => {
            AgentAction::TaskWait { task: text(a.get("task")), wait_ms: words::task_wait_ms(a.get("timeout_seconds")) }
        }
        "wisp_task" => owner(owners::TASK, with_session(a, s)),
        "wisp_message" => owner(owners::MESSAGE, with_session(a, s)),
        "approve" if info.approve => approve(&a, s),
        // v1's default parameter: only a missing `wait` waits by default; a falsy one doesn't.
        "delegate" => {
            AgentAction::Delegate { wait: a.get("wait").is_none_or(truthy), args: json!({ "session": s, "tasks": a.get("tasks") }) }
        }
        "subagent_results" => results(&a, s, info),
        "wisp_plugins" => owner(owners::PLUGINS, json!({ "session": s })),
        "wisp_plugin_schema" => owner(owners::PLUGIN_SCHEMA, json!({ "session": s })),
        "wisp_plugin_data" => owner(owners::PLUGIN_DATA, json!({ "session": s, "command": text(a.get("command")), "args": a.get("args") })),
        "wisp_plugin_check" => owner(
            owners::PLUGIN_CHECK,
            json!({ "session": s, "manifest": a.get("manifest"), "files": a.get("files").cloned().unwrap_or_else(|| json!({})) }),
        ),
        _ => return Ok(None),
    };
    Ok(Some(action))
}

/// A question stays a question: only its words go to the user, never a card or a prompt of its own.
fn ask(a: &Args) -> Result<AgentAction, McpError> {
    let question = text(a.get("question"));
    if question.trim().is_empty() {
        return Err(McpError::Required("question"));
    }
    let context = a.get("context").map(|v| text(Some(v))).filter(|c| !c.is_empty());
    let options = a
        .get("options")
        .and_then(Value::as_array)
        .map(|o| o.iter().filter_map(|x| x.as_str().map(str::to_owned)).collect())
        .unwrap_or_default();
    Ok(AgentAction::Ask { question, context, options })
}

fn session_read(a: &Args, s: &str) -> Result<AgentAction, McpError> {
    let id = a.get("id").filter(|v| truthy(v)).ok_or(McpError::Required("id"))?;
    let mut args = json!({ "session": s, "of": text(Some(id)) });
    if let (Some(turn), Some(o)) = (a.get("turn"), args.as_object_mut()) {
        o.insert("turn".into(), turn.clone());
    }
    Ok(owner(owners::SESSION, args))
}

const fn setup(command: &'static str, args: Value) -> AgentAction {
    AgentAction::Setup { command, args }
}

/// v1 asked the user before a local one (a command every task would start); now every add is a card (ADR-0113).
fn connector_add(mut a: Args, s: &str) -> AgentAction {
    let remote = a.get("url").is_some_and(truthy);
    a.insert("transport".into(), Value::String(if remote { "remote" } else { "local" }.into()));
    setup(owners::CONNECTORS_ADD, with_session(a, s))
}

fn launch(mut a: Args, s: &str) -> AgentAction {
    let wait = a.remove("wait").is_some_and(|v| truthy(&v));
    let wait_ms = words::task_wait_ms(a.remove("timeout_seconds").as_ref());
    AgentAction::Launch { args: with_session(a, s), wait, wait_ms }
}

/// Claude Code's own question tool: it needs the user whatever the mode, so its call comes as a permission prompt.
const ASK_TOOL: &str = "AskUserQuestion";

fn approve(a: &Args, s: &str) -> AgentAction {
    let input = a.get("input").cloned().unwrap_or_else(|| json!({}));
    if a.get("tool_name").and_then(Value::as_str) == Some(ASK_TOOL) {
        return AgentAction::Questions { questions: questions(&input), input };
    }
    let mut args = json!({ "session": s, "tool": a.get("tool_name"), "input": input });
    if let (Some(id), Some(o)) = (a.get("tool_use_id"), args.as_object_mut()) {
        o.insert("tool_use_id".into(), id.clone());
    }
    AgentAction::Approve { args, input }
}

fn questions(input: &Value) -> Vec<Question> {
    let list = |v: &Value, key: &str| v.get(key).and_then(Value::as_array).cloned().unwrap_or_default();
    list(input, "questions")
        .iter()
        .map(|q| {
            let options = list(q, "options");
            let mut said: Vec<String> = options
                .iter()
                .filter(|o| o.get("description").is_some_and(truthy))
                .map(|o| format!("- {}: {}", text(o.get("label")), text(o.get("description"))))
                .collect();
            if q.get("multiSelect").is_some_and(truthy) {
                said.push("More than one can apply: type them, separated by commas.".into());
            }
            Question {
                question: text(q.get("question")),
                context: (!said.is_empty()).then(|| said.join("\n")),
                options: options.iter().map(|o| text(o.get("label"))).collect(),
            }
        })
        .filter(|q| !q.question.trim().is_empty())
        .collect()
}

fn results(a: &Args, s: &str, info: &SessionInfo) -> AgentAction {
    let ids: Vec<String> = a.get("ids").and_then(Value::as_array).map(|v| v.iter().map(|x| text(Some(x))).collect()).unwrap_or_default();
    AgentAction::Results { wait: a.get("wait") != Some(&Value::Bool(false)), args: results_args(s, &ids, info) }
}

/// `subagent_results`' read: these ids (none: every task delegated this turn), of this turn.
pub fn results_args(s: &str, ids: &[String], info: &SessionInfo) -> Value {
    json!({ "session": s, "ids": ids, "turn": info.turn_id.clone().unwrap_or_default() })
}

/// The owner's answer: its text, or its refusal.
pub fn owner_text(out: &Value) -> Result<String, McpError> {
    if let Some(e) = out.get("error").filter(|e| truthy(e)) {
        return Err(McpError::Refused(text(Some(e))));
    }
    Ok(text(out.get("text")))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: Value) -> Args {
        match v {
            Value::Object(m) => m,
            _ => Args::new(),
        }
    }

    // wisp_pr's `wait` reached ship.agent.pr as false, so no agent that asked to wait on CI was ever woken
    #[test]
    fn wisp_pr_hands_ship_every_argument_the_agent_gave_wait_included() {
        let a = args(json!({ "pr": "https://github.com/o/r/pull/7", "wait": true, "session": "someone-else" }));
        let got = agent_action("wisp_pr", a, "t1", &SessionInfo::default());
        let want = AgentAction::Owner {
            command: owners::PR,
            args: json!({ "session": "t1", "pr": "https://github.com/o/r/pull/7", "remove": false, "wait": true }),
        };
        assert_eq!(got.ok().flatten(), Some(want));
        let plain = agent_action("wisp_pr", args(json!({ "pr": "7", "remove": true })), "t1", &SessionInfo::default());
        let want = AgentAction::Owner { command: owners::PR, args: json!({ "session": "t1", "pr": "7", "remove": true, "wait": false }) };
        assert_eq!(plain.ok().flatten(), Some(want));
    }

    #[test]
    fn claude_codes_own_question_tool_is_asked_not_approved_adr_0243() {
        let input = json!({ "questions": [
            { "question": "Which tone?", "header": "Tone", "options": [{ "label": "Formal", "description": "polite" }, { "label": "Casual" }] },
            { "question": "Which files?", "multiSelect": true, "options": [{ "label": "a.js" }, { "label": "b.js" }] },
        ] });
        let info = SessionInfo { approve: true, ..SessionInfo::default() };
        let got = agent_action("approve", args(json!({ "tool_name": "AskUserQuestion", "input": input })), "t1", &info);
        let Ok(Some(AgentAction::Questions { input: given, questions })) = got else { unreachable!("{got:?}") };
        assert_eq!(given, input);
        assert_eq!(questions[0].context.as_deref(), Some("- Formal: polite"));
        assert_eq!(questions[0].options, ["Formal", "Casual"]);
        assert_eq!(questions[1].context.as_deref(), Some("More than one can apply: type them, separated by commas."));
        let bash = agent_action("approve", args(json!({ "tool_name": "Bash", "input": { "command": "ls" } })), "t1", &info);
        assert!(matches!(bash, Ok(Some(AgentAction::Approve { .. }))), "anything else still asks for a yes: {bash:?}");
    }
}
