//! What a Claude Code tool call is, in words: the live ticker's sentence and a coarse kind for the
//! trail (`describe_tool`), a permission prompt's subject (`action_of`), the exact thing allowed
//! (`detail_of`), the --allowedTools rule for a retry (`rule_of`), and the diff an edit's input holds.

use serde_json::Value;
use wisp_harness_kit::js::{self, or, str, string, truthy};
use wisp_harness_kit::protocol::crew_tool_label;
use wisp_harness_kit::{Change, Edit, HarnessEvent, IoStep, Out, Re, RunPaths, Tool, ToolKind, clip, clip_value, rel, rel_value};

static GITHUB: Re = Re::new(r"^https://github\.com/");
static SLASH: Re = Re::new(r"[\\/]");

fn file_of(input: &Value, paths: &RunPaths) -> String {
    rel_value(or(or(&input["file_path"], &input["notebook_path"]), &input["path"]), paths)
}

/// `String(v ?? '')`
fn string_or_empty(v: &Value) -> String {
    if v.is_null() { String::new() } else { string(v) }
}

/// A tool's CamelCase name as lower-case words ("NewThing" → "new thing"): a tool this file doesn't know yet still
/// reads as words in the list, never as the harness's identifier.
fn words(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    let mut prev_lower = false;
    for ch in name.chars() {
        if ch.is_uppercase() && prev_lower {
            out.push(' ');
        }
        prev_lower = ch.is_lowercase() || ch.is_ascii_digit();
        out.extend(ch.to_lowercase());
    }
    out.replace('_', " ")
}

fn mcp_name(name: &str) -> String {
    name.split("__").skip(1).collect::<Vec<_>>().join(" · ")
}

/// wisp's own MCP tools, by full name.
fn wisp_tool(name: &str, input: &Value) -> Option<Tool> {
    let t = |label: String| Some(Tool::new(ToolKind::Tool, label));
    match name {
        "mcp__wisp__ask_user" => Some(Tool::new(ToolKind::Wait, "Waiting for your answer")),
        "mcp__wisp__delegate" => {
            // [...new Set(tasks.map((t) => t.subagent))].join(', ')
            let mut who: Vec<&Value> = Vec::new();
            for task in js::arr(&input["tasks"]) {
                let s = if task.is_object() { &task["subagent"] } else { &Value::Null };
                if !who.contains(&s) {
                    who.push(s);
                }
            }
            let names = who.iter().map(|v| string_or_empty(v)).collect::<Vec<_>>().join(", ");
            Some(Tool::new(ToolKind::Agent, format!("Delegating to {}", clip(if names.is_empty() { "subagents" } else { &names }, 60))))
        }
        "mcp__wisp__subagent_results" => Some(Tool::new(ToolKind::Agent, "Waiting on subagents")),
        "mcp__wisp__resume_later" => t(if truthy(&input["cancel"]) {
            "Cancelling a scheduled follow-up".into()
        } else if truthy(&input["minutes"]) {
            format!("Scheduling a follow-up in {} min", str(&input["minutes"]))
        } else {
            "Scheduling a follow-up".into()
        }),
        "mcp__wisp__wisp_tag" => {
            let tags = js::arr(&input["tags"]);
            let list = tags.iter().map(|x| format!("#{}", str(x))).collect::<Vec<_>>().join(" ");
            t(if tags.is_empty() { "Tagging the task".into() } else { format!("Tagging the task: {}", clip(&list, 60)) })
        }
        _ => wisp_store_tool(name, input),
    }
}

/// wisp's MCP tools for the task's PR, My Stuff and wisp's own records.
fn wisp_store_tool(name: &str, input: &Value) -> Option<Tool> {
    let t = |label: String| Some(Tool::new(ToolKind::Tool, label));
    match name {
        "mcp__wisp__wisp_pr" => t(if truthy(&input["remove"]) {
            "Detaching a PR".into()
        } else {
            let pr = if truthy(&input["pr"]) { string(&input["pr"]) } else { String::new() };
            format!("Attaching PR {}", clip(&GITHUB.replace(&pr, ""), 60))
        }),
        "mcp__wisp__wisp_run" => t(if truthy(&input["remove"]) {
            "Detaching a run".into()
        } else if truthy(&input["workflow"]) {
            format!("Attaching the newest {} run", clip(&string(&input["workflow"]), 40))
        } else {
            let run = if truthy(&input["run"]) { string(&input["run"]) } else { String::new() };
            format!("Attaching run {}", clip(&GITHUB.replace(&run, ""), 60))
        }),
        "mcp__wisp__wisp_preview" => t(wisp_harness_kit::protocol::preview_label(
            &string(&input["action"]),
            &string(&input["path"]),
            &string(&input["size"]),
            &input["port"],
        )),
        "mcp__wisp__wisp_device" => {
            t(wisp_harness_kit::protocol::device_label(&string(&input["action"]), &string(&input["label"]), &string(&input["value"])))
        }
        "mcp__wisp__wisp_save" => {
            let named = or(&input["title"], &input["name"]);
            let what = if truthy(named) {
                string(named)
            } else {
                let src = or(or(&input["app"], &input["path"]), &input["url"]);
                let src = if truthy(src) { string(src) } else { String::new() };
                let last = SLASH.split(&src).last().copied().unwrap_or("").to_owned();
                if last.is_empty() { "it".into() } else { last }
            };
            let id = truthy(&input["id"]);
            t(format!("{} {} {} My Stuff", if id { "Updating" } else { "Saving" }, clip(&what, 50), if id { "in" } else { "to" }))
        }
        "mcp__wisp__wisp_stuff" => t("Looking in My Stuff".into()),
        "mcp__wisp__wisp_blocks" => t("Reading block formats".into()),
        "mcp__wisp__wisp_stats" => t("Reading wisp stats".into()),
        "mcp__wisp__wisp_sessions" => t("Listing wisp tasks".into()),
        "mcp__wisp__wisp_session" => {
            t(format!("Reading wisp task {}", clip_value(if truthy(&input["id"]) { &input["id"] } else { &Value::Null }, 40)))
        }
        _ => None,
    }
}

fn on_file(kind: ToolKind, verb: &str, f: String) -> Tool {
    Tool::new(kind, format!("{verb} {f}")).file(f)
}

/// Human sentence for the live ticker + a coarse kind for the trail summary.
pub fn describe_tool(name: &str, input: &Value, paths: &RunPaths) -> Tool {
    match name {
        "Read" => on_file(ToolKind::Read, "Reading", file_of(input, paths)),
        "Edit" | "MultiEdit" => on_file(ToolKind::Edit, "Editing", file_of(input, paths)),
        "Write" => on_file(ToolKind::Edit, "Writing", file_of(input, paths)),
        "NotebookEdit" => on_file(ToolKind::Edit, "Editing notebook", file_of(input, paths)),
        "Bash" => {
            let cmd = &input["command"];
            let said = truthy(&input["description"]).then(|| str(&input["description"]));
            let (label, title) = wisp_harness_kit::run_label(&str(cmd), paths, said.as_deref());
            let mut t = Tool::new(ToolKind::Run, label);
            t.title = title; // the whole one, when the label was cut (v1 #780)
            // v1 passed `input.command` as it came; JSON drops it when missing.
            t.detail = match cmd {
                Value::Null => None,
                Value::String(s) => Some(s.clone()),
                other => Some(other.to_string()),
            };
            t
        }
        "Grep" => Tool::new(ToolKind::Search, format!("Searching for “{}”", clip_value(&input["pattern"], 40))),
        "Glob" => Tool::new(ToolKind::Search, format!("Finding {}", clip_value(&input["pattern"], 50))),
        "WebSearch" => Tool::new(ToolKind::Web, format!("Searching the web: {}", clip_value(&input["query"], 50))),
        "WebFetch" => Tool::new(ToolKind::Web, format!("Reading {}", clip_value(&input["url"], 60))),
        "Task" | "Agent" => {
            Tool::new(ToolKind::Agent, format!("Delegating: {}", clip_value(or(&input["description"], &input["prompt"]), 60)))
        }
        "TodoWrite" => {
            let active = js::arr(&input["todos"]).iter().find(|t| t["status"].as_str() == Some("in_progress"));
            Tool::new(ToolKind::Plan, active.map_or_else(|| "Planning".into(), |a| clip_value(or(&a["activeForm"], &a["content"]), 80)))
        }
        // Claude Code's other built-ins, in words (R2-18: a list row read "Using ToolSearch")
        "ToolSearch" => Tool::new(ToolKind::Tool, "Finding tools"),
        "BashOutput" | "TaskOutput" => Tool::new(ToolKind::Run, "Reading a command's output"),
        "KillShell" | "KillBash" | "TaskStop" => Tool::new(ToolKind::Run, "Stopping a command"),
        "Monitor" => Tool::new(ToolKind::Run, "Watching a command"),
        "ExitPlanMode" => Tool::new(ToolKind::Plan, "Finishing the plan"),
        "ListMcpResourcesTool" | "ReadMcpResourceTool" => Tool::new(ToolKind::Tool, "Reading MCP resources"),
        // the name is how a shared task finds the skills it used
        "Skill" => Tool::new(
            ToolKind::Tool,
            if truthy(&input["skill"]) {
                format!("Using the {} skill", clip(&string(&input["skill"]), 64))
            } else {
                "Using a skill".into()
            },
        ),
        _ => wisp_tool(name, input).or_else(|| crew_tool_label(name.strip_prefix("mcp__wisp__").unwrap_or(name), input)).unwrap_or_else(
            || {
                Tool::new(
                    ToolKind::Tool,
                    if name.starts_with("mcp__") { format!("Using {}", mcp_name(name)) } else { format!("Using {}", words(name)) },
                )
            },
        ),
    }
}

/// A browser tool's action in words (Claude in Chrome's `mcp__claude-in-chrome__*`, Playwright's `mcp__browser__*`,
/// ADR-0128): what the card asks about is the page and the step, never "use claude-in-chrome · computer".
fn browser_action(name: &str, input: &Value) -> Option<String> {
    let tool = name.strip_prefix("mcp__claude-in-chrome__").or_else(|| name.strip_prefix("mcp__browser__"))?;
    let text = |k: &str| clip_value(&input[k], 80);
    let on = |verb: &str| {
        let el = or(&input["element"], &input["ref"]);
        if truthy(el) { format!("{verb} {} in the browser", clip_value(el, 60)) } else { format!("{verb} in the browser") }
    };
    Some(match tool {
        "navigate" | "browser_navigate" => match input["url"].as_str() {
            Some("back") => "go back in the browser".into(),
            Some("forward") => "go forward in the browser".into(),
            _ => format!("open {}", clip_value(&input["url"], 120)),
        },
        "tabs_create_mcp" | "browser_tabs" => "open a browser tab".into(),
        "computer" => match input["action"].as_str().unwrap_or("") {
            "screenshot" | "zoom" => "take a screenshot of the page".into(),
            "type" => format!("type “{}” in the browser", text("text")),
            "key" => format!("press {} in the browser", text("text")),
            "scroll" | "scroll_to" => "scroll the page".into(),
            a if a.contains("click") => "click on the page".into(),
            "" => "use the browser".into(),
            a => format!("{} in the browser", a.replace('_', " ")),
        },
        "browser_click" => on("click"),
        "browser_hover" => on("hover over"),
        "browser_type" => format!("type “{}” in the browser", text("text")),
        "browser_press_key" => format!("press {} in the browser", text("key")),
        "browser_take_screenshot" | "browser_snapshot" => "take a screenshot of the page".into(),
        "javascript_tool" | "browser_evaluate" => "run JavaScript in the page".into(),
        "form_input" | "browser_fill_form" | "browser_select_option" => "fill in a form in the browser".into(),
        "file_upload" | "browser_file_upload" | "upload_image" => "upload a file in the browser".into(),
        "find" => format!("find “{}” on the page", text("query")),
        "read_page" | "get_page_text" => "read the page".into(),
        "browser_navigate_back" => "go back in the browser".into(),
        other => format!("use the browser ({})", other.trim_start_matches("browser_").replace('_', " ")),
    })
}

/// A permission prompt's subject: "run `npm publish`", "edit src/a.ts", "fetch https://…".
pub fn action_of(name: &str, input: &Value, paths: &RunPaths) -> String {
    if let Some(a) = browser_action(name, input) {
        return a;
    }
    let f = file_of(input, paths);
    match name {
        "Bash" => format!("run `{}`", clip_value(&input["command"], 200)),
        "Edit" | "MultiEdit" | "NotebookEdit" if !f.is_empty() => format!("edit {f}"),
        "Write" if !f.is_empty() => format!("write {f}"),
        "WebFetch" => format!("fetch {}", clip_value(&input["url"], 120)),
        "WebSearch" => format!("search the web for “{}”", clip_value(&input["query"], 80)),
        "ExitPlanMode" => "leave plan mode and start making changes".into(),
        _ if name.starts_with("mcp__") => format!("use {}", mcp_name(name)),
        _ => format!("use {name}"),
    }
}

/// The exact thing being allowed, so "always allow" matches only the same command or file.
pub fn detail_of(name: &str, input: &Value, paths: &RunPaths) -> String {
    if name == "Bash" {
        return string_or_empty(&input["command"]);
    }
    let f = or(or(&input["file_path"], &input["notebook_path"]), &input["path"]);
    if truthy(f) {
        return rel(&string(f), paths);
    }
    // String(input.url ?? input.query ?? input.pattern ?? '')
    string_or_empty([&input["url"], &input["query"], &input["pattern"]].into_iter().find(|v| !v.is_null()).unwrap_or(&Value::Null))
}

/// An --allowedTools rule for a retry: the exact command for Bash, the tool for the rest.
pub fn rule_of(name: &str, input: &Value) -> String {
    if name == "Bash" && truthy(&input["command"]) { format!("Bash({})", string(&input["command"])) } else { name.to_owned() }
}

/// The diff an edit's input already holds, so wisp shows real diffs without asking the agent. A Write
/// needs the file as it is now (tool_use streams before the tool runs): an IO step (edge case 6).
pub fn capture_change(name: &str, input: &Value, paths: &RunPaths) -> Option<Out> {
    let file = input["file_path"].as_str().filter(|s| !s.is_empty())?;
    let r = rel(file, paths);
    let edit = |e: &Value| Edit { before: str(&e["old_string"]), after: str(&e["new_string"]) };
    let change = |edits| {
        Out::Event(HarnessEvent::Change(Change { file: r.clone(), op: "edit".into(), edits, early: Some(true), before_file: None }))
    };
    match name {
        "Edit" => Some(change(vec![edit(input)])),
        "MultiEdit" => {
            Some(change(js::arr(&input["edits"]).iter().map(|e| if e.is_object() { edit(e) } else { edit(&Value::Null) }).collect()))
        }
        "Write" => Some(Out::Io(IoStep::WriteBefore {
            abs: wisp_harness_kit::paths::resolve(&paths.cwd, file),
            file: r,
            after: string_or_empty(&input["content"]),
        })),
        _ => None,
    }
}

#[cfg(test)]
#[path = "describe_tests.rs"]
mod tests;
