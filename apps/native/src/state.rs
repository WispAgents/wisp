//! What the app holds and what happens to it. Server data only changes when the wisp says so ([`App::poll`]); the one
//! exception is a task you settle or save for later, which leaves at once and comes back if the wisp refuses.

use crate::sys::{Instant, SystemTime, UNIX_EPOCH};
use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::time::Duration;

use rune::{TextEdit, Waker};
use serde_json::{Value, json};
use wisp_protocol::{Change, EntityOp};
use wisp_runtime_api::feed::{Prefs, Row};
use wisp_runtime_api::feed_reduce::Reducer;
use wisp_runtime_api::feed_words::LiveText;
use wisp_sync::client::State as Conn;
use wisp_view::model::{Tasks, Transcript, s};
use wisp_view::sections::{Section, project_of_row};

use crate::beside::take_in;
use crate::clock::{self, Back, back_at};
use crate::compose::{Extra, File, Place, lower};
use crate::far::Far;
use crate::find::Find;
use crate::link::{For, Link, News};
use crate::panel::Panel;

const NOTIFY: &str = "settings.notify";

/// A setting's row says on.
/// Whether this holds the step that says your message was taken into the turn (ADR-0217).
fn took(v: &Value, words: &str) -> bool {
    match v {
        Value::String(x) => x.strip_prefix("You added: ").is_some_and(|x| x.starts_with(words)),
        Value::Array(x) => x.iter().any(|v| took(v, words)),
        Value::Object(x) => x.values().any(|v| took(v, words)),
        _ => false,
    }
}

fn on(v: &Value) -> bool {
    let v = v.get("value").unwrap_or(v);
    *v == true || *v == "on"
}

/// How long a toast (and its Undo) stays.
pub(crate) const TOAST: Duration = Duration::from_secs(6);

/// The sidebar on a desktop: how wide, and whether it's put away.
#[derive(Debug, Default)]
pub struct Nav {
    pub shut: bool,
    /// scrolled away from its top
    pub down: bool,
    /// as wide as it was dragged
    pub w: Option<i64>,
    /// the panel before pointing began
    pub before: Option<(Option<crate::panel::Tab>, Option<f32>)>,
    /// the crew member whose tasks alone are in the sidebar
    pub only: Option<String>,
    /// whose card is open beside their face, whose should be, and when that's settled
    pub card: Option<String>,
    pub want: Option<(Option<String>, crate::sys::Instant)>,
    /// since when ⌘ is held, alone or (`true`) with ⌥
    pub held: Option<(crate::sys::Instant, bool)>,
    /// long enough that the first tasks say their number; with ⌥, those side by side
    pub numbers: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum Page {
    #[default]
    New,
    Task(String),
    /// a task whose sandbox is still coming up
    Launch(String),
    /// whom to call, beside the calls you have
    Calls,
    Crew,
    /// a crew member, by id
    Member(String),
    Scheduled,
    /// the runs of one job, side by side
    Versus(String),
    /// a workflow's run from the inside: its task, and the run
    Trace(String, String),
    Later,
    /// what you wrote down, and where it stands
    Pad,
    Settled,
    /// what agents did in a project, as its repo keeps it, and one of those tasks
    Repo(String),
    Saved(String, String),
    /// what you and your agents kept, and one of its apps
    Stuff,
    App(String),
    /// a page a plugin of yours has in the sidebar
    Piece(String),
    Settings(crate::settings::Part),
}

/// Which small list is open over the prompt box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pop {
    Agent,
    Mode,
    Project,
    Place,
    /// what can go with a prompt
    Plus,
    Team,
    /// other agents on the same job, to pick the better
    Also,
    /// the same job twice, one thing changed
    Ways,
    /// other folders it may work in
    Folders,
    /// a kept prompt to run
    Recipes,
    When,
    Issue,
    /// what it works until, and who says so
    Goal,
    /// that goal as it stands: its rounds, its judges
    Aim,
    /// who helps
    Helpers,
    /// its pull requests and runs
    Ships,
}

#[derive(Debug, Clone, Default)]
pub struct Agent {
    pub id: String,
    pub name: String,
    pub models: Vec<(String, String)>,
    /// what each model is for, in the same order
    pub hints: Vec<String>,
    /// installed, but nobody is signed in
    pub out: bool,
    /// how hard it can think, least first
    pub efforts: Vec<String>,
    /// what a second run of the same job can change (`subagentModel`, `skills`)
    pub varies: Vec<String>,
}

/// What the next prompt runs on. Empty: the wisp's own default.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Pick {
    pub agent: String,
    pub model: String,
    pub mode: String,
    pub effort: String,
    pub project: String,
    /// which of its accounts; empty: the saved one, or the next when that's at its limit
    pub account: String,
}

/// One line of the sidebar's list.
#[derive(Debug, Clone, PartialEq)]
pub enum Side {
    Project(String),
    Task(String),
}

/// How many tasks you left stay whole in memory.
const KEPT: usize = 8;

/// A turn as it's drawn, worked out once per change rather than once per frame.
#[derive(Debug)]
pub struct Turn {
    pub id: String,
    pub idx: i64,
    pub prompt: String,
    pub who: crate::sender::Who,
    /// someone's words, which answer what was asked before them
    pub replies: bool,
    pub by: By,
    pub status: String,
    /// its steps as rows, worked out when it first comes on screen: opening a long task reads only what you see
    feed: OnceCell<(Reducer, Vec<Row>)>,
    /// the answer's own words, its `wisp` blocks taken out
    pub answer: String,
    pub blocks: Vec<Value>,
    /// what it changed, file by file, where its agent said so
    pub changes: Vec<Value>,
    pub edits: OnceCell<Vec<crate::edits::Edited>>,
    /// what its small apps kept, by block
    pub apps: serde_json::Map<String, Value>,
    /// pictures and files that went with the prompt
    pub sent: Vec<Value>,
    pub took: Option<i64>,
    /// tokens read, from the cache too, and written
    pub tokens: i64,
    pub ends: crate::ends::Ends,
    /// what its first request held, when that's kept
    pub context: Value,
}

/// What a prompt ran on: shown under it while the pointer is on it.
#[derive(Debug, Clone, Default)]
pub struct By {
    pub agent: String,
    pub model: String,
    pub at: i64,
}

#[allow(clippy::struct_excessive_bools)] // each is its own switch on the screen, never a state together
pub struct App {
    pub link: Link,
    pub waker: Option<Waker>,
    /// a trigger's form that waited for a connector's events: the connector, and the trigger it changes
    /// Words came into the box by themselves: the caret goes there on the next look.
    pub to_prompt: bool,
    /// the task that went back to before a message, and what the box held right after
    pub went: Option<(String, String)>,
    pub next_form: Option<(String, Option<(String, Value)>)>,
    /// a task's prompt, to be kept as a saved one
    pub next_recipe: Option<Value>,
    /// the other computers, by their id here, and the ones that are awake
    pub machines: Vec<Value>,
    pub far: BTreeMap<String, Far>,
    pub conn: Conn,
    /// the first list came: before it, nothing is said about there being no tasks
    pub loaded: bool,
    /// the words in the box as they were last looked at, and when to keep them: a moment after you stop typing
    pub writing: (String, Option<crate::sys::Instant>),
    /// what another app shared with this one while no computer was there to take it
    pub shared: Option<Value>,
    /// the judge's run on screen: its task and its id
    pub check: Option<(String, String)>,
    /// the minute the words on screen were written in
    pub minute: i64,
    pub tasks: Tasks,
    /// ids by section, in order (worked out when the list changes)
    pub by: BTreeMap<Section, Vec<String>>,
    pub side: Vec<Side>,
    pub page: Page,
    pub open: Option<Transcript>,
    pub turns: Vec<Turn>,
    /// a side discussion in the panel
    pub beside: Option<crate::beside::Seat>,
    /// the calls read in the conversation of the task on screen, and the older ones you opened there
    pub talks: BTreeMap<String, crate::beside::Seat>,
    pub heard: HashSet<String>,
    /// the window has room for one page at a time
    pub narrow: std::cell::Cell<bool>,
    pub was_narrow: bool,
    /// how large everything may be drawn in this window, and how large it was
    pub most: std::cell::Cell<(f32, f32)>,
    /// how much larger the system asks for its words
    pub system: std::cell::Cell<f32>,
    /// a phone's width, and the tallest it was at that width: without its keyboard
    pub tallest: std::cell::Cell<(f32, f32)>,
    pub panel: Panel,
    pub tiles: crate::tiles::Tiles,
    /// the open task's shell, and the app it runs
    pub shell: Option<crate::term::Term>,
    /// the other one on the screen, in the half you are not in
    pub shell_by: Option<crate::term::Term>,
    pub run: Option<crate::term::Term>,
    pub rooms: [Option<crate::term::Room>; 2],
    pub preview: crate::preview::Preview,
    pub web: Option<crate::web::Web>,
    pub stuff: crate::stuff::Shelf,
    /// what an app to be made should do
    pub stuff_ask: TextEdit,
    /// the task whose links are on a card
    pub sharing: Option<crate::share::Sharing>,
    /// a link someone sent, in the new task's box
    pub sent: Option<crate::share::Sent>,
    /// what guests sent that was answered here, before the task says so
    pub answered: BTreeSet<String>,
    /// the app of My Stuff that runs in the window
    pub pane: Option<crate::apps::Pane>,
    /// what your plugins show in Settings, while it's open
    pub pieces: Vec<crate::piece::Piece>,
    /// what they run with nothing to see ([`crate::acts`])
    pub ran: Vec<crate::piece::Piece>,
    /// what plugins put in the app by themselves
    pub bits: crate::bits::Bits,
    /// the window is dark right now, whoever decided it
    pub dark_now: std::cell::Cell<bool>,
    /// this window is the one in use, as far as a plugin's page need know
    pub looked_at: std::cell::Cell<bool>,
    /// which wisp this is, and how getting to it goes
    pub here: crate::here::Here,
    /// Settings has notifications on
    pub notify: bool,
    /// tasks to tell of, and when
    pub due: BTreeMap<String, Instant>,
    /// notes that were pressed: their tasks
    pub clicked: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    pub badge: u32,
    /// a command waiting for its task's shell to start
    pub to_run: Option<(String, String)>,
    /// by task: the command last run in its shell, and the prompt it was typed at
    pub ran_here: BTreeMap<String, (String, String)>,
    /// pictures in the open task's answers, and the one shown whole
    pub pics: crate::pics::Pics,
    pub covers: crate::cover::Covers,
    pub slid: crate::shown::Shown,
    pub films: crate::films::Films,
    /// the headings in the sidebar you closed
    pub folded: BTreeSet<String>,
    /// under each of those, how many tasks there are and whether one needs you
    pub under: BTreeMap<String, (usize, bool)>,
    pub zoom: Option<String>,
    /// the diagram that's open, as Mermaid writes it
    pub drawn: Option<String>,
    /// how far a browser is with the diagrams it lays out aside
    laid: u64,
    pub near: crate::near::Near,
    /// how it's laid out, for the keys and the buttons
    pub framed: std::cell::Cell<crate::near::Frame>,
    /// the video playing over the page: its address and its name
    pub watching: Option<(String, String)>,
    /// notes made on a page, by task, until they're sent
    pub pins: BTreeMap<String, Vec<crate::pins::Pin>>,
    /// the ones that went, still marked where they were made
    pub marked: BTreeMap<String, Vec<crate::pins::Pin>>,
    pub devices: crate::devices::Devices,
    /// each task's further shells and previews, and the previews that aren't looked at now, their pages as they were
    pub more: BTreeMap<String, Vec<crate::more::More>>,
    /// how each task's panel is laid out
    pub layouts: BTreeMap<String, crate::halves::Layout>,
    pub pages: Vec<(crate::preview::Preview, Option<crate::web::Web>)>,
    /// each task's side discussions, the last one first; they aren't its helpers (ADR-0241)
    pub sides: BTreeMap<String, Vec<String>>,
    /// each task's helpers, by their lead's id
    pub kids: BTreeMap<String, Vec<String>>,
    /// the tasks open before this one, latest last: going back to one shows it at once, then its news
    kept: Vec<(Transcript, Vec<Turn>)>,
    pub agents: Vec<Agent>,
    /// the check-ins that share a line, by the task that stands for them: how many, whether they show, and their key
    /// the task this window was left on, until the first list says whether it's still there
    pub back_to: Option<String>,
    /// a phone's own computers
    pub pocket: crate::pocket::Pocket,
    /// what the browser's address bar says
    pub addressed: String,
    /// the browser has a step for what's over the page, and one more step back is our own doing (route.rs)
    pub step_over: bool,
    pub stepped: bool,
    pub same: std::collections::HashMap<String, (usize, bool, (String, u64))>,
    pub crew: Vec<Value>,
    /// why the crew couldn't be read
    pub crew_bad: String,
    /// who hands work to whom, by member id
    pub hands: Vec<(String, String)>,
    /// the crew page shows that instead of the list
    /// a member's page shows what they're about
    pub about: bool,
    /// a member being written or changed
    /// the crew page's list, map or record
    pub crew_tab: usize,
    /// how far back the record looks, and whose is open
    pub record_days: u32,
    pub record_open: Option<String>,
    /// the member whose face is on a card, and the face so far
    pub making: Option<(String, String)>,
    pub find_dir: crate::adding::Adding,
    /// where the pointer last was over an answer, in the window
    pub at: std::cell::Cell<[f32; 2]>,
    pub lit: Option<crate::remarks::Picked>,
    /// the turn whose first request is being looked at
    pub started: Option<String>,
    /// Auto said what it would run, so a pick of your own is one over it
    pub auto_shown: bool,
    pub noting: Option<crate::remarks::Noting>,
    pub offers: BTreeMap<String, Vec<Value>>,
    pub setup: crate::setup::Setup,
    pub olds: crate::olds::Olds,
    /// a task dragged over another: which, and whether it lands after it
    pub over: Option<(String, bool)>,
    /// a project in hand, and where it went last, in words
    pub lift: Option<crate::order::Lift>,
    pub moved_to: String,
    /// the orders of your projects on their way to the wisp, and whether it said one meanwhile
    pub(crate) moving: (usize, bool),
    /// what settled tasks leave, while it asks
    pub leaving: Option<crate::leaves::Leaving>,
    /// settled here, until the wisp has it too
    pub(crate) settling: BTreeSet<String>,
    /// files a member proposed that won't be kept: the offer, and which
    pub untick: BTreeSet<(String, usize)>,
    /// a file on its way out: its name and its words
    pub to_save: Option<(String, String)>,
    /// a file is about to be asked for
    pub wants_file: bool,
    pub plans: Vec<Value>,
    pub settings: Vec<Value>,
    /// each setting's row, as the wisp keeps it
    pub conf: BTreeMap<String, Value>,
    /// the settings as the wisp last said them: what changed in one is a change to this, not to what's shown here first
    said: BTreeMap<String, Value>,
    pub setting_q: TextEdit,
    /// how many days back Usage looks
    pub span: u32,
    /// whose memory is shown
    pub scope: String,
    /// a long list shown whole
    pub whole: bool,
    /// what a project's saved tasks are looked through by
    pub repo_q: TextEdit,
    /// a list over the prompt box was open the last time it looked
    pub popped: bool,
    /// the computer a task's next message goes to, when that isn't the one it's on
    pub moves: std::collections::HashMap<String, crate::compose::Place>,
    /// whether messages to a working task wait their turn, for the ones where you said
    pub queued: std::collections::HashMap<String, bool>,
    /// long lists shown to their end, by what they're called
    /// how many settled tasks are drawn
    pub settled_to: usize,
    pub longer: std::collections::BTreeSet<String>,
    /// a box of its own over the page
    pub card: Option<crate::ui::Card>,
    /// the line of a list that shows more
    pub shown: Option<String>,
    /// the keys you gave actions, by action
    pub keys: BTreeMap<String, String>,
    /// the action whose next key press is its new key
    pub taking: Option<String>,
    /// tasks set going again a moment ago: their card has nothing left to press
    pub trying: BTreeMap<String, (String, Instant)>,
    /// what was pressed and isn't answered yet, and how many were
    pub going: Vec<crate::going::Going>,
    /// the tasks told to stop
    pub stopping: BTreeMap<String, Instant>,
    pub pressed: u64,
    /// the held run you skipped, and when that can't be undone any more
    pub skipping: Option<(String, Instant)>,
    /// a letter pressed outside any field, waiting to be a key or the start of a message
    pub held: Option<crate::keys::Held>,
    /// what's to have the keyboard, and what's to be on screen, once it's drawn
    pub focus: Option<&'static str>,
    pub glide: Option<(&'static str, f32)>,
    /// its colours, light and dark, with what your trusted plugins make of them
    pub worn: [crate::theme::Theme; 2],
    /// its letters, corners, rows and places, and the change to wisp being asked for or tried
    pub shape: crate::worn::Shape,
    /// what they draw under its words
    pub scenes: crate::scene::Scenes,
    pub scenes_failed: std::cell::RefCell<Vec<rune::ShaderSpec>>,
    pub change: crate::change::Change,
    pub reveal: Option<String>,
    /// comments waiting to go with each task's next message
    pub comments: BTreeMap<String, Vec<crate::review::Comment>>,
    /// files changed and not saved, by the task they're in: there again when you come back
    pub left: BTreeMap<String, Vec<crate::files::Opened>>,
    /// the findings you said no to, by task
    pub gone: BTreeMap<String, BTreeSet<String>>,
    /// lines of files with the words looked for, and the one picked
    pub hits: Vec<Value>,
    pub hit: usize,
    /// a page to open in the browser
    pub visit: Option<String>,
    /// words a plugin's action copies, once there's a clipboard at hand
    pub copies: Option<String>,
    /// the task you were on before this page
    pub before: Option<String>,
    /// the pages you came through, for a phone's Back
    pub way: Vec<Page>,
    /// the iPhone's edge was swiped: back, with the next frame
    pub swiped: bool,
    /// the tasks you were on, the newest first, and the list ⌃Tab steps through
    pub visited: Vec<String>,
    pub flip: Option<crate::flip::Flip>,
    /// the settings being typed into
    pub typing: BTreeMap<String, TextEdit>,
    pub issues: Vec<Value>,
    pub issues_say: String,
    /// what would mend it: a connector or `gh` to sign in to
    pub issue_fix: String,
    /// github, linear or jira
    pub issue_from: String,
    /// whether Linear and Jira are connected
    pub issue_more: [bool; 2],
    pub find: Option<Find>,
    pub ask: Option<crate::menus::Ask>,
    /// a form over the page
    pub sheet: Option<crate::desk::Sheet>,
    /// the topics the page on screen listens to, and which of its reads each one makes old
    pub follows: Vec<(String, String)>,
    /// the rows of the topics it follows, by topic, kind and id
    pub rows: BTreeMap<(String, String, String), Value>,
    /// the computer it's for; empty: this one
    pub login_on: String,
    pub login: Option<crate::accounts::Login>,
    /// an account being made: signed in to once it's there
    pub adding: Option<crate::accounts::Login>,
    /// the agent whose keys are shown
    pub keys_of: Option<(String, String)>,
    /// the name asked about in a file
    pub hint: String,
    /// what the file that's open means to its language
    pub lens: crate::lens::Lens,
    /// how many files are held over the window, about to be let go
    pub dropping: usize,
    /// they're held over the call's own window or line
    pub drops_on_call: bool,
    /// what the pages asked the wisp for
    pub reads: BTreeMap<String, crate::desk::Read>,
    /// what an open task's next messages run on, once picked: its agent, model and effort
    pub runs: BTreeMap<String, Pick>,
    pub suggest: Option<crate::suggest::Suggest>,
    /// each folder's files, for `@`
    pub names: BTreeMap<String, Vec<String>>,
    /// the names picked in each draft, with what they stand for
    pub linked: BTreeMap<String, Vec<(String, String)>>,
    /// the task whose way back is being picked (For later)
    pub back: Option<String>,
    pub pick: Pick,
    pub pad: crate::pad::Pad,
    /// an answer's small app or video, running over the task
    pub mini: Option<crate::mini::Mini>,
    /// a document of an answer, read over the page
    pub doc: Option<crate::doc::Doc>,
    /// what a step printed, whole or unmasked, once you asked for it: by its turn and its number
    pub printed: BTreeMap<(String, u64), String>,
    /// the blocks about a .env file you asked to read as they are: by their turn and place
    pub bared: BTreeMap<(String, usize), Value>,
    /// how a goal is checked when you don't say, as the wisp keeps it
    pub judges: Value,
    /// the last pick was read back
    pub pick_kept: bool,
    /// its project was set, by you or from your last task
    pub picked: bool,
    pub pop: Option<Pop>,
    /// what that list picks for
    pub pop_for: crate::goes::Goes,
    /// what's typed to find something in it
    pub pop_q: TextEdit,
    /// the agent whose models it shows
    pub pop_agent: String,
    /// its longer half is open
    pub pop_more: bool,
    /// one draft per place (a task's id, or "" for a new one): switching tasks keeps what you typed
    pub drafts: BTreeMap<String, TextEdit>,
    pub files: BTreeMap<String, Vec<File>>,
    pub files_made: u64,
    pub extra: Extra,
    /// the tasks that need you, and the settled ones that come back, as they were last arranged
    pub need: Vec<String>,
    pub back_later: Vec<String>,
    /// the other boxes', by whose they are
    pub extras: BTreeMap<String, Extra>,
    pub trace: crate::trace::Trace,
    pub past: crate::launch::Past,
    /// where the next task runs
    pub place: Place,
    pub opened: BTreeSet<(String, u64)>,
    pub spot: crate::spot::Spot,
    pub seek: Option<crate::seek::Seek>,
    pub down: crate::outage::Down,
    pub watch: Option<crate::watch::Watch>,
    /// tasks that wait for a secret, and its name
    pub wants: BTreeMap<String, Value>,
    /// 1Password, open to pick a field
    pub picking: Option<crate::vault::Picking>,
    /// how often each task's agent had opened its page when you last looked
    pub watch_seen: BTreeMap<String, i64>,
    /// the prompt the pointer is on (or a finger tapped)
    pub hover: Option<String>,
    pub cut: crate::cutoff::Cut,
    pub toasts: Vec<crate::toasts::Toast>,
    pub toast_n: u64,
    /// a field has the keyboard, so a letter is one of its words and not a key
    pub typing_now: bool,
    /// the task whose use is being looked at
    pub uses: crate::uses::Tally,
    /// words waiting to go on the clipboard
    pub clip: Option<String>,
    /// phones: the list slides over the page
    pub drawer: bool,
    /// what a finger is dragging
    pub slide: crate::ui::slide::Slide,
    pub dark: Option<bool>,
    /// the theme it wears: the wisp's, or the last it had while it hasn't said
    pub theme: String,
    /// the window lets what's behind it through
    pub clear: bool,
    /// and is light or dark whatever the system is
    pub clear_dark: Option<bool>,
    /// the microphone is in the prompt box
    pub mic: bool,
    /// how large everything is drawn, in percent
    pub size: i64,
    /// words checked as you type
    pub spells: bool,
    /// who cleans what was said (`agent` or `agent:model`): empty, it stays as said
    pub cleans: String,
    /// the tips of an empty New task are put away
    pub no_tips: bool,
    /// a window of its own for one task: what it's like isn't remembered
    pub solo: bool,
    /// an update put a newer app here: this one goes, and opens that one when nobody else does
    pub make_way: Option<bool>,
    pub told: crate::bar::Asked,
    /// a menu the system can't draw (Linux), drawn here
    pub menu: Option<rune::PopupMenuRequest>,
    /// which of its own menus you're in, by name (a phone opens one in place of the other)
    pub menu_in: Vec<String>,
    /// Only one with a wisp behind it remembers anything: a test's or a bench's never writes over the real app's file.
    pub keeps: bool,
    /// when Home last asked what plans have left, and the ones put away with their reset
    pub spared: (i64, Vec<(String, i64)>),
    /// the last ask of each task's agent to look at its page that you answered
    pub page_asks: std::collections::BTreeMap<String, u64>,
    /// a dictation going on
    pub voice: Option<crate::voice::Voice>,
    /// a note on the Pad that listens now
    pub listen: Option<crate::listen::Listen>,
    pub oncall: crate::oncall::OnCall,
    /// what you cancelled can come back
    pub took: Option<crate::voice::Took>,
    /// a call's voice being heard before it's picked
    pub sampling: Option<crate::voices::Trying>,
    /// the call you're on, whatever page you're on. After Hang up, one on hold that waits to be taken up
    pub call: Option<crate::call::Call>,
    /// the others: on hold, the one left last at the end
    pub on_hold: Vec<crate::call::Call>,
    /// what Calls calls in a project, once you picked one there
    pub call_agent: String,
    /// where its window was left
    pub call_at: crate::call::Place,
    /// and on the desktop
    pub afloat: crate::afloat::Afloat,
    pub anywhere: crate::anywhere::Anywhere,
    pub nav: Nav,
    /// the turns something came for since they were last read
    dirty: Dirty,
}

#[derive(Debug, Default)]
pub enum Dirty {
    #[default]
    No,
    Turns(BTreeSet<String>),
    All,
}

impl Dirty {
    pub fn turn(&mut self, id: String) {
        match self {
            Self::No => *self = Self::Turns(BTreeSet::from([id])),
            Self::Turns(t) => {
                t.insert(id);
            }
            Self::All => {}
        }
    }
}

/// What a task put away for a while is given to say as it comes back.
pub const SAVED: &str = "You saved this for now";

/// What Undo does.
#[derive(Clone)]
pub enum Undo {
    /// puts a task back as it was
    Task(String, Value),
    Do(std::rc::Rc<dyn Fn(&mut App)>),
}

/// Settling a task drops what its agent scheduled, and keeps what you did: the wisp does the same.
fn without_wakes(o: &mut serde_json::Map<String, Value>) {
    if let Some(all) = o.get_mut("later").and_then(Value::as_array_mut) {
        all.retain(|x| s(x, "by") == "user");
    }
}

#[must_use]
pub fn now_ms() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

/// The wisp this app talks to: `WISP_URL`, or this computer's own.
/// The wisp to show: the one this was started with, the one last picked here, or this computer's.
#[cfg(target_arch = "wasm32")]
fn url(_: &Value) -> String {
    // the wisp that serves this page
    web_sys::window().and_then(|w| w.location().origin().ok()).unwrap_or_default()
}

#[cfg(not(target_arch = "wasm32"))]
fn url(kept: &Value) -> String {
    let set = std::env::var("WISP_URL").ok().filter(|u| !u.is_empty());
    // `wisp --port 5000` opened this app: that one, whatever it showed last
    let set = set.or_else(|| crate::own::asked_port().map(|_| crate::own::home()));
    let set = set.or_else(|| Some(s(kept, "at").to_owned()).filter(|u| !u.is_empty()));
    set.unwrap_or_else(crate::own::home).trim_end_matches('/').to_owned()
}

impl Turn {
    pub fn edited(&self) -> &[crate::edits::Edited] {
        self.edits.get_or_init(|| crate::edits::edited(&self.changes))
    }
}

/// What tasks share that stand in one line: a member's check-ins, a workflow's and a factory's runs their title, the runs
/// of one job their group.
fn alike(t: &Value) -> Option<&str> {
    let group = s(t, "groupId");
    if !group.is_empty() {
        return Some(group);
    }
    let ran =
        t.get("factory").is_some_and(Value::is_object) || t.get("workflowRuns").and_then(Value::as_array).is_some_and(|r| !r.is_empty());
    Some(s(t, "title")).filter(|x| !x.is_empty() && (ran || x.ends_with(" \u{b7} Check-in")))
}

impl App {
    pub fn start() -> Self {
        let kept = crate::here::kept();
        let pocket = crate::pocket::is().then(crate::pocket::Pocket::load);
        // a phone shows the computer it showed last; an address said by hand (a test) goes first
        let own = pocket.as_ref().filter(|_| std::env::var_os("WISP_URL").is_none()).map(|p| {
            p.current().map_or_else(String::new, |c| {
                crate::pocket::let_in(c);
                s(c, "url").to_owned()
            })
        });
        let mut me = Self::at(&own.unwrap_or_else(|| url(&kept)));
        me.pocket = pocket.unwrap_or_default();
        if std::env::var_os("WISP_URL").is_none() && me.pocket.current().is_some_and(crate::tunnel::is) {
            me.pocket_again();
        }
        me.look_newer();
        me.as_kept(&kept);
        if let Some(id) = std::env::var(crate::here::ONE).ok().filter(|x| !x.is_empty()) {
            (me.solo, me.nav.shut) = (true, true);
            if let Ok(mut c) = me.clicked.lock() {
                c.push(id);
            }
        }
        #[cfg(target_arch = "wasm32")]
        if let Some(at) = web_sys::window().and_then(|w| w.location().href().ok()) {
            if crate::route::page_of(&at).is_some_and(|p| p != Page::New) {
                me.come_from(&at);
            }
            me.bring(&at);
        }
        me
    }

    /// This window's own ways: how it looks, your keys, what you were in the middle of. From the last run, or from the
    /// computer it showed before this one.
    pub fn as_kept(&mut self, kept: &Value) {
        self.dark = kept.get("dark").and_then(Value::as_bool);
        if let Some(t) = kept.get("theme").and_then(Value::as_str) {
            t.clone_into(&mut self.theme);
            self.worn = [false, true].map(|dark| crate::theme::Theme::named(t, dark));
        }
        let keys = kept.get("keys").and_then(Value::as_object).into_iter().flatten();
        self.keys = keys.filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_owned()))).collect();
        self.take_up(kept.get("middle").unwrap_or(&Value::Null));
        self.past.prompts = kept.get("sent").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
        let looks = |i: usize| kept.pointer(&format!("/lines/{i}")) == Some(&Value::Bool(true));
        (self.stuff.lines, self.stuff.by_task) = (looks(0), looks(1));
        self.mic = kept.get("mic") == Some(&Value::Bool(true));
        self.size = kept.get("size").and_then(Value::as_i64).unwrap_or(100).clamp(80, 200);
        self.spells = kept.get("spells") != Some(&Value::Bool(false));
        (self.panel.look.sided, self.panel.look.quiet) = (looks(2), looks(3));
        // in a browser the address says where to be
        self.back_to = kept.get("open").and_then(Value::as_str).filter(|_| cfg!(not(target_arch = "wasm32"))).map(str::to_owned);
        self.take_more(kept.get("more").unwrap_or(&Value::Null));
        self.tiles.cols = crate::tiles::taken(kept.pointer("/tiles/1").unwrap_or(&Value::Null));
        kept.pointer("/tiles/0").and_then(Value::as_str).unwrap_or_default().clone_into(&mut self.tiles.at);
        self.tiles.back = kept.pointer("/tiles/2").and_then(Value::as_str).map(str::to_owned);
        self.take_layouts(kept.get("panels").unwrap_or(&Value::Null));
        self.spot.take_up(kept.get("places").unwrap_or(&Value::Null));
        s(kept, "cleans").clone_into(&mut self.cleans);
        self.no_tips = kept.get("noTips") == Some(&Value::Bool(true));
        self.cut.answered = kept.get("cut").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
        self.spared.1 = kept.get("spared").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
        self.panel.activity = kept.pointer("/activity/0") == Some(&Value::Bool(true)) && !crate::pocket::is();
        #[allow(clippy::cast_possible_truncation)] // a width in points
        let list = kept.pointer("/activity/1").and_then(Value::as_f64).map(|w| w as f32);
        self.panel.list = list;
        self.pics.shapes = kept.get("shapes").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
        self.page_asks = kept.get("pageAsks").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
        self.nav.shut = kept.get("shut") == Some(&Value::Bool(true));
        self.pad.board = kept.pointer("/pad/0") == Some(&Value::Bool(true));
        self.pad.project = kept.pointer("/pad/1").and_then(Value::as_str).map(str::to_owned);
        self.nav.w = kept.get("side").and_then(Value::as_i64);
        self.folded = kept.get("folded").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
    }

    #[must_use]
    pub fn at(url: &str) -> Self {
        let link = if url.is_empty() { Link::offline() } else { Link::open(url, &["list", "config"]) };
        let mut me = Self::with(link);
        me.here = crate::here::Here::new(url);
        me.keeps = true;
        me
    }

    #[must_use]
    #[allow(clippy::too_many_lines)] // a line for each thing it holds
    pub fn with(link: Link) -> Self {
        Self {
            minute: 0,
            check: None,
            beside: None,
            talks: BTreeMap::new(),
            heard: HashSet::new(),
            follows: Vec::new(),
            rows: BTreeMap::new(),
            login_on: String::new(),
            login: None,
            adding: None,
            keys_of: None,
            hint: String::new(),
            lens: crate::lens::Lens::default(),
            dropping: 0,
            drops_on_call: false,
            conf: BTreeMap::new(),
            said: BTreeMap::new(),
            pop_q: TextEdit::new(""),
            pop_agent: String::new(),
            pop_more: false,
            sheet: None,
            reads: BTreeMap::new(),
            narrow: std::cell::Cell::new(false),
            was_narrow: false,
            most: std::cell::Cell::new((f32::MAX, 1.0)),
            system: std::cell::Cell::new(1.0),
            tallest: std::cell::Cell::new((0.0, 0.0)),
            link,
            here: crate::here::Here::new(&crate::own::home()),
            notify: false,
            due: BTreeMap::new(),
            clicked: std::sync::Arc::default(),
            badge: 0,
            waker: None,
            to_prompt: false,
            went: None,
            next_form: None,
            next_recipe: None,
            machines: Vec::new(),
            far: BTreeMap::new(),
            conn: Conn::Connecting,
            loaded: false,
            shared: None,
            writing: (String::new(), None),
            tasks: Tasks::default(),
            by: BTreeMap::new(),
            side: Vec::new(),
            page: Page::New,
            open: None,
            kept: Vec::new(),
            turns: Vec::new(),
            panel: Panel::default(),
            tiles: crate::tiles::Tiles::default(),
            shell: None,
            shell_by: None,
            run: None,
            rooms: [None; 2],
            preview: crate::preview::Preview::default(),
            web: None,
            stuff: crate::stuff::Shelf::default(),
            stuff_ask: TextEdit::new(""),
            sharing: None,
            sent: None,
            answered: BTreeSet::new(),
            pane: None,
            pieces: Vec::new(),
            ran: Vec::new(),
            bits: crate::bits::Bits::default(),
            dark_now: std::cell::Cell::new(true),
            looked_at: std::cell::Cell::new(true),
            pics: crate::pics::Pics::default(),
            covers: crate::cover::Covers::default(),
            slid: crate::shown::Shown::default(),
            films: crate::films::Films::default(),
            folded: BTreeSet::new(),
            under: BTreeMap::new(),
            zoom: None,
            drawn: None,
            laid: 0,
            near: crate::near::Near::default(),
            framed: std::cell::Cell::default(),
            watching: None,
            to_run: None,
            ran_here: BTreeMap::new(),
            pins: BTreeMap::new(),
            marked: BTreeMap::new(),
            devices: crate::devices::Devices::default(),
            more: BTreeMap::new(),
            layouts: BTreeMap::new(),
            pages: Vec::new(),
            sides: BTreeMap::new(),
            kids: BTreeMap::new(),
            agents: Vec::new(),
            back_to: None,
            pocket: crate::pocket::Pocket::default(),
            addressed: String::new(),
            step_over: false,
            stepped: false,
            same: std::collections::HashMap::new(),
            crew: Vec::new(),
            crew_bad: String::new(),
            hands: Vec::new(),
            about: false,
            crew_tab: 0,
            record_days: 30,
            record_open: None,
            making: None,
            find_dir: crate::adding::Adding::default(),
            at: std::cell::Cell::new([0.0, 0.0]),
            lit: None,
            started: None,
            auto_shown: false,
            noting: None,
            offers: BTreeMap::new(),
            setup: crate::setup::Setup::default(),
            olds: crate::olds::Olds::default(),
            over: None,
            lift: None,
            moved_to: String::new(),
            moving: (0, false),
            leaving: None,
            settling: BTreeSet::new(),
            untick: BTreeSet::new(),
            to_save: None,
            wants_file: false,
            plans: Vec::new(),
            settings: Vec::new(),
            setting_q: TextEdit::new(""),
            span: 7,
            scope: String::new(),
            whole: false,
            repo_q: TextEdit::new(""),
            popped: false,
            moves: std::collections::HashMap::new(),
            queued: std::collections::HashMap::new(),
            settled_to: crate::ui::lists::SETTLED,
            longer: std::collections::BTreeSet::new(),
            card: None,
            shown: None,
            keys: BTreeMap::new(),
            taking: None,
            held: None,
            trying: BTreeMap::new(),
            going: Vec::new(),
            stopping: BTreeMap::new(),
            pressed: 0,
            skipping: None,
            focus: None,
            glide: None,
            worn: [crate::theme::Theme::of(false), crate::theme::Theme::of(true)],
            shape: crate::worn::Shape::default(),
            scenes: crate::scene::Scenes::default(),
            scenes_failed: std::cell::RefCell::default(),
            change: crate::change::Change::default(),
            reveal: None,
            comments: BTreeMap::new(),
            gone: BTreeMap::new(),
            left: BTreeMap::new(),
            hits: Vec::new(),
            hit: 0,
            visit: None,
            copies: None,
            before: None,
            way: Vec::new(),
            swiped: false,
            typing: BTreeMap::new(),
            issues: Vec::new(),
            issues_say: String::new(),
            issue_fix: String::new(),
            issue_from: "github".to_owned(),
            issue_more: [false; 2],
            find: None,
            ask: None,
            runs: BTreeMap::new(),
            suggest: None,
            names: BTreeMap::new(),
            linked: BTreeMap::new(),
            back: None,
            pick: Pick::default(),
            pad: crate::pad::Pad::default(),
            mini: None,
            doc: None,
            printed: BTreeMap::new(),
            bared: BTreeMap::new(),
            judges: Value::Null,
            pick_kept: false,
            picked: false,
            pop: None,
            pop_for: crate::goes::Goes::Box,
            drafts: BTreeMap::from([(String::new(), TextEdit::new(""))]),
            files: BTreeMap::new(),
            files_made: 0,
            extra: Extra::default(),
            need: Vec::new(),
            back_later: Vec::new(),
            extras: BTreeMap::new(),
            visited: Vec::new(),
            flip: None,
            trace: crate::trace::Trace::default(),
            past: crate::launch::Past::default(),
            place: Place::Here,
            opened: BTreeSet::new(),
            spot: crate::spot::Spot::default(),
            seek: None,
            down: crate::outage::Down::default(),
            watch: None,
            wants: BTreeMap::new(),
            picking: None,
            watch_seen: BTreeMap::new(),
            hover: None,
            cut: crate::cutoff::Cut::default(),
            toasts: Vec::new(),
            toast_n: 0,
            typing_now: false,
            uses: crate::uses::Tally::default(),
            clip: None,
            drawer: false,
            slide: crate::ui::slide::Slide::default(),
            dark: None,
            theme: wisp_view::themes::OWN.to_owned(),
            clear: false,
            clear_dark: None,
            mic: false,
            size: 100,
            spells: true,
            cleans: String::new(),
            no_tips: false,
            voice: None,
            listen: None,
            oncall: crate::oncall::OnCall::default(),
            took: None,
            sampling: None,
            call: None,
            on_hold: Vec::new(),
            call_agent: String::new(),
            call_at: crate::call::Place::default(),
            afloat: crate::afloat::Afloat::default(),
            anywhere: crate::anywhere::Anywhere::default(),
            spared: (0, Vec::new()),
            page_asks: std::collections::BTreeMap::new(),
            solo: false,
            make_way: None,
            told: crate::bar::Asked::default(),
            menu: None,
            menu_in: Vec::new(),
            keeps: false,
            nav: Nav::default(),
            dirty: Dirty::No,
        }
    }

    pub fn list(&self, sec: Section) -> &[String] {
        self.by.get(&sec).map_or(&[], Vec::as_slice)
    }

    pub fn task(&self, id: &str) -> Option<&Value> {
        self.tasks.rows.get(id)
    }

    /// The open task's id, or the member's, or "" anywhere else: whose draft the prompt box holds.
    /// This page has a prompt box.
    #[must_use]
    pub fn writes_here(&self) -> bool {
        matches!(self.page, Page::New | Page::Task(_) | Page::Member(_))
    }

    pub fn draft_key(&self) -> &str {
        match &self.page {
            Page::Task(id) | Page::Member(id) => id,
            _ => "",
        }
    }

    /// Another page. What goes with the words in a box (a goal, a time, folders) stays with that box.
    pub fn turn_to(&mut self, page: Page) {
        let was = self.draft_key().to_owned();
        self.page = page;
        if self.draft_key() != was {
            let now = self.draft_key().to_owned();
            let mine = self.extras.remove(&now).unwrap_or_default();
            self.extras.insert(was, std::mem::replace(&mut self.extra, mine));
        }
    }

    /// What a new task's command is for: the send being made, from the page it was sent from.
    pub fn created(&self) -> For {
        let n = self.past.n;
        For::Created(n, self.past.sent.iter().find(|x| x.n == n).map_or_else(|| self.page.clone(), |x| x.page.clone()))
    }

    /// A task you began is there: it opens, unless you've gone on to something else by then.
    pub fn came(&mut self, n: u64, from: &Page, id: &str) {
        if id.is_empty() {
            return;
        }
        let key = self.draft_key();
        let writing =
            n > 0 && (self.past.on_way.iter().any(|x| x.key == key) || self.drafts.get(key).is_some_and(|d| !d.text.trim().is_empty()));
        if self.page == *from && !writing {
            self.go(Page::Task(id.to_owned()));
        } else {
            self.say("Your task has started".to_owned());
        }
    }

    /// Whether a name is being typed: `@` and maybe more, with nothing offered yet.
    fn draft_ends_at(&self) -> bool {
        self.drafts.get(self.draft_key()).and_then(|d| d.text.split_whitespace().next_back()).is_some_and(|w| w.starts_with('@'))
    }

    /// What the next message on this task runs on.
    pub fn run_of(&self, id: &str) -> Pick {
        if let Some(r) = self.runs.get(id) {
            return Pick { mode: self.mode_of(id), ..r.clone() };
        }
        // a new side discussion runs as its task does until you pick
        let id = crate::beside::about(id).unwrap_or(id);
        let of = |k: &str| self.task(id).map_or_else(String::new, |t| s(t, k).to_owned());
        Pick { agent: of("agent"), model: of("model"), mode: of("mode"), effort: of("effort"), ..Pick::default() }
    }

    /// Picks it: for the open task's next messages, or for the next new task.
    pub fn run_on(&mut self, id: Option<&str>, agent: &str, model: &str, effort: &str) {
        let effort = if self.agents.iter().any(|a| a.id == agent && a.efforts.iter().any(|e| e == effort)) { effort } else { "" };
        let p = Pick { agent: agent.to_owned(), model: model.to_owned(), effort: effort.to_owned(), ..Pick::default() };
        if let Some(id) = id {
            let mode = self.runs.get(id).map_or_else(String::new, |r| r.mode.clone());
            self.runs.insert(id.to_owned(), Pick { mode, ..p });
        } else {
            let account = if self.pick.agent == p.agent { std::mem::take(&mut self.pick.account) } else { String::new() };
            self.pick = Pick { mode: self.pick.mode.clone(), project: self.pick.project.clone(), account, ..p };
            self.pick_kept = true;
            self.keep_pick();
        }
    }

    /// What a file says a task runs on: for this one, so what you pick next time stays yours.
    pub fn run_once(&mut self, agent: &str, model: &str, effort: &str) {
        self.pick = Pick {
            agent: agent.to_owned(),
            model: model.to_owned(),
            effort: effort.to_owned(),
            mode: self.pick.mode.clone(),
            project: self.pick.project.clone(),
            ..Pick::default()
        };
        self.pick_kept = true;
    }

    pub fn draft(&mut self) -> Option<&mut TextEdit> {
        let k = self.draft_key().to_owned();
        Some(self.drafts.entry(k).or_insert_with(|| TextEdit::new("")))
    }

    #[allow(clippy::too_many_lines)] // what each part of a page forgets as you leave it
    pub fn go(&mut self, page: Page) {
        self.anywhere.went = true;
        if self.page == page {
            self.drawer = false;
            return self.tiles_same();
        }
        self.pad_left();
        self.pad.back = false;
        // from one task on screen to another: neither was left
        let within = self.tiles_go(&page);
        if !within {
            self.left_page();
            self.tiles.full = false;
        }
        // what a face said while you pointed at it goes with the page you left
        (self.nav.card, self.nav.want) = (None, None);
        if let Page::Task(id) = &self.page {
            self.before = Some(id.clone());
        }
        if let Page::Task(id) = &page {
            crate::flip::visit(&mut self.visited, id);
            // its note has been answered
            crate::native::tell("removeDelivered", &json!({ "notifications": [{ "id": id }] }));
        }
        self.pieces.clear();
        (self.change.asking, self.change.open) = (false, None);
        self.end_design();
        self.note_layout();
        // a discussion is its own task's: the next one shows its changes
        let on_side = self.panel.tab == Some(crate::panel::Tab::Side) && !self.narrow.get();
        self.leave_beside();
        if on_side {
            self.panel.tab = Some(crate::panel::Tab::Review);
        }
        self.leave_talks();
        self.unfollow();
        let turns = std::mem::take(&mut self.turns);
        let dirty = std::mem::take(&mut self.dirty);
        if let Some(t) = self.open.take() {
            if within {
                self.tiles.seats.insert(t.task.clone(), crate::beside::Seat { t, turns, dirty, settled: true });
            } else {
                self.put_by(t, turns);
            }
        }
        if let (Some(id), Page::Task(_)) = (self.before.clone(), &self.page) {
            let mine = self.unsaved();
            if !mine.is_empty() {
                self.left.insert(id, mine);
            }
        }
        let was = self.panel.next();
        let was = std::mem::replace(&mut self.panel, was);
        if let Some(id) = self.page_task().filter(|id| self.stands(id)) {
            self.tiles.outs.insert(id.to_owned(), was);
        }
        if !within {
            self.pics.clear();
            self.films.clear();
            self.covers.clear();
            self.opened.clear();
            self.longer.clear();
        }
        self.end_mini();
        self.zoom = None;
        self.watching = None;
        self.to_run = None;
        self.spot.open(&page);
        self.end_seek();
        self.hover = None;
        self.pop = None;
        self.back = None;
        self.find = None;
        self.ask = None;
        self.shut_sheet();
        (self.card, self.keys_of, self.taking, self.shown, self.whole) = (None, None, None, None, false);
        self.suggest = None;
        self.drawer = false;
        if let Page::Member(id) = &page {
            self.drafts.entry(id.clone()).or_insert_with(|| TextEdit::new(""));
        }
        match &page {
            // it's in sight in the sidebar too, wherever you came to it from
            Page::Task(id) => self.reveal = Some(format!("tasks/{id}")),
            Page::Calls => self.link.cmd("crew.list", json!({}), For::Crew),
            Page::Crew | Page::Member(_) => {
                self.link.cmd("crew.list", json!({}), For::Crew);
                self.link.cmd("crew.graph", json!({}), For::Hands);
            }
            Page::Scheduled => self.ask_autos(),
            Page::Pad => self.open_pad(),
            Page::Repo(p) => {
                self.repo_q = TextEdit::new("");
                self.read_repo(&p.clone());
            }
            Page::Saved(p, id) => {
                let a = json!({ "repo": self.repo_of(p), "id": id });
                self.read("report", "history.report", a);
            }
            Page::Settings(p) => self.open_part(*p),
            Page::Stuff | Page::App(_) => self.open_stuff(),
            Page::Piece(id) => self.start_piece(id, None),
            Page::New => self.home_pieces(),
            _ => {}
        }
        if let Page::Task(id) = &page {
            if let Some(b) = self.tiles.seats.remove(id) {
                (self.open, self.turns, self.dirty) = (Some(b.t), b.turns, b.dirty);
            } else {
                self.wake_for(id);
                self.on(id).watch(format!("session:{id}"), true);
                let (open, turns) = self.from_kept(id);
                (self.open, self.turns) = (Some(open), turns);
            }
            if let Some(was) = self.tiles.outs.remove(id) {
                self.panel = self.panel.with(was);
            }
            self.panel.by = self.left.remove(id).unwrap_or_default();
            self.drafts.entry(id.clone()).or_insert_with(|| TextEdit::new(""));
            if self.task(id).is_some_and(|t| t.get("unread").and_then(Value::as_bool) == Some(true)) {
                self.on(id).cmd("runtime.markRead", json!({ "id": id, "unread": false }), For::Other);
            }
        }
        self.turn_to(page);
        self.seat();
        self.come_layout();
        self.home_pieces();
        self.past.versus.clear();
        self.read_runs();
        self.read_trace();
        self.look_watch();
        self.keep();
    }

    /// Stops hearing of a task and keeps it as it was.
    pub fn put_by(&mut self, mut t: Transcript, turns: Vec<Turn>) {
        let link = self.on(&t.task).clone();
        link.watch(format!("session:{}", t.task), false);
        if t.has_stubs() {
            link.watch(format!("session:{}/all", t.task), false);
        }
        t.live = None;
        self.kept.push((t, turns));
        if self.kept.len() > KEPT {
            self.kept.remove(0);
        }
    }

    pub fn from_kept(&mut self, id: &str) -> (Transcript, Vec<Turn>) {
        match self.kept.iter().position(|(t, _)| t.task == *id) {
            Some(i) => self.kept.remove(i),
            None => (Transcript::new(id), Vec::new()),
        }
    }

    /// The turns are worked out again when a setting changes how they show.
    pub fn redraws(&mut self, key: &str) {
        if key == wisp_view::themes::THEME {
            self.themed();
        }
        if matches!(key, "settings.chatFeed" | "settings.chatThinking") {
            self.dirty = Dirty::All;
            self.kept.clear();
            if let Some(b) = &mut self.beside {
                b.dirty = Dirty::All;
            }
            for b in self.talks.values_mut().chain(self.tiles.seats.values_mut()) {
                b.dirty = Dirty::All;
            }
        }
    }

    /// Everything that came since the last frame. True: something to draw.
    pub fn poll(&mut self) -> bool {
        let far = self.poll_native() | self.poll_pocket() | self.poll_far();
        let news = self.link.take();
        let web = self.poll_web()
            | self.poll_app()
            | self.poll_pieces()
            | self.poll_scenes()
            | self.poll_mini()
            | self.poll_live()
            | self.poll_watch()
            | self.poll_device()
            | self.look_launch();
        #[cfg(target_arch = "wasm32")]
        let pasted = self.poll_pasted();
        #[cfg(not(target_arch = "wasm32"))]
        let pasted = false;
        #[cfg(target_arch = "wasm32")]
        self.poll_own_pages();
        self.stuff_due();
        self.words_due();
        self.skip_due();
        let uses = self.uses_due();
        let carded = self.card_due();
        self.lens_due();
        self.pad_due();
        self.listen_due();
        self.oncall_due();
        // "12 min ago" is true for a minute
        let minute = now_ms() / 60_000;
        let old = std::mem::replace(&mut self.minute, minute) != minute;
        if old {
            self.link.wake_in(60);
        }
        if self.page == Page::New {
            self.look_spare();
        }
        let flip = self.flip_waited() | self.numbers_waited() | self.pics.read();
        // in a browser a diagram is laid out aside, and is here once this has gone up
        let laid = rune_kit::mermaid::web_ready_generation();
        let drew = std::mem::replace(&mut self.laid, laid) != laid;
        let late = self.past.gone_late(now_ms()) | self.one_moment();
        self.hear(news) || far || web || old || flip || late || carded || uses || pasted || drew
    }

    fn conn_is(&mut self, c: Conn) {
        // asked each time it's back: what they say may have changed while it was away
        if c == Conn::Live && self.conn != Conn::Live {
            self.link.cmd("runtime.agents", json!({}), For::Agents);
            self.link.cmd("settings.list", json!({}), For::Settings);
            self.ask_declared("project");
            self.follow(crate::boxes::TOPIC, "launches");
            self.follow(crate::desk::HARNESSES, "agents");
            self.follow("plugin:wisp.telemetry:state", "ratings");
            self.follow("machines", "computers");
            self.follow("plugin:wisp.update:state", "update");
            self.follow(crate::ui::ASKING, "pairs");
            self.read("update", "update.view", json!({}));
            self.link.cmd("crew.list", json!({}), For::Crew);
            self.link.cmd("machines.list", json!({}), For::Machines);
            self.pages_back();
        }
        if c == Conn::Live {
            self.pocket.since = None;
        } else if self.conn == Conn::Live {
            self.pocket.since = Some(crate::sys::Instant::now());
            self.link.wake_in(3);
            self.went_quiet();
        }
        self.conn = c;
    }

    pub fn hear(&mut self, news: Vec<News>) -> bool {
        let drew = !news.is_empty();
        let mut list = false;
        for n in news {
            match n {
                News::Here(st) => self.here_is(st),
                News::Serves(pid, new) => self.serves(pid, new),
                News::Named(name) => self.here.called = name,
                News::State(c) => self.conn_is(c),
                News::Snapshot(topic, rows) => match topic.as_str() {
                    "list" => {
                        self.tasks.fold(Some(rows), Vec::new());
                        self.join_all();
                        self.loaded = true;
                        self.take_shared();
                        self.wants.clear();
                        self.look_wants();
                        self.wonder_olds();
                        list = true;
                    }
                    "config" => {
                        self.tasks.fold_task_order(Some(&rows), &[]);
                        self.conf = rows.iter().filter(|r| r.e == "setting").map(|r| (r.id.clone(), r.v.clone())).collect();
                        self.said.clone_from(&self.conf);
                        self.themed();
                        self.notify = rows.iter().any(|r| r.e == "setting" && r.id == NOTIFY && on(&r.v));
                        self.pair_push();
                        self.tasks.projects.fold_on(None, Some(rows), Vec::new());
                        // the sidebar and answers name what's kept there
                        self.read("stuff", "stuff.list", json!({}));
                        self.read_worn();
                        self.ask_account();
                        self.look_wants();
                        list = true;
                    }
                    t if self.follows.iter().any(|f| f.0 == t) => {
                        self.rows.retain(|k, _| k.0 != t);
                        self.rows.extend(rows.into_iter().map(|r| ((t.to_owned(), r.e, r.id), r.v)));
                        self.moved(&[t.to_owned()]);
                    }
                    t => {
                        let t = t.strip_prefix("session:").unwrap_or(t);
                        let (id, all) = t.strip_suffix("/all").map_or((t, false), |x| (x, true));
                        let link = self.on(id).clone();
                        let seat = self.beside.as_mut().map(|b| (&mut b.t, &mut b.dirty));
                        let main = self.open.as_mut().map(|o| (o, &mut self.dirty));
                        let talks = self.talks.values_mut().chain(self.tiles.seats.values_mut()).map(|b| (&mut b.t, &mut b.dirty));
                        if let Some((o, dirty)) = main.into_iter().chain(seat).chain(talks).find(|x| x.0.task == id) {
                            o.snapshot(rows);
                            // the first look is the latest turns; the older ones' answers and steps come right after,
                            // once: from there the window's own news keeps them current
                            if all || o.has_stubs() {
                                link.watch(format!("session:{id}/all"), !all);
                            }
                            *dirty = Dirty::All;
                        }
                    }
                },
                News::Ops(ops) => list |= self.ops(ops),
                News::Live(v) => {
                    let more = self.talks.values_mut().chain(self.tiles.seats.values_mut()).map(|b| &mut b.t);
                    for o in self.open.iter_mut().chain(self.beside.as_mut().map(|b| &mut b.t)).chain(more) {
                        o.live = LiveText::frames(o.live.take(), &v, &o.task);
                    }
                }
                News::Plugins => self.plugins_changed(),
                News::Told(v) => self.told(&v),
                News::Heard(n, h) => self.words_came(n, h),
                News::Ear(run, who, says) => self.listen_says(run, who, says),
                News::Call(n, said) => self.called(n, *said),
                News::Answer(why, r) => self.answered(why, r),
                News::Term(key, said) => self.term_said(key, &said),
                News::Bytes(key, r) => self.pic_came(&key, r),
                News::Taken(then, r) => (then.0)(self, r),
            }
        }
        list |= self.call_home();
        if list {
            self.arrange();
            self.look_watch();
            self.look_outage();
            self.first_project();
            self.tell_app();
            self.open_forks();
            if self.loaded {
                self.back_on();
            }
            // a member's last job is in their own record, written as it ends
            if matches!(self.page, Page::Crew | Page::Member(_)) {
                self.link.cmd("crew.list", json!({}), For::Crew);
            }
        }
        self.open_begun();
        self.read_runs();
        self.read_trace();
        self.look_calls();
        self.read_turns();
        self.read_ends();
        self.read_ways_out();
        self.read_wants();
        self.check_beside();
        self.check_tiles();
        self.read_panel();
        self.cut_gone() | self.old_toasts() || drew
    }

    /// Words are the note's that listens, or what you dictate.
    fn words_came(&mut self, n: u64, h: crate::voice::Heard) {
        if let Some(h) = self.listen_heard(n, h) {
            self.dictated(n, h);
        }
    }

    /// A new task starts in the project you were last in, until you pick another.
    fn first_project(&mut self) {
        if self.picked || !self.pick.project.is_empty() {
            return;
        }
        let list = &self.tasks.projects.list;
        let last =
            self.tasks.rows.values().filter_map(|t| Some((wisp_view::model::updated(t), project_of_row(t, list)?))).max_by_key(|x| x.0);
        if let Some((_, p)) = last {
            self.pick.project = p.id.clone();
            self.picked = true;
        }
    }

    /// Shows a setting as the wisp has it.
    pub(crate) fn as_said(&mut self, key: &str) {
        match self.said.get(key) {
            Some(v) => self.conf.insert(key.to_owned(), v.clone()),
            None => self.conf.remove(key),
        };
    }

    /// A setting changed somewhere: here, in another window, or by the wisp itself. One that was there comes as what
    /// changed in it.
    fn setting_came(&mut self, op: &EntityOp) {
        match &op.change {
            Change::Upsert { v } => {
                self.said.insert(op.id.clone(), v.clone());
            }
            Change::Patch { ops } => {
                let _ = wisp_protocol::apply_patch(self.said.entry(op.id.clone()).or_default(), ops);
            }
            Change::Del => {
                self.said.remove(&op.id);
            }
            Change::Append { .. } => return,
        }
        // moved again since: the last move stays on the screen until the wisp has it
        if op.id == crate::order::PROJECTS && self.moving.0 > 0 {
            self.moving.1 = true;
            return;
        }
        self.as_said(&op.id);
        if op.id == wisp_view::themes::THEME {
            self.themed();
        }
        if op.id == NOTIFY {
            self.notify = self.conf.get(NOTIFY).is_some_and(on);
            if self.notify {
                self.pair_push();
            } else {
                self.unpair_push();
            }
        }
        self.redraws(&op.id);
    }

    fn ops(&mut self, ops: Vec<EntityOp>) -> bool {
        let (mut list, mut config, mut mine) = (Vec::new(), Vec::new(), Vec::new());
        self.open_hears(&ops);
        if !self.past.steered.is_empty() {
            let news: Vec<Value> = ops.iter().filter_map(|o| serde_json::to_value(&o.change).ok()).collect();
            self.past.steered.retain(|(_, words)| !news.iter().any(|v| took(v, words)));
        }
        for op in ops {
            match op.topic.as_str() {
                "list" => list.push(op),
                "config" => config.push(op),
                _ => mine.push(op),
            }
        }
        let mut moved = !config.is_empty();
        if !list.is_empty() {
            // a working task says something many times a second; the list is sorted again only when one changes place
            let ids: BTreeSet<String> = list.iter().map(|o| o.id.clone()).collect();
            let places = |t: &Tasks| ids.iter().map(|id| t.place(id)).collect::<Vec<_>>();
            let before = places(&self.tasks);
            let was: Vec<_> = ids.iter().map(|id| (id.clone(), self.stood(id))).collect();
            let at: Vec<String> = ids.iter().filter(|id| self.at_it(id)).cloned().collect();
            self.tasks.fold(None, list);
            self.rewant(ids.iter());
            self.tell_acts(&was, &at);
            self.heard(was);
            // it's over: what it didn't take goes on as a message of its own
            let rows = &self.tasks.rows;
            self.past.steered.retain(|(id, _)| rows.get(id).is_some_and(|t| matches!(s(t, "state"), "running" | "starting")));
            let after = places(&self.tasks);
            moved |= before != after;
            // the task you're on goes down the list as it finishes: it stays in sight
            if let Page::Task(on) = &self.page
                && ids
                    .iter()
                    .zip(before.iter().zip(&after))
                    .any(|(id, (was, now))| id == on && was.is_some() && was.as_ref().map(|p| p.0) != now.as_ref().map(|p| p.0))
            {
                self.reveal = Some(format!("tasks/{on}"));
            }
        }
        if !config.is_empty() {
            for op in config.iter().filter(|o| o.e == "setting") {
                self.setting_came(op);
            }
            self.tasks.fold_task_order(None, &config);
            self.tasks.projects.fold_on(None, None, config);
        }
        if !self.follows.is_empty() && !mine.is_empty() {
            let topics: Vec<String> = mine.iter().map(|o| o.topic.as_str().to_owned()).collect();
            self.fold_rows(&mine);
            self.moved(&topics);
        }
        moved
    }

    /// The wisp took it. On its way into a working turn it's kept in sight: an agent may not take it at once.
    fn went(&mut self, n: u64, id: &str, text: &str, v: &Value) {
        self.past.took(n);
        if v.get("joins") != Some(&Value::Bool(true)) {
            return;
        }
        let words = text.lines().next().unwrap_or_default().to_owned();
        let there = self.open_of(id).is_some_and(|t| t.of("event").chain(t.of("turn")).any(|v| took(v, &words)));
        if !there {
            self.past.steered.push((id.to_owned(), words));
        }
    }

    /// The tasks on screen take in what's theirs.
    pub fn open_hears(&mut self, ops: &[EntityOp]) {
        if let Some(o) = &mut self.open {
            take_in(o, &mut self.dirty, ops);
        }
        if let Some(b) = &mut self.beside {
            take_in(&mut b.t, &mut b.dirty, ops);
        }
        for b in self.talks.values_mut().chain(self.tiles.seats.values_mut()) {
            take_in(&mut b.t, &mut b.dirty, ops);
        }
    }

    fn answered(&mut self, why: For, r: Result<Value, String>) {
        if let For::Created(n, _) | For::Sent(n, ..) = &why {
            let task = if let For::Sent(_, id, _) = &why { id.as_str() } else { "" };
            self.past.answered(*n, task);
            self.soon_answered(*n, task, &r);
        }
        match (why, r) {
            (For::Agents, Ok(v)) => {
                self.agents = v
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|a| a.get("available").and_then(Value::as_bool) == Some(true))
                    .map(|a| Agent {
                        out: a.get("signedIn") == Some(&Value::Bool(false)),
                        hints: a.get("models").and_then(Value::as_array).into_iter().flatten().map(|m| s(m, "hint").to_owned()).collect(),
                        efforts: a
                            .get("efforts")
                            .and_then(Value::as_array)
                            .into_iter()
                            .flatten()
                            .filter_map(|x| x.as_str().map(str::to_owned))
                            .collect(),
                        varies: a
                            .get("variants")
                            .and_then(Value::as_array)
                            .into_iter()
                            .flatten()
                            .filter_map(|x| x.as_str().map(str::to_owned))
                            .collect(),
                        id: s(a, "id").to_owned(),
                        name: s(a, "name").to_owned(),
                        models: a
                            .get("models")
                            .and_then(Value::as_array)
                            .into_iter()
                            .flatten()
                            .map(|m| (s(m, "id").to_owned(), s(m, "label").to_owned()))
                            .collect(),
                    })
                    .collect();
                if self.pick.agent.is_empty()
                    && let Some(a) = self.agents.iter().find(|a| !a.out).or_else(|| self.agents.first())
                {
                    self.pick.agent.clone_from(&a.id);
                }
                self.last_pick();
            }
            (why @ (For::Files(_) | For::File(_) | For::Prs(_)), r) => self.panel_came(why, r),
            (For::Then(f), r) => {
                if let Some(f) = f.take() {
                    f(self, r);
                }
            }
            (For::Said(words), Ok(_)) if words.is_empty() => {}
            (For::Said(words), Ok(_)) => self.say(words),
            (For::Said(_), Err(e)) => self.say(e),
            (For::Started(key), r) => self.term_started(key, r),
            (For::Run(id), r) => self.run_info(&id, r),
            (For::Shot(id, n), r) => self.shot_up(&id, n, r),
            (For::Found(q), Ok(v)) => self.found(&q, &v),
            (For::Uploaded(key, n), r) => self.attached(&key, n, r),
            (For::Created(n, from), Ok(v)) => {
                self.past.took(n);
                self.ask_notes();
                self.came(n, &from, v.pointer("/session/id").and_then(Value::as_str).unwrap_or_else(|| s(&v, "id")));
            }
            (For::Read(key), r) => self.read_came(&key, r),
            (For::Did { cmd, said, again }, r) => self.did(&cmd, said, &again, r),
            (For::Sent(n, id, text), Ok(v)) => self.went(n, &id, &text, &v),
            (For::Sent(n, id, text), Err(e)) => {
                if self.past.sent.iter().any(|x| x.n == n) {
                    return self.sent_back(n, e);
                }
                let d = self.drafts.entry(id).or_insert_with(|| TextEdit::new(""));
                if d.text.is_empty() {
                    *d = TextEdit::new(text);
                }
                self.refused(e);
            }
            (For::Created(n, _), Err(e)) => self.sent_back(n, e),
            (For::Moved(id, _), Ok(_)) => {
                if self.settling.remove(&id) {
                    self.look_left(&id);
                }
            }
            (For::Moved(id, was), Err(e)) => {
                self.settling.remove(&id);
                // it didn't happen, so there's nothing to take back
                self.toasts.retain(|t| !matches!(&t.undo, Some(Undo::Task(of, _)) if *of == id));
                let name: String = s(&was, "title").chars().take(48).collect();
                self.tasks.rows.insert(id, *was);
                self.arrange();
                self.say(if e == crate::link::GONE { format!("“{name}” is as it was: can't reach {}", self.home_said()) } else { e });
            }
            (For::Other, Err(e)) => self.refused(e),
            (why, r) => self.page_came(why, r),
        }
    }

    pub fn ask_crew(&mut self) {
        self.link.cmd("crew.list", json!({}), For::Crew);
    }

    fn crew_came(&mut self, r: Result<Value, String>) {
        match r {
            Ok(v) => {
                self.crew = v.as_array().cloned().unwrap_or_default();
                self.crew_bad.clear();
            }
            Err(e) => self.crew_bad = e,
        }
    }

    /// What was asked on the side is answered: it takes the place of the question.
    fn aside_came(&mut self, id: &str, q: &str, r: Result<Value, String>) {
        let left = self.kept.iter_mut().map(|(t, _)| t);
        for o in self.open.as_mut().into_iter().chain(left).filter(|o| o.task == id) {
            if let Some(i) = o.asked.iter().position(|x| s(x, "id").is_empty() && s(x, "question") == q) {
                o.asked.remove(i);
            }
            o.asked.extend(r.as_ref().ok().cloned());
        }
        if let Err(e) = r {
            self.say(e);
        }
    }

    /// What the crew, the plans, the settings and the prompt's lists asked for.
    fn page_came(&mut self, why: For, r: Result<Value, String>) {
        match (why, r) {
            (For::Crew, v) => self.crew_came(v),
            (For::Hands, Ok(v)) => {
                self.hands = v
                    .get("edges")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .map(|e| (s(e, "from").to_owned(), s(e, "to").to_owned()))
                    .collect();
            }
            (For::Joined, Ok(v)) => {
                self.link.cmd("crew.list", json!({}), For::Crew);
                let id = s(&v, "id");
                if !id.is_empty() {
                    self.go(Page::Member(id.to_owned()));
                }
            }
            (For::CrewMoved, Ok(_)) => self.link.cmd("crew.list", json!({}), For::Crew),
            (For::Copied, Ok(v)) => {
                let words =
                    if s(&v, "text").is_empty() { serde_json::to_string_pretty(&v).unwrap_or_default() } else { s(&v, "text").to_owned() };
                self.clip = Some(words);
                self.say("Copied. Anyone with wisp can import it".to_owned());
            }
            (For::Resume, Ok(v)) => {
                self.clip = Some(s(&v, "command").to_owned());
                self.say("Copied. Run it in a terminal".to_owned());
            }
            (For::Names(k), Ok(v)) => {
                let all = v.get("files").and_then(Value::as_array).into_iter().flatten();
                self.names.insert(k, all.filter_map(|x| x.as_str().map(str::to_owned)).collect());
                self.lay_tree();
                if self.suggest.is_some() || self.draft_ends_at() {
                    self.suggest();
                }
            }
            (For::Names(k), Err(_)) => drop(self.names.remove(&k)),
            (For::Aside(id, q), r) => self.aside_came(&id, &q, r),
            (For::TakeOver(id), Ok(v)) if self.page == Page::Task(id.clone()) => self.run_here(s(&v, "command")),
            (For::Restored | For::TakeOver(_), Err(e)) => self.say(e),
            (For::Restored, Ok(v)) => {
                self.panel.seen = Value::Null;
                self.read_panel();
                let done = v.get("restored") == Some(&Value::Bool(true));
                self.say(
                    if done {
                        "The files are as they were before it"
                    } else {
                        "Nothing to go back to: this message has no copy of the files"
                    }
                    .to_owned(),
                );
            }
            (For::Again(id), Ok(v)) => self.again(&id, &v),
            (For::Machines, Ok(v)) => self.machines_came(&v),
            (For::Awake(_), Ok(_)) => self.link.cmd("machines.list", json!({}), For::Machines),
            (For::Awake(id), Err(e)) => {
                if self.place == Place::Far(id) {
                    self.place = Place::Here;
                }
                self.say(e);
            }
            (For::Plans, Ok(v)) => {
                if let Some(l) = v.as_array() {
                    self.plans.clone_from(l);
                } else {
                    self.link.cmd("later.plans", json!({}), For::Plans);
                }
            }
            (For::Settings, Ok(v)) => {
                if let Some(l) = v.as_array() {
                    self.settings.clone_from(l);
                    for x in l.iter().filter(|x| !x.get("value").unwrap_or(&Value::Null).is_null()) {
                        self.conf.insert(s(x, "key").to_owned(), json!({ "value": x["value"] }));
                    }
                    self.themed();
                    self.last_pick();
                } else {
                    self.link.cmd("settings.list", json!({}), For::Settings);
                }
            }
            (For::Issues, r) => match r {
                Ok(v) => {
                    self.issues = v.get("issues").and_then(Value::as_array).cloned().unwrap_or_default();
                    self.issue_more = ["linear", "jira"].map(|k| v.get(k) == Some(&Value::Bool(true)));
                    s(&v, "fix").clone_into(&mut self.issue_fix);
                    self.issues_say = if s(&v, "error").is_empty() { "No open issues".to_owned() } else { s(&v, "error").to_owned() };
                }
                Err(e) => self.issues_say = e,
            },
            (For::Joined | For::CrewMoved | For::Plans | For::Settings | For::Resume | For::Again(_) | For::Copied, Err(e)) => {
                self.refused(e);
            }
            _ => {}
        }
    }

    /// What was changed here before the wisp said no is read again as it is.
    pub fn refused(&mut self, e: String) {
        match self.page {
            Page::Settings(_) => self.link.cmd("settings.list", json!({}), For::Settings),
            Page::Crew | Page::Member(_) => self.link.cmd("crew.list", json!({}), For::Crew),
            _ => {}
        }
        self.say(e);
    }

    /// A member's check-ins are one line, and so are the runs of one job: the one that asks, else the first. The others
    /// follow it when it's opened.
    fn one_line_each(&mut self, project: &str, ids: Vec<String>) -> Vec<String> {
        let mut by: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for id in &ids {
            if let Some(k) = self.task(id).and_then(alike) {
                by.entry(k.to_owned()).or_default().push(id.clone());
            }
        }
        by.retain(|_, x| x.len() > 1);
        if by.is_empty() {
            return ids;
        }
        let mut out = Vec::with_capacity(ids.len());
        for id in ids {
            let title = self.task(&id).and_then(alike).unwrap_or_default().to_owned();
            // its line stands where the first of them was
            if let Some(all) = by.get_mut(&title) {
                if all.is_empty() {
                    continue;
                }
                let mut all = std::mem::take(all);
                if let Some(i) = all.iter().position(|x| self.need.contains(x)) {
                    let asks = all.remove(i);
                    all.insert(0, asks);
                }
                let key = (format!("same-{project}-{title}"), 0);
                let open = self.opened.contains(&key);
                self.same.insert(all[0].clone(), (all.len(), open, key));
                out.extend(all.into_iter().take(if open { usize::MAX } else { 1 }));
            } else {
                out.push(id);
            }
        }
        out
    }

    /// Shows or puts away the check-ins behind this line.
    pub fn fold_same(&mut self, id: &str) {
        let Some((_, _, key)) = self.same.get(id).cloned() else { return };
        if !self.opened.remove(&key) {
            self.opened.insert(key);
        }
        self.arrange();
    }

    /// The sections and the sidebar's lines: settled, archived and For later tasks have no line in it.
    pub fn arrange(&mut self) {
        // it went from somewhere else while you were being asked
        if matches!(&self.ask, Some(crate::menus::Ask::Delete(id) | crate::menus::Ask::Rename(id, _)) if self.loaded && self.task(id).is_none())
        {
            self.ask = None;
        }
        self.order_projects();
        let mut by: BTreeMap<Section, Vec<String>> = BTreeMap::new();
        let mut projects: BTreeMap<String, Vec<String>> = BTreeMap::new();
        let mut pinned: Vec<String> = Vec::new();
        // someone who left the crew has no list
        if self.nav.only.as_ref().is_some_and(|o| self.loaded && !self.crew.is_empty() && self.member(o).is_none()) {
            self.nav.only = None;
        }
        for (sec, id, t) in self.tasks.ordered(None) {
            // settled is out of sight, wherever it was settled and whether or not it's still pinned
            let sec = if sec == Section::Pinned && s(t, "state") == "done" { Section::Done } else { sec };
            // your call has its line from the start, though its agent is done after each answer; another device's has none
            let sec = if self.calls_on().any(|c| c.task == *id) { Section::Working } else { sec };
            if crate::ui::call::was(t) == Some(None) && !matches!(sec, Section::Working | Section::Done | Section::Archived) {
                continue;
            }
            by.entry(sec).or_default().push(id.clone());
            if self.nav.only.as_ref().is_some_and(|o| crate::crew::of(t) != o) {
                continue;
            }
            if sec == Section::Pinned {
                pinned.push(id.clone());
            } else if !matches!(sec, Section::Done | Section::Archived | Section::Later) {
                projects.entry(self.project(t)).or_default().push(id.clone());
            }
        }
        // where you put them leads; the rest sort themselves
        let rank: std::collections::HashMap<&str, usize> = self.tasks.order.iter().enumerate().map(|(i, x)| (x.as_str(), i)).collect();
        if !rank.is_empty() {
            for ids in projects.values_mut().chain(std::iter::once(&mut pinned)) {
                ids.sort_by_key(|id| rank.get(id.as_str()).copied().unwrap_or(usize::MAX));
            }
        }
        let mut projects: Vec<(String, Vec<String>)> = projects.into_iter().collect();
        let at: std::collections::HashMap<&str, usize> =
            self.tasks.projects.list.iter().enumerate().map(|(i, p)| (p.id.as_str(), i)).collect();
        // your own order, with what's in no project first; a folder you never added has its place in it too
        let put: std::collections::HashMap<String, usize> = self.project_order().into_iter().enumerate().map(|(i, x)| (x, i)).collect();
        let place = |of: Option<&usize>| of.copied().unwrap_or(usize::MAX);
        projects.sort_by_key(|(p, _)| (p != "No project", place(put.get(p)), place(at.get(p.as_str()))));
        let pinned = (!pinned.is_empty()).then(|| ("Pinned".to_owned(), pinned));
        self.by = by;
        self.back_later = crate::ui::lists::settled_until(self);
        self.need = crate::ui::home::in_need(self);
        self.under.clear();
        self.side.clear();
        self.same.clear();
        for (p, ids) in pinned.into_iter().chain(projects) {
            // with one in hand only the headings matter
            let shut = self.folded.contains(&p) || self.lifted().is_some();
            if shut {
                self.under.insert(p.clone(), (ids.len(), ids.iter().any(|id| self.need.contains(id))));
            }
            self.side.push(Side::Project(p.clone()));
            if !shut {
                let ids = self.one_line_each(&p, ids);
                self.side.extend(ids.into_iter().map(Side::Task));
            }
        }
        self.kids.clear();
        self.sides.clear();
        for (id, t) in &self.tasks.rows {
            if wisp_view::model::is_side(t) {
                self.sides.entry(s(t, "parentId").to_owned()).or_default().push(id.clone());
            } else if let Some(began) = t.pointer("/call/task").and_then(Value::as_str) {
                // a call from before ADR-0270, whose first job was a task apart: each is found from the other
                self.sides.entry(began.to_owned()).or_default().push(id.clone());
                if s(t, "parentId").is_empty() && began != id {
                    self.kids.entry(id.clone()).or_default().push(began.to_owned());
                }
            } else if !s(t, "calledFrom").is_empty() && s(t, "parentId").is_empty() {
                self.kids.entry(s(t, "calledFrom").to_owned()).or_default().push(id.clone());
            } else if !s(t, "parentId").is_empty() {
                self.kids.entry(s(t, "parentId").to_owned()).or_default().push(id.clone());
            }
        }
        for ids in self.kids.values_mut() {
            ids.sort_by_key(|id| self.tasks.rows.get(id).map_or(0, wisp_view::model::created));
        }
        for ids in self.sides.values_mut() {
            ids.sort_by_key(|id| std::cmp::Reverse(self.tasks.rows.get(id).map_or(0, wisp_view::model::created)));
        }
    }

    /// A project's name, from its folder.
    pub fn name_of_place(&self, path: &str) -> String {
        let known = self.tasks.projects.list.iter().find(|p| p.path == path).map(|p| p.id.clone());
        known.unwrap_or_else(|| path.trim_end_matches('/').rsplit('/').next().unwrap_or(path).to_owned())
    }

    pub fn project(&self, t: &Value) -> String {
        if let Some(p) = project_of_row(t, &self.tasks.projects.list) {
            return p.id.clone();
        }
        let named = s(t, "project");
        if !named.is_empty() {
            return named.to_owned();
        }
        if s(t, "cwd").contains("/scratch/01") {
            return "No project".to_owned();
        }
        s(t, "cwd").trim_end_matches('/').rsplit('/').next().filter(|x| !x.is_empty()).unwrap_or("No project").to_owned()
    }

    /// Reads again only the turns something came for: a step of the last turn costs the same in a long task as in a new one.
    fn read_turns(&mut self) {
        if let Some(o) = &self.open {
            reread(o, &mut self.turns, &mut self.dirty);
        }
        if let Some(b) = &mut self.beside {
            reread(&b.t, &mut b.turns, &mut b.dirty);
        }
        for b in self.talks.values_mut().chain(self.tiles.seats.values_mut()) {
            reread(&b.t, &mut b.turns, &mut b.dirty);
        }
        if !self.past.soon.is_empty() {
            self.soon_came();
        }
    }

    /// A task leaves Home and the sidebar at once; the wisp hears about it after, and Undo puts it back.
    fn leave(&mut self, id: &str, cmd: &str, args: Value, local: (&str, Value), said: &str) {
        let Some(was) = self.tasks.rows.get(id).cloned() else { return };
        if let Some(o) = self.tasks.rows.get_mut(id).and_then(Value::as_object_mut) {
            o.insert(local.0.to_owned(), local.1);
            if cmd == "runtime.setState" {
                without_wakes(o);
            }
            // a pinned one would stay in sight
            if o.remove("pinned") == Some(json!(true)) {
                self.on(id).cmd("runtime.pin", json!({ "id": id, "pinned": false }), For::Other);
            }
        }
        self.arrange();
        let next = self.up_next();
        self.on(id).cmd(cmd, args, For::Moved(id.to_owned(), Box::new(was.clone())));
        self.toast(said, Some(Undo::Task(id.to_owned(), was)));
        self.back = None;
        self.put_parts_away(id);
        if self.tiled() && self.tile(id) {
            self.put_tile_away(id);
        } else if self.page == Page::Task(id.to_owned()) {
            self.go(next);
        }
    }

    /// Where you go when the open task goes: on to the one its foot names. With no room for that name, Home says what's next.
    pub fn up_next(&self) -> Page {
        let next = if self.narrow.get() { None } else { crate::ui::home::needs(self).first().map(|x| x.0.clone()) };
        next.map_or(Page::New, Page::Task)
    }

    pub fn settle(&mut self, id: &str) {
        // the wisp would refuse it, by which time you'd be looking at another task
        if self.task(id).is_some_and(|t| s(t, "state") == "running") {
            return self.say("It is still working: stop it first".to_owned());
        }
        self.forget_return(id);
        let name: String = self.task(id).map_or("", |t| s(t, "title")).chars().take(48).collect();
        let said = if name.is_empty() { "Settled".to_owned() } else { format!("Settled “{name}”") };
        self.settling.insert(id.to_owned());
        self.leave(id, "runtime.setState", json!({ "id": id, "state": "done" }), ("state", json!("done")), &said);
    }

    /// Out of the way until then; its agent needing you brings it back sooner.
    pub fn park(&mut self, id: &str, back: Back) {
        let at = back_at(back, now_ms());
        let mark = json!({ "at": now_ms() });
        let said = at.map_or_else(|| "Saved for later".to_owned(), |at| format!("Back {}", lower(&clock::said(at, now_ms()))));
        self.leave(id, "runtime.forLater", json!({ "id": id, "forLater": true }), ("forLater", mark), &said);
        if let Some(at) = at {
            let a = json!({ "sessionId": id, "at": at, "text": SAVED, "remind": true });
            self.on(id).cmd("later.add", a, For::Other);
        }
    }

    /// Asks for a time in your own words.
    pub fn ask_time(&mut self, title: &str, go: &str, does: impl Fn(&mut Self, i64) + 'static, tx: &mut rune::Tx) {
        use crate::desk::{Kind, Sheet, field};
        let sheet = Sheet::new(title, go, move |a, v| match clock::read(s(&v, "at"), now_ms()) {
            Some(at) => does(a, at),
            None => a.sheet_says("Try “tomorrow at 9am”, “friday 8:30” or “in 2 hours”".to_owned()),
        });
        self.open_sheet(sheet.with(field("at", "When", Kind::Line).hint("tomorrow at 9am, friday 8:30, in 2 hours").must()), tx);
    }

    pub fn park_at(&mut self, id: &str, tx: &mut rune::Tx) {
        let id = id.to_owned();
        self.ask_time("Bring it back", "Save for later", move |a, at| a.park(&id, Back::At(at)), tx);
    }

    /// The reminder that would bring it back is dropped with it.
    fn forget_return(&self, id: &str) {
        for x in self.task(id).into_iter().flat_map(wisp_view::sections::later) {
            if x.get("remind").and_then(Value::as_bool) == Some(true) {
                self.on(id).cmd("later.cancel", json!({ "sessionId": id, "item": s(x, "id") }), For::Other);
            }
        }
    }

    /// Closes a heading of the sidebar over its tasks, or opens it: the next window has it so too.
    pub fn fold_project(&mut self, p: &str) {
        if !self.folded.remove(p) {
            self.folded.insert(p.to_owned());
        }
        self.arrange();
        self.keep();
    }

    /// Opens what's folded, or folds it.
    pub fn toggle_open(&mut self, key: &(String, u64)) {
        // what it shows opens under where you pressed
        self.spot.still = true;
        if !self.opened.remove(key) {
            self.opened.insert(key.clone());
        }
    }

    pub(crate) fn undo_leaving(&mut self, id: String, was: Value) {
        if self.task(&id).is_some_and(|t| wisp_view::sections::truthy(t, "forLater")) {
            self.forget_return(&id);
            self.on(&id).cmd("runtime.forLater", json!({ "id": id, "forLater": false }), For::Other);
        } else {
            self.on(&id).cmd("runtime.setState", json!({ "id": id, "state": s(&was, "state") }), For::Other);
            // settling dropped what its agent had scheduled
            for x in wisp_view::sections::later(&was).iter().filter(|x| s(x, "by") != "user") {
                let mut a = json!({ "sessionId": id, "at": x["at"], "text": x["text"], "by": x["by"] });
                if let Some(on) = x.get("waitingOn") {
                    a["waitingOn"] = on.clone();
                }
                self.on(&id).cmd("later.add", a, For::Other);
            }
        }
        self.not_left(&id);
        if wisp_view::sections::truthy(&was, "pinned") {
            self.on(&id).cmd("runtime.pin", json!({ "id": id, "pinned": true }), For::Other);
        }
        self.tasks.rows.insert(id.clone(), was);
        self.arrange();
        self.go(Page::Task(id));
    }

    /// Whether the sidebar is out of the way.
    pub fn side_shut(&self) -> bool {
        self.nav.shut
    }

    pub fn toggle_side(&mut self) {
        self.nav.shut = !self.nav.shut;
        self.keep();
    }

    /// Back into view from For later or Settled.
    pub fn bring_back(&mut self, id: &str) {
        let parked = self.list(Section::Later).iter().any(|x| x == id);
        if parked {
            self.forget_return(id);
            self.on(id).cmd("runtime.forLater", json!({ "id": id, "forLater": false }), For::Other);
        } else {
            if self.task(id).is_some_and(|t| wisp_view::sections::truthy(t, "archived")) {
                self.on(id).cmd("runtime.archive", json!({ "id": id, "archived": false }), For::Other);
            }
            self.forget_return(id);
            self.not_left(id);
            self.on(id).cmd("runtime.setState", json!({ "id": id, "state": "review" }), For::Other);
        }
        // it's back on Home before the wisp says so
        if let Some(o) = self.tasks.rows.get_mut(id).and_then(Value::as_object_mut) {
            if parked {
                o.remove("forLater");
            } else {
                o.insert("state".to_owned(), json!("review"));
                o.remove("archived");
            }
        }
        self.arrange();
        self.say(if parked { "Back under New task" } else { "Back in the list" }.to_owned());
    }

    /// Every finished task away at once.
    pub fn settle_all(&mut self, ids: &[String]) {
        for id in ids {
            let Some(was) = self.tasks.rows.get(id).cloned() else { continue };
            self.settling.insert(id.clone());
            if let Some(o) = self.tasks.rows.get_mut(id).and_then(Value::as_object_mut) {
                o.insert("state".to_owned(), json!("done"));
                without_wakes(o);
            }
            self.on(id).cmd("runtime.setState", json!({ "id": id, "state": "done" }), For::Moved(id.clone(), Box::new(was)));
        }
        self.arrange();
        self.say(format!("Settled {} tasks. They're in Settled if you want one back", ids.len()));
    }

    /// Stops it, once you know what else that stops.
    pub fn ask_stop(&mut self, id: &str) {
        let live = self.kids.get(id).into_iter().flatten().filter(|k| self.task(k).is_some_and(|t| s(t, "state") == "running")).count();
        let (title, note) = match live {
            0 => return self.stop(id),
            1 => ("Stop it and its helper?", "The one helping it stops too.".to_owned()),
            n => ("Stop it and its helpers?", format!("The {n} helping it stop too.")),
        };
        let id = id.to_owned();
        self.sure(title, &note, "Stop", move |s| s.stop(&id));
    }

    pub fn stop(&mut self, id: &str) {
        if self.is_stopping(id) {
            return;
        }
        self.stopping.insert(id.to_owned(), Instant::now());
        self.link.wake_in(crate::ends::TRIES.as_secs() + 1);
        let me = id.to_owned();
        self.then(id, "runtime.stop", json!({ "id": id }), move |a, r| {
            if let Err(e) = r {
                a.stopping.remove(&me);
                a.say(e);
            }
        });
    }

    /// The names of an agent and its model as people write them.
    pub fn named(&self, agent: &str, model: &str) -> (String, String) {
        let a = self.agents.iter().find(|a| a.id == agent);
        let name = a.map_or_else(|| if agent == "auto" { "Auto" } else { agent }.to_owned(), |a| a.name.clone());
        let m = a.and_then(|a| a.models.iter().find(|m| m.0 == model && !m.0.is_empty())).map_or_else(|| model.to_owned(), |m| m.1.clone());
        (name, m)
    }
}

/// Reads a task's turns again: only the ones something came for.
fn reread(o: &Transcript, turns: &mut Vec<Turn>, dirty: &mut Dirty) {
    match std::mem::take(dirty) {
        Dirty::No => {}
        Dirty::All => {
            let session = o.session();
            *turns = o.turns().iter().map(|t| read_turn(&session, t)).collect();
        }
        Dirty::Turns(ids) => {
            let session = o.session();
            for id in ids {
                let Some(t) = o.turn(&id) else { continue };
                let turn = read_turn(&session, &t);
                if let Some(at) = turns.iter().rposition(|x| x.id == id) {
                    turns[at] = turn;
                } else {
                    let at = turns.partition_point(|x| x.idx <= turn.idx);
                    turns.insert(at, turn);
                }
            }
        }
    }
}

pub fn read_turn(session: &Value, t: &Value) -> Turn {
    let pick = |k: &str| if s(t, k).is_empty() { s(session, k).to_owned() } else { s(t, k).to_owned() };
    let started = t.get("started_at").and_then(Value::as_i64).unwrap_or(0);
    let call = crate::sender::on_call(session, t);
    let (who, prompt) = if call { crate::sender::heard(s(t, "prompt")) } else { crate::sender::of(t) };
    Turn {
        id: s(t, "id").to_owned(),
        idx: t.get("idx").and_then(Value::as_i64).unwrap_or(0),
        prompt,
        replies: who != crate::sender::Who::Wisp && wisp_view::model::replies(s(t, "by")),
        who,
        by: By { agent: pick("agent"), model: pick("model"), at: started },
        status: s(t, "status").to_owned(),
        took: t.get("ended_at").and_then(Value::as_i64).map(|e| e - started).filter(|n| *n > 0 && started > 0),
        tokens: ["/stats/inputTokens", "/stats/cacheTokens", "/stats/outputTokens"]
            .iter()
            .filter_map(|k| t.pointer(k).and_then(Value::as_i64))
            .sum(),
        answer: if call { unmarked(s(t, "answer")) } else { without_blocks(s(t, "answer")) },
        blocks: t.pointer("/presentation/blocks").and_then(Value::as_array).cloned().unwrap_or_default(),
        changes: t.pointer("/ext/wisp.runtime/changes").and_then(Value::as_array).cloned().unwrap_or_default(),
        edits: OnceCell::new(),
        apps: t.pointer("/ext/wisp.apps").and_then(Value::as_object).cloned().unwrap_or_default(),
        ends: crate::ends::ends(t),
        context: t.pointer("/ext/wisp.runtime/context").cloned().unwrap_or_default(),
        sent: t.get("attachments").and_then(Value::as_array).cloned().unwrap_or_default(),
        feed: OnceCell::new(),
    }
}

impl Turn {
    /// Whether its question `q` still waits, `all` being its task's turns.
    pub fn waits(&self, q: &Value, all: &[Self]) -> bool {
        let later = all.iter().filter(|t| t.idx > self.idx);
        wisp_view::model::still_open(q, later.map(|t| (t.replies, t.blocks.as_slice())))
    }

    pub fn feed(&self, o: &Transcript, prefs: &Prefs) -> &(Reducer, Vec<Row>) {
        self.feed.get_or_init(|| o.turn(&self.id).map_or_else(|| (Reducer::default(), Vec::new()), |t| o.feed(&t, prefs)))
    }
}

/// What an agent on a call wrote, without the marks around what it said aloud.
#[must_use]
pub fn unmarked(text: &str) -> String {
    text.replace("<say>", "").replace("</say>", "").trim().to_owned()
}

/// The answer's prose: its fenced `wisp` blocks are drawn as blocks, not as code.
#[must_use]
pub fn without_blocks(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut inside = false;
    for line in text.split_inclusive('\n') {
        let t = line.trim();
        if inside {
            inside = t != "```";
        } else if t == "```wisp" {
            inside = true;
        } else {
            out.push_str(line);
        }
    }
    out.trim().to_owned()
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use wisp_protocol::{Change, EntityOp, Row, Topic};
    use wisp_runtime_api::feed::Prefs;

    use super::{App, Page, without_blocks};
    use crate::link::{Link, News};

    fn row(e: &str, id: &str, v: Value) -> Row {
        Row { e: e.to_owned(), id: id.to_owned(), v }
    }

    fn op(topic: &str, e: &str, id: &str, change: Change) -> EntityOp {
        EntityOp { topic: Topic::parse(topic).unwrap(), e: e.to_owned(), id: id.to_owned(), change }
    }

    fn step(seq: u64, turn: &str) -> Value {
        json!({ "id": seq, "seq": seq, "t": 1, "kind": "tool", "turn_id": turn, "body": { "kind": "tool", "tool": "run", "label": "Running tests", "callId": seq.to_string(), "detail": "cargo test" } })
    }

    fn turn(id: &str, idx: i64) -> Row {
        row("turn", id, json!({ "id": id, "idx": idx, "status": "running", "prompt": id, "answer": "" }))
    }

    fn app(tasks: &[(&str, i64)]) -> App {
        let mut a = App::with(Link::offline());
        let rows = tasks
            .iter()
            .map(|(id, at)| row("session", id, json!({ "id": id, "state": "running", "created_at": at, "updated_at": at })))
            .collect();
        a.hear(vec![News::Snapshot("list".to_owned(), rows)]);
        a
    }

    #[test]
    fn a_new_task_starts_on_an_agent_that_is_signed_in() {
        let row = |id: &str, on: Value| json!({ "id": id, "name": id, "available": true, "signedIn": on });
        let first = |rows: Value| {
            let mut a = App::with(crate::link::Link::offline());
            a.answered(crate::link::For::Agents, Ok(rows));
            a.pick.agent
        };
        assert_eq!(first(json!([row("claude", json!(false)), row("codex", json!(false)), row("opencode", Value::Null)])), "opencode");
        assert_eq!(first(json!([row("claude", Value::Null), row("opencode", Value::Null)])), "claude");
        assert_eq!(
            first(json!([row("claude", json!(false)), row("codex", json!(false))])),
            "claude",
            "none is: the first, which offers Sign in"
        );
    }

    #[test]
    fn a_page_opens_when_its_agent_asks_and_point_is_a_switch() {
        let mut a = app(&[("t", 1)]);
        a.go(Page::Task("t".to_owned()));
        assert_eq!(a.page_ask("t"), None);
        let asks = |a: &mut App, seq: u64| {
            let ask = json!({ "preview": { "suggest": { "seq": seq, "path": "/pricing", "note": "Is this right?" } } });
            let t = json!({ "id": "t", "state": "review", "created_at": 1, "updated_at": seq, "ext": { "wisp.terminal": ask } });
            a.hear(vec![News::Snapshot("list".to_owned(), vec![row("session", "t", t)])]);
        };
        asks(&mut a, 1);
        assert_eq!(a.page_ask("t").as_deref(), Some("Is this right?"));
        a.answer_page("t", false);
        assert!(a.page_ask("t").is_none() && a.panel.tab.is_none(), "put away");
        asks(&mut a, 2);
        assert!(a.page_ask("t").is_some(), "it asked again");
        a.answer_page("t", true);
        assert_eq!((a.panel.tab, a.preview.want.as_str()), (Some(crate::panel::Tab::Preview), "/pricing"));
        assert!(!a.designing(), "the page is yours until you ask to point");
        a.point();
        assert!(a.designing());
        a.point();
        assert!(!a.designing() && a.panel.tab == Some(crate::panel::Tab::Preview), "off again, the page stays");
        a.show(None);
        assert_eq!(a.page_ask("t"), None);
    }

    #[test]
    fn an_ask_to_look_is_over_once_you_open_the_page_write_back_or_answer_elsewhere() {
        let ask = |a: &mut App, seq: u64, answered: bool| {
            let ask = json!({ "preview": { "suggest": { "seq": seq, "path": "/", "note": "Look", "answered": answered } } });
            let t = json!({ "id": "t", "state": "review", "created_at": 1, "updated_at": seq, "ext": { "wisp.terminal": ask } });
            a.hear(vec![News::Snapshot("list".to_owned(), vec![row("session", "t", t)])]);
        };
        let mut a = app(&[("t", 1)]);
        a.go(Page::Task("t".to_owned()));
        ask(&mut a, 1, false);
        assert!(a.page_ask("t").is_some());
        a.show(Some(crate::panel::Tab::Preview));
        a.show(None);
        assert_eq!(a.page_ask("t"), None, "you opened the page yourself");
        ask(&mut a, 2, false);
        assert!(a.page_ask("t").is_some());
        a.send_on("t", "Make it smaller", None, &[]);
        assert_eq!(a.page_ask("t"), None, "you wrote back");
        ask(&mut a, 3, true);
        assert_eq!(a.page_ask("t"), None, "answered on another of your devices");
        ask(&mut a, 4, false);
        assert!(a.page_ask("t").is_some(), "a new one is asked");
    }

    #[test]
    fn a_step_reads_its_own_turn_and_leaves_the_others_as_they_were() {
        let mut a = app(&[("t", 1)]);
        a.go(Page::Task("t".to_owned()));
        a.hear(vec![News::Snapshot("session:t".to_owned(), vec![turn("a", 0), turn("b", 1)])]);
        let o = a.open.as_ref().unwrap();
        assert!(a.turns.iter().all(|t| t.feed(o, &Prefs::default()).1.is_empty()));
        a.hear(vec![News::Ops(vec![op("session:t", "event", "7", Change::Append { v: vec![step(7, "b")] })])]);
        let o = a.open.as_ref().unwrap();
        assert!(a.turns[0].feed.get().is_some(), "a was read before and nothing came for it");
        assert!(a.turns[1].feed.get().is_none(), "b is read again when it's drawn");
        assert!(!a.turns[1].feed(o, &Prefs::default()).1.is_empty(), "with its new step");
    }

    #[test]
    fn a_new_turn_goes_where_its_number_says() {
        let mut a = app(&[("t", 1)]);
        a.go(Page::Task("t".to_owned()));
        a.hear(vec![News::Snapshot("session:t".to_owned(), vec![turn("z", 0), turn("a", 1)])]);
        a.hear(vec![News::Ops(vec![op("session:t", "turn", "m", Change::Upsert { v: turn("m", 2).v })])]);
        assert_eq!(a.turns.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["z", "a", "m"]);
    }

    #[test]
    fn going_back_to_a_task_shows_it_before_the_wisp_answers() {
        let mut a = app(&[("t", 1), ("u", 2)]);
        a.go(Page::Task("t".to_owned()));
        a.hear(vec![News::Snapshot("session:t".to_owned(), vec![turn("a", 0)])]);
        a.go(Page::Task("u".to_owned()));
        assert!(a.turns.is_empty(), "u has nothing of t's");
        a.go(Page::Task("t".to_owned()));
        assert_eq!(a.turns.len(), 1);
    }

    #[test]
    fn the_older_turns_a_window_leaves_out_stay_whole_once_they_came() {
        let mut a = app(&[("t", 1)]);
        let stub = row("turn", "a", json!({ "id": "a", "idx": 0, "status": "done", "prompt": "a", "body": { "stub": true } }));
        let whole = row("turn", "a", json!({ "id": "a", "idx": 0, "status": "done", "prompt": "a", "answer": "Fixed." }));
        a.go(Page::Task("t".to_owned()));
        a.hear(vec![News::Snapshot("session:t".to_owned(), vec![stub.clone(), turn("b", 1)])]);
        assert!(a.open.as_ref().unwrap().has_stubs());
        a.hear(vec![News::Snapshot("session:t/all".to_owned(), vec![whole, turn("b", 1)])]);
        assert_eq!(a.turns[0].answer, "Fixed.");
        a.hear(vec![News::Snapshot("session:t".to_owned(), vec![stub, turn("b", 1)])]);
        assert_eq!(a.turns[0].answer, "Fixed.", "a resync of the window keeps it");
    }

    #[test]
    fn a_message_that_steers_is_shown_until_the_agent_takes_it() {
        let mut a = app(&[("t", 1), ("u", 2)]);
        a.tasks.rows.get_mut("t").unwrap()["state"] = json!("running");
        let sent = || crate::link::For::Sent(0, "t".to_owned(), "use tabs\nplease".to_owned());
        a.answered(sent(), Ok(json!({ "joins": true })));
        assert_eq!(a.past.steered, [("t".to_owned(), "use tabs".to_owned())]);
        let step = |x: &str| op("session:t", "event", "1", Change::Upsert { v: json!({ "ev": { "label": x } }) });
        a.ops(vec![step("Ran tests")]);
        assert_eq!(a.past.steered.len(), 1);
        a.ops(vec![step("You added: use tabs\nplease")]);
        assert_eq!(a.past.steered, []);
        // the turn ended without it: it's a message of its own by then
        a.answered(sent(), Ok(json!({ "joins": true })));
        a.ops(vec![op("list", "session", "t", Change::Upsert { v: json!({ "id": "t", "state": "done" }) })]);
        assert_eq!(a.past.steered, []);
        a.answered(sent(), Ok(json!({ "joins": false })));
        assert_eq!(a.past.steered, []);
    }

    #[test]
    fn the_list_is_sorted_again_only_when_a_task_changes_place() {
        let mut a = app(&[("t", 1), ("u", 2)]);
        let patch = |path: &str, v: Value| {
            op(
                "list",
                "session",
                "t",
                Change::Patch { ops: serde_json::from_value(json!([{ "op": "add", "path": path, "value": v }])).unwrap() },
            )
        };
        a.go(Page::Task("t".to_owned()));
        a.reveal = None;
        assert!(!a.ops(vec![patch("/preview", json!("Reading a file"))]));
        assert!(a.reveal.is_none());
        assert!(a.ops(vec![patch("/state", json!("done"))]));
        assert_eq!(a.reveal.as_deref(), Some("tasks/t"), "the one you're on is followed to its new place");
    }

    #[test]
    fn an_answers_wisp_block_is_not_shown_as_code() {
        assert_eq!(without_blocks("Fixed.\n\n```wisp\n{\"blocks\":[]}\n```\nMore."), "Fixed.\n\nMore.");
        assert_eq!(without_blocks("```js\n1\n```"), "```js\n1\n```", "other code stays");
        assert_eq!(without_blocks("Writing\n```wisp\n{\"blo"), "Writing", "one still being written is hidden too");
    }
}
