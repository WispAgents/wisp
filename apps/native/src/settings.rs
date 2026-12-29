//! What every setting is called here, where it sits, and what its choices are said as. One the table doesn't know keeps
//! the words its plugin gave it, so a plugin of yours shows too.

use serde_json::{Value, json};
use wisp_view::model::s;

use crate::link::{For, Then};
use crate::state::App;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Part {
    #[default]
    General,
    Look,
    Answers,
    Calls,
    Notifications,
    Privacy,
    Agents,
    Usage,
    Memory,
    Tasks,
    Past,
    Pulls,
    Worktrees,
    Computers,
    Sandboxes,
    Grid,
    Connectors,
    Secrets,
    Messages,
    Plugins,
    Setup,
    Keys,
}

/// The parts as the list beside them has them, a group after a group.
pub const PARTS: [&[(Part, &str)]; 5] = [
    &[
        (Part::General, "General"),
        (Part::Look, "Look"),
        (Part::Answers, "Answers"),
        (Part::Calls, "Calls"),
        (Part::Notifications, "Notifications"),
        (Part::Privacy, "Privacy"),
    ],
    &[(Part::Agents, "Agents"), (Part::Usage, "Usage and limits"), (Part::Memory, "Memory")],
    &[(Part::Tasks, "Tasks"), (Part::Past, "Past sessions"), (Part::Pulls, "Pull requests"), (Part::Worktrees, "Worktrees")],
    &[
        (Part::Computers, "Computers"),
        (Part::Sandboxes, "Sandboxes"),
        (Part::Grid, "wisp Grid"),
        (Part::Connectors, "Connectors"),
        (Part::Secrets, "Secrets"),
        (Part::Messages, "Messages"),
    ],
    &[(Part::Plugins, "Plugins"), (Part::Setup, "Setup file"), (Part::Keys, "Keys")],
];

#[must_use]
pub fn name_of(p: Part) -> &'static str {
    PARTS.iter().flat_map(|g| g.iter()).find(|x| x.0 == p).map_or("Settings", |x| x.1)
}

struct Known {
    key: &'static str,
    part: Part,
    name: &'static str,
    says: &'static str,
}

const fn k(key: &'static str, part: Part, name: &'static str, says: &'static str) -> Known {
    Known { key, part, name, says }
}

/// In the order they're shown in their part.
const KNOWN: &[Known] = &[
    k("settings.sendShortcut", Part::General, "Send with", ""),
    k("settings.readTimes", Part::General, "Read times in what you ask", "\u{201c}tomorrow at 9, check the build\u{201d} waits until then"),
    k("settings.timeFormat", Part::General, "Clock", ""),
    k("settings.timeZone", Part::General, "Time zone", "What tomorrow at 9 is counted in"),
    k("settings.editor", Part::General, "Open files in", "A file an answer or a change names"),
    k("terminal.terminal", Part::General, "Go on in a terminal", "Where you carry a task on yourself"),
    k("terminal.command", Part::General, "Your own terminal command", "{cwd} and {cmd} are filled in"),
    k("terminal.design", Part::General, "Design mode", "Point at the page a task built and say what to change"),
    k("update.updateChannel", Part::General, "Which ones", "Beta and nightly get changes sooner, and break sooner"),
    k("settings.theme", Part::Look, "Theme", ""),
    k("settings.chatFeed", Part::Answers, "Steps while it works", "Quiet folds them into one line. Detailed shows each one"),
    k("settings.chatThinking", Part::Answers, "Show its thinking", ""),
    k("settings.chatWidth", Part::Answers, "Reading width", ""),
    k("settings.transcript", Part::Answers, "Talk as in a chat", "Off, each answer ends with a report"),
    k("runtime.blocks", Part::Answers, "Rich answers", "Tables, charts, diffs and pages. Off: words only"),
    k("runtime.apps", Part::Answers, "Small apps in answers", "An agent may answer with something you can try"),
    k("runtime.contextPeek", Part::Answers, "What went in", "What a task's first request carried, before it answers"),
    k("git.maskEnvFiles", Part::Privacy, "Hide secrets", "Values from .env files show as dots, and never leave wisp"),
    k("settings.notify", Part::Notifications, "Tell me on this computer", "When a task needs you or finishes"),
    k("budget.drainWatch", Part::Notifications, "A plan going faster than usual", "Tells your phone"),
    k("budget.windowNotice", Part::Notifications, "A usage window that changed", "Its length, or a reset that came early"),
    k("budget.spareCard", Part::Notifications, "Usage about to go unused", "When a week resets within a day with a fifth or more left"),
    k("runtime.vendorDown", Part::Notifications, "An agent that's down", "When it fails the same way on three tasks, offers to move them"),
    k("accounts.updateCheck", Part::Agents, "Look for newer versions", "Once a day"),
    k("runtime.auto", Part::Agents, "Auto", "Let wisp pick the agent and model for a task"),
    k("runtime.keepRunning", Part::Agents, "Keep agents running between messages", "The next message starts at once"),
    k("runtime.keepRunningMax", Part::Agents, "How many stay running", "Each takes 200 to 400 MB of memory"),
    k("runtime.keepRunningFor", Part::Agents, "Stop one after", "Without a message. Its next one takes about a second more"),
    k("runtime.subagentModel", Part::Agents, "Claude Code's own helpers use", ""),
    k("runtime.leanRuns", Part::Agents, "Lean Claude Code runs", "No telemetry, update checks or claude.ai connectors"),
    k("runtime.browser", Part::Agents, "The browser agents use", ""),
    k("runtime.watch", Part::Agents, "Let agents open what they built", "In wisp's browser, to check it"),
    k("computer.enabled", Part::Agents, "Let agents use this screen", "They see and use this computer through Cua Driver"),
    k("browser.enabled", Part::Agents, "wisp for Chrome", "Point at anything on a page and start a task from it"),
    k("devices.on", Part::Agents, "Phones and simulators", "A live iOS Simulator or Android phone in design mode"),
    k("acp.enabled", Part::Agents, "Other agents", "Any agent that speaks the Agent Client Protocol"),
    k("budget.limitHold", Part::Usage, "Ask before a plan runs out", "When a task would take it past this"),
    k("runtime.limitWait", Part::Usage, "Carry on after the reset", "A task that hit its limit goes on by itself"),
    k("budget.burnWatch", Part::Usage, "Warn when tokens cost more", "An update that takes this many times the plan per token"),
    k("budget.liveLimits", Part::Usage, "Check Codex and Antigravity while waiting", "Every 10 minutes. It spends nothing"),
    k("budget.silentStop", Part::Usage, "Stop a silent run after", ""),
    k("learn.enabled", Part::Memory, "Learn from your tasks", "What you prefer and what went wrong, for the tasks after"),
    k(
        "runtime.nameTasks",
        Part::Tasks,
        "Name a new task as it starts",
        "A short run on its own agent writes the title. Off, the first answer names it",
    ),
    k(crate::tiles::SHOW, Part::Tasks, "Tasks side by side", "Drag a task from the list onto the page to have both on screen"),
    k("pad.show", Part::Tasks, "Pad", "A page to write things down on, whose lines run as tasks"),
    k(
        "pad.listen",
        Part::Tasks,
        "Listen on the Pad",
        "Voice notes from your microphone, and notes of a call in any app. An agent reads what was said. The sound isn't kept",
    ),
    k(
        "pad.offer",
        Part::Tasks,
        "Offer to listen on a call",
        "When another app is on one. It never starts by itself, and only this computer looks",
    ),
    k("runtime.followUp", Part::Tasks, "A message while it works", ""),
    k("runtime.followUpJoins", Part::Tasks, "Read messages between steps", "It takes yours in and carries on, where the agent can"),
    k("runtime.rewind", Part::Tasks, "Edit from here", "Take a chat back to a message you sent, and write it again"),
    k("runtime.taskMessages", Part::Tasks, "Tasks may message each other", "What they say waits in the other's queue"),
    k("runtime.backgroundWait", Part::Tasks, "Wait for background commands", "Minutes, before they're stopped"),
    k(
        "runtime.retentionDays",
        Part::Tasks,
        "Move old settled tasks to the end after",
        "Days. They stay in Settled; 0 leaves them where they are",
    ),
    k("terminal.terminalSessions", Part::Tasks, "Open tasks in the agent's own terminal", ""),
    k("termctx.enabled", Part::Tasks, "What happened in your terminal", "wisp in a terminal may bring it along"),
    k("threads.compactAudit", Part::Tasks, "Check what it remembers", "After a long conversation was shortened"),
    k("machine.maxRuns", Part::Computers, "Automations wait past", "Tasks working at once"),
    k("machine.memoryFloor", Part::Computers, "Automations wait under", "Free memory"),
    k("machine.cpuCeiling", Part::Computers, "Automations wait over", "Processor use, of one core per core"),
    k("machine.batteryHold", Part::Computers, "Automations wait on battery under", ""),
    k("review.harness", Part::Pulls, "Second look", "Another agent reads each pull request before you merge"),
    k("risk.harness", Part::Pulls, "Merge risk", "Another agent says how risky each one is"),
    k("ship.steward", Part::Pulls, "Fix what fails", "On each pull request a task opens, until it's green"),
    k("ship.fixConflicts", Part::Pulls, "Fix conflicts by itself", ""),
    k("ship.attachPasted", Part::Pulls, "Follow ones you link", "A link in a message shows its checks on the task"),
    k("gitlab.enabled", Part::Pulls, "GitLab", "Merge requests, their pipelines and merging, signed in as glab or with a token in Secrets"),
    k("gitlab.hosts", Part::Pulls, "Your own GitLab", "Its address, when it doesn't start with gitlab."),
    k("git.cloneDir", Part::Pulls, "Clone into", "The folder a new clone lands in"),
    k(
        "call.on",
        Part::Calls,
        "Call an agent",
        "A button beside the prompt. One agent talks with you while others do the work. Its voice runs on the computer wisp runs on, and downloads the first time (350 MB)",
    ),
    k(
        "call.desktop",
        Part::Calls,
        "Keep a call over your other apps",
        if cfg!(target_os = "macos") {
            "Its small window stays on your desktop when you leave the app or the call. \u{2325}C hides it and brings it back"
        } else {
            "Its small window stays on your desktop when you leave the app or the call"
        },
    ),
    k("call.voice", Part::Calls, "Voice on a call", "How the agent sounds. A crew member can have their own, in Edit"),
    k(
        "call.jobs",
        Part::Calls,
        "Quick jobs on a call",
        "A subagent leaves the agent free to talk. The same agent answers once it's done, and talking over it stops it. Long jobs always go to a subagent",
    ),
    k(
        "voice.model",
        Part::Calls,
        "What hears you",
        "On calls and when you dictate. Accurate understands accents better and downloads 490 MB the first time. Cloud sends your voice to the service you pick; the other two keep it on this computer",
    ),
    k(
        "voice.cloud",
        Part::Calls,
        "Cloud service",
        "With your own key: the service bills you. When it doesn't answer, this computer hears you",
    ),
    k("call.model", Part::Calls, "Model on a call", "The one you talk with. Subagents use the task's own"),
    k(
        "runtime.anywhere",
        Part::General,
        "Start a task from any app",
        "\u{2325}W opens a box over the app you're in, with a picture of its window. Hold it to talk. \u{2325}C calls an agent. wisp is in the menu bar too",
    ),
    k("worktrees.worktree", Part::Worktrees, "A worktree for each new task", "Your own files stay as they are"),
    k("worktrees.makeAhead", Part::Worktrees, "Make it while you type", "So the task starts at once. One you don't send is removed"),
    k("worktrees.onDone", Part::Worktrees, "When you settle a task", "What becomes of its worktree"),
    k("worktrees.cleanup", Part::Worktrees, "Clear idle ones after", ""),
    k("worktrees.max", Part::Worktrees, "Keep at most", ""),
    k("worktrees.projectAsk", Part::Worktrees, "Ask before running a project's setup", ""),
    k("caches.enabled", Part::Worktrees, "Free up tool caches", "Shows what your tools can make again"),
    k("sandbox.byoc", Part::Sandboxes, "Sandboxes on your own accounts", "Docker here, or your own cloud"),
    k("sandbox.defaultDestination", Part::Sandboxes, "Where a sandbox goes", ""),
    k("sandbox.makeAhead", Part::Sandboxes, "Make a sandbox while you type", "So it starts at once"),
    k("sandbox.keepTasks", Part::Sandboxes, "Keep a sandbox's task when it goes", ""),
    k("grid-client.previews", Part::Grid, "Show local pages from your other devices", ""),
    k("grid-client.phoneApp", Part::Grid, "Suggest the phone apps under New task", ""),
    k("share.guestLinks", Part::Grid, "Live guest links", "Someone can follow one task. What they send waits for you"),
    k("secrets.enabled", Part::Secrets, "Let agents ask for a secret", "On a card only you see. It also reads what you keep in 1Password"),
    k("connectors.events.callback", Part::Connectors, "This wisp's public address", "For events that are pushed. Empty: they're fetched"),
    k("events.webhooks.allowPrivate", Part::Connectors, "Send events to private addresses", "On your network, or for a test"),
    k("channels.acceptChannels", Part::Messages, "Messages may start tasks here", ""),
    k("channels.project", Part::Messages, "Their project", "When a message names none"),
    k("automations.webhookTriggers", Part::Messages, "Other services may start triggers", "With each trigger's own secret"),
    k("crew.tint", Part::General, "Tint the list with a member's colour", ""),
];

/// The settings that go together, in the order a part shows them. One left out is under "More".
const GROUPS: &[(&str, &[&str])] = &[
    ("Writing", &["settings.sendShortcut", "settings.readTimes"]),
    ("Opening things", &["settings.editor", "terminal.terminal", "terminal.command"]),
    ("Time", &["settings.timeFormat", "settings.timeZone"]),
    ("From any app", &["runtime.anywhere"]),
    ("Talking with an agent", &["call.on", "call.voice", "call.jobs", "call.model", "call.desktop"]),
    ("Hearing you", &["voice.model", "voice.cloud"]),
    ("While it works", &["settings.chatFeed", "settings.chatThinking"]),
    ("How they read", &["settings.chatWidth", "settings.transcript", "runtime.blocks", "runtime.apps"]),
    ("What an agent sees", &["runtime.contextPeek"]),
    ("Your secrets", &["git.maskEnvFiles"]),
    ("About your tasks", &["settings.notify"]),
    ("About your plans", &["budget.drainWatch", "budget.windowNotice", "budget.spareCard"]),
    ("About your agents", &["runtime.vendorDown"]),
    (
        "Runs",
        &[
            "runtime.auto",
            "runtime.keepRunning",
            "runtime.keepRunningMax",
            "runtime.keepRunningFor",
            "runtime.leanRuns",
            "runtime.subagentModel",
            "accounts.updateCheck",
        ],
    ),
    ("What agents may use", &["runtime.watch", "runtime.browser", "computer.enabled", "browser.enabled", "devices.on", "acp.enabled"]),
    ("Limits", &["budget.limitHold", "runtime.limitWait", "budget.silentStop", "budget.burnWatch", "budget.liveLimits"]),
    ("Learning", &["learn.enabled"]),
    (
        "Starting one",
        &[crate::tiles::SHOW, "pad.show", "pad.listen", "pad.offer", "runtime.nameTasks", "terminal.terminalSessions", "termctx.enabled"],
    ),
    ("While one works", &["runtime.followUp", "runtime.followUpJoins", "runtime.rewind", "runtime.taskMessages", "runtime.backgroundWait"]),
    ("Afterwards", &["runtime.retentionDays", "threads.compactAudit"]),
    ("Before you merge", &["review.harness", "risk.harness"]),
    ("Once one is open", &["ship.steward", "ship.fixConflicts", "ship.attachPasted"]),
    ("Beside GitHub", &["gitlab.enabled", "gitlab.hosts"]),
    ("Projects from GitHub", &["git.cloneDir"]),
    ("New tasks", &["worktrees.worktree", "worktrees.makeAhead", "worktrees.projectAsk"]),
    ("Cleaning up", &["worktrees.onDone", "worktrees.cleanup", "worktrees.max", "caches.enabled"]),
    ("When this computer is busy", &["machine.maxRuns", "machine.memoryFloor", "machine.cpuCeiling", "machine.batteryHold"]),
    ("How they run", &["sandbox.makeAhead", "sandbox.keepTasks"]),
    ("Who can look in", &["share.guestLinks", "grid-client.previews"]),
    ("Events", &["connectors.events.callback", "events.webhooks.allowPrivate"]),
    ("Tasks from a message", &["channels.acceptChannels", "channels.project", "automations.webhookTriggers"]),
];

/// Shown beside what they're about, not in a group.
const BESIDE: [&str; 5] = ["settings.theme", "update.updateChannel", "secrets.enabled", "sandbox.byoc", "sandbox.defaultDestination"];

/// Settings that only mean something once another one is on.
#[must_use]
pub fn needs(key: &str) -> Option<(&'static str, &'static str)> {
    match key {
        "terminal.command" => Some(("terminal.terminal", "custom")),
        "runtime.keepRunningMax" | "runtime.keepRunningFor" => Some(("runtime.keepRunning", "true")),
        "runtime.followUpJoins" => Some(("runtime.followUp", "interrupt")),
        "sandbox.defaultDestination" => Some(("sandbox.byoc", "true")),
        "channels.project" => Some(("channels.acceptChannels", "true")),
        "pad.listen" => Some(("pad.show", "true")),
        "pad.offer" => Some(("pad.listen", "true")),
        "call.voice" | "call.jobs" | "call.model" => Some(("call.on", "true")),
        "voice.cloud" => Some(("voice.model", "cloud")),
        "gitlab.hosts" => Some(("gitlab.enabled", "true")),
        _ => None,
    }
}

/// The group a setting is in, and where it stands there.
#[must_use]
pub fn group(key: &str) -> (usize, &'static str, usize) {
    GROUPS.iter().enumerate().find_map(|(i, (name, keys))| keys.iter().position(|k| *k == key).map(|at| (i, *name, at))).unwrap_or((
        usize::MAX,
        if key.starts_with("user.") || BESIDE.contains(&key) { "Beside its own" } else { "More" },
        place(key),
    ))
}

/// Kept by the app itself, or shown whole somewhere else: not a line here.
const HIDDEN: [&str; 13] = [
    "runtime.launch",
    "runtime.picker",
    "runtime.projectOrder",
    "runtime.taskOrder",
    "runtime.teams",
    "runtime.subagents",
    "runtime.browsers",
    "runtime.setupAnswerSets",
    "stuff.panes",
    "events.sinks",
    // the rail it tints isn't in this window, and Home here has no phone card
    "crew.tint",
    "grid-client.phoneApp",
    "terminal.design",
];

/// What a choice is said as.
#[must_use]
pub fn choice(key: &str, v: &str) -> String {
    let words = match (key, v) {
        ("settings.sendShortcut", "enter") => "Return",
        ("settings.sendShortcut", "mod-enter-multiline") => "Return, or \u{2318}Return after a new line",
        ("settings.sendShortcut", "mod-enter") => "\u{2318}Return",
        ("settings.timeFormat", "locale") | ("runtime.browser", "default") => "Same as the system",
        ("settings.theme", "wisp") => "wisp",
        ("settings.timeFormat", "12-hour") => "2:30 PM",
        ("settings.timeFormat", "24-hour") => "14:30",
        ("voice.model", "moonshine-base") => "Fast",
        ("voice.model", "parakeet-v3") => "Accurate",
        ("voice.cloud", "assemblyai") => "AssemblyAI",
        ("voice.cloud", "elevenlabs") => "ElevenLabs",
        ("call.jobs", "helper") => "A subagent",
        ("call.jobs", "itself") => "The same agent",
        ("runtime.followUp", "interrupt") => "Interrupts it",
        ("runtime.followUp", "queue") => "Waits its turn",
        ("runtime.subagentModel", "task") => "The task's model",
        ("runtime.leanRuns", "on") => "wisp's own",
        ("runtime.leanRuns", "all") => "Every run",
        ("runtime.browser", "chrome") => "Your Chrome",
        ("runtime.browser", "headless") => "A hidden one",
        ("ship.steward", "fix") => "Until it's green",
        ("ship.steward", "review") => "And have it reviewed",
        ("review.harness" | "risk.harness", "other") => "Any other agent",
        ("worktrees.onDone", "ask") => "Ask",
        ("worktrees.onDone", "remove") => "Remove it",
        ("worktrees.onDone", "keep") => "Keep it",
        ("machine.maxRuns", "auto") => "Auto",
        (_, "off") => "Off",
        (_, "on") => "On",
        _ => "",
    };
    if let Some(t) = wisp_view::themes::named(v).filter(|_| key == wisp_view::themes::THEME) {
        return t.name.to_owned();
    }
    if !words.is_empty() {
        return words.to_owned();
    }
    match key {
        "worktrees.cleanup" => format!("{v} days"),
        "budget.silentStop" => {
            if v == "1" {
                "1 hour".to_owned()
            } else {
                format!("{v} hours")
            }
        }
        "budget.limitHold" | "machine.memoryFloor" | "machine.cpuCeiling" | "machine.batteryHold" => format!("{v}%"),
        "budget.burnWatch" => format!("{v} times"),
        _ => capital(v),
    }
}

/// What it is until someone changes it, for one whose row says nothing.
#[must_use]
pub fn unset(key: &str) -> &'static str {
    match key {
        "worktrees.cleanup" => "7",
        "settings.chatFeed" => "quiet",
        "machine.maxRuns" => "auto",
        "machine.memoryFloor" => "15",
        "machine.cpuCeiling" => "200",
        "machine.batteryHold" => "20",
        _ => "",
    }
}

pub fn capital(x: &str) -> String {
    // a link keeps its case
    if x.contains("://") && x.find("://") < x.find(' ').or(Some(usize::MAX)) {
        return x.to_owned();
    }
    let mut c = x.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// "Name: what it does" as its two halves, without the notes wisp's own developers keep in brackets.
#[must_use]
pub fn halves(title: &str) -> (String, String) {
    let mut t = title.to_owned();
    let mut from = 0;
    while let Some(a) = t[from..].find('(').map(|i| i + from) {
        let Some(b) = t[a..].find(')').map(|i| i + a) else { break };
        if t[a..b].contains("ADR-") || t[a..b].contains("the owner") {
            t.replace_range(t[..a].trim_end().len()..=b, "");
            from = a.saturating_sub(1).min(t.len());
            while !t.is_char_boundary(from) {
                from -= 1;
            }
        } else {
            from = b;
        }
    }
    let (name, says) = t.split_once(": ").filter(|(a, _)| a.len() < 60).unwrap_or((&t, ""));
    (name.to_owned(), capital(says))
}

/// A setting's part, name and what it does. None: not shown.
pub fn about(x: &Value) -> Option<(Part, String, String)> {
    let key = s(x, "key");
    // a phone and a browser have no window to put there
    if HIDDEN.contains(&key)
        || (matches!(key, "call.desktop" | "pad.offer") && !cfg!(desk))
        || (key == crate::anywhere::ON && !cfg!(target_os = "macos"))
    {
        return None;
    }
    if let Some(k) = KNOWN.iter().find(|k| k.key == key) {
        return Some((k.part, name_here(k).to_owned(), k.says.to_owned()));
    }
    let (name, says) = halves(x.pointer("/decl/title").and_then(Value::as_str).unwrap_or_default());
    Some((Part::Plugins, name, says))
}

/// Its name where you read it: a phone tells you itself, and a browser can't, only the app can.
fn name_here(k: &Known) -> &'static str {
    match k.key {
        "settings.notify" if crate::pocket::is() => "Tell me on this phone",
        "settings.notify" if !cfg!(desk) => "Tell me in the wisp app",
        _ => k.name,
    }
}

/// What a setting is called, by its key.
#[must_use]
pub fn title_of(key: &str) -> String {
    KNOWN.iter().find(|k| k.key == key).map_or_else(|| key.to_owned(), |k| name_here(k).to_owned())
}

/// Where a setting stands in its part.
#[must_use]
pub fn place(key: &str) -> usize {
    KNOWN.iter().position(|k| k.key == key).unwrap_or(usize::MAX)
}

impl App {
    /// What a setting is now, wherever you are in the app.
    pub fn conf(&self, key: &str) -> &Value {
        self.conf.get(key).map_or(&Value::Null, |v| v.get("value").unwrap_or(v))
    }

    pub fn conf_is(&self, key: &str, v: &str) -> bool {
        self.conf(key).as_str() == Some(v)
    }

    pub fn set(&mut self, key: &str, value: &Value) {
        let was = self.conf.get(key).cloned();
        let old = self.settings.iter().find(|x| s(x, "key") == key).and_then(|x| x.get("value")).cloned();
        let kept = json!({ "value": value });
        self.setting_shows(key, Some(kept.clone()), Some(value));
        self.typing.remove(key);
        let k = key.to_owned();
        let came = Then::new(move |a: &mut Self, r: Result<Value, String>| match r {
            Ok(_) => {
                a.link.cmd("settings.list", json!({}), For::Settings);
                if k.starts_with("voice.") {
                    a.reread(&["voice".to_owned()]);
                }
            }
            Err(e) => {
                // changed again since: that one has its own answer
                if a.conf.get(&k) == Some(&kept) {
                    a.setting_shows(&k, was, old.as_ref());
                }
                a.say(if e == crate::link::GONE { format!("Not changed: can't reach {}", a.home_said()) } else { e });
            }
        });
        self.link.cmd("settings.set", json!({ "key": key, "value": value }), For::Then(came));
    }

    /// What a setting shows: as it's kept, and in its row.
    fn setting_shows(&mut self, key: &str, kept: Option<Value>, row: Option<&Value>) {
        for x in self.settings.iter_mut().filter(|x| s(x, "key") == key) {
            x["value"] = row.cloned().unwrap_or_default();
        }
        match kept {
            Some(v) => self.conf.insert(key.to_owned(), v),
            None => self.conf.remove(key),
        };
        self.redraws(key);
    }

    /// How answers show the work, as Settings has it.
    #[must_use]
    pub fn feed_prefs(&self) -> wisp_runtime_api::feed::Prefs {
        use wisp_runtime_api::feed::{Density, Prefs};
        let density = if self.conf_is("settings.chatFeed", "detailed") { Density::Detailed } else { Density::Quiet };
        Prefs { density, thinking: *self.conf("settings.chatThinking") != Value::Bool(false), ..Prefs::default() }
    }

    /// How wide what you read may be, in the room there is.
    #[must_use]
    pub fn reading(&self, room: f32) -> f32 {
        match self.conf("settings.chatWidth").as_str() {
            Some("wide") => 960.0,
            Some("full") => (room - 48.0).max(crate::ui::COLUMN),
            _ => crate::ui::COLUMN,
        }
    }

    /// Takes what was typed for a setting: a number stays a number.
    pub fn set_typed(&mut self, key: &str, number: bool) {
        let Some(t) = self.typing.get(key).map(|e| e.text.trim().to_owned()) else { return };
        let v =
            if number { t.parse::<i64>().map(|n| json!(n)).or_else(|_| t.parse::<f64>().map(|n| json!(n))).ok() } else { Some(json!(t)) };
        match v {
            Some(v) => self.set(key, &v),
            None => self.say(format!("{t} isn't a number")),
        }
    }

    /// What a part of Settings has to ask the wisp, each time it opens.
    pub fn open_part(&mut self, p: Part) {
        self.link.cmd("settings.list", json!({}), For::Settings);
        self.setting_q = rune::TextEdit::new("");
        self.ask_part(p);
        // a phone has the parts in a row to push along: the one you're on is in sight
        let name = PARTS.iter().flat_map(|g| g.iter()).find(|x| x.0 == p).map(|x| x.1);
        self.reveal = name.map(|n| format!("part-{n}"));
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use serde_json::json;

    use super::{KNOWN, PARTS, Part, about, choice, halves};

    #[test]
    fn a_title_reads_as_a_name_and_what_it_does() {
        let is = |t: &str, a: &str, b: &str| assert_eq!(halves(t), (a.to_owned(), b.to_owned()));
        is("Learn: a short look back (ADR-0099)", "Learn", "A short look back");
        is("Auto (the owner, 2026-11-17): the one switch", "Auto", "The one switch");
        is("Runs at once (4 or more)", "Runs at once (4 or more)", "");
    }

    #[test]
    fn each_setting_is_named_once_and_its_part_has_a_place_in_the_list() {
        let keys: BTreeSet<_> = KNOWN.iter().map(|k| k.key).collect();
        assert_eq!(keys.len(), KNOWN.len());
        let listed: Vec<Part> = PARTS.iter().flat_map(|g| g.iter()).map(|x| x.0).collect();
        assert!(KNOWN.iter().all(|k| listed.contains(&k.part)));
    }

    #[test]
    fn a_plugins_own_setting_keeps_its_words() {
        let x = json!({ "key": "mine.on", "decl": { "title": "Mine: does things" } });
        assert_eq!(about(&x), Some((Part::Plugins, "Mine".to_owned(), "Does things".to_owned())));
        assert_eq!(about(&json!({ "key": "runtime.launch" })), None);
        assert_eq!(choice("worktrees.cleanup", "14"), "14 days");
        assert_eq!(choice("mine.x", "weekly"), "Weekly");
    }
}
