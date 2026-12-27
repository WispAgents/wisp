//! A call as it goes: one task of its own that hears everything (the ear, the agent, the helpers, the client), asks the
//! floor (`wisp_call_core::floor`) what to do, and does it. Nothing here waits on the agent or a helper: what takes time
//! runs beside it, so the user is always heard.

use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use base64::Engine as _;
use serde_json::Value;
use tokio::sync::{mpsc, oneshot};
use tokio::time::Instant;
use wisp_call_api::{Down, Given, Helper, HelperState, Question, State};
use wisp_call_core::floor::{self, Act, Event, Floor};
use wisp_call_core::{prompt, say::Splitter, screen};
use wisp_crew_api::{Member, commands as crew};
use wisp_kernel::http::sse_frame;
use wisp_kernel::{Call, Caller, Ctx, Result, WireError};
use wisp_runtime_api::commands as rt;
use wisp_runtime_api::model::{Attachment, SessionState, TurnStatus};
use wisp_runtime_api::{SessionId, TurnId};
use wisp_stuff_api::Upload;
use wisp_voice_api::{Heard, SPOKEN_RATE, VoiceService};

/// With nobody on its stream for this long, the call is over: a closed app, a lost network that didn't come back.
const ALONE: Duration = Duration::from_secs(20);
/// Said when the agent's answer failed: a call that goes silent can't be told from one that hears nothing.
const TROUBLE: &str = "Sorry, I ran into a problem. The details are on your screen.";
/// Files put on the call with no word about them are told after this much quiet: the words mostly come as they land.
const UNSAID: Duration = Duration::from_secs(3);
/// The most of a helper's report the agent on the call reads: the rest is in the helper's own thread.
const REPORT: usize = 2_000;
/// The most of a call its task's own agent reads.
const SAID: usize = 6_000;

/// How a turn of the call's agent or of a helper ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TurnEnd {
    Done,
    /// somebody pressed Stop
    Stopped,
    Failed(String),
}

/// What reaches a call from outside.
pub enum In {
    /// files that went with words the agent never got
    Untold(Vec<String>),
    /// the agent's words as it writes them
    Prose {
        turn: String,
        more: String,
        end: bool,
    },
    /// a turn of the call's agent or of a helper is over
    Ended {
        session: String,
        turn: String,
        end: TurnEnd,
    },
    Started {
        session: String,
        turn: String,
    },
    /// a turn waits for the user before it starts (their usage limit, a repo's own programs): `kind` as its card has it
    Held {
        session: String,
        kind: String,
    },
    /// something about a helper's task changed: it may ask the user something now, or be answered
    Changed {
        session: String,
    },
    /// what a helper asks now
    Asks {
        session: String,
        ask: Option<Question>,
    },
    HandOff(HandOff),
    /// the voice from the next sentence on
    Voice(String),
    /// files the user put on the call
    Give(Vec<Upload>),
    /// blocks for the call's screen
    Screen(Vec<Value>),
    /// the user pressed a choice on the screen, by its label
    Pick(String),
    /// a helper's report, read
    Report {
        name: String,
        text: String,
    },
    /// the whole of an answer that didn't stream, read once it was over
    Whole {
        turn: String,
        text: String,
    },
    /// a crew member's job began: the task it is, in place of the id it was handed off by
    Began {
        was: String,
        id: String,
    },
    /// a job that isn't followed from here: it waits its turn, or runs on another computer
    Apart {
        id: String,
        why: String,
    },
    /// a job didn't reach its helper
    NotHanded {
        id: String,
        why: String,
    },
    Played(u32),
    Mute(bool),
    Hold(bool),
    /// a client opens the stream
    Attach {
        out: mpsc::Sender<Vec<u8>>,
        /// the last sentence the app has played
        played: Option<u32>,
    },
    End(String),
}

pub struct HandOff {
    pub to: String,
    /// one of the user's tasks, when that's who it's for
    pub task: Option<Theirs>,
    pub job: String,
    /// what the user put on the call that goes with it, by name
    pub files: Vec<String>,
    pub reply: oneshot::Sender<std::result::Result<String, String>>,
}

/// A task of the user's that the call didn't start.
pub struct Theirs {
    pub id: String,
    pub title: String,
    pub state: SessionState,
}

/// An answer on its way: its turn, once it has words, what's written of it, and what it put on the screen.
#[derive(Default)]
pub struct Giving {
    turn: String,
    pub words: String,
    pub shown: Vec<Value>,
}

/// The calls going on, by their agent's task; and whose helper each helper is.
#[derive(Default)]
pub struct Calls {
    on: Mutex<HashMap<String, mpsc::UnboundedSender<In>>>,
    /// each helper's calls: a crew member's job is on the call of everyone who rang them
    helpers: Mutex<HashMap<String, HashSet<String>>>,
    /// each call's agent's task, by its line: what the one who called was given, and nobody else
    lines: Mutex<HashMap<String, String>>,
    /// the lines on hold
    held: Mutex<HashSet<String>>,
    /// the answer each call's agent is giving, as far as it goes
    giving: Mutex<HashMap<String, Giving>>,
    /// the tasks whose agent is reading what was said on a call about them
    reads: Mutex<HashSet<String>>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Calls {
    /// Tells the call whose agent is `session`; false when there is none. `what` is only made for a call: this is asked
    /// for every batch of every task's words.
    pub fn tell(&self, session: &str, what: impl FnOnce() -> In) -> bool {
        let tx = lock(&self.on).get(session).cloned();
        tx.is_some_and(|tx| tx.send(what()).is_ok())
    }

    /// Tells every call `session` is on, as its agent or a helper.
    pub fn news(&self, session: &str, what: impl Fn() -> In) {
        let on = lock(&self.on);
        if on.is_empty() {
            return;
        }
        let of = lock(&self.helpers).get(session).cloned().unwrap_or_default();
        for tx in of.iter().map(String::as_str).chain([session]).filter_map(|c| on.get(c)) {
            let _ = tx.send(what());
        }
    }

    /// The agent of `session`'s call writes on.
    pub fn writes(&self, session: &str, turn: &str, more: &str, end: bool) {
        if self.tell(session, || In::Prose { turn: turn.to_owned(), more: more.to_owned(), end }) {
            let mut all = lock(&self.giving);
            let g = all.entry(session.to_owned()).or_default();
            // the one before was talked over: it was never kept, and is no part of this one
            if !g.turn.is_empty() && g.turn != turn {
                *g = Giving::default();
            }
            turn.clone_into(&mut g.turn);
            g.words.push_str(more);
            if end {
                g.words.push('\n');
            }
        }
    }

    /// The answer it gave in `turn`, once.
    pub fn gave(&self, session: &str, turn: &str) -> Giving {
        lock(&self.giving).remove(session).filter(|g| g.turn.is_empty() || g.turn == turn).unwrap_or_default()
    }

    /// Puts blocks on the screen of `session`'s call; false when it's on none.
    pub fn put(&self, session: &str, blocks: Vec<Value>) -> bool {
        let kept: Vec<Value> = blocks.iter().flat_map(screen::kept).collect();
        let there = self.tell(session, || In::Screen(blocks));
        if there {
            lock(&self.giving).entry(session.to_owned()).or_default().shown.extend(kept);
        }
        there
    }

    pub fn tells(&self, task: &str) {
        lock(&self.reads).insert(task.to_owned());
    }

    /// Whether the turn that ended had read it: once is enough.
    pub fn told(&self, task: &str) -> bool {
        lock(&self.reads).remove(task)
    }

    pub fn helper(&self, id: &str, call: &str) {
        lock(&self.helpers).entry(id.to_owned()).or_default().insert(call.to_owned());
    }

    /// Tells the call on `line`; false when there is none.
    pub fn on_line(&self, line: &str, what: impl FnOnce() -> In) -> bool {
        self.of(line).is_some_and(|id| self.tell(&id, what))
    }

    /// The task of the agent on `line`.
    pub fn of(&self, line: &str) -> Option<String> {
        lock(&self.lines).get(line).cloned()
    }

    /// Puts the call on `line` on hold, or takes it up; false when there is none.
    pub fn hold(&self, line: &str, on: bool) -> bool {
        let there = self.on_line(line, || In::Hold(on));
        let mut held = lock(&self.held);
        if there && on {
            held.insert(line.to_owned());
        } else {
            held.remove(line);
        }
        there
    }

    /// Whether what `line`'s microphone hears is for its agent: sound still on its way when it's put on hold isn't.
    pub fn hears(&self, line: &str) -> bool {
        !lock(&self.held).contains(line)
    }

    fn goes_on(&self, call: &str) -> bool {
        lock(&self.on).contains_key(call)
    }

    pub fn over(&self, call: &str) {
        lock(&self.lines).retain(|line, c| {
            let other = c != call;
            if !other {
                lock(&self.held).remove(line);
            }
            other
        });
        lock(&self.on).remove(call);
        lock(&self.giving).remove(call);
        lock(&self.helpers).retain(|_, c| {
            c.remove(call);
            !c.is_empty()
        });
    }

    pub fn open(&self, id: &str, line: &str) -> mpsc::UnboundedReceiver<In> {
        let (tx, rx) = mpsc::unbounded_channel();
        lock(&self.lines).insert(line.to_owned(), id.to_owned());
        lock(&self.on).insert(id.to_owned(), tx);
        rx
    }
}

/// The crew member on the call.
pub struct Who {
    pub member: Member,
    /// their jobs under way: the task, and its title
    pub at_work: Vec<(String, String)>,
}

/// What starts a call.
pub struct Setup {
    pub id: String,
    /// the task it's about, and whether it's at work
    pub main: Option<(String, bool)>,
    /// what a new helper runs on: the task's own harness, model and folder
    pub helper: rt::StartArgs,
    /// the crew member who was called: each job is one of theirs
    pub who: Option<Who>,
    /// the voice it speaks with, one of `wisp_call_api::VOICES`
    pub voice: String,
    /// from New task: what the first job's task starts with
    pub agent: Option<String>,
    pub cwd: Option<String>,
    pub start: rt::StartArgs,
    /// what its own task's agent has once the call is over: the crew member's picks, else New task's
    pub after: rt::PutToWorkArgs,
    /// the user who called: what starts a task of theirs speaks for them. The request that started the call is long over
    /// by then (and what ran under it cancelled), so each thing done for them is a call of its own ([`by`])
    pub user: Caller,
}

/// A fresh call of `caller`'s, with their rights.
fn by(caller: &Caller) -> Call {
    Call::new_root(caller.clone())
}

/// What goes to the helpers, one at a time and in order.
enum Ask {
    /// a job: a new helper, under the task that has the call
    New(Box<rt::StartArgs>),
    /// a job of the crew member's; `id`: what it's known by until it begins
    Job {
        id: String,
        member: String,
        job: String,
        files: Vec<Attachment>,
    },
    /// the call is over: task `lead` waits for these from here on (id and name). Last, so each has its task by then
    Over {
        lead: String,
        jobs: Vec<(String, String)>,
    },
    More {
        id: String,
        name: String,
        text: String,
        files: Vec<Attachment>,
        wait: bool,
    },
}

struct Helping {
    id: String,
    name: String,
    state: HelperState,
    /// what it asks the user now
    ask: Option<Question>,
    /// a job given out on this call, whose outcome its agent hasn't been told
    due: bool,
    /// it did something for this call: the task you call about is no news until then
    worked: bool,
    look: Look,
    /// a task that was there before the call: what it's told waits behind what it's doing
    theirs: bool,
}

/// Whether its task is being read for what it asks.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
enum Look {
    #[default]
    No,
    On,
    /// it changed meanwhile
    Again,
}

/// A message for the call's own agent: its turn, the text, the files.
type Words = (String, String, Vec<Attachment>);

#[allow(clippy::struct_excessive_bools)] // separate facts about the call, never a state together
struct Line {
    ctx: Ctx,
    calls: Arc<Calls>,
    voice: Arc<dyn VoiceService>,
    set: Setup,
    floor: Floor,
    from: Instant,
    /// the stream, and since when nobody is on it
    out: Option<mpsc::UnboundedSender<Vec<u8>>>,
    alone: Instant,
    beat: Instant,
    /// the answer asked for last: the runtime's turn, the floor's, and whether it answers the user
    asked: (String, u64, bool),
    /// who was given a job in it: once each, a second is the agent talking to itself
    handed: Vec<String>,
    /// the helpers' turns whose end was told
    ended: HashSet<String>,
    /// the agent's task was made
    made: bool,
    splitter: Splitter,
    /// the answer had words as it was written (a harness that doesn't stream has them only at its end)
    streamed: bool,
    n: u32,
    to_say: VecDeque<(u32, String)>,
    saying: Option<(u32, mpsc::Receiver<Vec<u8>>)>,
    /// the sentences the floor thinks are being played, by number
    unplayed: VecDeque<(u32, String)>,
    helpers: Vec<Helping>,
    /// what the call's own agent asks the user, doing a short job itself (ADR-0277)
    own: (Look, Option<Question>),
    /// it does short jobs itself
    works: bool,
    /// what's on the call's screen, and the answer that put it there
    screen: (String, Vec<Value>),
    /// what the user put on the call, and those its agent hasn't been told of
    files: Vec<Attachment>,
    fresh: Vec<Attachment>,
    /// they were told and it failed: they wait for words, never told by themselves over and over
    waits: bool,
    /// since when nobody said anything and no file came
    still: Instant,
    /// a call from New task is named after the first thing you say
    named: bool,
    /// the task it's a part of; none: it's a task of its own
    of: Option<String>,
    /// what was said, for that task's own agent
    log: Vec<String>,
    /// it was picked up
    on: bool,
    /// jobs not handed off yet, each with the floor's turn it came in
    waiting: Vec<(u64, HandOff)>,
    /// the turn its agent is on, as the runtime says: a job from one before it is of an answer they cut off
    live: String,
    state: Option<State>,
    ask: mpsc::UnboundedSender<Ask>,
    /// words for the call's own agent, by the turn they start, with the files that go with them. Never behind the helpers' jobs: one that waits for its
    /// folder would keep the agent from answering
    talk: mpsc::UnboundedSender<Words>,
    /// held while words go to the agent
    going: Arc<tokio::sync::Mutex<()>>,
    me: mpsc::UnboundedSender<In>,
}

/// Runs the call to its end.
pub async fn run(ctx: Ctx, calls: Arc<Calls>, voice: Arc<dyn VoiceService>, set: Setup, mut rx: mpsc::UnboundedReceiver<In>) {
    let id = set.id.clone();
    let began = Instant::now();
    let Some(me) = lock(&calls.on).get(&id).cloned() else { return };
    let (ask, asks) = mpsc::unbounded_channel();
    ctx.spawn(to_helpers(ctx.clone(), calls.clone(), set.user.clone(), id.clone(), asks, me.clone()));
    let (talk, talks) = mpsc::unbounded_channel();
    let going = Arc::new(tokio::sync::Mutex::new(()));
    ctx.spawn(to_agent(ctx.clone(), calls.clone(), set.user.clone(), id.clone(), talks, going.clone(), me.clone()));
    let mut l = Line {
        ctx: ctx.clone(),
        calls: calls.clone(),
        voice: voice.clone(),
        floor: Floor::default(),
        from: began,
        out: None,
        alone: began,
        beat: began,
        asked: (String::new(), 0, true),
        handed: Vec::new(),
        ended: HashSet::new(),
        made: false,
        splitter: Splitter::default(),
        streamed: false,
        n: 0,
        to_say: VecDeque::new(),
        saying: None,
        unplayed: VecDeque::new(),
        helpers: Vec::new(),
        own: (Look::No, None),
        works: set.start.works,
        screen: (String::new(), Vec::new()),
        files: Vec::new(),
        fresh: Vec::new(),
        waits: false,
        still: began,
        of: set.main.as_ref().map(|m| m.0.clone()),
        log: Vec::new(),
        named: set.main.is_some() || set.who.is_some(),
        on: false,
        waiting: Vec::new(),
        live: String::new(),
        state: None,
        ask,
        talk,
        going,
        me,
        set,
    };
    let why = match l.pick_up(&mut rx).await {
        Ok(mut ear) => l.go(&mut rx, &mut ear).await,
        Err(e) => e.message,
    };
    l.hang_up(&why, began.elapsed()).await;
}

/// The words for the call's agent, one message after another. Each interrupts the answer before it in place, so its
/// harness's process stays up. None goes once the call is over: it would start the agent again, with nobody there.
async fn to_agent(
    ctx: Ctx,
    calls: Arc<Calls>,
    user: Caller,
    id: String,
    mut talks: mpsc::UnboundedReceiver<Words>,
    going: Arc<tokio::sync::Mutex<()>>,
    me: mpsc::UnboundedSender<In>,
) {
    while let Some((turn, text, attachments)) = talks.recv().await {
        let _one = going.lock().await;
        if !calls.goes_on(&id) {
            return;
        }
        let with: Vec<String> = attachments.iter().map(|f| f.id.clone()).collect();
        let args = rt::FollowUpArgs {
            id: SessionId(id.clone()),
            text,
            attachments,
            turn_id: Some(TurnId(turn.clone())),
            queue: Some(false),
            ..rt::FollowUpArgs::default()
        };
        if let Err(e) = ctx.run::<rt::FollowUp>(&by(&user), args).await {
            let _ = me.send(In::Untold(with));
            let _ = me.send(In::Ended { session: id.clone(), turn, end: TurnEnd::Failed(e.message) });
        }
    }
}

/// The jobs, sent one after another. They go on after the call: the agent said they would.
async fn to_helpers(
    ctx: Ctx,
    calls: Arc<Calls>,
    user: Caller,
    on: String,
    mut asks: mpsc::UnboundedReceiver<Ask>,
    me: mpsc::UnboundedSender<In>,
) {
    // what became of a crew member's jobs, by the id they were handed off by: their task, or none to follow
    let mut became: HashMap<String, Option<String>> = HashMap::new();
    // and the jobs that never started
    let mut failed: HashMap<String, String> = HashMap::new();
    while let Some(ask) = asks.recv().await {
        match ask {
            Ask::New(args) => {
                let new = args.id.clone().unwrap_or_else(|| SessionId(String::new())).0;
                // under the user's own call a task with a parent is a side discussion: a helper is wisp's to start
                if let Err(e) = ctx.run::<rt::Create>(&ctx.root_call(), *args).await {
                    failed.insert(new.clone(), e.message.clone());
                    let _ = me.send(In::NotHanded { id: new, why: e.message });
                }
            }
            Ask::Job { id, member, job, files } => {
                let attachments = files.iter().filter_map(|f| serde_json::to_value(f).ok()).collect();
                let args = crew::AssignArgs { id: member, prompt: job, attachments, ..crew::AssignArgs::default() };
                let _ = me.send(match ctx.run::<crew::Assign>(&by(&user), args).await {
                    Err(e) => {
                        failed.insert(id.clone(), e.message.clone());
                        In::NotHanded { id, why: e.message }
                    }
                    Ok(s) => match began(&s) {
                        Ok(task) => {
                            became.insert(id.clone(), Some(task.clone()));
                            // known before what happens to it is heard; one already over by now is asked about
                            calls.helper(&task, &on);
                            // it's the member's own task, so the call's shows it by this
                            keep(&ctx, SessionId(task.clone()), serde_json::json!({ "from": on })).await;
                            ctx.spawn(over_already(ctx.clone(), task.clone(), me.clone()));
                            In::Began { was: id, id: task }
                        }
                        Err(why) => {
                            became.insert(id.clone(), None);
                            In::Apart { id, why }
                        }
                    },
                });
            }
            Ask::More { id, name, text, files, wait } => {
                // said before its job had a task: the words go to that one, or their loss is told
                let id = match became.get(&id) {
                    Some(Some(task)) => task.clone(),
                    Some(None) => {
                        let text = format!("What you added didn't reach this job, which isn't followed from the call. It was: {text}");
                        let _ = me.send(In::Report { name, text });
                        continue;
                    }
                    None => id,
                };
                // from an agent, so it's never taken for the user's answer to what the helper asks them
                let args = rt::FollowUpArgs {
                    id: SessionId(id.clone()),
                    text,
                    attachments: files,
                    queue: Some(wait),
                    by: Some("agent".to_owned()),
                    ..rt::FollowUpArgs::default()
                };
                if let Err(e) = ctx.run::<rt::FollowUp>(&by(&user), args).await {
                    let _ = me.send(In::NotHanded { id, why: e.message });
                }
            }
            Ask::Over { lead, jobs } => {
                let mut wait = Vec::new();
                for (id, name) in jobs {
                    let error = failed.remove(&id);
                    // one that isn't followed from here (it waits its turn, or is on another computer) tells them itself
                    let Some(id) = became.get(&id).cloned().unwrap_or(Some(id)) else { continue };
                    wait.push(rt::WaitedJob { id: SessionId(id), name, error });
                }
                let a = rt::WaitForArgs { id: SessionId(lead.clone()), jobs: wait };
                if let Err(e) = ctx.run::<rt::WaitFor>(&ctx.root_call(), a).await {
                    tracing::warn!(task = %lead, "call: its jobs report to nobody: {}", e.message);
                }
            }
        }
    }
}

/// The task a crew member's job is, or why it isn't one to follow from here.
fn began(s: &crew::Started) -> std::result::Result<String, String> {
    let on_page = "how it went will be on your page.";
    if let Some(why) = &s.why {
        let why = why.trim_end_matches('.');
        return Err(format!("It couldn't start now: {why}. It waits first in line and is tried again; {on_page}"));
    }
    match s.session.as_ref().and_then(|s| s.get("id")).and_then(serde_json::Value::as_str).unwrap_or_default() {
        "" => Err(format!("It waits its turn: you have as many jobs under way as you may. It starts by itself; {on_page}")),
        away if away.contains('|') => Err(format!("It's under way on another computer. You won't hear of it on this call: {on_page}")),
        id => Ok(id.to_owned()),
    }
}

/// A job may be over before the call heard of its task: then its end is told now. Told twice, it's heard once.
async fn over_already(ctx: Ctx, id: String, me: mpsc::UnboundedSender<In>) {
    let now = ctx.run::<rt::Get>(&ctx.root_call(), rt::IdArgs { id: SessionId(id.clone()) }).await;
    // one that asks has ended its turn, and isn't over
    if now.is_ok_and(|s| matches!(s.state, SessionState::Running | SessionState::Waiting)) {
        return;
    }
    let args = rt::TurnsArgs { id: SessionId(id.clone()), before: None, limit: Some(1), masked: None };
    let turns = ctx.run::<rt::Turns>(&ctx.root_call(), args).await.unwrap_or_default();
    let Some(t) = turns.last() else { return };
    let end = match t.status {
        TurnStatus::Error => TurnEnd::Failed("it stopped with an error".to_owned()),
        TurnStatus::Stopped => TurnEnd::Stopped,
        TurnStatus::Done => TurnEnd::Done,
        _ => return,
    };
    let _ = me.send(In::Ended { session: id, turn: t.id.0.clone(), end });
}

/// The stream's own queue: sound is made faster than it's played, so it waits here rather than being dropped.
async fn forward(mut from: mpsc::UnboundedReceiver<Vec<u8>>, to: mpsc::Sender<Vec<u8>>) {
    while let Some(b) = from.recv().await {
        if to.send(b).await.is_err() {
            return;
        }
    }
}

/// What a turn said: its prose, else the text of its blocks.
async fn text_of(ctx: &Ctx, id: &str, turn: &str) -> String {
    let args = rt::TurnsArgs { id: SessionId(id.to_owned()), before: None, limit: Some(3), masked: None };
    let turns = ctx.run::<rt::Turns>(&ctx.root_call(), args).await.unwrap_or_default();
    let Some(t) = turns.iter().find(|t| t.id.0 == turn) else { return String::new() };
    let prose = t.text.clone().filter(|x| !x.trim().is_empty());
    prose.unwrap_or_else(|| {
        let v = serde_json::to_value(&t.presentation).unwrap_or_default();
        let blocks = v.get("blocks").and_then(serde_json::Value::as_array).cloned().unwrap_or_default();
        blocks.iter().filter_map(|b| b.get("text").and_then(serde_json::Value::as_str)).collect::<Vec<_>>().join("\n")
    })
}

fn clip(text: &str, most: usize) -> String {
    let t = text.trim();
    if t.chars().count() <= most { t.to_owned() } else { t.chars().take(most).chain("… (the rest is in its thread)".chars()).collect() }
}

/// What a helper goes by.
fn clip_name(n: &str) -> String {
    n.trim().chars().filter(|c| !c.is_control()).take(40).collect()
}

/// A helper's state, in words for the call's agent.
fn at(state: HelperState) -> &'static str {
    match state {
        HelperState::Working => "at work",
        HelperState::Needs => "waits on the user, who answers on their screen",
        HelperState::Done => "done",
        HelperState::Stopped => "stopped before it finished",
        HelperState::Failed => "failed",
    }
}

/// The task's own agent, as the call names it.
const MAIN: &str = "the task";

impl Line {
    fn now(&self) -> u64 {
        u64::try_from(self.from.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    /// Sends one event to whoever is on the stream.
    fn down(&mut self, d: &Down) {
        self.send(sse_frame(None, &serde_json::to_string(d).unwrap_or_default()));
    }

    fn send(&mut self, frame: Vec<u8>) {
        if self.out.as_ref().is_some_and(|o| o.send(frame).is_err()) {
            self.out = None;
            self.alone = Instant::now();
        }
    }

    fn attach(&mut self, to: mpsc::Sender<Vec<u8>>) {
        let (tx, rx) = mpsc::unbounded_channel();
        self.ctx.spawn(forward(rx, to));
        self.out = Some(tx);
    }

    /// The call's task is there at once, and its agent starts while the voice loads: the call listens once both can.
    async fn pick_up(&mut self, rx: &mut mpsc::UnboundedReceiver<In>) -> Result<mpsc::Receiver<Heard>> {
        let first = self.begin().await?;
        let (tx, mut progress) = mpsc::channel(64);
        let prepare = self.voice.prepare(tx);
        tokio::pin!(prepare);
        let mut early = Vec::new();
        loop {
            tokio::select! {
                r = &mut prepare => { r?; break }
                Some(p) = progress.recv() => self.down(&Down::Loading { progress: p }),
                i = rx.recv() => match i {
                    Some(In::Attach { out, .. }) => { self.attach(out); self.down(&Down::Loading { progress: 0.0 }); }
                    Some(In::End(why)) => return Err(WireError::unavailable(why)),
                    Some(i) => early.push(i),
                    None => return Err(WireError::unavailable("the call was dropped")),
                },
            }
        }
        let ear = self.voice.open(self.set.id.clone()).await?;
        self.warm();
        self.floor.ring();
        self.asked = (first, self.floor.turn(), true);
        self.on = true;
        self.down(&Down::Ready { rate: SPOKEN_RATE });
        for i in early {
            self.take(i);
        }
        // the task, or a job of theirs, may have been waiting for you before you called
        for id in self.helpers.iter().map(|h| h.id.clone()).collect::<Vec<_>>() {
            self.look(&id);
        }
        Ok(ear)
    }

    /// Makes the call's task. Its first turn: the agent picks up.
    async fn begin(&mut self) -> Result<String> {
        let mut start = std::mem::take(&mut self.set.start);
        start.prompt = self.hello();
        start.id = Some(SessionId(self.set.id.clone()));
        if let Some((id, working)) = self.set.main.clone() {
            self.calls.helper(&id, &self.set.id);
            let state = if working { HelperState::Working } else { HelperState::Done };
            self.helpers.push(Helping {
                id,
                name: MAIN.to_owned(),
                state,
                ask: None,
                due: false,
                worked: working,
                look: Look::No,
                theirs: false,
            });
        }
        let made = self.ctx.run::<rt::Create>(&by(&self.set.user), start).await?;
        self.made = true;
        // called from no project, wisp made the agent a folder: "here" is that one for its helpers too
        if self.set.main.is_none() && self.set.cwd.as_deref().is_none_or(str::is_empty) {
            let id = SessionId(self.set.id.clone());
            let cwd = self.ctx.run::<rt::Get>(&by(&self.set.user), rt::IdArgs { id }).await?.cwd;
            self.set.cwd = Some(cwd.clone());
            self.set.helper.cwd = Some(cwd);
        }
        Ok(made.turn_id.map(|t| t.0).unwrap_or_default())
    }

    /// What the agent picks up on. A crew member's jobs under way are helpers from the start.
    fn hello(&mut self) -> String {
        let Some(w) = &self.set.who else { return prompt::hello(self.set.main.is_some()).to_owned() };
        let mut at_work: Vec<String> = Vec::new();
        for (id, title) in &w.at_work {
            // each by a name of its own: it's how the agent says which one
            let mut name = clip_name(title);
            if at_work.contains(&name) {
                name = format!("{name} {}", at_work.len() + 1);
            }
            self.calls.helper(id, &self.set.id);
            // read as you rang; the voice may have taken a while since
            self.ctx.spawn(over_already(self.ctx.clone(), id.clone(), self.me.clone()));
            at_work.push(name.clone());
            self.helpers.push(Helping {
                id: id.clone(),
                name,
                state: HelperState::Working,
                ask: None,
                due: false,
                worked: true,
                look: Look::No,
                theirs: false,
            });
        }
        let m = &w.member;
        let notebook = clip(&m.notebook, REPORT);
        prompt::hello_member(&prompt::Member { name: &m.name, role: &m.role, brief: &m.brief, notebook: &notebook, at_work: &at_work })
    }

    /// A voice other than the usual one loads with its first sentence: while the agent starts, not on its first words.
    fn warm(&self) {
        let mut rx = self.voice.speak("Hi.".to_owned(), &self.set.voice);
        self.ctx.spawn(async move { while rx.recv().await.is_some() {} });
    }

    /// The call, until something ends it: why.
    async fn go(&mut self, rx: &mut mpsc::UnboundedReceiver<In>, ear: &mut mpsc::Receiver<Heard>) -> String {
        let mut tick = tokio::time::interval(Duration::from_millis(50));
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        self.helpers_changed();
        loop {
            self.speak_next();
            self.show_state();
            let piece = async {
                match &mut self.saying {
                    Some((n, rx)) => (*n, rx.recv().await),
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                h = ear.recv() => match h {
                    Some(Heard::Gone(why)) => return why,
                    None => return "The voice engine stopped".to_owned(),
                    Some(h) => self.heard(h),
                },
                (n, pcm) = piece => self.sound(n, pcm),
                i = rx.recv() => match i {
                    Some(In::End(why)) => return why,
                    None => return "the call was dropped".to_owned(),
                    Some(i) => self.take(i),
                },
                _ = tick.tick() => {
                    let acts = self.floor.tick(self.now());
                    self.act(acts);
                    self.decide();
                    self.unsaid();
                    // said even when nothing happens: it's how a client that left is noticed
                    if self.beat.elapsed() > Duration::from_secs(5) {
                        self.beat = Instant::now();
                        self.send(b": here\n\n".to_vec());
                    }
                    if self.out.is_none() && self.alone.elapsed() > ALONE {
                        return "The connection was lost".to_owned();
                    }
                }
            }
        }
    }

    fn heard(&mut self, h: Heard) {
        let e = match h {
            Heard::Voice(on) => Event::Voice(on),
            Heard::Words(w) => {
                self.down(&Down::Words { text: w.clone(), sent: false });
                Event::Words(w)
            }
            Heard::Judged(p) => Event::Judged(p),
            Heard::Gone(_) => return,
        };
        self.on(e);
    }

    fn on(&mut self, e: Event) {
        let acts = self.floor.on(self.now(), e);
        self.act(acts);
    }

    /// A choice on the screen was pressed: words of theirs. One that's gone from it is nothing.
    fn pressed(&mut self, option: &str) {
        if let Some(p) = screen::picked(&self.screen.1, option) {
            self.on(Event::Pressed(p));
        }
    }

    /// A helper's job never started: said, as its news.
    fn not_handed(&mut self, id: &str, why: &str) {
        self.helper_state(id, HelperState::Failed);
        if let Some(h) = self.helpers.iter().find(|h| h.id == id) {
            let news = prompt::helper(&h.name, &format!("The job couldn't start: {why}"));
            self.on(Event::News(news));
        }
    }

    fn take(&mut self, i: In) {
        match i {
            In::Prose { turn, more, end } => self.wrote(&turn, &more, end),
            In::Voice(v) => self.set.voice = v,
            In::Started { session, turn } if session == self.set.id => self.live = turn,
            In::Started { session, .. } => self.helper_state(&session, HelperState::Working),
            // whichever turn it is: words said to a held one wait behind it, and it is the older one that's held again
            In::Held { session, kind } if session == self.set.id => {
                tracing::warn!(call = %self.set.id, "call: its agent waits before it starts: {kind}");
                self.say(vec![prompt::held(&kind).to_owned()]);
                self.answer_over();
            }
            In::Held { session, kind } => {
                self.helper_state(&session, HelperState::Needs);
                if let Some(h) = self.helpers.iter().find(|h| h.id == session) {
                    let news = prompt::helper(&h.name, prompt::helper_held(&kind));
                    self.on(Event::News(news));
                }
            }
            In::Ended { session, turn, end } if session == self.set.id => {
                self.answered(&turn, if let TurnEnd::Failed(why) = &end { Some(why) } else { None });
            }
            In::Ended { turn, .. } if !self.ended.insert(turn.clone()) => {}
            In::Ended { session, turn, end } => {
                let state = match end {
                    TurnEnd::Done => HelperState::Done,
                    TurnEnd::Stopped => HelperState::Stopped,
                    TurnEnd::Failed(_) => HelperState::Failed,
                };
                if let Some(h) = self.helpers.iter_mut().find(|h| h.id == session) {
                    h.ask = None;
                }
                self.helper_state(&session, state);
                if let Some(h) = self.helpers.iter().find(|h| h.id == session) {
                    self.ctx.spawn(report(self.ctx.clone(), session, turn, h.name.clone(), end, self.me.clone()));
                }
            }
            In::Whole { turn, text } => {
                if self.asked.0 == turn {
                    let said = self.splitter.push(&text);
                    self.say(said);
                    self.answer_over();
                }
            }
            In::Report { name, text } => self.on(Event::News(prompt::helper(&name, &text))),
            In::Changed { session } => self.look(&session),
            In::Asks { session, ask } if session == self.set.id => self.own_ask(ask),
            In::Asks { session, ask } => {
                let Some(h) = self.helpers.iter_mut().find(|h| h.id == session) else { return };
                let again = std::mem::take(&mut h.look) == Look::Again;
                if h.ask != ask {
                    // answered: it goes on, and says itself when it's done
                    h.state = if ask.is_some() { HelperState::Needs } else { HelperState::Working };
                    h.ask.clone_from(&ask);
                    let news = ask.map(|q| {
                        prompt::helper(&h.name, &format!("It needs the user, who answers on their screen: {}", clip(&q.question, REPORT)))
                    });
                    self.helpers_changed();
                    if let Some(n) = news {
                        self.on(Event::News(n));
                    }
                }
                if again {
                    self.look(&session);
                }
            }
            In::HandOff(h) => {
                // of a turn already behind them: never handed off
                let turn = if self.live.is_empty() || self.live == self.asked.0 { self.floor.turn() } else { 0 };
                self.waiting.push((turn, h));
                self.decide();
            }
            In::Screen(blocks) => self.put(blocks),
            In::Pick(option) => self.pressed(&option),
            In::Give(files) => self.given(files),
            In::Untold(ids) => self.untold(&ids),
            In::NotHanded { id, why } => self.not_handed(&id, &why),
            In::Began { was, id } => self.began(&was, &id),
            In::Apart { id, why } => self.apart(&id, &why),
            In::Played(n) => self.played(n),
            In::Mute(on) => self.on(Event::Mute(on)),
            In::Hold(on) => self.on(Event::Hold(on)),
            In::Attach { out, played } => {
                self.attach(out);
                if let Some(n) = played {
                    self.played(n);
                }
                self.state = None;
                self.down(&Down::Ready { rate: SPOKEN_RATE });
                // what the last stream never said it played wasn't heard: said again, from the sentence it was in
                self.saying = None;
                self.to_say.clone_from(&self.unplayed);
                if self.floor.paused() {
                    self.down(&Down::Pause);
                }
                self.helpers_changed();
                self.show_screen();
                self.show_files();
            }
            In::End(_) => {}
        }
    }

    /// A crew member's job is a task now: known by that from here on.
    fn began(&mut self, was: &str, id: &str) {
        let Some(h) = self.helpers.iter_mut().find(|h| h.id == was) else { return };
        id.clone_into(&mut h.id);
        for x in self.handed.iter_mut().filter(|x| *x == was) {
            id.clone_into(x);
        }
        self.helpers_changed();
        self.look(id);
    }

    /// A job that isn't followed from here leaves the call, and the agent hears why.
    fn apart(&mut self, id: &str, why: &str) {
        let Some(i) = self.helpers.iter().position(|h| h.id == id) else { return };
        let h = self.helpers.remove(i);
        self.helpers_changed();
        self.on(Event::News(prompt::helper(&h.name, why)));
    }

    fn played(&mut self, n: u32) {
        for _ in 0..heard_to(&mut self.unplayed, n) {
            self.on(Event::Played);
        }
        // played by the stream before this one, and about to be said again
        self.to_say.retain(|s| s.0 > n);
    }

    fn act(&mut self, acts: Vec<Act>) {
        for a in acts {
            match a {
                Act::Judge => self.voice.judge(&self.set.id),
                Act::Forget => self.voice.next(&self.set.id),
                Act::Speak(text) => {
                    self.log.push(format!("Agent: {text}"));
                    self.n += 1;
                    self.unplayed.push_back((self.n, text.clone()));
                    self.to_say.push_back((self.n, text));
                }
                Act::Pause => self.down(&Down::Pause),
                Act::Resume => self.down(&Down::Resume),
                Act::Hush => {
                    self.hush();
                    self.unplayed.clear();
                    self.down(&Down::Hush);
                }
                // the words that took the floor are on their way: as a follow-up they interrupt it in place, where a stop
                // would end the harness's process and make the next answer wait for a new one
                Act::Interrupt => {}
                Act::Send { turn, words, cut, pressed } => {
                    self.voice.next(&self.set.id);
                    self.down(&Down::Words { text: words.clone(), sent: true });
                    self.name(&words);
                    self.log.push(format!("User: {words}"));
                    let now = prompt::helpers(self.helpers.iter().map(|h| (h.name.as_str(), at(h.state))));
                    let said = if pressed { prompt::pressed(&words) } else { prompt::said(&words, cut.as_deref()) };
                    self.ask(turn, said + &now, true);
                }
                Act::Tell { turn, news } => {
                    // over, and its agent hears how: nothing is left to tell once they hang up
                    for h in self.helpers.iter_mut().filter(|h| !matches!(h.state, HelperState::Working | HelperState::Needs)) {
                        h.due &= !news.contains(&prompt::helper(&h.name, ""));
                    }
                    self.ask(turn, news, false);
                }
            }
        }
    }

    fn ask(&mut self, floor: u64, text: String, answers_user: bool) {
        let turn = wisp_kernel::ids::uuid7();
        self.asked = (turn.clone(), floor, answers_user);
        self.handed.clear();
        // a helper's news may go unsaid, and the files with it: they wait for your words
        let theirs = answers_user || text.contains(prompt::NO_WORDS);
        let files = if theirs { std::mem::take(&mut self.fresh) } else { Vec::new() };
        let on = files.iter().map(|f| (f.name.as_str(), f.mime.as_str(), f.path.as_deref().unwrap_or_default()));
        let text = text + &prompt::files(on);
        (self.splitter, self.streamed) = (Splitter::default(), false);
        let _ = self.talk.send((turn, text, files.into_iter().map(sent).collect()));
    }

    fn hush(&mut self) {
        self.to_say.clear();
        self.saying = None;
    }

    fn say(&mut self, sentences: Vec<String>) {
        for text in sentences {
            self.on(Event::Say { turn: self.asked.1, text });
        }
    }

    /// The agent's answer is over.
    fn answered(&mut self, turn: &str, failed: Option<&str>) {
        if self.asked.0 != turn {
            return;
        }
        if let Some(why) = failed {
            tracing::warn!(call = %self.set.id, "call: an answer failed: {why}");
            self.say(vec![TROUBLE.to_owned()]);
            self.answer_over();
        } else if self.streamed {
            self.answer_over();
        } else {
            let (ctx, me, id, turn) = (self.ctx.clone(), self.me.clone(), self.set.id.clone(), turn.to_owned());
            self.ctx.spawn(async move {
                let text = text_of(&ctx, &id, &turn).await;
                let _ = me.send(In::Whole { turn, text });
            });
        }
    }

    fn answer_over(&mut self) {
        let last = self.splitter.end(self.asked.2);
        self.say(last);
        // after all it said itself: the app lights each stop as its words are heard
        if self.screen.0 == self.asked.0 {
            self.say(screen::tour(&self.screen.1));
        }
        self.on(Event::Answered { turn: self.asked.1 });
    }

    fn speak_next(&mut self) {
        if self.saying.is_none()
            && let Some((n, text)) = self.to_say.pop_front()
        {
            self.down(&Down::Say { n, text: text.clone() });
            self.saying = Some((n, self.voice.speak(text, &self.set.voice)));
        }
    }

    fn sound(&mut self, n: u32, pcm: Option<Vec<u8>>) {
        let last = pcm.is_none();
        if last {
            self.saying = None;
        }
        let pcm = base64::engine::general_purpose::STANDARD.encode(pcm.unwrap_or_default());
        self.down(&Down::Audio { n, pcm, last });
    }

    fn show_state(&mut self) {
        let now = match self.floor.state() {
            floor::State::Muted => State::Muted,
            floor::State::Listening => State::Listening,
            floor::State::Thinking => State::Thinking,
            floor::State::Speaking => State::Speaking,
        };
        if self.state != Some(now) {
            self.state = Some(now);
            self.down(&Down::State { state: now });
        }
    }

    fn helper_state(&mut self, id: &str, state: HelperState) {
        if let Some(h) = self.helpers.iter_mut().find(|h| h.id == id && h.state != state) {
            (h.state, h.ask) = (state, None);
            self.helpers_changed();
        }
    }

    fn helpers_changed(&mut self) {
        for h in &mut self.helpers {
            h.worked |= h.state != HelperState::Done;
        }
        let shown = self.helpers.iter().filter(|h| h.worked);
        let one = |h: &Helping| Helper { id: h.id.clone(), name: h.name.clone(), state: h.state, ask: h.ask.clone(), theirs: h.theirs };
        // the call's agent is in the list only while it waits for a press
        let own = self.own.1.clone().map(|q| Helper {
            id: self.set.id.clone(),
            name: "The agent on the call".into(),
            state: HelperState::Needs,
            ask: Some(q),
            theirs: false,
        });
        let helpers = shown.map(one).chain(own).collect();
        self.down(&Down::Helpers { helpers });
    }

    fn wrote(&mut self, turn: &str, more: &str, end: bool) {
        if self.asked.0 != turn {
            return;
        }
        self.streamed = true;
        let mut said = self.splitter.push(more);
        if end {
            said.extend(self.splitter.push("\n"));
        }
        self.say(said);
    }

    /// One answer may put things there one after another; the next answer's take their place.
    fn put(&mut self, blocks: Vec<Value>) {
        if self.screen.0 != self.asked.0 || blocks.is_empty() {
            self.screen = (self.asked.0.clone(), Vec::new());
        }
        self.screen.1.extend(blocks);
        self.show_screen();
    }

    fn show_screen(&mut self) {
        self.down(&Down::Screen { blocks: self.screen.1.clone() });
    }

    /// The agent has them with your next words: "look at this" and what it's about go together.
    fn given(&mut self, files: Vec<Upload>) {
        for u in files {
            let had: Vec<&str> = self.files.iter().map(|f| f.name.as_str()).collect();
            let name = prompt::file_name(&u.name, &had);
            let f = Attachment { id: u.id, name, mime: u.mime, size: u.size, path: u.path };
            self.log.push(format!("User put a file on the call: {} at {}", f.name, f.path.as_deref().unwrap_or_default()));
            self.fresh.push(f.clone());
            self.files.push(f);
        }
        self.waits = false;
        self.still = Instant::now();
        self.show_files();
    }

    /// The agent never got them: they go with the next words.
    fn untold(&mut self, ids: &[String]) {
        let back = self.files.iter().filter(|f| ids.contains(&f.id) && !self.fresh.iter().any(|x| x.id == f.id));
        let back: Vec<_> = back.cloned().collect();
        self.waits |= !back.is_empty();
        self.fresh.splice(0..0, back);
    }

    /// Files nobody says anything about are told by themselves.
    fn unsaid(&mut self) {
        if !self.floor.free() {
            self.still = Instant::now();
        } else if !self.fresh.is_empty() && !self.waits && self.still.elapsed() > UNSAID {
            self.on(Event::News(prompt::NO_WORDS.to_owned()));
        }
    }

    fn show_files(&mut self) {
        if self.files.is_empty() {
            return;
        }
        let one = |f: &Attachment| Given { id: f.id.clone(), name: f.name.clone(), mime: f.mime.clone() };
        let files = self.files.iter().map(one).collect();
        self.down(&Down::Files { files });
    }

    /// Several calls in the list are told apart by what they were about.
    fn name(&mut self, words: &str) {
        if std::mem::replace(&mut self.named, true) {
            return;
        }
        let args = rt::RenameArgs { id: SessionId(self.set.id.clone()), title: prompt::title(words) };
        let ctx = self.ctx.clone();
        self.ctx.spawn(async move {
            if let Err(e) = ctx.run::<rt::Rename>(&ctx.root_call(), args).await {
                tracing::warn!("call: its task wasn't named: {}", e.message);
            }
        });
    }

    /// What the call's own agent asks the user now. No news for it: it's the one waiting.
    fn own_ask(&mut self, ask: Option<Question>) {
        let again = std::mem::take(&mut self.own.0) == Look::Again;
        if self.own.1 != ask {
            self.own.1 = ask;
            self.helpers_changed();
        }
        if again {
            self.look(&self.set.id.clone());
        }
    }

    /// Reads what a helper asks, one read at a time: a change while one is on its way is looked at after it.
    fn look(&mut self, session: &str) {
        let look = if session == self.set.id {
            // one that only talks has nothing to ask
            if !self.works {
                return;
            }
            &mut self.own.0
        } else {
            let Some(h) = self.helpers.iter_mut().find(|h| h.id == session) else { return };
            &mut h.look
        };
        if *look == Look::No {
            *look = Look::On;
            self.ctx.spawn(asks(self.ctx.clone(), session.to_owned(), self.me.clone()));
        } else {
            *look = Look::Again;
        }
    }

    /// The jobs the agent hands off go once it's clear the user isn't cutting in: "no, wait" must come before the work
    /// it stops, not after.
    fn decide(&mut self) {
        if self.waiting.is_empty() {
            return;
        }
        let now = self.floor.turn();
        for (turn, h) in std::mem::take(&mut self.waiting) {
            let cut = turn != now || now != self.asked.1;
            if !cut && self.floor.undecided() {
                self.waiting.push((turn, h));
                continue;
            }
            let answer = if cut {
                Err("Not handed off: the user cut in. Their words come next; answer those first.".to_owned())
            } else {
                picked(&self.files, &h.files).map(|files| {
                    if let Some(t) = h.task {
                        self.joins(t);
                    }
                    self.hand_off(&h.to, h.job, files)
                })
            };
            let _ = h.reply.send(answer);
        }
    }

    /// One of the user's tasks joins the call: its news is heard here from now on.
    fn joins(&mut self, t: Theirs) {
        if self.helpers.iter().any(|h| h.id == t.id) {
            return;
        }
        self.calls.helper(&t.id, &self.set.id);
        let state = match t.state {
            SessionState::Running => HelperState::Working,
            SessionState::Waiting => HelperState::Needs,
            _ => HelperState::Done,
        };
        // two tasks of one name are told apart
        let same = self.helpers.iter().filter(|h| h.name.starts_with(&clip_name(&t.title))).count();
        let name = if same == 0 { clip_name(&t.title) } else { format!("{} {}", clip_name(&t.title), same + 1) };
        self.helpers.push(Helping { id: t.id, name, state, ask: None, due: false, worked: false, look: Look::No, theirs: true });
    }

    fn hand_off(&mut self, to: &str, job: String, files: Vec<Attachment>) -> String {
        let called = clip_name(if to.eq_ignore_ascii_case("task") || to.eq_ignore_ascii_case(MAIN) { &job } else { to });
        let job = job + &prompt::with_job(&files.iter().map(|f| f.name.as_str()).collect::<Vec<_>>());
        let main = to.eq_ignore_ascii_case("task") || to.eq_ignore_ascii_case(MAIN);
        let own = self.set.main.as_ref().map(|m| m.0.clone());
        let is_own = |h: &Helping| own.as_deref() == Some(h.id.as_str());
        let known = self.helpers.iter().position(|h| if main { is_own(h) } else { h.id == to || h.name.eq_ignore_ascii_case(to) });
        if let Some(h) = known.map(|i| &mut self.helpers[i]) {
            let main = main || h.theirs || is_own(h);
            // only the user's own press on their screen answers it
            if h.state == HelperState::Needs {
                return format!(
                    "Not handed off: {} waits for the user to answer what it asked, on their screen. You can't answer for them: tell them so.",
                    h.name
                );
            }
            if self.handed.contains(&h.id) {
                return format!("{} already has what you gave it. Your turn is over: write nothing more.", h.name);
            }
            self.handed.push(h.id.clone());
            // more of the task's own work goes after what it's doing; a word to a helper is about the job it's on
            let (id, name, busy) = (h.id.clone(), h.name.clone(), h.state == HelperState::Working);
            (h.state, h.ask) = (HelperState::Working, None);
            // one it was given here is waited for again; another task of theirs tells them itself
            h.due = !h.theirs && self.of.as_deref() != Some(h.id.as_str());
            let _ = self.ask.send(Ask::More { id, name: name.clone(), text: job, files, wait: main });
            self.helpers_changed();
            let when = if main && busy { "It takes this up after what it's doing now." } else { "It's on it." };
            return format!("Told {name}. {when} You'll get a [helper {name}] message. Your turn is over: write nothing more.");
        }
        let id = wisp_kernel::ids::uuid7();
        if let Some(member) = self.set.who.as_ref().map(|w| w.member.id.clone()) {
            let name = called;
            self.handed.push(id.clone());
            self.helpers.push(Helping {
                id: id.clone(),
                name: name.clone(),
                state: HelperState::Working,
                ask: None,
                due: true,
                worked: true,
                look: Look::No,
                theirs: false,
            });
            let _ = self.ask.send(Ask::Job { id, member, job, files });
            self.helpers_changed();
            return format!(
                "{name} is starting, as your own job. You'll get a [helper {name}] message. Your turn is over: write nothing more."
            );
        }
        // the first job of a call from New task is what "the task" means on it
        let first = self.set.main.is_none();
        // by the name the agent gave it: told another, it takes the job for one it hasn't handed off yet
        let name = if main { MAIN.to_owned() } else { called };
        let mut args = rt::StartArgs { id: Some(SessionId(id.clone())), prompt: job, attachments: files, ..rt::StartArgs::default() };
        if first {
            (args.agent, args.cwd) = (self.set.agent.clone(), self.set.cwd.clone());
            self.set.main = Some((id.clone(), true));
        } else {
            let h = &self.set.helper;
            (args.agent, args.model, args.mode) = (h.agent.clone(), h.model.clone(), h.mode);
            (args.cwd, args.effort, args.account) = (h.cwd.clone(), h.effort.clone(), h.account.clone());
            args.worktree = Some(false);
        }
        args.title = (!main).then(|| name.clone());
        // under the task whose conversation the call is in, where a subagent of it would be
        args.parent_id = Some(SessionId(self.lead().to_owned()));
        self.calls.helper(&id, &self.set.id);
        self.handed.push(id.clone());
        self.helpers.push(Helping {
            id,
            name: name.clone(),
            state: HelperState::Working,
            ask: None,
            due: true,
            worked: true,
            look: Look::No,
            theirs: false,
        });
        let _ = self.ask.send(Ask::New(Box::new(args)));
        self.helpers_changed();
        format!("{name} has it and is starting. You'll get a [helper {name}] message. Your turn is over: write nothing more.")
    }

    /// The task that has the call: the one it's about, else its own.
    fn lead(&self) -> &str {
        self.of.as_deref().unwrap_or(&self.set.id)
    }

    /// The jobs whose outcome wasn't told on the call are its task's to wait for, as its own subagents' are (ADR-0270).
    fn leave_jobs(&self) {
        let jobs: Vec<_> = self.helpers.iter().filter(|h| h.due).map(|h| (h.id.clone(), h.name.clone())).collect();
        if !jobs.is_empty() {
            let _ = self.ask.send(Ask::Over { lead: self.lead().to_owned(), jobs });
        }
    }

    async fn hang_up(&mut self, why: &str, lasted: Duration) {
        self.down(&Down::Ended { why: why.to_owned() });
        self.voice.close(&self.set.id);
        self.calls.over(&self.set.id);
        if !self.made {
            return;
        }
        // words on their way to it land first, or they'd start it again after it's let go
        let _ = tokio::time::timeout(Duration::from_secs(5), self.going.lock()).await;
        let (ctx, id) = (&self.ctx, SessionId(self.set.id.clone()));
        // `task`: what it was about
        let value = serde_json::json!({ "seconds": lasted.as_secs(), "task": self.of });
        // first, so the conversation it's in shows it as you hang up. A task of its own says it once it can be written to
        if self.of.is_some() {
            keep(ctx, id.clone(), value.clone()).await;
        }
        if let Some(task) = self.of.clone().filter(|_| !self.files.is_empty() || self.log.iter().any(|x| x.starts_with("User: "))) {
            carry(ctx, SessionId(task), &self.log.join("\n")).await;
        }
        let _ = ctx.run::<rt::Stop>(&ctx.root_call(), rt::StopArgs { id: id.clone(), clear_queue: true }).await;
        // done: the runtime lets the harness's process go. Refused while its last turn is still being put away: asked again,
        // or that process would wait for a next turn that never comes
        let mut why = String::new();
        for _ in 0..50 {
            let over = rt::SetStateArgs { id: id.clone(), state: SessionState::Done };
            match ctx.run::<rt::SetState>(&ctx.root_call(), over).await {
                Ok(_) => {
                    // a task of its own is finished like any: in the list until the user settles it. One nobody picked up isn't
                    if self.of.is_none() {
                        works(ctx, rt::PutToWorkArgs { id: id.clone(), ..self.set.after.clone() }, value).await;
                    }
                    if self.on && self.of.is_none() {
                        let kept = rt::SetStateArgs { id, state: SessionState::Review };
                        if let Err(e) = ctx.run::<rt::SetState>(&ctx.root_call(), kept).await {
                            tracing::warn!("call: it left the list: {}", e.message);
                        }
                    }
                    self.leave_jobs();
                    return;
                }
                Err(e) => why = e.message,
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        tracing::warn!(call = %id.0, "call: its agent wasn't let go: {why}");
        self.leave_jobs();
    }
}

/// A call's own task is one like any other once it's over (ADR-0267): `value` says it was a call, and that it can be
/// written to.
async fn works(ctx: &Ctx, a: rt::PutToWorkArgs, value: Value) {
    let id = a.id.clone();
    match ctx.run::<rt::PutToWork>(&ctx.root_call(), a).await {
        Ok(_) => keep(ctx, id, value).await,
        Err(e) => tracing::warn!(call = %id.0, "call: its agent still only talks: {}", e.message),
    }
}

/// The calls that wisp stopped in the middle of, or that ended before their tasks could be written to.
pub async fn left_over(ctx: Ctx, calls: Arc<Calls>) {
    let all = ctx.run::<rt::List>(&ctx.root_call(), rt::ListArgs { archived: Some(false), limit: None }).await.unwrap_or_default();
    for s in all {
        let Some(call) = s.fields.get("call").filter(|_| s.parent_id.is_none() && !calls.goes_on(&s.id.0)) else { continue };
        let mut value = call.clone();
        if value["seconds"].is_null() {
            value["seconds"] = ((s.updated_at - s.created_at).max(0) / 1000).into();
        }
        works(&ctx, rt::PutToWorkArgs { id: s.id.clone(), ..rt::PutToWorkArgs::default() }, value).await;
    }
}

/// Keeps what was said with the task the call was about, until its agent has read it. The end of a long one: what was
/// settled is there.
async fn carry(ctx: &Ctx, id: SessionId, said: &str) {
    let had = slot(ctx, &id).await;
    let all = had["said"].as_str().map(|s| format!("{s}\n")).unwrap_or_default() + said;
    let skip = all.chars().count().saturating_sub(SAID);
    keep(ctx, id, with_said(had, Some(all.chars().skip(skip).collect()))).await;
}

/// The task's agent has read it.
pub async fn forget(ctx: Ctx, id: SessionId) {
    let had = slot(&ctx, &id).await;
    keep(&ctx, id, with_said(had, None)).await;
}

async fn slot(ctx: &Ctx, id: &SessionId) -> Value {
    let s = ctx.run::<rt::Get>(&ctx.root_call(), rt::IdArgs { id: id.clone() }).await;
    s.ok().and_then(|mut s| s.ext.remove(wisp_call_api::PLUGIN_ID)).unwrap_or_default()
}

/// A task's slot with what was said on calls about it, or without: one that was a call itself still says so.
fn with_said(slot: Value, said: Option<String>) -> Value {
    let mut m = if let Value::Object(m) = slot { m } else { serde_json::Map::new() };
    match said {
        Some(s) => m.insert("said".into(), s.into()),
        None => m.remove("said"),
    };
    if m.is_empty() { Value::Null } else { Value::Object(m) }
}

async fn keep(ctx: &Ctx, id: SessionId, value: Value) {
    // set-ext: whole only wisp.call's own steps write it, one after another
    let args = rt::SetExtArgs { id, plugin: wisp_call_api::PLUGIN_ID.to_owned(), value, expect: None };
    if let Err(e) = ctx.run::<rt::SetExt>(&ctx.root_call(), args).await {
        tracing::warn!("call: what it leaves with its task wasn't kept: {}", e.message);
    }
}

/// What a helper asks the user now, if anything.
async fn asks(ctx: Ctx, session: String, me: mpsc::UnboundedSender<In>) {
    let got = ctx.run::<rt::Get>(&ctx.root_call(), rt::IdArgs { id: SessionId(session.clone()) }).await;
    let ask = got.ok().and_then(|s| question(s.ext.get("wisp.runtime")?.get("ask")?));
    let _ = me.send(In::Asks { session, ask });
}

/// The question on a task, as the runtime keeps it: its options are words, or have a label.
fn question(ask: &serde_json::Value) -> Option<Question> {
    let word = |v: &serde_json::Value| v.as_str().or_else(|| v["label"].as_str()).unwrap_or_default().to_owned();
    let id = word(&ask["id"]);
    // a command as wisp wraps it (`wisp_threads_core::offload`) says nothing to a person: what the agent says it's for
    let (said, why) = (word(&ask["question"]), word(&ask["context"]));
    let question = match said.split_once(" to run `# wisp: ") {
        Some((who, _)) if why.is_empty() => format!("{who} to run a command?"),
        Some((who, _)) => format!("{who} to run a command? {why}"),
        None => said,
    };
    (!id.is_empty()).then(|| Question {
        id,
        question,
        options: ask["options"].as_array().into_iter().flatten().map(word).filter(|w| !w.is_empty()).collect(),
    })
}

/// A file as a message carries it: the runtime finds it by its id, on whichever computer reads it.
fn sent(f: Attachment) -> Attachment {
    Attachment { path: None, ..f }
}

/// The files of a job, by the names the agent said; or what's wrong with those, in words it can act on.
fn picked(on: &[Attachment], names: &[String]) -> std::result::Result<Vec<Attachment>, String> {
    let find = |n: &String| {
        let n = n.trim();
        // it has the path too, and may say that
        let f = on.iter().find(|f| f.name.eq_ignore_ascii_case(n) || f.path.as_deref() == Some(n));
        f.cloned().map(sent).ok_or_else(|| {
            let all: Vec<&str> = on.iter().map(|f| f.name.as_str()).collect();
            let there = if all.is_empty() { "nothing".to_owned() } else { all.join("; ") };
            format!("Not handed off: \"{n}\" isn't on the call. The user put there: {there}.")
        })
    };
    names.iter().map(find).collect()
}

/// How many sentences are over now that `n` is: they play in order, so word of an earlier one was lost. One a hush forgot
/// meanwhile isn't the floor's any more.
fn heard_to(unplayed: &mut VecDeque<(u32, String)>, n: u32) -> usize {
    let over = unplayed.iter().position(|u| u.0 == n).map_or(0, |i| i + 1);
    unplayed.drain(..over).count()
}

/// What the call's agent is told of a helper's turn that is over.
fn outcome(end: &TurnEnd, said: &str) -> String {
    let said = clip(said, REPORT);
    match end {
        TurnEnd::Failed(why) => format!("It failed: {}", clip(why, REPORT)),
        TurnEnd::Stopped if said.is_empty() => "It was stopped before it finished.".to_owned(),
        TurnEnd::Stopped => format!("It was stopped before it finished. Until then it said: {said}"),
        TurnEnd::Done if said.is_empty() => "It's done, and said nothing.".to_owned(),
        TurnEnd::Done => format!("It's done. {said}"),
    }
}

/// A helper's turn is over: what it said, for the call's agent.
async fn report(ctx: Ctx, id: String, turn: String, name: String, end: TurnEnd, me: mpsc::UnboundedSender<In>) {
    let said = if matches!(end, TurnEnd::Failed(_)) { String::new() } else { text_of(&ctx, &id, &turn).await };
    let _ = me.send(In::Report { name, text: outcome(&end, &said) });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_of_a_sentence_is_word_of_the_ones_before_it() {
        let mut left: VecDeque<_> = (3..=5).map(|n| (n, String::new())).collect();
        assert_eq!(heard_to(&mut left, 4), 2);
        assert_eq!(heard_to(&mut left, 4), 0, "told twice");
        assert_eq!(left.iter().map(|u| u.0).collect::<Vec<_>>(), [5]);
    }

    /// A job that waits, or runs on another computer, is told apart: nothing of it would ever be heard here.
    #[test]
    fn a_members_job_is_followed_only_when_its_task_is_here() {
        let s = |id: &str| crew::Started { session: Some(serde_json::json!({ "id": id })), ..crew::Started::default() };
        assert_eq!(began(&s("a1")).as_deref(), Ok("a1"));
        assert!(began(&s("box|a1")).is_err_and(|w| w.contains("another computer")));
        let waits = crew::Started { queued: Some("w".into()), position: Some(1), ..crew::Started::default() };
        assert!(began(&waits).is_err_and(|w| w.contains("waits its turn")));
        // one that couldn't start waits too, and says why rather than that they have too much to do
        let no = crew::Started { why: Some("devbox is off.".into()), ..waits };
        assert!(began(&no).is_err_and(|w| w.contains("devbox is off") && !w.contains("as many jobs")));
    }

    /// A job takes the files the agent names, never one it made up.
    #[test]
    fn a_job_takes_the_files_it_names() {
        let f =
            |id: &str, name: &str| Attachment { id: id.into(), name: name.into(), path: Some(format!("/f/{id}")), ..Attachment::default() };
        let on = [f("1", "shot.png"), f("2", "shot 2.png")];
        let got = picked(&on, &["Shot 2.png".into(), "/f/1".into()]).unwrap_or_default();
        assert_eq!(got.iter().map(|x| (x.id.as_str(), x.path.is_none())).collect::<Vec<_>>(), [("2", true), ("1", true)]);
        assert!(picked(&on, &["log.txt".into()]).is_err_and(|e| e.contains("shot.png; shot 2.png")));
        assert!(picked(&[], &[]).is_ok_and(|l| l.is_empty()));
    }

    /// A task that was a call may be called about: what's said then comes and goes, and it's still one that was a call.
    #[test]
    fn a_task_that_was_a_call_stays_one() {
        let was = serde_json::json!({ "seconds": 9, "task": null });
        let told = with_said(was.clone(), Some("User: hi".into()));
        assert_eq!((&told["said"], &told["seconds"]), (&"User: hi".into(), &9.into()));
        assert_eq!(with_said(told, None), was);
        assert_eq!(with_said(with_said(Value::Null, Some("x".into())), None), Value::Null);
    }

    #[test]
    fn a_stopped_helper_isnt_told_as_done() {
        assert_ne!(at(HelperState::Stopped), at(HelperState::Done));
        assert_eq!(outcome(&TurnEnd::Done, "Tests pass."), "It's done. Tests pass.");
        assert_eq!(outcome(&TurnEnd::Stopped, ""), "It was stopped before it finished.");
        assert!(!outcome(&TurnEnd::Stopped, "Editing").contains("done"));
        assert_eq!(outcome(&TurnEnd::Failed("no".into()), ""), "It failed: no");
    }

    /// wisp.runtime as a call uses it: what it was asked, in order.
    #[derive(Clone, Default)]
    struct Asked(Arc<Mutex<Vec<(&'static str, Value)>>>);
    impl Asked {
        fn note(&self, what: &'static str, a: &impl serde::Serialize) {
            lock(&self.0).push((what, serde_json::to_value(a).unwrap_or_default()));
        }
        fn all(&self, what: &str) -> Vec<Value> {
            lock(&self.0).iter().filter(|a| a.0 == what).map(|a| a.1.clone()).collect()
        }
        async fn wait(&self, what: &str, n: usize) -> Vec<Value> {
            for _ in 0..1000 {
                if self.all(what).len() >= n {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            self.all(what)
        }
    }
    struct Runtime(Asked);
    impl wisp_kernel::Plugin for Runtime {
        fn manifest(&self) -> wisp_kernel::Manifest {
            let m = serde_json::json!({ "wispPlugin": 1, "id": "wisp.runtime", "version": "1.0.0-alpha.1", "api": "^1" });
            wisp_kernel::Manifest::from_value(m).unwrap_or_else(|e| panic!("{e:?}"))
        }
        fn setup(&self, s: &mut wisp_kernel::Setup) -> Result<()> {
            let k = self.0.clone();
            s.command::<rt::Create, _, _>(move |_ctx, _call, a| {
                k.note("create", &a);
                async move {
                    if a.prompt == "never starts" {
                        return Err(WireError::invalid("no such model"));
                    }
                    Ok(rt::Created { id: a.id.unwrap_or_else(|| SessionId("none".into())), turn_id: Some(TurnId("hello".into())) })
                }
            });
            let k = self.0.clone();
            s.command::<rt::WaitFor, _, _>(move |_ctx, _call, a| {
                k.note("waitFor", &a);
                async { Ok(rt::Ack {}) }
            });
            let k = self.0.clone();
            s.command::<rt::SetExt, _, _>(move |_ctx, _call, a| {
                k.note("setExt", &a);
                async { Ok(rt::Ack {}) }
            });
            s.command::<rt::PutToWork, _, _>(|_ctx, _call, _a| async { Ok(rt::Ack {}) });
            s.command::<rt::SetState, _, _>(|_ctx, _call, _a| async { Ok(rt::Ack {}) });
            s.command::<rt::Stop, _, _>(|_ctx, _call, _a| async { Ok(rt::Ack {}) });
            s.command::<rt::FollowUp, _, _>(|_ctx, _call, _a| async {
                serde_json::from_value::<rt::FollowedUp>(serde_json::json!({})).map_err(|e| WireError::internal(e.to_string()))
            });
            Ok(())
        }
    }

    /// wisp.call with its own manifest: what it may not run is refused here too.
    struct Itself;
    impl wisp_kernel::Plugin for Itself {
        fn manifest(&self) -> wisp_kernel::Manifest {
            crate::CallPlugin.manifest()
        }
        fn setup(&self, _s: &mut wisp_kernel::Setup) -> Result<()> {
            Ok(())
        }
    }

    /// Nobody speaks; it's only there.
    struct Silent(Mutex<Vec<mpsc::Sender<Heard>>>);
    impl VoiceService for Silent {
        fn sample(&self, _: String, _: &str) -> wisp_kernel::BoxFuture<'static, Result<Vec<u8>>> {
            Box::pin(async { Ok(Vec::new()) })
        }
        fn prepare(&self, _progress: mpsc::Sender<f64>) -> wisp_kernel::BoxFuture<'static, Result<()>> {
            Box::pin(async { Ok(()) })
        }
        fn open(&self, _id: String) -> wisp_kernel::BoxFuture<'static, Result<mpsc::Receiver<Heard>>> {
            let (tx, rx) = mpsc::channel(8);
            lock(&self.0).push(tx);
            Box::pin(async move { Ok(rx) })
        }
        fn audio(&self, _id: &str, _pcm: &[u8]) -> bool {
            true
        }
        fn judge(&self, _id: &str) {}
        fn next(&self, _id: &str) {}
        fn close(&self, _id: &str) {}
        fn speak(&self, _text: String, _voice: &str) -> mpsc::Receiver<Vec<u8>> {
            mpsc::channel(1).1
        }
    }

    /// Every job of a call is a helper of the task that has it, the first one too, and what isn't over as you hang up is that
    /// task's to wait for.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_calls_jobs_are_its_tasks_helpers_and_left_to_it() {
        for about in [None, Some("the-task")] {
            let asked = Asked::default();
            let k = wisp_testkit::TestApp::new().with(Runtime(asked.clone())).with(Itself).start().await;
            let ctx = k.ctx("wisp.call").unwrap_or_else(|| panic!("no call"));
            let calls = Arc::new(Calls::default());
            let rx = calls.open("c", "line");
            let set = Setup {
                voice: "marius".into(),
                id: "c".into(),
                main: about.map(|t| (t.to_owned(), false)),
                helper: rt::StartArgs::default(),
                who: None,
                agent: None,
                cwd: Some("/code/web".into()),
                start: rt::StartArgs::default(),
                after: rt::PutToWorkArgs::default(),
                user: Caller::user(),
            };
            let voice = Arc::new(Silent(Mutex::default()));
            let on = tokio::spawn(run(ctx, calls.clone(), voice, set, rx));
            for (to, job) in [("list query", "Make it fast"), ("docs", "Write them"), ("third", "never starts")] {
                let (reply, answer) = oneshot::channel();
                calls.tell("c", || In::HandOff(HandOff { to: to.into(), task: None, job: job.into(), files: Vec::new(), reply }));
                assert!(answer.await.is_ok_and(|a| a.is_ok()), "{to}");
            }
            let made = asked.wait("create", 4).await;
            let lead = about.unwrap_or("c");
            let of: Vec<_> = made[1..].iter().map(|a| (a["parentId"].as_str(), a["title"].as_str())).collect();
            assert_eq!(of, [(Some(lead), Some("list query")), (Some(lead), Some("docs")), (Some(lead), Some("third"))]);
            let id = |i: usize| made[i]["id"].as_str().unwrap_or_default().to_owned();
            calls.tell("c", || In::End("you hung up".into()));
            assert!(on.await.is_ok());
            let left = asked.wait("waitFor", 1).await;
            assert_eq!(left[0]["id"], lead);
            let names: Vec<_> = left[0]["jobs"].as_array().into_iter().flatten().map(|j| (j["id"].as_str(), j["error"].as_str())).collect();
            assert_eq!(names, [(Some(&*id(1)), None), (Some(&*id(2)), None), (Some(&*id(3)), Some("no such model"))]);
        }
    }

    /// One whose outcome was heard on the call isn't told again after it.
    #[test]
    fn a_name_is_found_in_what_was_told() {
        let news = prompt::helper("docs", "It's done.") + "\n" + &prompt::helper("list query", "It's done.");
        assert!(news.contains(&prompt::helper("list query", "")) && !news.contains(&prompt::helper("list", "")));
    }
}
