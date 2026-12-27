//! wisp.runtime's commands. Each id is also its permission (`runtime.create` → `runtime:create`), checked
//! by the kernel before the handler runs (default deny). Shapes are v1's request bodies (routes/sessions.js)
//! so the HTTP adapters stay thin.

use serde_json::Value;
use wisp_kernel::Command;

mod more;
mod pack;
mod slots;
mod tasks;
mod trial;
mod vendor;

pub use more::*;
pub use pack::*;
pub use slots::*;
pub use tasks::*;
pub use trial::*;
pub use vendor::*;

use crate::model::{Presentation, SearchHit, Session, Summary, Turn};

macro_rules! command {
    ($(#[$m:meta])* $name:ident = $id:literal : $args:ty => $out:ty $(, $ro:ident)?) => {
        $(#[$m])*
        #[derive(Debug)]
        pub struct $name;
        impl Command for $name {
            const ID: &'static str = $id;
            $(const READ_ONLY: bool = { let _ = stringify!($ro); true };)?
            const TASK_ARGS: &'static [&'static str] = TASK_ARGS;
            const ALL_TASKS: bool = EVERY_TASK.contains(&$id);
            type Args = $args;
            fn args_ts() -> Option<String> {
                Some(format!("{}{}", <$args as ::ts_rs::TS>::docs().unwrap_or_default(), <$args as ::ts_rs::TS>::inline(&::ts_rs::Config::default())))
            }
            type Out = $out;
        }
    };
}

/// The args that name a task in wisp.runtime's commands: `id` is always the task here.
/// (`of`: the task an agent tool reads, `runtime.agent.session` / `taskState`)
const TASK_ARGS: &[&str] = &["id", "sessionId", "session", "parentId", "from", "taskId", "of"];
/// Its commands that answer about every task: refused to an agent's token (`wisp_kernel::scope`).
const EVERY_TASK: Lists =
    Lists(&["runtime.list", "runtime.search", "runtime.history", "runtime.slots", "runtime.vendorDown", "runtime.moveStuck"]);

struct Lists(&'static [&'static str]);
impl Lists {
    const fn contains(&self, id: &&str) -> bool {
        let mut i = 0;
        while i < self.0.len() {
            if const_eq(self.0[i], id) {
                return true;
            }
            i += 1;
        }
        false
    }
}

const fn const_eq(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0;
    while i < a.len() {
        if a[i] != b[i] {
            return false;
        }
        i += 1;
    }
    true
}

command!(Create = "runtime.create": StartArgs => Created);
command!(FollowUp = "runtime.followUp": FollowUpArgs => FollowedUp);
command!(
    /// A stop never discards queued follow-ups: it holds them (v1 runner stop).
    Stop = "runtime.stop": StopArgs => Ack
);
command!(Rename = "runtime.rename": RenameArgs => Ack);
command!(
    /// A new title for the task, written by its harness from what it asked and answered (the head's More → Regenerate title).
    Retitle = "runtime.retitle": IdArgs => Retitled
);
command!(Archive = "runtime.archive": ArchiveArgs => Ack);
command!(MarkRead = "runtime.markRead": MarkReadArgs => Ack);
command!(SetState = "runtime.setState": SetStateArgs => Ack);
command!(Delete = "runtime.delete": IdArgs => Ack);
command!(QueueEdit = "runtime.queue.edit": QueueEditArgs => Ack);
command!(QueueSendNow = "runtime.queue.sendNow": QueueItemArgs => FollowedUp);
command!(QueueMerge = "runtime.queue.merge": QueueMergeArgs => Ack);
command!(QueueText = "runtime.queue.text": QueueTextArgs => Ack);
command!(Release = "runtime.release": ReleaseArgs => Ack);
command!(Held = "runtime.held": HeldArgs => Ack);
command!(SetMode = "runtime.setMode": SetModeArgs => Ack);
command!(PutToWork = "runtime.putToWork": PutToWorkArgs => Ack);
command!(WaitFor = "runtime.waitFor": WaitForArgs => Ack);
command!(SetLean = "runtime.setLean": SetLeanArgs => Ack);
command!(SetAgent = "runtime.setAgent": SetAgentArgs => Ack);
command!(ForLater = "runtime.forLater": ForLaterArgs => Ack);
command!(Pin = "runtime.pin": PinArgs => Ack);
command!(QueueOrder = "runtime.queue.order": QueueOrderArgs => Ack);
command!(QueueCancel = "runtime.queue.cancel": QueueItemArgs => Ack);
command!(Get = "runtime.get": IdArgs => Session, read_only);
command!(ResumeCommand = "runtime.resumeCommand": IdArgs => ResumeLine, read_only);
command!(List = "runtime.list": ListArgs => Vec<Summary>, read_only);
command!(Slots = "runtime.slots": SlotsArgs => Vec<TaskSlots>, read_only);
command!(Turns = "runtime.turns": TurnsArgs => Vec<Turn>, read_only);
command!(ActivityOf = "runtime.activity": ActivityArgs => ActivityPage, read_only);
command!(PresentationOf = "runtime.presentation": PresentationArgs => Option<Presentation>, read_only);
// blocks a call shows before its turn is over, as they'll be kept with it. Additive (2026-12-27, ADR-0272).
command!(ReadyBlocks = "runtime.readyBlocks": ReadyBlocksArgs => Vec<Value>);
command!(SetExt = "runtime.setExt": SetExtArgs => Ack);
command!(TurnSetExt = "runtime.turn.setExt": TurnExtArgs => Ack);
command!(Exec = "runtime.exec": ExecArgs => ExecOut);
command!(AppState = "runtime.appState": AppStateArgs => Ack);
command!(Answer = "runtime.answer": AnswerArgs => Value);
command!(Ask = "runtime.ask": AskArgs => Asked);
// a plugin takes back the question it put (the goal's "Keep going?" once the goal is dropped). Additive (2026-11-18).
command!(Unask = "runtime.unask": UnaskArgs => Value);
command!(Approval = "runtime.approval": ApprovalArgs => Value);
// an agent asks the user to change their setup (ADR-0113): a card, and the write runs only on the user's Allow.
// Additive (2026-11-20).
command!(SetupAsk = "runtime.setup.ask": SetupAskArgs => SetupAsked);
command!(PollAnswerOf = "runtime.pollAnswer": PollAnswerArgs => PollAnswer, read_only);
command!(ApproveBlocked = "runtime.approveBlocked": ApproveBlockedArgs => Value);
// a side discussion's write to a file its main task changed, proposed there: the user applies or discards it on the main
// task's page. Additive (2026-11-25).
command!(ProposalApply = "runtime.proposal.apply": ProposalArgs => Value);
command!(ProposalDiscard = "runtime.proposal.discard": ProposalArgs => Value);
command!(Btw = "runtime.btw": BtwArgs => BtwEntry);
command!(BtwDrop = "runtime.btw.drop": BtwDropArgs => Ack);
command!(Probe = "runtime.probe": ProbeArgs => ProbeAnswer);
command!(Reveal = "runtime.reveal": RevealArgs => Value);
command!(Unmasked = "runtime.unmasked": UnmaskedArgs => Value, read_only);
// Find in a task (R4-3, ADR-0133): the words in the turns the window sends as stubs, masked as they leave. Additive
// (2026-11-26).
command!(SearchTask = "runtime.searchTask": SearchTaskArgs => SearchTaskOut, read_only);
// a clipped step's whole output (`Activity` `full`), for its "Show all N lines". Additive (2026-11-26).
command!(FullOutput = "runtime.fullOutput": FullOutputArgs => FullOutputText, read_only);
command!(Compact = "runtime.compact": IdArgs => FollowedUp);
command!(
    /// A terminal task's CLI in its terminal (v1 services/tui.js `openTui`): opened on its first prompt the first
    /// time, else resumed (on `prompt`, a follow-up, when given). Its follow-ups go the same way.
    Terminal = "runtime.terminal": TerminalArgs => serde_json::Value
);
command!(Delegate = "runtime.delegate": DelegateArgs => Vec<Delegation>);
command!(Results = "runtime.results": ResultsArgs => Reports, read_only);
command!(Rerun = "runtime.rerun": RerunArgs => FollowedUp);
command!(SignIn = "runtime.signIn": TurnArgs => Ack);
command!(SignInDone = "runtime.signInDone": SignInDoneArgs => Ack);
command!(Overage = "runtime.overage": OverageArgs => Ack);
command!(Note = "runtime.note": NoteArgs => Ack);
command!(Settle = "runtime.settle": SettleArgs => Ack);
command!(Search = "runtime.search": SearchArgs => Vec<SearchHit>, read_only);
command!(Quick = "runtime.quick": QuickArgs => QuickResult);
command!(QuickCancel = "runtime.quickCancel": QuickCancelArgs => QuickCancelled);
command!(ProjectRun = "runtime.projectRun": ProjectRunArgs => Value);
command!(ProjectTest = "runtime.projectTest": ProjectTestArgs => Ack);
command!(ProjectAdd = "runtime.projectAdd": ProjectAddArgs => ProjectAdded);
command!(Discover = "runtime.discover": DiscoverArgs => Vec<FoundRepo>, read_only);
command!(Folders = "runtime.folders": FoldersArgs => Vec<String>, read_only);
command!(Usage = "runtime.usage": UsageArgs => UsageSummary, read_only);
command!(HandoffPreview = "runtime.handoffPreview": HandoffPreviewArgs => HandoffPreviewView, read_only);
command!(
    /// The harnesses failing the same way on several tasks (ADR-0168).
    VendorDown = "runtime.vendorDown": VendorDownArgs => VendorDownView, read_only
);
command!(
    /// Hand every task stuck on a harness that isn't answering to another vendor's (ADR-0168). Only when asked.
    MoveStuck = "runtime.moveStuck": MoveStuckArgs => MovedStuck
);
command!(Sessions = "runtime.sessions": SessionsArgs => Vec<crate::harness::sessions::OutsideSession>, read_only);
command!(PastSessions = "runtime.pastSessions": PastSessionsArgs => Vec<PastSession>, read_only);
command!(AdoptSession = "runtime.adoptSession": AdoptSessionArgs => Created);
command!(RestoreSession = "runtime.restoreSession": RestoreSessionArgs => Value);
command!(TaskSetup = "runtime.setup": IdArgs => Value, read_only);
command!(Agents = "runtime.agents": AgentsArgs => Vec<AgentStatus>, read_only);
command!(DefaultModel = "runtime.defaultModel": DefaultModelArgs => Option<String>, read_only);
command!(Card = "runtime.card": CardArgs => Created);
command!(Fork = "runtime.fork": ForkArgs => Created);
command!(
    /// What going back to before a message would do, and what putting the files back would lose (ADR-0256).
    RewindPreviewOf = "runtime.rewindPreview": RewindPreviewArgs => RewindPreview, read_only
);
command!(
    /// The conversation back to just before one of your messages, in the same task (ADR-0256).
    Rewind = "runtime.rewind": RewindArgs => Rewound
);
command!(
    /// The messages the last `runtime.rewind` took out, back, until the next one is sent (ADR-0256).
    RewindUndo = "runtime.rewindUndo": IdArgs => RewindUndone
);
command!(
    /// Every turn a rewind took out of the task, oldest first (ADR-0256).
    RemovedTurns = "runtime.removedTurns": IdArgs => Vec<crate::model::Turn>, read_only
);
command!(
    /// A whole task as one value, to go to another wisp (ADR-0203).
    Pack = "runtime.pack": PackArgs => TaskPack, read_only
);
command!(
    /// A packed task written here under its own id (ADR-0203).
    Unpack = "runtime.unpack": UnpackArgs => Unpacked
);
command!(
    /// Try it two ways (F-comp-31): one task twice on one harness, one setting changed, as a linked pair.
    Trial = "runtime.trial": TrialArgs => TrialStarted
);
command!(
    /// Keep this (Try it two ways): every run of the trial says which one you kept; the others are archived.
    TrialKeep = "runtime.trial.keep": IdArgs => Ack
);
command!(Import = "runtime.import": ImportArgs => ImportReport);
command!(
    /// The named agent profiles (`agents:` in a formula).
    Profiles = "runtime.profiles": Value => Vec<crate::spec::Profile>, read_only
);
command!(
    /// Adds or replaces a profile.
    ProfileSet = "runtime.profile.set": crate::spec::Profile => crate::spec::Profile
);
command!(ProfileRemove = "runtime.profile.remove": crate::spec::NameArgs => Ack);
command!(ProfileRename = "runtime.profile.rename": crate::spec::RenameArgs => crate::spec::Profile);
command!(
    /// A task's spec: what was asked, from which code, under which formula, from where (ADR-0027).
    SpecOf = "runtime.spec": IdArgs => crate::spec::TaskSpec, read_only
);
command!(
    /// A read-only task from shared turns (`wisp open --import`).
    Adopt = "runtime.adopt": crate::spec::AdoptArgs => Created
);
command!(
    /// Tasks by what made them: agent, crew, workflow, project, since, the profiles they ran with.
    History = "runtime.history": crate::spec::HistoryArgs => Vec<crate::spec::HistoryRow>, read_only
);
command!(
    /// The effective formula a task ran with, by its hash or the task's id (ADR-0029).
    SnapshotOf = "runtime.snapshot": crate::spec::HashArgs => crate::spec::Snapshot, read_only
);
command!(
    /// A large idle task's prompt cache (gone cold: the next reply re-reads it) and Compact now's estimate.
    Cold = "runtime.cold": ColdArgs => ColdOut, read_only
);

/// `wisp_sessions`: an `agent:session` token reads every task's line (the lead's decision); a capped one
/// only its own and its children's.
#[derive(Debug)]
pub struct AgentSessions;
impl Command for AgentSessions {
    const ID: &'static str = "runtime.agent.sessions";
    const READ_ONLY: bool = true;
    const TASK_ARGS: &'static [&'static str] = &["session"];
    const READS_ANY_TASK: bool = true;
    type Args = AgentSessionsArgs;
    fn args_ts() -> Option<String> {
        Some(format!(
            "{}{}",
            <AgentSessionsArgs as ::ts_rs::TS>::docs().unwrap_or_default(),
            <AgentSessionsArgs as ::ts_rs::TS>::inline(&::ts_rs::Config::default())
        ))
    }
    type Out = AgentText;
}

/// `wisp_watch` (F-page-32): the page an agent keeps beside its own task while it works. Additive (2026-11-12).
#[derive(Debug)]
pub struct AgentWatch;
impl Command for AgentWatch {
    const ID: &'static str = "runtime.agent.watch";
    const TASK_ARGS: &'static [&'static str] = &["session"];
    type Args = AgentWatchArgs;
    fn args_ts() -> Option<String> {
        Some(format!(
            "{}{}",
            <AgentWatchArgs as ::ts_rs::TS>::docs().unwrap_or_default(),
            <AgentWatchArgs as ::ts_rs::TS>::inline(&::ts_rs::Config::default())
        ))
    }
    type Out = AgentText;
}

/// `wisp_tag`: the agent names its own task's topics (what the user finds it by, ⌘K and #tag). Additive (2026-11-13).
#[derive(Debug)]
pub struct AgentTag;
impl Command for AgentTag {
    const ID: &'static str = "runtime.agent.tag";
    const TASK_ARGS: &'static [&'static str] = &["session"];
    type Args = AgentTagArgs;
    fn args_ts() -> Option<String> {
        Some(format!(
            "{}{}",
            <AgentTagArgs as ::ts_rs::TS>::docs().unwrap_or_default(),
            <AgentTagArgs as ::ts_rs::TS>::inline(&::ts_rs::Config::default())
        ))
    }
    type Out = AgentText;
}

/// `wisp_blocks`: the fields of the answer blocks the agent's instructions only name. Additive (2026-11-13).
#[derive(Debug)]
pub struct AgentBlocks;
impl Command for AgentBlocks {
    const ID: &'static str = "runtime.agent.blocks";
    const READ_ONLY: bool = true;
    const TASK_ARGS: &'static [&'static str] = &["session"];
    type Args = AgentBlocksArgs;
    fn args_ts() -> Option<String> {
        Some(format!(
            "{}{}",
            <AgentBlocksArgs as ::ts_rs::TS>::docs().unwrap_or_default(),
            <AgentBlocksArgs as ::ts_rs::TS>::inline(&::ts_rs::Config::default())
        ))
    }
    type Out = AgentText;
}

/// `wisp_stats`: tool calls, turns, cost and success across the user's tasks; a capped agent's stay in its
/// task's project. Additive (2026-11-13).
#[derive(Debug)]
pub struct AgentStats;
impl Command for AgentStats {
    const ID: &'static str = "runtime.agent.stats";
    const READ_ONLY: bool = true;
    const TASK_ARGS: &'static [&'static str] = &["session"];
    type Args = AgentStatsArgs;
    fn args_ts() -> Option<String> {
        Some(format!(
            "{}{}",
            <AgentStatsArgs as ::ts_rs::TS>::docs().unwrap_or_default(),
            <AgentStatsArgs as ::ts_rs::TS>::inline(&::ts_rs::Config::default())
        ))
    }
    type Out = AgentText;
}

/// `wisp_available`: the harnesses, machines, projects, saved teams and crew an agent can pick from. Additive (2026-11-13).
#[derive(Debug)]
pub struct AgentAvailable;
impl Command for AgentAvailable {
    const ID: &'static str = "runtime.agent.available";
    const READ_ONLY: bool = true;
    const TASK_ARGS: &'static [&'static str] = &["session"];
    type Args = AgentAvailableArgs;
    fn args_ts() -> Option<String> {
        Some(format!(
            "{}{}",
            <AgentAvailableArgs as ::ts_rs::TS>::docs().unwrap_or_default(),
            <AgentAvailableArgs as ::ts_rs::TS>::inline(&::ts_rs::Config::default())
        ))
    }
    type Out = AgentText;
}

/// `wisp_task`: act on another task as the user would from its card (`task` names it; the guards are wisp.runtime's,
/// so it is not one of the task args the kernel scopes to the caller's own tree). Additive (2026-11-13).
#[derive(Debug)]
pub struct AgentTask;
impl Command for AgentTask {
    const ID: &'static str = "runtime.agent.task";
    const TASK_ARGS: &'static [&'static str] = &["session"];
    type Args = AgentTaskArgs;
    fn args_ts() -> Option<String> {
        Some(format!(
            "{}{}",
            <AgentTaskArgs as ::ts_rs::TS>::docs().unwrap_or_default(),
            <AgentTaskArgs as ::ts_rs::TS>::inline(&::ts_rs::Config::default())
        ))
    }
    type Out = AgentText;
}

/// `wisp_message` (ADR-0184): an agent leaves a message for another task of this wisp, queued there as a follow-up the
/// user sees, marked as from this task. `task` names the other task: the guards (the switch, the limits) are
/// wisp.runtime's, so it is not one of the task args the kernel scopes to the caller's own tree. Additive (2026-12-06).
#[derive(Debug)]
pub struct AgentMessage;
impl Command for AgentMessage {
    const ID: &'static str = "runtime.agent.message";
    const TASK_ARGS: &'static [&'static str] = &["session"];
    type Args = AgentMessageArgs;
    fn args_ts() -> Option<String> {
        Some(format!(
            "{}{}",
            <AgentMessageArgs as ::ts_rs::TS>::docs().unwrap_or_default(),
            <AgentMessageArgs as ::ts_rs::TS>::inline(&::ts_rs::Config::default())
        ))
    }
    type Out = AgentText;
}

/// `wisp_session`: one task in words, readable like `AgentSessions`.
#[derive(Debug)]
pub struct AgentSession;
impl Command for AgentSession {
    const ID: &'static str = "runtime.agent.session";
    const READ_ONLY: bool = true;
    const TASK_ARGS: &'static [&'static str] = &["session", "of"];
    const READS_ANY_TASK: bool = true;
    type Args = AgentSessionArgs;
    fn args_ts() -> Option<String> {
        Some(format!(
            "{}{}",
            <AgentSessionArgs as ::ts_rs::TS>::docs().unwrap_or_default(),
            <AgentSessionArgs as ::ts_rs::TS>::inline(&::ts_rs::Config::default())
        ))
    }
    type Out = AgentText;
}
