//! Running wisp here: the kernel with this build's plugin group and services, then the edge on
//! 127.0.0.1:<port> (`WISP_HOST` in a grid container), until Ctrl-C or SIGTERM. Env read once here:
//!   `WISP_HOME`, `WISP_PORT`, `WISP_HOST`, `WISP_WEB_DIR`, `WISP_EXIT_WITH_STDIN` (the desktop app's child),
//!   `WISP_BOX` (a grid box: the `box` set, `BoxPlugins`),
//!   `WISP_SANDBOX` + `WISP_SANDBOX_CLAIM` (a BYOC sandbox, ADR-0192: the `box` set and plugins, its claim and bearer
//!   gate, gone unclaimed after 5 minutes) and `WISP_SANDBOX_DEADLINE` (unix ms: it exits then, the host asleep or not),
//!   `WISP_TRUSTED_PROXY_SECRET`, `WISP_PUBLIC_URL`, `WISP_PREVIEW_URL`, `WISP_BROWSER` (the program a page opens with).
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Instant;

use wisp_api::{Edge, EdgeConfig, Hub, Server, TrustedProxy};
use wisp_kernel::services::NotifyService;
use wisp_kernel::{App, Kernel};

use crate::client::{CliError, Result};
use crate::groups::{Group, Where};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

fn env(k: &str) -> Option<String> {
    std::env::var(k).ok().filter(|v| !v.is_empty())
}

/// The built web app: `WISP_WEB_DIR`, else `web/` beside or above the binary, else (a dev build) the
/// checkout's apps/native/web/dist (`npm run build`).
pub fn web_dir() -> Option<PathBuf> {
    if let Some(d) = env("WISP_WEB_DIR") {
        return Some(PathBuf::from(d));
    }
    let exe = std::env::current_exe().ok()?;
    let at = exe.parent()?;
    let mut tries = vec![at.join("web"), at.join("../web")];
    if cfg!(debug_assertions) {
        tries.push(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/native/web/dist"));
    }
    tries.into_iter().find(|d| d.join("index.html").is_file())
}

fn master_token() -> String {
    let b: [u8; 16] = rand::random();
    crate::services::hex(&b)
}

/// Who this wisp is to a client: features come from its plugins, not its version number. Each plugin that's on
/// (active, or resolved and waiting on its first event) is listed with the commands and topics its manifest
/// contributes: the UI's `hasFeature` gates a command on this list, so an empty one refused every gated command
/// ("Mark read needs a newer wisp.runtime").
/// `peer` stays what it was (`$HOSTNAME`): phones saved it as the computer's id. `name` is the one people read.
fn peer(kernel: &Kernel, name: String) -> wisp_protocol::PeerInfo {
    let id = env("HOSTNAME").or_else(|| env("COMPUTERNAME")).unwrap_or_else(|| "this computer".into());
    let manifests: std::collections::BTreeMap<String, wisp_kernel::Manifest> =
        kernel.manifests().into_iter().map(|m| (m.id.clone(), m)).collect();
    let plugins = kernel
        .status()
        .into_iter()
        .filter(|s| s.state == "active" || s.state == "resolved")
        .map(|s| {
            let m = manifests.get(&s.id);
            let commands = m.map(|m| m.commands().into_iter().map(|c| c.id).collect()).unwrap_or_default();
            let topics =
                m.map(|m| m.contributions("topics").iter().filter_map(|t| t.as_str().map(str::to_owned)).collect()).unwrap_or_default();
            wisp_protocol::PeerPlugin { id: s.id, version: s.version, commands, topics, blocks: Vec::new() }
        })
        .collect();
    // a team's hub (the grid says so, ADR-0148): its UI names it by its name, never "This computer"
    let kind = env("WISP_HUB").filter(|v| v == "1").map(|_| "hub".to_owned());
    wisp_protocol::PeerInfo { peer: id, name, build: VERSION.into(), version: VERSION.into(), proto_min: 2, proto_max: 2, plugins, kind }
}

/// How a task's agent reaches this wisp: the edge's address, and the task's own token (HMAC of the
/// master token, `agent:session` for that task only; wisp-api's auth checks it).
struct Access {
    url: String,
    master: String,
}

impl wisp_runtime_api::points::AgentAccess for Access {
    fn url(&self) -> String {
        self.url.clone()
    }
    fn token(&self, session: &str) -> String {
        wisp_api::auth::session_token(&self.master, session)
    }
}

#[derive(Debug)]
pub struct Running {
    pub server: Server,
    pub kernel: Kernel,
    pub started: Instant,
    pub store: wisp_store::Store,
    /// the store's commits feeding the v2 stream: dropped, the feed stops
    pub feed: wisp_store::Subscription,
    /// glibc's heap handed back after bursts of first looks (ADR-0084), stopped with the server
    pub trimmer: Option<tokio::task::JoinHandle<()>>,
    /// the store's hourly prune and blob gc (`upkeep`), stopped with the server
    pub upkeep: tokio::task::JoinHandle<()>,
    /// this home's one server ([`lock_home`]): held until the server is gone
    _home_lock: HomeLock,
    /// told when this wisp should stop by itself: a BYOC sandbox unclaimed past its window, or at its deadline
    pub ending: Arc<tokio::sync::Notify>,
    /// set when it stops to start again with other plugins: a person's box whose `sandbox.byoc` changed (`own_box`)
    pub restart: Arc<std::sync::atomic::AtomicBool>,
}

/// A BYOC sandbox's wisp (ADR-0192 §3.1): `WISP_SANDBOX=1` with a claim hash, and not a grid box (whose edge is the
/// grid's proxy). `Err`: a claim hash that isn't one (said at start, never served without its gate).
fn byoc(box_mode: bool) -> Result<Option<(String, Option<i64>)>> {
    if box_mode || env("WISP_SANDBOX").as_deref() != Some("1") {
        return Ok(None);
    }
    // a sandbox image started by hand, with no claim: served as is, it would be a wisp open to anyone who reaches it
    let Some(claim) = env("WISP_SANDBOX_CLAIM") else {
        return Err(CliError::usage(
            "WISP_SANDBOX=1 needs WISP_SANDBOX_CLAIM (sha256:<64 hex>): a sandbox's wisp serves no one until it's claimed. Start it from wisp (a sandbox destination).",
        ));
    };
    let deadline = match env("WISP_SANDBOX_DEADLINE") {
        Some(d) => {
            Some(d.trim().parse::<i64>().map_err(|_| CliError::usage(format!("WISP_SANDBOX_DEADLINE {d} is not unix milliseconds")))?)
        }
        None => None,
    };
    Ok(Some((claim, deadline)))
}

/// A BYOC sandbox's edge (ADR-0192 §3): its claim's gate, its deadline, its memory kept from same-user processes,
/// and its own TLS when the provider has no TLS edge.
fn sandbox_edge(cfg: &mut EdgeConfig, claim: &str, deadline: Option<i64>, ending: &Arc<tokio::sync::Notify>) -> Result<()> {
    // the claimed variables (sign-ins, the user's env) are handed to every child, never this process's own env
    let on_claim: wisp_api::sandbox::OnClaim = Arc::new(|env: &std::collections::BTreeMap<String, String>| {
        #[cfg(feature = "proc")]
        wisp_proc::set_env(env.iter().map(|(k, v)| (k.clone(), v.clone())).collect());
        #[cfg(not(feature = "proc"))]
        let _ = env;
    });
    let gate = wisp_api::sandbox::SandboxGate::new(claim, wisp_api::edge::now_ms(), on_claim)
        .ok_or_else(|| CliError::usage("WISP_SANDBOX_CLAIM is not sha256:<64 hex>"))?;
    let gate = Arc::new(gate);
    #[cfg(feature = "proc")]
    if !wisp_proc::not_dumpable() && cfg!(target_os = "linux") {
        tracing::warn!("sandbox: couldn't make this process undumpable; an agent here could read its memory");
    }
    watch_sandbox(gate.clone(), deadline, ending.clone());
    cfg.sandbox = Some(gate);
    if env("WISP_SANDBOX_SELF_TLS").as_deref() == Some("1") {
        // §3.3.3: the key stays in this process; the pin goes to stdout once, for the provider's logs
        let tls = wisp_api::selftls::generate().map_err(|e| CliError::usage(format!("WISP_SANDBOX_SELF_TLS: {e}")))?;
        {
            use std::io::Write as _;
            let mut out = std::io::stdout().lock();
            let _ = writeln!(out, "{}{}", wisp_api::selftls::PIN_LINE, tls.pin).and_then(|()| out.flush());
        }
        cfg.tls = Some(tls);
    }
    Ok(())
}

/// Ends a BYOC sandbox's wisp by itself: unclaimed past its window (nothing will ever claim it), or at its deadline
/// (the box bills until it stops, and the computer that made it may be asleep). A cloud's container ends with it.
fn watch_sandbox(gate: Arc<wisp_api::sandbox::SandboxGate>, deadline: Option<i64>, ending: Arc<tokio::sync::Notify>) {
    tokio::spawn(async move {
        loop {
            let now = wisp_api::edge::now_ms();
            if gate.expired(now) {
                tracing::warn!("nothing claimed this sandbox in 5 minutes: stopping");
                break;
            }
            if deadline.is_some_and(|d| now >= d) {
                tracing::info!("this sandbox reached its deadline: stopping");
                break;
            }
            tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        }
        ending.notify_one();
    });
}

/// `<home>/server.lock`, locked by the one server running on that home. Two servers on one home (a `wisp serve` and the
/// headless one a command started, the app's and a terminal's) each ran its triggers and schedules, and the second
/// clobbered `server.json` and removed it on exit. The OS frees the lock however the process ends, so a crash never
/// leaves a stale one behind.
#[derive(Debug)]
pub struct HomeLock {
    _file: std::fs::File,
}

fn lock_file(home: &Path) -> std::io::Result<std::fs::File> {
    std::fs::create_dir_all(home)?;
    std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(home.join("server.lock"))
}

/// The home's lock, or the words for the server that holds it: `wisp is already running for this home at <url> (pid N)`
/// (from its `server.json`, while it has written one).
pub fn lock_home(home: &Path) -> Result<HomeLock> {
    let file = lock_file(home)?;
    match file.try_lock() {
        Ok(()) => Ok(HomeLock { _file: file }),
        Err(std::fs::TryLockError::WouldBlock) => Err(held_by(home)),
        Err(std::fs::TryLockError::Error(e)) => Err(CliError::Io(e)),
    }
}

/// How long a start waits on a server that holds the home but serves nothing (no `server.json`): one stopping, which
/// removed it first and lets the lock go a second or so after its port closed (the desktop app quit and opened again at
/// once, DESK2-08), or one still starting.
const HOME_WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// [`lock_home`] for a start: a holder with no `server.json` is waited on, up to [`HOME_WAIT`]; one that serves says
/// where at once, as before.
pub async fn lock_home_waiting(home: &Path) -> Result<HomeLock> {
    lock_home_within(home, HOME_WAIT).await
}

async fn lock_home_within(home: &Path, wait: std::time::Duration) -> Result<HomeLock> {
    let until = Instant::now() + wait;
    loop {
        match lock_home(home) {
            Err(CliError::Said(_)) if !home.join("server.json").exists() && Instant::now() < until => {
                tokio::time::sleep(std::time::Duration::from_millis(50)).await;
            }
            got => return got,
        }
    }
}

/// The words for the server that holds `home`, from its `server.json` (none: it serves nothing yet, or any more).
fn held_by(home: &Path) -> CliError {
    let v: Option<serde_json::Value> = std::fs::read(home.join("server.json")).ok().and_then(|b| serde_json::from_slice(&b).ok());
    let field = |k: &str| v.as_ref().and_then(|v| v.get(k)).map(|x| x.as_str().map_or_else(|| x.to_string(), str::to_owned));
    CliError::said(match (field("url"), field("pid")) {
        (Some(url), Some(pid)) => format!("wisp is already running for this home at {url} (pid {pid})"),
        (Some(url), None) => format!("wisp is already running for this home at {url}"),
        _ => "wisp is already running for this home (it is starting or stopping)".to_owned(),
    })
}

/// Whether a live server holds `home` ([`lock_home`]): asked and let go at once, nothing else touched.
pub fn home_held(home: &Path) -> bool {
    lock_file(home).is_ok_and(|f| matches!(f.try_lock(), Err(std::fs::TryLockError::WouldBlock)))
}

/// What `config` reads in full: the kernel's own kinds (settings, plugins). Plugins add theirs.
fn snapshot_sources() -> Vec<wisp_api::v2_store::TopicSource> {
    let config = |t: &str| t == "config";
    [wisp_store::SETTING, wisp_store::PLUGIN]
        .into_iter()
        .map(|d| wisp_api::v2_store::TopicSource { kind: d.kind, key: d.key, matches: config, query: |_| wisp_store::Query::new() })
        // the projects (wisp.runtime's `project` kind, `StoredKind::published`): read in full while runtime is on
        .chain(std::iter::once(wisp_api::v2_store::TopicSource {
            kind: "project",
            key: "id",
            matches: config,
            query: |_| wisp_store::Query::new(),
        }))
        .chain(goal_sources())
        .chain(threads_sources())
        .chain(pad_sources())
        .chain(secrets_sources())
        .collect()
}

/// wisp.runtime's tasks on `list`, read from the session table in pages (ADR-0081): the 50 latest unarchived first
/// (ADR-0093: 100 sat at the 5 ms budget on CI's runners; 50 still fill the tallest first screen)
/// (on the `(archived, updated_at)` index), then the rest 500 at a time, the archived
/// last, all at one seq. A first look is one read, never a replay of every change the list ever had (~54 ms on
/// 5 000 tasks, and empty once retention pruned the feed); a client with a cursor still resumes from the change feed.
fn list_pages() -> Vec<wisp_api::v2_store::PagedSource> {
    #[cfg(feature = "runtime")]
    {
        let s = wisp_runtime::schema::SESSION;
        vec![wisp_api::v2_store::PagedSource {
            kind: s.kind,
            key: s.key,
            matches: |t| t == wisp_runtime_api::TOPIC_LIST,
            queries: |_| {
                // ties on `updated_at` (an import) by id, so every page cuts the same order
                let by = |archived: bool| wisp_store::Query::new().eq("archived", archived).desc("updated_at").desc("id");
                vec![by(false), by(true)]
            },
            first: 50,
            page: 500,
        }]
    }
    #[cfg(not(feature = "runtime"))]
    {
        Vec::new()
    }
}

/// wisp.goal's check records on their task's topic (`session:<id>`), read beside runtime's task window, so a check
/// opened after it ran (Goal checks…) has its record on the first look.
fn goal_sources() -> Vec<wisp_api::v2_store::TopicSource> {
    #[cfg(feature = "goal")]
    {
        vec![wisp_api::v2_store::TopicSource {
            kind: wisp_goal::runs::KIND,
            key: "id",
            matches: |t| t.starts_with("session:"),
            query: |t| {
                wisp_store::Query::new().eq("task", t.trim_start_matches("session:")).desc("started_at").limit(wisp_goal::runs::KEEP as u64)
            },
        }]
    }
    #[cfg(not(feature = "goal"))]
    {
        Vec::new()
    }
}

/// The newest versions of a task's Notes a first look carries (each section's own versions are a handful: this is
/// every one for any task but the longest); `threads.revisions` answers the rest.
const THREAD_REVISIONS: u64 = 200;

/// wisp.threads' rows on their task's topic (`session:<id>`, ADR-0079, ADR-0096): its Notes, their versions, the
/// Notes' rev, the thread's health and the compaction audits, read beside runtime's task window. Without them a first
/// look had none, and the next change's patch of `threads_meta` found no row: the topic drifted and its resync came
/// back without them again (the Thread tab stayed empty while `wisp notes --set` wrote).
fn threads_sources() -> Vec<wisp_api::v2_store::TopicSource> {
    #[cfg(feature = "threads")]
    {
        use wisp_api::v2_store::TopicSource;
        use wisp_threads::kinds;
        let session = |t: &str| t.starts_with("session:");
        vec![
            TopicSource {
                kind: kinds::NOTES,
                key: "id",
                matches: session,
                query: |t| wisp_store::Query::new().eq("task_id", t.trim_start_matches("session:")),
            },
            TopicSource {
                kind: kinds::REVISIONS,
                key: "id",
                matches: session,
                query: |t| wisp_store::Query::new().eq("task_id", t.trim_start_matches("session:")).desc("at").limit(THREAD_REVISIONS),
            },
            TopicSource {
                kind: kinds::META,
                key: "id",
                matches: session,
                query: |t| wisp_store::Query::new().eq("id", t.trim_start_matches("session:")),
            },
            TopicSource {
                kind: kinds::HEALTH,
                key: "id",
                matches: session,
                query: |t| wisp_store::Query::new().eq("id", t.trim_start_matches("session:")),
            },
            TopicSource {
                kind: kinds::AUDITS,
                key: "id",
                matches: session,
                query: |t| wisp_store::Query::new().eq("task_id", t.trim_start_matches("session:")).desc("at"),
            },
        ]
    }
    #[cfg(not(feature = "threads"))]
    {
        Vec::new()
    }
}

/// wisp.pad's lines (ADR-0278): every project's, in full.
fn pad_sources() -> Vec<wisp_api::v2_store::TopicSource> {
    #[cfg(feature = "pad")]
    {
        vec![wisp_api::v2_store::TopicSource {
            kind: wisp_pad_api::KIND,
            key: "id",
            matches: |t| t == wisp_pad_api::TOPIC,
            query: |_| wisp_store::Query::new(),
        }]
    }
    #[cfg(not(feature = "pad"))]
    {
        Vec::new()
    }
}

/// wisp.secrets' requests on their task's topic (ADR-0190): a first look at a task has its secret cards (waiting,
/// provided, declined), and a later answer's patch has its row to land on.
fn secrets_sources() -> Vec<wisp_api::v2_store::TopicSource> {
    #[cfg(feature = "secrets")]
    {
        vec![wisp_api::v2_store::TopicSource {
            kind: wisp_secrets_api::REQUEST_KIND,
            key: "id",
            matches: |t| t.starts_with("session:"),
            query: |t| wisp_store::Query::new().eq("task_id", t.trim_start_matches("session:")).asc("at"),
        }]
    }
    #[cfg(not(feature = "secrets"))]
    {
        Vec::new()
    }
}

/// The topics a plugin reads itself for a first look: wisp.runtime's task window (v1 #788: the latest turns
/// whole, older ones as stubs, only the whole ones' events), so a long task never sends every event it had; a
/// change to a stubbed turn goes as its stub (ADR-0051).
fn snapshot_readers() -> Vec<wisp_api::v2_store::TopicReader> {
    #[cfg(feature = "runtime")]
    {
        use wisp_runtime::turn_window as w;
        let live = wisp_api::v2_store::Live { kinds: w::LIVE_KINDS, change: w::live, delta: w::delta };
        vec![wisp_api::v2_store::TopicReader { matches: w::matches, read: w::read, kinds: w::READ_KINDS, live: Some(live) }]
    }
    #[cfg(not(feature = "runtime"))]
    {
        Vec::new()
    }
}

/// The user's own plugins (`<home>/plugins/<slug>`, ADR-0046) join the group, each off at start: the plugin manager
/// switches back on the ones you switched on.
fn with_user_plugins(g: wisp_kernel::PluginGroup, home: &Path) -> wisp_kernel::PluginGroup {
    #[cfg(feature = "plugins")]
    {
        let mut g = g;
        for p in wisp_plugins::user_plugins(&home.join("plugins")) {
            let id = wisp_kernel::Plugin::manifest(&p).id;
            g = g.add(p).disable(&id);
        }
        g
    }
    #[cfg(not(feature = "plugins"))]
    {
        let _ = home;
        g
    }
}

/// `<home>/wisp.db`, opened before the kernel so every plugin finds it as a service. Startup only:
/// opening and migrating block, which is fine here and nowhere else.
fn open_store(home: &Path) -> Result<wisp_store::Store> {
    wisp_store::Store::open(wisp_store::Location::Path(home.join("wisp.db")), Arc::new(wisp_store::SystemClock))
        .map_err(|e| CliError::said(format!("wisp could not open its database: {e}")))
}

/// The first upkeep this long after start: a cold start does none of it.
const UPKEEP_FIRST: std::time::Duration = std::time::Duration::from_secs(5 * 60);
const UPKEEP_EVERY: std::time::Duration = std::time::Duration::from_secs(60 * 60);

/// The store's upkeep (plan §4.1), hourly: change rows and mutation records past retention pruned, then the blobs
/// nobody refs freed. Nothing ran either (audit doc14c), so the feed and `blobs/` only ever grew. A failure is
/// logged and the next hour tries again.
fn upkeep(store: wisp_store::Store) -> tokio::task::JoinHandle<()> {
    tokio::spawn(async move {
        tokio::time::sleep(UPKEEP_FIRST).await;
        let mut every = tokio::time::interval(UPKEEP_EVERY);
        loop {
            every.tick().await;
            match store.prune().await {
                Ok(r) => tracing::info!(changes = r.changes, mutations = r.mutations, "store upkeep: pruned"),
                Err(e) => tracing::warn!(error = %e, "store upkeep: prune failed"),
            }
            match store.gc_blobs().await {
                Ok(r) => tracing::info!(blobs = r.blobs, files = r.files, bytes = r.bytes, "store upkeep: blobs freed"),
                Err(e) => tracing::warn!(error = %e, "store upkeep: blob gc failed"),
            }
        }
    })
}

/// The address `wisp serve` binds: `--host`, else `WISP_HOST`, else `127.0.0.1`; `localhost` (any case) is
/// `127.0.0.1`. A value that's no IP address is a usage error naming where it came from (it always said `WISP_HOST`,
/// even for `--host foo`).
pub fn bind_host(flag: Option<&str>, env: Option<&str>) -> Result<IpAddr> {
    let (from, v) = match (flag, env.filter(|e| !e.trim().is_empty())) {
        (Some(f), _) => ("--host", f),
        (None, Some(e)) => ("WISP_HOST", e),
        (None, None) => return Ok(IpAddr::from([127, 0, 0, 1])),
    };
    let v = v.trim();
    if v.eq_ignore_ascii_case("localhost") {
        return Ok(IpAddr::from([127, 0, 0, 1]));
    }
    // `[::1]` as a URL spells it is the address too
    let bare = v.strip_prefix('[').and_then(|x| x.strip_suffix(']')).unwrap_or(v);
    bare.parse().map_err(|_| CliError::usage(format!("{from} {v} is not an IP address (127.0.0.1, 0.0.0.0, ::1 or localhost)")))
}

pub async fn boot(home: &Path, port: u16, host: Option<&str>) -> Result<Running> {
    let started = Instant::now();
    // a bad address is said before the home is locked or anything in it is made (it was parsed after the store opened)
    let ip = bind_host(host, env("WISP_HOST").as_deref())?;
    // Windows (ADR-0070): every process this server starts is born in a job that ends with it, however it ends
    #[cfg(feature = "proc")]
    if let Err(e) = wisp_proc::nursery() {
        tracing::warn!(error = %e, "no nursery job: a child started just as wisp is killed may outlive it");
    }
    let box_mode = env("WISP_BOX").is_some_and(|v| v != "0");
    let byoc = byoc(box_mode)?;
    // asked of the OS while the kernel starts, not after it (cold start budget)
    let name = tokio::spawn(crate::self_name::of_this_wisp(box_mode));
    let hub = Hub::new();
    let notify: NotifyService = hub.clone();
    let at = Where { home: home.to_owned(), user_home: crate::services::user_home().unwrap_or_else(|| home.to_owned()) };
    let hub_box = env("WISP_HUB").is_some_and(|v| v == "1");
    // one server per home, before its store is opened or its server.json written; a second says where the first is
    let home_lock = lock_home_waiting(home).await?;
    let store = open_store(home)?;
    // settings outlive a restart: the kernel's registry saves them through the store
    let mut settings =
        crate::settings_store::StoreSettings::open(&store).map_err(|e| CliError::said(format!("wisp could not read its settings: {e}")))?;
    // a person's grid box with sandboxes on runs the hub set, and restarts when the switch moves (own_box, ADR-0192)
    let own_box = box_mode && !hub_box && byoc.is_none();
    let own_sandboxes = own_box && crate::own_box::on(&settings.load());
    let ending = Arc::new(tokio::sync::Notify::new());
    let restart = Arc::new(std::sync::atomic::AtomicBool::new(false));
    if own_box {
        settings = Arc::new(crate::own_box::RestartOn::new(settings, own_sandboxes, ending.clone(), restart.clone()));
    }
    // a BYOC sandbox runs a box's plugins, as a grid sandbox does
    let fallback = crate::own_box::group(box_mode || byoc.is_some(), hub_box, own_sandboxes);
    let group = env("WISP_PLUGINS").and_then(|g| Group::named(&g)).unwrap_or(fallback);
    tracing::info!("plugins in this build: {:?}", crate::groups::compiled(group));
    // bound first: the agents' runs are told this address before the edge serves it
    let listener = tokio::net::TcpListener::bind((ip, port)).await.map_err(|e| {
        if e.kind() == std::io::ErrorKind::AddrInUse {
            CliError::said(format!("port {port} is in use: is wisp already running? (wisp --port N picks another)"))
        } else {
            CliError::Io(e)
        }
    })?;
    let master = master_token();
    let access: Arc<dyn wisp_runtime_api::points::AgentAccess> =
        Arc::new(Access { url: wisp_api::advertised_url(listener.local_addr().unwrap_or((ip, port).into())), master: master.clone() });
    let log = wisp_kernel::durable::EventLogService(std::sync::Arc::new(store.clone()));
    // a grid box's user, as its edge says (x-wisp-proxy-client-ip): usage stats are placed where they are
    let client_addr: wisp_kernel::services::ClientAddrService = Arc::default();
    let app = crate::services::provide(App::new(), home, VERSION, notify)
        .service(client_addr.clone())
        .service(store.clone())
        .service(log)
        .service(access)
        .service(settings)
        .plugins(with_user_plugins(group.build(&at), home));
    let kernel = app.start().await.map_err(|e| CliError::said(format!("wisp could not start: {}", e.message)))?;
    for s in kernel.status().iter().filter(|s| s.state == "refused") {
        tracing::warn!("plugin {} refused: {}", s.id, s.reason.as_deref().unwrap_or(""));
    }
    let proxy = TrustedProxy::new(env("WISP_TRUSTED_PROXY_SECRET").as_deref(), env("WISP_PUBLIC_URL").as_deref());
    let mut cfg = EdgeConfig::new(master, VERSION);
    cfg.previews = proxy.on() && env("WISP_PREVIEW_URL").is_some();
    cfg.proxy = proxy;
    cfg.client_addr = Some(client_addr);
    cfg.web_dir = web_dir();
    cfg.home = Some(home.to_owned());
    if box_mode || byoc.is_some() {
        // a person's own box with sandboxes on reaches the sandboxes it keeps (machines), as a hub's owner does
        let set = if own_sandboxes { wisp_api::auth::sets::BOX_SANDBOXES } else { wisp_api::auth::sets::BOX };
        set.clone_into(&mut cfg.user_set);
    }
    if let Some((claim, deadline)) = &byoc {
        sandbox_edge(&mut cfg, claim, *deadline, &ending)?;
    }
    if cfg.web_dir.is_none() {
        tracing::warn!("no web build found (WISP_WEB_DIR, or npm run build): serving the API only");
    }
    let backend: Arc<dyn wisp_api::Backend> = Arc::new(kernel.clone());
    // the v2 stream on the store: snapshots and deltas from its tables and change feed (under its
    // epoch), and every commit streamed as it lands (Store::on_commit → Driver::committed)
    // every row leaves through its owner's `kernel.egress` view (ADR-0050: .env values never leave)
    let views: Arc<dyn wisp_api::egress::ViewSource> = Arc::new(kernel.clone());
    let readers = snapshot_readers();
    let snaps = wisp_api::v2_store::StoreSnapshots::new(store.clone(), snapshot_sources(), Vec::new())
        .with_readers(readers.clone())
        .with_pages(list_pages())
        .with_views(views.clone());
    let (snaps, trimmer) = crate::trim::wrap(Arc::new(snaps));
    let driver = wisp_api::v2::Driver::start(snaps, backend.clone(), peer(&kernel, name.await.unwrap_or_else(|_| "this computer".into())));
    let feed = wisp_api::v2_store::feed_read(&store, driver.clone(), views, readers.into());
    hub.mount(driver);
    let edge = Edge::new(cfg, backend, hub);

    let server = wisp_api::serve(edge, listener).await?;
    let upkeep = upkeep(store.clone());
    Ok(Running { server, kernel, started, store, feed, trimmer, upkeep, _home_lock: home_lock, ending, restart })
}

/// What the desktop app may tell its server on the stdin pipe, one line each. Nothing else is read there, and nothing
/// else can reach it: only the app holds the pipe (default deny by construction, desktop only).
#[derive(Debug, PartialEq, Eq)]
enum FromShell {
    /// `wisp:path <PATH>`: the login shell's PATH, read behind the first window (desktop/src-tauri/src/shell_path.rs):
    /// agent CLIs are found and started on it from now on.
    Path(String),
}

impl FromShell {
    fn parse(line: &[u8]) -> Option<Self> {
        let line = std::str::from_utf8(line).ok()?.trim_end_matches(['\r', '\n']);
        let path = line.strip_prefix("wisp:path ")?;
        (!path.is_empty() && !path.contains('\0')).then(|| Self::Path(path.to_owned()))
    }

    fn apply(self) {
        match self {
            Self::Path(path) => {
                tracing::info!(target: "wisp::serve", "PATH from the desktop app's login shell");
                #[cfg(feature = "proc")]
                wisp_proc::set_path(&path);
                #[cfg(not(feature = "proc"))]
                let _ = path;
            }
        }
    }
}

/// What the desktop app says on the stdin pipe, line by line (`FromShell`); a line that isn't one is skipped. Returns
/// once the pipe closes.
fn hear_the_app() {
    use std::io::BufRead as _;
    let mut stdin = std::io::stdin().lock();
    let mut line = Vec::new();
    while matches!(stdin.read_until(b'\n', &mut line), Ok(n) if n > 0) {
        if let Some(said) = FromShell::parse(&line) {
            said.apply();
        }
        line.clear();
    }
}

/// With `WISP_EXIT_WITH_STDIN` set (a child that mustn't outlive who started it): done once stdin closes. Only that
/// one holds the pipe, so when it quits, crashes or is killed -9 the server stops too (v1 desktop/entry.mjs).
/// With `WISP_STDIN_PATH` (the desktop app, apps/native): it's heard the same, and the server lives on after it, as
/// agents work while no window is open.
async fn stdin_closed() {
    let set = |k: &str| std::env::var_os(k).is_some();
    if set("WISP_EXIT_WITH_STDIN") {
        let _ = tokio::task::spawn_blocking(hear_the_app).await;
        return;
    }
    if set("WISP_STDIN_PATH") {
        // its own thread: one the runtime waits for would hold the end up until the pipe closes
        let _ = std::thread::Builder::new().name("wisp-app".to_owned()).spawn(hear_the_app);
    }
    std::future::pending::<()>().await;
}

/// Until Ctrl-C, SIGTERM or (the desktop app's child) stdin closing, then a clean stop (server.json removed if it
/// is ours).
pub async fn until_signal(r: Running) {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut term = signal(SignalKind::terminate()).ok();
        tokio::select! {
            _ = tokio::signal::ctrl_c() => {}
            () = async { match term.as_mut() { Some(t) => { t.recv().await; } None => std::future::pending().await } } => {}
            () = stdin_closed() => {}
            () = r.ending.notified() => {}
        }
    }
    #[cfg(not(unix))]
    tokio::select! {
        _ = tokio::signal::ctrl_c() => {}
        () = stdin_closed() => {}
        () = r.ending.notified() => {}
    }
    r.server.shutdown().await;
    if let Some(t) = &r.trimmer {
        t.abort();
    }
    r.upkeep.abort();
    // every plugin off, in reverse order: their scopes end their tasks and children
    let ids: Vec<String> = r.kernel.status().into_iter().filter(|s| s.state == "active").map(|s| s.id).collect();
    for id in ids.iter().rev() {
        let _ = r.kernel.set_enabled(id, false).await;
    }
    drop(r.feed);
    r.store.close();
}

/// The page in the user's browser (no shell: the address is ours), or in `WISP_BROWSER` (a program given the address).
pub fn open_url(url: &str) {
    let chosen = std::env::var("WISP_BROWSER").ok().filter(|b| !b.is_empty());
    let (cmd, args): (&str, Vec<&str>) = if let Some(b) = chosen.as_deref() {
        (b, vec![url])
    } else if cfg!(target_os = "macos") {
        ("open", vec![url])
    } else if cfg!(windows) {
        ("rundll32", vec!["url.dll,FileProtocolHandler", url])
    } else {
        ("xdg-open", vec![url])
    };
    let mut c = std::process::Command::new(cmd);
    c.args(args).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    // a browser started here outlives wisp: out of its nursery, never holding wisp's caller's pipes
    #[cfg(feature = "proc")]
    let _ = wisp_proc::spawn_outliving(&mut c, 0);
    #[cfg(not(feature = "proc"))]
    let _ = c.spawn();
}

#[cfg(test)]
mod tests {
    use super::FromShell;

    /// cli-r6 M4: `--host localhost` was "not an IP address", a bad value was found only after the home was locked and
    /// its store opened, and the words always blamed `WISP_HOST`.
    #[test]
    fn serve_host_takes_localhost_and_names_where_a_bad_one_came_from() {
        use std::net::IpAddr;
        let lo = IpAddr::from([127, 0, 0, 1]);
        assert_eq!(super::bind_host(None, None).unwrap(), lo);
        assert_eq!(super::bind_host(Some("localhost"), None).unwrap(), lo);
        assert_eq!(super::bind_host(Some("LocalHost"), None).unwrap(), lo);
        assert_eq!(super::bind_host(None, Some("localhost")).unwrap(), lo);
        assert_eq!(super::bind_host(Some("::1"), None).unwrap(), "::1".parse::<IpAddr>().unwrap());
        assert_eq!(super::bind_host(Some("[::1]"), None).unwrap(), "::1".parse::<IpAddr>().unwrap());
        assert_eq!(super::bind_host(Some("0.0.0.0"), Some("garbage")).unwrap(), IpAddr::from([0, 0, 0, 0]), "the flag wins");
        let flag = super::bind_host(Some("foo"), Some("127.0.0.1")).unwrap_err();
        assert!(flag.to_string().starts_with("--host foo is not an IP address"), "{flag}");
        assert_eq!(flag.exit_code(), crate::cli::USAGE_EXIT);
        let env = super::bind_host(None, Some("foo")).unwrap_err();
        assert!(env.to_string().starts_with("WISP_HOST foo is not an IP address"), "{env}");
        assert_eq!(env.exit_code(), crate::cli::USAGE_EXIT);
    }

    /// cli-r6 M4: a bad --host leaves a fresh home as it was: nothing locked, no store, no server.json.
    #[tokio::test]
    async fn a_bad_host_touches_nothing_in_the_home() {
        let home = std::env::temp_dir().join(format!("wisp-bad-host-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let Err(e) = super::boot(&home, 0, Some("not-an-ip")).await else { panic!("booted") };
        assert_eq!(e.exit_code(), crate::cli::USAGE_EXIT);
        assert!(!home.exists(), "the home was made");
    }

    #[cfg(feature = "threads")]
    #[test]
    fn a_tasks_first_look_carries_its_notes_versions_health_and_audits() {
        let kinds: Vec<&str> = super::snapshot_sources().iter().filter(|s| (s.matches)("session:t1")).map(|s| s.kind).collect();
        for k in ["threads_notes", "threads_revisions", "threads_meta", "threads_health", "threads_audit"] {
            assert!(kinds.contains(&k), "{k} on session:<id>: {kinds:?}");
        }
        assert!(
            super::snapshot_sources()
                .iter()
                .filter(|s| s.kind.starts_with("threads_"))
                .all(|s| !(s.matches)("list") && !(s.matches)("config"))
        );
    }

    /// Two servers ran on one home (each running its triggers, the second clobbering server.json): the second is
    /// refused, naming the first; another home is its own, and the lock goes with its holder.
    #[test]
    fn one_server_per_home_and_the_lock_goes_with_its_holder() {
        let root = std::env::temp_dir().join(format!("wisp-home-lock-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (a, b) = (root.join("a"), root.join("b"));
        let held = super::lock_home(&a).unwrap_or_else(|e| panic!("{e}"));
        assert!(super::home_held(&a));
        let said = super::lock_home(&a).map(|_| ()).unwrap_err().to_string();
        assert_eq!(said, "wisp is already running for this home (it is starting or stopping)");
        std::fs::write(a.join("server.json"), r#"{"url":"http://127.0.0.1:4477","port":4477,"pid":42}"#).unwrap_or_default();
        let said = super::lock_home(&a).map(|_| ()).unwrap_err().to_string();
        assert_eq!(said, "wisp is already running for this home at http://127.0.0.1:4477 (pid 42)");
        let other = super::lock_home(&b).unwrap_or_else(|e| panic!("another home: {e}"));
        drop(held);
        // Not asserted straight after the drop: a test elsewhere in this binary forking a child at that moment shares
        // the lock's open file description until the child execs (and O_CLOEXEC closes it), so the lock outlives the
        // drop by that instant (as does `home_held`'s own probe). Released means taken again within a bounded wait.
        let gone = std::time::Instant::now() + std::time::Duration::from_secs(10);
        let again = loop {
            match super::lock_home(&a) {
                Ok(l) => break l,
                Err(e) if std::time::Instant::now() >= gone => panic!("not released with its holder: {e}"),
                Err(_) => std::thread::sleep(std::time::Duration::from_millis(20)),
            }
        };
        drop((again, other));
        let _ = std::fs::remove_dir_all(&root);
    }

    /// DESK2-08 (CI red since 2026-12-07): the desktop app quit, then opened again the moment its port closed. The old
    /// server still held the home for a second or so (it removes its server.json, closes its port, then stops), so the
    /// new one refused to start and the app said "wisp can't start". A start waits on a holder that serves nothing; one
    /// that serves (its server.json) is still refused at once.
    #[tokio::test]
    async fn a_start_waits_for_a_stopping_server_to_let_go_but_not_for_one_serving() {
        let home = std::env::temp_dir().join(format!("wisp-home-wait-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let stopping = super::lock_home(&home).unwrap_or_else(|e| panic!("{e}"));
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(400));
            drop(stopping);
            let _ = tx.send(());
        });
        let t = std::time::Instant::now();
        let got =
            super::lock_home_within(&home, std::time::Duration::from_secs(10)).await.unwrap_or_else(|e| panic!("not waited for: {e}"));
        rx.recv().unwrap_or_default();
        assert!(t.elapsed() >= std::time::Duration::from_millis(300), "it took the lock only once the holder let go");
        // a server that serves: refused at once, naming it
        std::fs::write(home.join("server.json"), r#"{"url":"http://127.0.0.1:4477","port":4477,"pid":42}"#).unwrap_or_default();
        let t = std::time::Instant::now();
        let said = super::lock_home_within(&home, std::time::Duration::from_secs(10)).await.map(|_| ()).unwrap_err().to_string();
        assert_eq!(said, "wisp is already running for this home at http://127.0.0.1:4477 (pid 42)");
        assert!(t.elapsed() < std::time::Duration::from_secs(1), "no wait for a server that serves");
        // one that never lets go: refused once the wait is up
        std::fs::remove_file(home.join("server.json")).unwrap_or_default();
        let said = super::lock_home_within(&home, std::time::Duration::from_millis(200)).await.map(|_| ()).unwrap_err().to_string();
        assert_eq!(said, "wisp is already running for this home (it is starting or stopping)");
        drop(got);
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn the_desktop_app_may_hand_over_a_path_and_nothing_else() {
        assert_eq!(FromShell::parse(b"wisp:path /opt/homebrew/bin:/usr/bin\n"), Some(FromShell::Path("/opt/homebrew/bin:/usr/bin".into())));
        assert_eq!(FromShell::parse(b"wisp:path /a b/bin\r\n"), Some(FromShell::Path("/a b/bin".into())), "a space in a folder stays");
        for no in [&b"wisp:path \n"[..], b"wisp:path", b"wisp:path /a\0/b\n", b"wisp:env FOO=1\n", b"PATH=/x\n", b"\xff\xfe\n", b""] {
            assert_eq!(FromShell::parse(no), None, "{:?}", String::from_utf8_lossy(no));
        }
    }
}
