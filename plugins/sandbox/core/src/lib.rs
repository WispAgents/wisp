//! wisp.sandbox's rules, sans-IO (ADR-0047, v1 `design/sandboxes.md`): who owns a sandbox and when it goes, what the
//! sweep drops, how a project travels in (a git bundle and its uncommitted changes) and where it lands, which
//! harnesses may start in one, and reading `claude setup-token`'s output. Time comes in as `now` (ms).

use serde::{Deserialize, Serialize};
use serde_json::Value;

pub mod dest;

/// A launch that never got its task goes after this long (v1).
pub const PENDING_MS: i64 = 30 * 60_000;
/// How often the sweep runs.
pub const SWEEP_MS: u64 = 10 * 60_000;
/// A crew job waiting on a full grid tries again after this, doubling to `RETRY_MAX_MS`.
pub const RETRY_MS: i64 = 60_000;
pub const RETRY_MAX_MS: i64 = 30 * 60_000;

/// Who a sandbox belongs to (its machine's `data.owner`). One owner each; it goes with it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Owner {
    /// a task's (`/sandbox`): `<peer>:<id>` of the task, as the app keys it
    Task { task: String },
    /// a launch still making its task
    Pending { pending: i64 },
    /// a delegate's: the lead task and the member's name
    Delegate { lead: String, member: String },
    /// one crew job's: the member and the job's task
    Job { crew: String, job: String },
    /// a crew member's own, kept across their jobs
    Member { crew: String },
    /// a goal's judges, for that task
    Judges { judges: String },
}

impl Owner {
    pub fn to_value(&self) -> Value {
        serde_json::to_value(self).unwrap_or(Value::Null)
    }
}

/// A sandbox machine as the plugin reads it from `machines.list`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    /// the machine's local id
    pub machine: String,
    /// the grid's sandbox id
    pub sandbox: String,
    /// its machine's name, as Settings shows it
    pub name: String,
    pub owner: Option<Owner>,
    /// its drop failed once: the sweep tries again
    pub dropping: bool,
    /// the project's folder there (`data.cwd`, noted when it was placed; empty: not known)
    pub cwd: String,
    /// a patch of its changes is kept here (`data.kept`: a clash or a hold), work its owner never got
    pub kept: bool,
    /// how its link is (`online`, `asleep`, `off`, `error`, …), as `machines.list` says it
    pub state: String,
    /// when its machine was added here (ms): an owner never written, or a job's never named, goes [`PENDING_MS`]
    /// after this
    pub added: i64,
    /// the destination it runs on (`data.destination`, ADR-0192); empty: the grid
    pub destination: String,
    /// the provider's own handle for it (`data.remote`: a container id); empty on the grid
    pub remote: String,
}

/// The sandboxes among `machines.list`'s rows (the ones with `data.sandbox`).
pub fn held(machines: &[Value]) -> Vec<Held> {
    machines
        .iter()
        .filter_map(|m| {
            // `machines.list` flattens a machine's data into it; a stored row keeps it under `data`
            let data = if m.get("sandbox").is_some() { m } else { m.get("data")? };
            let sandbox = data.get("sandbox")?.as_str()?.to_owned();
            Some(Held {
                machine: m.get("id").and_then(Value::as_str).unwrap_or_default().to_owned(),
                sandbox,
                name: m.get("name").and_then(Value::as_str).unwrap_or_default().to_owned(),
                owner: data.get("owner").and_then(|o| serde_json::from_value(o.clone()).ok()),
                dropping: data.get("dropping").and_then(Value::as_bool).unwrap_or(false),
                cwd: data.get("cwd").and_then(Value::as_str).unwrap_or_default().to_owned(),
                kept: data.get("kept").and_then(Value::as_bool).unwrap_or(false),
                state: m.get("state").and_then(Value::as_str).unwrap_or_default().to_owned(),
                added: m.get("addedAt").and_then(Value::as_i64).unwrap_or_default(),
                destination: data.get("destination").and_then(Value::as_str).unwrap_or_default().to_owned(),
                remote: data.get("remote").and_then(Value::as_str).unwrap_or_default().to_owned(),
            })
        })
        .collect()
}

/// One sandbox as Settings → Computers → Sandboxes lists it: a machine here keeps it, or only the grid does
/// (`elsewhere`: made from another computer, or its machine here gone), which still holds one of the user's slots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Listed {
    /// its machine here (empty: elsewhere)
    pub machine: String,
    pub sandbox: String,
    pub name: String,
    pub owner: Value,
    pub state: String,
    pub elsewhere: bool,
    /// the destination that holds it (ADR-0192), and its provider; empty: the grid
    pub destination: String,
    pub provider: String,
}

/// The list Settings shows: every sandbox a machine here keeps (its owner and state as they are here), then each one
/// the grid holds that none here keeps. `grid`: the grid's `sandboxes` (`{id, name}` each), None when it couldn't be
/// asked, and then the list is this computer's alone rather than blank.
pub fn listed(machines: &[Value], grid: Option<&[Value]>) -> Vec<Listed> {
    let mut out: Vec<Listed> = machines
        .iter()
        .filter_map(|m| {
            let data = if m.get("sandbox").is_some() { m } else { m.get("data")? };
            let s = |k: &str| m.get(k).and_then(Value::as_str).unwrap_or_default().to_owned();
            Some(Listed {
                machine: s("id"),
                sandbox: data.get("sandbox")?.as_str()?.to_owned(),
                name: s("name"),
                owner: data.get("owner").cloned().unwrap_or(Value::Null),
                state: s("state"),
                elsewhere: false,
                destination: data.get("destination").and_then(Value::as_str).unwrap_or_default().to_owned(),
                provider: data.get("provider").and_then(Value::as_str).unwrap_or_default().to_owned(),
            })
        })
        .collect();
    for g in grid.unwrap_or_default() {
        let Some(id) = g.get("id").and_then(Value::as_str).filter(|id| !id.is_empty()) else { continue };
        if out.iter().any(|l| l.sandbox == id && l.destination.is_empty()) {
            continue;
        }
        let name = g.get("name").and_then(Value::as_str).filter(|n| !n.is_empty()).unwrap_or(id).to_owned();
        out.push(Listed {
            machine: String::new(),
            sandbox: id.to_owned(),
            name,
            owner: Value::Null,
            state: String::new(),
            elsewhere: true,
            destination: String::new(),
            provider: String::new(),
        });
    }
    out
}

/// Whether a machine may be offered as a place (Run on, a delegate's place, *Their jobs run on*, Machines): never a
/// sandbox, which belongs to its owner.
pub fn placeable(machine: &Value) -> bool {
    machine.get("sandbox").is_none_or(Value::is_null) && machine.pointer("/data/sandbox").is_none_or(Value::is_null)
}

/// A task's own id, from how its owner names it: `<peer>:<id>`, `<machine>|<id>` (a crew job there), or the id.
pub fn bare(task: &str) -> &str {
    task.rsplit([':', '|']).next().unwrap_or(task)
}

/// The sandboxes that go when task `task` (`<peer>:<id>` or a bare id) is deleted: its own, its judges', its
/// delegates', and a crew job's when the job is that task.
pub fn gone_with_task<'a>(all: &'a [Held], task: &str) -> Vec<&'a Held> {
    let me = bare(task);
    all.iter()
        .filter(|h| match &h.owner {
            Some(Owner::Task { task: t } | Owner::Judges { judges: t } | Owner::Delegate { lead: t, .. } | Owner::Job { job: t, .. }) => {
                bare(t) == me
            }
            _ => false,
        })
        .collect()
}

/// The task an owner names (a task's, its judges', a delegate's lead, a crew job's task), as its own id; None for one
/// that names no task (a launch, a crew member's own) or a crew job not named yet.
fn task_of(owner: &Owner) -> Option<&str> {
    match owner {
        Owner::Task { task: t } | Owner::Judges { judges: t } | Owner::Delegate { lead: t, .. } | Owner::Job { job: t, .. } => {
            Some(bare(t)).filter(|id| !id.is_empty())
        }
        Owner::Pending { .. } | Owner::Member { .. } => None,
    }
}

/// Whether an agent of task `me` may drop or re-own a sandbox `owner` holds (ADR-0136): only one its own task owns (its
/// `/sandbox`, its judges', its delegates', a crew job's when the job is its task). A launch's, a crew member's own,
/// one with no owner (the user's `wisp sandbox new`) and another task's are the user's to delete.
pub fn may_agent_touch(owner: Option<&Owner>, me: &str) -> bool {
    let me = bare(me);
    !me.is_empty() && owner.and_then(task_of) == Some(me)
}

/// Why an agent of task `me` may not drop `h`: another task's (or nobody's), or one still holding work its owner never
/// got (a delegate's, `holds_work`), which only the user deletes. None: it may.
pub fn agent_drop_refusal(h: &Held, me: &str, holds_work: bool) -> Option<String> {
    if !may_agent_touch(h.owner.as_ref(), me) {
        return Some(format!("{}: an agent drops only its own task's sandboxes", h.machine));
    }
    holds_work
        .then(|| format!("{} still holds work that never came back; the user deletes it in Settings → Computers → Sandboxes", h.machine))
}

/// Why an agent of task `me` may not make `next` the owner of a sandbox `now` holds. It names its own task's only, and
/// only on one its task owns already, or a crew job's not named yet that it names as a job of the same member (the
/// job it just handed out starting there: crew names it under the agent's call). Never a launch's (`{pending}`), never
/// someone else's box. None: it may.
pub fn agent_own_refusal(now: Option<&Owner>, next: &Owner, me: &str) -> Option<String> {
    let naming_a_job = matches!(
        (now, next),
        (Some(Owner::Job { crew: a, job: was }), Owner::Job { crew: b, job }) if a == b && bare(was).is_empty() && !bare(job).is_empty()
    );
    if naming_a_job || (may_agent_touch(now, me) && may_agent_touch(Some(next), me)) {
        return None;
    }
    Some("an agent names only its own task's sandboxes, as its own task's".to_owned())
}

/// The sandboxes Mark done asks about (design/worktrees-on-done.md): the task's own (`/sandbox`) and its goal's judges'.
/// A delegate's or a crew job's may still be at work, and one holding work its lead never got already stays when the
/// lead is deleted ([`gone_with_task`]), so they wait for that; one whose drop is under way is the sweep's.
pub fn for_done<'a>(all: &'a [Held], task: &str) -> Vec<&'a Held> {
    let me = bare(task);
    if me.is_empty() {
        return Vec::new();
    }
    all.iter()
        .filter(|h| !h.dropping)
        .filter(|h| matches!(&h.owner, Some(Owner::Task { task: t } | Owner::Judges { judges: t }) if bare(t) == me))
        .collect()
}

/// What a sandbox's project holds now (`sandbox.patch` there): changes since it came in, uncommitted files, and
/// whether its HEAD is on a branch it pushed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Left {
    /// the patch since it came in isn't empty
    pub changed: bool,
    pub uncommitted: u32,
    /// HEAD is on a remote branch (the work went up)
    pub pushed: bool,
}

/// Whether deleting a sandbox loses work: changes since it came in, unless they're committed and pushed. Nothing
/// changed: all it holds came from this computer (uncommitted files a dirty project brought along too). A goal's
/// judges' holds none (they only read). None: it couldn't be asked, which Done counts as holding work.
pub fn holds(owner: Option<&Owner>, left: Option<Left>) -> Option<bool> {
    if matches!(owner, Some(Owner::Judges { .. })) {
        return Some(false);
    }
    left.map(|l| l.changed && (l.uncommitted > 0 || !l.pushed))
}

/// The sandboxes that go when crew member `crew` leaves: their own, and any job's still here.
pub fn gone_with_member<'a>(all: &'a [Held], crew: &str) -> Vec<&'a Held> {
    all.iter().filter(|h| matches!(&h.owner, Some(Owner::Member { crew: c } | Owner::Job { crew: c, .. }) if c == crew)).collect()
}

/// The task id the minute's look asks a sandbox's own wisp about: a task's, or a crew job's once it's named. A job's
/// sandbox is placed as `{crew, job: ""}` and named after its task starts there; asked about `""` meanwhile, runtime
/// answers not found and the sandbox went mid-launch.
pub fn checkable(h: &Held) -> Option<&str> {
    match &h.owner {
        Some(Owner::Task { task: t } | Owner::Job { job: t, .. }) => Some(bare(t)).filter(|id| !id.is_empty()),
        _ => None,
    }
}

/// The sandboxes the minute's look asks, with the task id each is asked about: only those online now. Asking an
/// asleep box wakes it (a routed command is a real request), so none ever slept; asleep, off or in error, it's kept
/// and asked once it's up again.
pub fn to_check(all: &[Held]) -> Vec<(&Held, &str)> {
    all.iter().filter(|h| !h.dropping && h.state == "online").filter_map(|h| checkable(h).map(|id| (h, id))).collect()
}

/// The task a copy is kept of here while `h` runs it (ADR-0257): a task's own sandbox on one of the user's destinations.
pub fn copied(h: &Held) -> Option<&str> {
    let Some(Owner::Task { task }) = &h.owner else { return None };
    (!h.dropping && !h.destination.is_empty() && !h.remote.is_empty()).then(|| bare(task)).filter(|id| !id.is_empty())
}

/// How long until a running task is copied again: a quarter of a minute, longer when it's big (at most 100 KB a second).
pub fn copy_gap(size: u64) -> i64 {
    i64::try_from(size / 100).unwrap_or(i64::MAX).max(15_000)
}

/// What a run says when its sandbox was killed under it: why, how old the copy here is, and where its log is.
pub fn killed(why: &str, ago_s: i64, log: Option<&str>) -> String {
    let why = why.trim().trim_end_matches('.');
    let why = if why.is_empty() { String::new() } else { format!(": {why}") };
    let log = log.map(|l| format!(" The sandbox's log is in `{l}`.")).unwrap_or_default();
    format!(
        "The sandbox ended while this ran{why}. The conversation and the changes are kept here, up to {ago_s} s before wisp noticed. Reply to go on in a new sandbox.{log}"
    )
}

/// What the sweep drops: a drop that failed, a launch that never got its task, and a crew job's sandbox never named
/// (crew stopped before `sandbox.own`) [`PENDING_MS`] after its machine was added: it would hold one of the user's
/// few sandboxes for good. One with no owner at all stays: `wisp sandbox new` makes the user's own that way (a make
/// here that fails half way drops its box itself).
pub fn sweep(all: &[Held], now: i64) -> Vec<&Held> {
    all.iter()
        .filter(|h| {
            h.dropping
                || match &h.owner {
                    Some(Owner::Pending { pending }) => now - pending > PENDING_MS,
                    Some(Owner::Job { job, .. }) => bare(job).is_empty() && now - h.added > PENDING_MS,
                    _ => false,
                }
        })
        .collect()
}

/// The sandbox a reusable owner already has (a member's own, a delegate's, a task's judges').
pub fn reusable<'a>(all: &'a [Held], owner: &Owner) -> Option<&'a Held> {
    match owner {
        Owner::Member { .. } | Owner::Delegate { .. } | Owner::Judges { .. } => {
            all.iter().find(|h| !h.dropping && h.owner.as_ref() == Some(owner))
        }
        _ => None,
    }
}

/// A project's folder name in a sandbox (`~/code/<name>`): the folder's last part, letters, digits, `.`, `_`, `-`.
pub fn name_of(cwd: &str) -> String {
    let last = cwd.trim_end_matches(['/', '\\']).rsplit(['/', '\\']).next().unwrap_or_default();
    let n: String = last.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') { c } else { '-' }).collect();
    let n = n.trim_matches(['-', '.']).chars().take(60).collect::<String>();
    if n.is_empty() { "project".to_owned() } else { n }
}

/// A crew member's own sandbox takes each job's project into a folder of its own (`~/code/<name>-<seed>`): the
/// member runs jobs side by side in one sandbox, and a fresh copy into one shared `~/code/<name>` wiped the other
/// job's live folder, and the last job's unpushed work. `seed` is any id unique to this seed; its last 8 letters or
/// digits name it. [`name_of`]'s letters, 60 characters at most.
pub fn seed_folder(cwd: &str, seed: &str) -> String {
    let tail: Vec<char> = seed.chars().filter(char::is_ascii_alphanumeric).collect();
    let tail: String = tail[tail.len().saturating_sub(8)..].iter().collect::<String>().to_ascii_lowercase();
    let tail = if tail.is_empty() { "seed".to_owned() } else { tail };
    let base: String = name_of(cwd).chars().take(60 - 1 - tail.len()).collect();
    format!("{}-{tail}", base.trim_end_matches(['-', '.']))
}

/// Where the project goes raw (ADR-0060): `POST /api/sandbox/seed/<key>/<part>` on the sandbox, sent by
/// `machines.send` (every ref as one bundle, and what isn't committed, new files too), then `sandbox.seed {key}`.
pub const SEED_ROUTE: &str = "/sandbox/seed";

/// The upload of `part` (`bundle`, `patch`) for seed `key`, as a file name in `~/.sandbox/incoming`; `None`: not a
/// part. The key is cut to one path segment, whatever it says.
pub fn upload_name(key: &str, part: &str) -> Option<String> {
    let k: String = key.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '_' | '-') { c } else { '-' }).take(80).collect();
    let k = if k.trim_matches('-').is_empty() { "seed".to_owned() } else { k };
    // `task`: a kept task going into a new sandbox (ADR-0203)
    matches!(part, "bundle" | "patch" | "task").then(|| format!("{k}.{part}"))
}

/// The most chunks one part may come in: 256 MB in 1 MB chunks, with room (ADR-0192 §3.4).
pub const MAX_PARTS: u32 = 1024;

/// One chunk of a chunked upload (`POST /api/sandbox/seed/<key>/<part>/<index>`): its file in `~/.sandbox/incoming`.
pub fn chunk_name(key: &str, part: &str, index: &str) -> Option<String> {
    let i: u32 = index.parse().ok().filter(|i| *i < MAX_PARTS)?;
    // `007` and `7` would be one chunk written twice: only the plain number
    (i.to_string() == index).then_some(())?;
    upload_name(key, part).map(|n| format!("{n}.{i}"))
}

/// The origin as a sandbox can clone it without keys (ADR-0197): an SSH spelling (`git@host:o/r.git`,
/// `ssh://git@host/o/r.git`) as HTTPS, an HTTP(S) or `file://` one as it is (a box on this computer reaches the
/// latter; one far away fails at once and the project goes whole); `None` for a bare path or no origin.
pub fn clone_url(origin: &str) -> Option<String> {
    let o = origin.trim();
    if o.starts_with("https://") || o.starts_with("http://") || o.starts_with("file://") {
        return Some(o.to_owned());
    }
    if let Some(rest) = o.strip_prefix("ssh://") {
        let rest = rest.split_once('@').map_or(rest, |(_, r)| r);
        let (host, path) = rest.split_once('/')?;
        let host = host.split(':').next().unwrap_or(host);
        return (!host.is_empty() && !path.is_empty()).then(|| format!("https://{host}/{path}"));
    }
    // scp-like `user@host:path` (never a Windows drive `C:\…`)
    let (user_host, path) = o.split_once(':')?;
    let host = user_host.split_once('@').map_or(user_host, |(_, h)| h);
    let plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-');
    (user_host.contains('@') && host.contains('.') && host.chars().all(plain) && !path.is_empty() && !path.starts_with('/'))
        .then(|| format!("https://{host}/{path}"))
}

/// The git commands that take a thin seed in (ADR-0197), in `home/code`: a partial clone of the origin (`url`, as
/// [`clone_url`] spells it; blobs come as they're read), the bundle of what the origin lacks fetched into it (none:
/// the origin had it all), HEAD checked out on its branch, and `origin` set back to the folder's own spelling (pushes
/// go as they would from there).
pub fn seed_thin_commands(url: &str, bundle: Option<&str>, dir: &str, branch: &str, head: &str, origin: &str) -> Vec<Vec<String>> {
    let mut out = vec![
        ["clone", "--quiet", "--filter=blob:none", "--no-checkout", "-c", "core.autocrlf=false", url, dir].map(str::to_owned).to_vec(),
    ];
    if let Some(b) = bundle {
        out.push(["-C", dir, "fetch", "--quiet", b, "HEAD"].map(str::to_owned).to_vec());
    }
    out.push(if branch.is_empty() {
        ["-C", dir, "checkout", "--quiet", "--detach", head].map(str::to_owned).to_vec()
    } else {
        ["-C", dir, "checkout", "--quiet", "-B", branch, head].map(str::to_owned).to_vec()
    });
    if origin != url {
        out.push(["-C", dir, "remote", "set-url", "origin", origin].map(str::to_owned).to_vec());
    }
    out
}

/// A folder a warm sandbox seeded ahead (ADR-0202) brought to what Send carries, in `home/code`, without cloning again:
/// the bundle of what the origin lacks fetched in (none: nothing), `head` checked out over whatever was there, and
/// what isn't tracked cleared (ignored files, as a setup's `node_modules`, stay). `head` missing after the bundle is
/// fetched from `url` first ([`refresh_fetch`]); any step failing: the seed clones afresh as before.
pub fn refresh_commands(bundle: Option<&str>, dir: &str, branch: &str, head: &str) -> Vec<Vec<String>> {
    let mut out = Vec::new();
    if let Some(b) = bundle {
        out.push(["-C", dir, "fetch", "--quiet", b, "HEAD"].map(str::to_owned).to_vec());
    }
    out.push(if branch.is_empty() {
        ["-C", dir, "checkout", "--quiet", "--force", "--detach", head].map(str::to_owned).to_vec()
    } else {
        ["-C", dir, "checkout", "--quiet", "--force", "-B", branch, head].map(str::to_owned).to_vec()
    });
    out.push(["-C", dir, "clean", "-fdq"].map(str::to_owned).to_vec());
    out
}

/// The origin's commits fetched into a warm sandbox's folder (ADR-0202), when the head Send carries is newer than the
/// one seeded ahead: blobs as they're read, as the clone took them.
pub fn refresh_fetch(url: &str, dir: &str) -> Vec<String> {
    ["-C", dir, "fetch", "--quiet", "--filter=blob:none", url, "+refs/heads/*:refs/remotes/origin/*"].map(str::to_owned).to_vec()
}

/// The git commands that unpack it in the sandbox, in `home/code`: clone the bundle, check out the branch it was on,
/// keep its origin and author. The uncommitted patch is applied after (`git apply`), when there is one. The copy keeps
/// `core.autocrlf=false` in its config, so its files are byte for byte what was committed whatever the box's git says.
pub fn seed_commands(bundle: &str, dir: &str, branch: &str, origin: &str) -> Vec<Vec<String>> {
    let mut out = vec![["clone", "--quiet", "-c", "core.autocrlf=false", bundle, dir].map(str::to_owned).to_vec()];
    if !branch.is_empty() {
        out.push(["-C", dir, "checkout", "--quiet", branch].map(str::to_owned).to_vec());
    }
    out.push(["-C", dir, "remote", "remove", "origin"].map(str::to_owned).to_vec());
    if !origin.is_empty() {
        out.push(["-C", dir, "remote", "add", "origin", origin].map(str::to_owned).to_vec());
    }
    out
}

/// The sign-ins every sandbox starts with, as the grid says them: `{"claude": true}` (or a list of names).
pub fn logins_of(v: Option<&Value>) -> Vec<String> {
    match v {
        Some(Value::Object(m)) => m.iter().filter(|(_, on)| on.as_bool() == Some(true)).map(|(k, _)| k.clone()).collect(),
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(|x| x.as_str().map(str::to_owned).or_else(|| x.get("agent").and_then(Value::as_str).map(str::to_owned)))
            .collect(),
        _ => Vec::new(),
    }
}

/// Whether a harness may start in a sandbox, or why not. Claude (and Auto, which picks Claude there) runs on the
/// user's subscription once they signed in for sandboxes; the others sign in inside the sandbox (their device login,
/// asked on the task's first turn), so they may start.
pub fn may_start(agent: &str, logins: &[String]) -> Result<(), String> {
    let claude = matches!(agent, "" | "auto" | "claude");
    if claude && !logins.iter().any(|l| l == "claude") {
        return Err("Sign in to Claude for sandboxes first: Settings → Cloud → Sandboxes → Sign in (once for all of them).".into());
    }
    Ok(())
}

/// When a crew job that met a full grid tries again: after `RETRY_MS`, doubling per try, at most `RETRY_MAX_MS`.
pub fn retry_in(tries: u32) -> i64 {
    RETRY_MS.saturating_mul(1_i64 << tries.min(10)).min(RETRY_MAX_MS)
}

fn plain(out: &str) -> String {
    plain_with(out, false)
}

/// [`plain`], with the cursor moves that space words out (`ESC [ n G`, `ESC [ n C`: Claude Code 2.1 lays its messages
/// out that way, no space characters between the words) read as spaces.
fn plain_spaced(out: &str) -> String {
    plain_with(out, true)
}

fn plain_with(out: &str, spaced: bool) -> String {
    // the terminal's colours and cursor moves out (CSI: `ESC [ … final`), and its titles and hyperlinks (OSC:
    // `ESC ] … BEL` or `ESC ] … ESC \`): Claude prints its sign-in link as a hyperlink, whose target and text would
    // otherwise run together into one broken link
    let mut s = String::with_capacity(out.len());
    let mut it = out.chars().peekable();
    while let Some(c) = it.next() {
        if c != '\u{1b}' {
            if c != '\u{7}' {
                s.push(c);
            }
            continue;
        }
        match it.next() {
            Some('[') => {
                for c in it.by_ref() {
                    if ('@'..='~').contains(&c) {
                        if spaced && (c == 'G' || c == 'C') {
                            s.push(' ');
                        }
                        break;
                    }
                }
            }
            Some(']') => {
                while let Some(c) = it.next() {
                    if c == '\u{7}' {
                        break;
                    }
                    if c == '\u{1b}' && it.peek() == Some(&'\\') {
                        it.next();
                        break;
                    }
                }
            }
            _ => {}
        }
    }
    s
}

/// The sign-in link `claude setup-token` printed, once it has.
pub fn setup_link(out: &str) -> Option<String> {
    let p = plain(out);
    let at = p.find("https://")?;
    let link: String = p[at..].chars().take_while(|c| !c.is_whitespace()).collect();
    (link.contains("oauth") || link.contains("claude")).then_some(link)
}

/// Why `claude setup-token` refused the code it was given, in its own words ("That code wasn't accepted. It may be
/// incomplete, expired, …"), once it has said so: it then waits for Enter to try again, and prints no token.
pub fn setup_refused(out: &str) -> Option<String> {
    let p = plain_spaced(out);
    let at = p.find("OAuth error:")?;
    let rest = &p[at + "OAuth error:".len()..];
    let end = rest.find("Press Enter")?;
    let why = rest[..end].split_whitespace().collect::<Vec<_>>().join(" ");
    (!why.is_empty()).then_some(why)
}

/// The token `claude setup-token` printed at the end (`sk-ant-oat01-…`), once it has, the line breaks the
/// terminal put in it taken out.
pub fn setup_token(out: &str) -> Option<String> {
    token_read(out).map(|(t, _)| t)
}

/// [`setup_token`] once it's printed whole: something after it ends it (a blank line, the next words), so a token
/// still coming in over a wrapped line isn't taken half.
pub fn setup_token_whole(out: &str) -> Option<String> {
    token_read(out).and_then(|(t, ended)| ended.then_some(t))
}

/// The token, and whether anything after it ended it.
fn token_read(out: &str) -> Option<(String, bool)> {
    let p = plain(out);
    let at = p.find("sk-ant-oat01-")?;
    // a wrapped token goes on after a single line break; a blank line (or anything else) ends it
    let text: String = p[at..].chars().filter(|c| *c != '\r').collect();
    let mut tok = String::new();
    let mut breaks = 0;
    let mut ended = false;
    for c in text.chars() {
        if c == '\n' {
            breaks += 1;
            if breaks > 1 {
                ended = true;
                break;
            }
            continue;
        }
        if !(c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            ended = true;
            break;
        }
        breaks = 0;
        tok.push(c);
    }
    (tok.len() > 30).then_some((tok, ended))
}

// ADR-0203: a sandbox task kept here when its sandbox goes, reopened in a new one by a follow-up.

/// The parts `sandbox.keep` packs, each a file under `~/.sandbox/outgoing/<key>/` there and `<plugin>/kept/<task>/` here.
pub const KEPT_PARTS: [&str; 3] = ["task", "bundle", "patch"];

/// A kept part's file name: one of [`KEPT_PARTS`], else none (a route's part never names a path).
pub fn kept_part(part: &str) -> Option<&'static str> {
    KEPT_PARTS.into_iter().find(|p| *p == part)
}

/// A key or task id as a folder name: letters, digits, `-` and `_` only, never empty.
pub fn safe_key(key: &str) -> Option<String> {
    (!key.is_empty() && key.len() <= 96 && key.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))).then(|| key.to_owned())
}

/// The `git` args that pack a kept folder's commits into `bundle`: with an origin it has refs of (`thin`), only what no
/// remote-tracking ref of `origin` reaches (git refuses an empty one: then there's nothing but the head to send);
/// else HEAD and its branch whole.
pub fn keep_bundle_args(bundle: &str, branch: &str, thin: bool) -> Vec<String> {
    let mut b = vec!["bundle".to_owned(), "create".to_owned(), bundle.to_owned(), "HEAD".to_owned()];
    if !branch.is_empty() {
        b.push(branch.to_owned());
    }
    if thin {
        b.extend(["--not".to_owned(), "--remotes=origin".to_owned()]);
    }
    b
}

/// Whether git's refusal of a bundle says it would be empty (a remote has every commit already).
pub fn empty_bundle(said: &str) -> bool {
    said.contains("empty bundle")
}

/// The task's `wisp.sandbox` slot says it's kept here (its sandbox went).
pub fn is_kept(slot: Option<&Value>) -> bool {
    slot.and_then(|v| v.get("kept")).is_some_and(|k| !k.is_null())
}

/// The destination a kept task's sandbox ran on (none: the grid), so its reopen goes there again.
pub fn kept_destination(slot: Option<&Value>) -> Option<String> {
    slot?.get("kept")?.get("destination")?.as_str().filter(|d| !d.is_empty()).map(str::to_owned)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::needless_pass_by_value)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_chunk_is_named_by_its_upload_and_a_plain_index() {
        assert_eq!(chunk_name("seed-1", "bundle", "0").as_deref(), Some("seed-1.bundle.0"));
        assert_eq!(chunk_name("seed-1", "patch", "1023").as_deref(), Some("seed-1.patch.1023"));
        for (part, i) in [("bundle", "1024"), ("bundle", "07"), ("bundle", "-1"), ("bundle", "x"), ("bundle", ""), ("etc", "0")] {
            assert_eq!(chunk_name("k", part, i), None, "{part}/{i}");
        }
        assert_eq!(chunk_name("../../x", "bundle", "0").as_deref(), Some("------x.bundle.0"), "no path out of incoming");
    }

    fn m(id: &str, data: Value) -> Value {
        json!({ "id": id, "data": data })
    }

    #[test]
    fn done_asks_about_the_tasks_own_sandbox_and_its_judges_never_a_delegates() {
        let list = vec![
            m("s1", json!({ "sandbox": "a1", "owner": { "task": "peer1:t1" } })),
            m("s2", json!({ "sandbox": "a2", "owner": { "judges": "t1" } })),
            m("s3", json!({ "sandbox": "a3", "owner": { "lead": "t1", "member": "far" } })),
            m("s4", json!({ "sandbox": "a4", "owner": { "crew": "c1", "job": "t1" } })),
            m("s5", json!({ "sandbox": "a5", "owner": { "task": "peer1:t2" } })),
            m("s6", json!({ "sandbox": "a6", "owner": { "task": "peer1:t1" }, "dropping": true })),
            m("s7", json!({ "sandbox": "a7" })),
        ];
        let all = held(&list);
        let ids = |task: &str| for_done(&all, task).iter().map(|h| h.machine.clone()).collect::<Vec<_>>();
        // by the app's key or the bare id: the same task
        assert_eq!(ids("peer1:t1"), ["s1", "s2"]);
        assert_eq!(ids("t1"), ["s1", "s2"]);
        assert_eq!(ids("t2"), ["s5"]);
        assert_eq!(ids(""), Vec::<String>::new());
        assert_eq!(ids("peer1:"), Vec::<String>::new());
    }

    #[test]
    fn a_sandbox_holds_work_until_its_changes_are_pushed_and_committed() {
        let task = Owner::Task { task: "p:t1".into() };
        let at = |changed, uncommitted, pushed| holds(Some(&task), Some(Left { changed, uncommitted, pushed }));
        assert_eq!(at(false, 0, false), Some(false), "nothing changed since it came in");
        assert_eq!(at(true, 0, false), Some(true), "commits never pushed");
        assert_eq!(at(true, 0, true), Some(false), "pushed: the work is on its remote");
        assert_eq!(at(true, 2, true), Some(true), "pushed, but files left uncommitted");
        assert_eq!(at(false, 1, false), Some(false), "uncommitted, but only what came in from here");
        assert_eq!(holds(Some(&task), None), None, "couldn't ask: Done counts it as holding work");
        assert_eq!(holds(Some(&Owner::Judges { judges: "t1".into() }), None), Some(false), "judges only read");
    }

    #[test]
    fn a_sandbox_has_one_owner_and_is_never_a_place_you_pick() {
        let list = vec![
            m("mac", json!({ "computer": "c1" })),
            m("s1", json!({ "sandbox": "a1", "owner": { "task": "h:t1" } })),
            m("s2", json!({ "sandbox": "a2", "owner": { "crew": "ada" } })),
            m("s3", json!({ "sandbox": "a3", "owner": { "crew": "ada", "job": "t9" } })),
            m("s4", json!({ "sandbox": "a4", "owner": { "lead": "t1", "member": "codex" } })),
            m("s5", json!({ "sandbox": "a5", "owner": { "judges": "t1" } })),
            m("s6", json!({ "sandbox": "a6", "owner": { "pending": 5 } })),
        ];
        assert_eq!(list.iter().filter(|x| placeable(x)).count(), 1, "only the computer is a place");
        // as `machines.list` gives it: the data flattened into the machine
        let flat = json!({ "id": "s9", "sandbox": "a9", "owner": { "task": "s9:t" }, "url": "http://sb" });
        assert!(!placeable(&flat));
        assert_eq!(held(&[flat])[0].owner, Some(Owner::Task { task: "s9:t".into() }));
        let h = held(&list);
        assert_eq!(h.len(), 6);
        assert_eq!(h[0].owner, Some(Owner::Task { task: "h:t1".into() }));
        assert_eq!(h[1].owner, Some(Owner::Member { crew: "ada".into() }));
        assert_eq!(h[2].owner, Some(Owner::Job { crew: "ada".into(), job: "t9".into() }));
        assert_eq!(h[3].owner, Some(Owner::Delegate { lead: "t1".into(), member: "codex".into() }));
        assert_eq!(h[4].owner, Some(Owner::Judges { judges: "t1".into() }));
        assert_eq!(h[5].owner, Some(Owner::Pending { pending: 5 }));
        assert_eq!(Owner::Job { crew: "ada".into(), job: "t9".into() }.to_value(), json!({ "crew": "ada", "job": "t9" }));
        // the reusable ones come back for the same owner; a task's never does
        assert_eq!(reusable(&h, &Owner::Member { crew: "ada".into() }).map(|x| x.machine.as_str()), Some("s2"));
        assert_eq!(reusable(&h, &Owner::Task { task: "h:t1".into() }), None);
    }

    #[test]
    fn deleting_the_owner_drops_its_sandboxes_whatever_the_sandbox_answers() {
        let list = vec![
            m("s1", json!({ "sandbox": "a1", "owner": { "task": "h:t1" } })),
            m("s3", json!({ "sandbox": "a3", "owner": { "crew": "ada", "job": "m3|t9" } })),
            m("s4", json!({ "sandbox": "a4", "owner": { "lead": "h:t1", "member": "codex" } })),
            m("s5", json!({ "sandbox": "a5", "owner": { "judges": "t1" } })),
            m("s7", json!({ "sandbox": "a7", "owner": { "task": "h:t2" } })),
            m("s2", json!({ "sandbox": "a2", "owner": { "crew": "ada" } })),
        ];
        let h = held(&list);
        let ids = |v: Vec<&Held>| v.iter().map(|x| x.machine.clone()).collect::<Vec<_>>();
        assert_eq!(ids(gone_with_task(&h, "t1")), ["s1", "s4", "s5"], "its own, its delegates', its judges'");
        assert_eq!(ids(gone_with_task(&h, "h:t9")), ["s3"], "a job's goes with the job");
        assert_eq!(ids(gone_with_member(&h, "ada")), ["s3", "s2"]);
    }

    /// SBX-A2: the grid counts every sandbox of the user's against their cap, but Settings listed only the ones a
    /// machine here keeps; one made elsewhere (or whose machine went) held a slot nobody could see or delete.
    #[test]
    fn settings_lists_every_sandbox_the_grid_holds_and_this_computers_alone_when_the_grid_cant_be_asked() {
        let local = vec![
            json!({ "id": "m1", "name": "Sandbox web", "sandbox": "aa", "owner": { "task": "p:t1" }, "state": "asleep" }),
            json!({ "id": "mac", "name": "Mac", "computer": "c1" }),
        ];
        let grid = vec![json!({ "id": "aa", "name": "web" }), json!({ "id": "bb", "name": "api" }), json!({ "id": "cc", "name": "" })];
        let ids = |v: &[Listed]| v.iter().map(|l| (l.sandbox.clone(), l.elsewhere)).collect::<Vec<_>>();
        // local only (the grid lists none)
        let only = listed(&local, Some(&[]));
        assert_eq!(ids(&only), [("aa".to_owned(), false)]);
        assert_eq!((only[0].machine.as_str(), only[0].state.as_str()), ("m1", "asleep"), "its owner and state as here");
        // both: the local row keeps its owner; the grid's others come after, elsewhere
        let both = listed(&local, Some(&grid));
        assert_eq!(ids(&both), [("aa".to_owned(), false), ("bb".to_owned(), true), ("cc".to_owned(), true)]);
        assert_eq!(both[0].owner, json!({ "task": "p:t1" }));
        assert_eq!((both[1].name.as_str(), both[1].machine.as_str(), &both[1].owner), ("api", "", &Value::Null));
        assert_eq!(both[2].name, "cc", "no name: its id");
        // grid only
        assert_eq!(ids(&listed(&[], Some(&grid[1..2]))), [("bb".to_owned(), true)]);
        // the grid unreachable: this computer's, never blank
        assert_eq!(ids(&listed(&local, None)), [("aa".to_owned(), false)]);
    }

    /// SBX-A1: an agent's `sandbox.drop {machine}` and `sandbox.own` reached any sandbox; now only its own task's, and a
    /// delegate's still holding work is the user's to delete.
    #[test]
    fn an_agent_touches_only_its_own_tasks_sandboxes() {
        let h = held(&[
            m("mine", json!({ "sandbox": "a1", "owner": { "task": "p:A" } })),
            m("judges", json!({ "sandbox": "a2", "owner": { "judges": "A" } })),
            m("delegate", json!({ "sandbox": "a3", "owner": { "lead": "h:A", "member": "codex" } })),
            m("job", json!({ "sandbox": "a4", "owner": { "crew": "ada", "job": "m|A" } })),
            m("theirs", json!({ "sandbox": "a5", "owner": { "task": "p:B" } })),
            m("member", json!({ "sandbox": "a6", "owner": { "crew": "ada" } })),
            m("pending", json!({ "sandbox": "a7", "owner": { "pending": 5 } })),
            m("nobody", json!({ "sandbox": "a8" })),
            m("unnamed", json!({ "sandbox": "a9", "owner": { "crew": "ada", "job": "" } })),
        ]);
        let ok: Vec<&str> = h.iter().filter(|x| may_agent_touch(x.owner.as_ref(), "srv:A")).map(|x| x.machine.as_str()).collect();
        assert_eq!(ok, ["mine", "judges", "delegate", "job"], "own task allowed, every other refused");
        assert!(!may_agent_touch(h[0].owner.as_ref(), ""), "no task, nothing");
        // drop: its own goes; another task's is refused; its own still holding work is the user's
        assert_eq!(agent_drop_refusal(&h[0], "A", false), None);
        assert!(agent_drop_refusal(&h[4], "A", false).unwrap().contains("only its own task's"));
        assert!(agent_drop_refusal(&h[2], "A", true).unwrap().contains("the user deletes it"));
        // own: its own as its own; never another's, never a launch's, never `{pending}` on someone else's
        let task = |t: &str| Owner::Task { task: t.into() };
        assert_eq!(agent_own_refusal(h[0].owner.as_ref(), &Owner::Judges { judges: "A".into() }, "A"), None);
        assert!(agent_own_refusal(h[4].owner.as_ref(), &task("p:A"), "A").is_some(), "stealing another task's");
        assert!(agent_own_refusal(h[0].owner.as_ref(), &task("p:B"), "A").is_some(), "giving its own away");
        assert!(agent_own_refusal(h[4].owner.as_ref(), &Owner::Pending { pending: 1 }, "A").is_some(), "pending-steal");
        assert!(agent_own_refusal(h[0].owner.as_ref(), &Owner::Pending { pending: 1 }, "A").is_some());
        assert!(agent_own_refusal(h[6].owner.as_ref(), &task("p:A"), "A").is_some(), "a launch's isn't its own");
        assert!(agent_own_refusal(h[7].owner.as_ref(), &task("p:A"), "A").is_some(), "nobody's is the user's");
        // a job it handed out starting in that member's sandbox: crew names it, under the agent's call
        let job = |crew: &str| Owner::Job { crew: crew.into(), job: "m|J".into() };
        assert_eq!(agent_own_refusal(h[8].owner.as_ref(), &job("ada"), "A"), None);
        assert!(agent_own_refusal(h[8].owner.as_ref(), &job("bob"), "A").is_some(), "another member's job");
        assert!(agent_own_refusal(h[3].owner.as_ref(), &job("ada"), "B").is_some(), "a named job isn't renamed");
    }

    #[test]
    fn the_sweep_drops_failed_drops_and_launches_that_never_finished() {
        let list = vec![
            m("s1", json!({ "sandbox": "a1", "owner": { "pending": 0 } })),
            m("s2", json!({ "sandbox": "a2", "owner": { "pending": PENDING_MS } })),
            m("s3", json!({ "sandbox": "a3", "owner": { "task": "t" }, "dropping": true })),
            m("s4", json!({ "sandbox": "a4", "owner": { "task": "t" } })),
        ];
        let h = held(&list);
        assert_eq!(sweep(&h, PENDING_MS + 1).iter().map(|x| x.machine.as_str()).collect::<Vec<_>>(), ["s1", "s3"]);
    }

    /// A box as `machines.list` gives it: its data flattened in, its link's state, when it was added.
    fn row(id: &str, state: &str, added: i64, owner: Value) -> Value {
        json!({ "id": id, "sandbox": format!("sb-{id}"), "owner": owner, "state": state, "addedAt": added })
    }

    /// SBX-1: a crew job's sandbox is placed as `{crew, job: ""}` and named once its task started there. The minute's
    /// look asked runtime there about task `""` (not found) and deleted it while it was still being seeded; it's never
    /// asked now, and one crew never named goes with the sweep after `PENDING_MS`, as a launch that never got its task.
    #[test]
    fn a_crew_jobs_sandbox_not_named_yet_is_never_checked_and_the_sweep_takes_it_once_it_is_old() {
        let h = held(&[
            row("unnamed", "online", 1_000, json!({ "crew": "ada", "job": "" })),
            row("named", "online", 1_000, json!({ "crew": "ada", "job": "m|t1" })),
            row("task", "online", 1_000, json!({ "task": "p:t2" })),
        ]);
        assert_eq!(checkable(&h[0]), None, "job \"\" isn't asked about");
        assert_eq!(checkable(&h[1]), Some("t1"));
        assert_eq!(checkable(&h[2]), Some("t2"));
        let ids = |v: Vec<&Held>| v.iter().map(|x| x.machine.clone()).collect::<Vec<_>>();
        assert!(sweep(&h, 1_000 + PENDING_MS).is_empty(), "not before PENDING_MS");
        assert_eq!(ids(sweep(&h, 1_001 + PENDING_MS)), ["unnamed"], "after it, only the one never named");
    }

    /// SBX-2: asking an asleep box about its task wakes it (machines sends a routed command to a box that wakes on a
    /// request), so the minute's look kept every task's sandbox awake. Only online boxes are asked.
    #[test]
    fn the_minutes_look_asks_only_online_task_and_job_sandboxes() {
        let mut list = Vec::new();
        for state in ["online", "asleep", "off", "error", "connecting"] {
            list.push(row(&format!("{state}-task"), state, 0, json!({ "task": "p:t1" })));
            list.push(row(&format!("{state}-job"), state, 0, json!({ "crew": "ada", "job": "m|t2" })));
            list.push(row(&format!("{state}-unnamed"), state, 0, json!({ "crew": "ada", "job": "" })));
            list.push(row(&format!("{state}-member"), state, 0, json!({ "crew": "ada" })));
            list.push(row(&format!("{state}-pending"), state, 0, json!({ "pending": 5 })));
        }
        let h = held(&list);
        let asked: Vec<(&str, &str)> = to_check(&h).into_iter().map(|(h, id)| (h.machine.as_str(), id)).collect();
        assert_eq!(asked, [("online-task", "t1"), ("online-job", "t2")]);
    }

    /// SBX-4: the sweep's rules around a make that failed half way. A make drops its own box on failure (host test
    /// `tests/make.rs`); the sweep keeps an ownerless one, which `wisp sandbox new` makes as the user's own, keeps owned
    /// ones, and takes failed drops and old launches as before.
    #[test]
    fn the_sweep_keeps_ownerless_and_owned_sandboxes_and_takes_failed_drops_and_old_launches() {
        let h = held(&[
            json!({ "id": "bare", "sandbox": "a0", "state": "off", "addedAt": 0 }),
            row("member", "off", 0, json!({ "crew": "ada" })),
            row("job", "off", 0, json!({ "crew": "ada", "job": "m|t1" })),
            row("task", "off", 0, json!({ "task": "p:t1" })),
            row("pending", "off", 0, json!({ "pending": 0 })),
            json!({ "id": "dropping", "sandbox": "a5", "owner": { "task": "p:t" }, "dropping": true, "addedAt": PENDING_MS * 9 }),
            json!({ "id": "young", "sandbox": "a6", "addedAt": PENDING_MS }),
        ]);
        assert_eq!(h[0].owner, None);
        let ids: Vec<&str> = sweep(&h, PENDING_MS + 1).iter().map(|x| x.machine.as_str()).collect();
        assert_eq!(ids, ["pending", "dropping"], "a `wisp sandbox new` box (no owner) is the user's");
    }

    /// SBX-3: each seed into a member's own sandbox gets a folder of its own, never another job's.
    #[test]
    fn a_members_seed_lands_in_a_folder_of_its_own() {
        let a = seed_folder("/Users/me/code/web app/", "019a2b3c-0000-7000-8000-00000000abcd");
        let b = seed_folder("/Users/me/code/web app/", "019a2b3c-0000-7000-8000-00000000abce");
        assert_eq!(a, "web-app-0000abcd");
        assert_ne!(a, b, "unique per seed");
        assert_ne!(a, name_of("/Users/me/code/web app/"));
        let long = seed_folder(&"x".repeat(200), "deadbeef");
        assert!(long.len() <= 60 && long.ends_with("-deadbeef"), "{long}");
        assert_eq!(seed_folder("/a/../.ssh", "../x"), "ssh-x", "letters, digits, ., _ and - only");
        assert_eq!(name_of(&seed_folder("/a/web", "k1")), seed_folder("/a/web", "k1"), "the seed's name_of keeps it");
    }

    #[test]
    fn a_projects_work_goes_in_as_a_bundle_and_its_uncommitted_changes() {
        assert_eq!(name_of("/Users/me/code/web app/"), "web-app");
        assert_eq!(name_of("/"), "project");
        assert_eq!(upload_name("seed-1", "bundle").as_deref(), Some("seed-1.bundle"));
        assert_eq!(upload_name("../../.ssh/x", "patch").as_deref(), Some("-------ssh-x.patch"), "one segment, whatever it says");
        assert_eq!(upload_name("..", "bundle").as_deref(), Some("seed.bundle"));
        assert!(upload_name("k", "../x").is_none());
        // ADR-0197: a thin seed clones the origin a sandbox can reach, keys or not
        assert_eq!(clone_url("git@github.com:me/web.git").as_deref(), Some("https://github.com/me/web.git"));
        assert_eq!(clone_url("ssh://git@github.com/me/web.git").as_deref(), Some("https://github.com/me/web.git"));
        assert_eq!(clone_url("ssh://git@gitlab.example.com:2222/me/web.git").as_deref(), Some("https://gitlab.example.com/me/web.git"));
        assert_eq!(clone_url("https://github.com/WispAgents/wisp").as_deref(), Some("https://github.com/WispAgents/wisp"));
        assert_eq!(clone_url("file:///srv/web.git").as_deref(), Some("file:///srv/web.git"));
        for local in ["/Users/me/web", "C:\\code\\web", "../web", ""] {
            assert_eq!(clone_url(local), None, "{local}: a sandbox can't reach it");
        }
        let thin = seed_thin_commands(
            "https://github.com/me/web.git",
            Some("/h/in.bundle"),
            "/h/code/web",
            "fix",
            "abc123",
            "git@github.com:me/web.git",
        );
        assert_eq!(
            thin[0],
            [
                "clone",
                "--quiet",
                "--filter=blob:none",
                "--no-checkout",
                "-c",
                "core.autocrlf=false",
                "https://github.com/me/web.git",
                "/h/code/web"
            ]
        );
        assert_eq!(thin[1], ["-C", "/h/code/web", "fetch", "--quiet", "/h/in.bundle", "HEAD"]);
        assert_eq!(thin[2], ["-C", "/h/code/web", "checkout", "--quiet", "-B", "fix", "abc123"]);
        assert_eq!(thin[3], ["-C", "/h/code/web", "remote", "set-url", "origin", "git@github.com:me/web.git"]);
        let all_there = seed_thin_commands("https://h/r", None, "/d", "", "abc", "https://h/r");
        assert_eq!(all_there.len(), 2, "no bundle, same spelling: clone and check out, detached");
        assert_eq!(all_there[1], ["-C", "/d", "checkout", "--quiet", "--detach", "abc"]);
        let seed = seed_commands("/h/in.bundle", "/h/code/web", "fix-login", "git@github.com:me/web.git");
        assert_eq!(seed[0], ["clone", "--quiet", "-c", "core.autocrlf=false", "/h/in.bundle", "/h/code/web"]);
        assert_eq!(seed[1], ["-C", "/h/code/web", "checkout", "--quiet", "fix-login"]);
        assert_eq!(seed.last().unwrap(), &["-C", "/h/code/web", "remote", "add", "origin", "git@github.com:me/web.git"]);
        assert_eq!(seed_commands("b", "d", "", "").len(), 2, "no branch, no origin: clone, and the bundle's origin goes");
    }

    /// ADR-0202: a warm sandbox's folder is brought to Send's head in place: the bundle in, the head checked out over
    /// what the seed ahead left (forced), untracked files cleared but ignored ones kept (`clean -fd`, never `-x`).
    #[test]
    fn a_warm_folder_is_refreshed_in_place_and_keeps_its_ignored_files() {
        let r = refresh_commands(Some("/h/in.bundle"), "/h/code/web", "fix", "abc123");
        assert_eq!(r[0], ["-C", "/h/code/web", "fetch", "--quiet", "/h/in.bundle", "HEAD"]);
        assert_eq!(r[1], ["-C", "/h/code/web", "checkout", "--quiet", "--force", "-B", "fix", "abc123"]);
        assert_eq!(r[2], ["-C", "/h/code/web", "clean", "-fdq"]);
        assert!(!r[2].iter().any(|a| a.starts_with('-') && a.contains('x')), "ignored files stay (no -x)");
        let detached = refresh_commands(None, "/d", "", "abc");
        assert_eq!(detached.len(), 2, "no bundle: nothing fetched from it");
        assert_eq!(detached[0], ["-C", "/d", "checkout", "--quiet", "--force", "--detach", "abc"]);
        assert_eq!(
            refresh_fetch("https://github.com/me/web.git", "/d"),
            ["-C", "/d", "fetch", "--quiet", "--filter=blob:none", "https://github.com/me/web.git", "+refs/heads/*:refs/remotes/origin/*"]
        );
    }

    #[test]
    fn a_launch_on_a_harness_not_signed_in_for_sandboxes_is_refused_up_front() {
        assert!(may_start("claude", &[]).unwrap_err().contains("Settings → Cloud → Sandboxes"));
        assert!(may_start("auto", &[]).is_err());
        assert_eq!(may_start("claude", &["claude".into()]), Ok(()));
        assert_eq!(may_start("codex", &[]), Ok(()), "codex signs in inside, with its device login");
        // the grid says them as a map
        assert_eq!(logins_of(Some(&json!({ "claude": true }))), ["claude"]);
        assert_eq!(logins_of(Some(&json!({ "claude": false }))), Vec::<String>::new());
        assert_eq!(logins_of(Some(&json!(["claude"]))), ["claude"]);
    }

    #[test]
    fn a_crew_job_that_met_a_full_grid_tries_again_later_and_later() {
        assert_eq!((retry_in(0), retry_in(1), retry_in(9)), (60_000, 120_000, RETRY_MAX_MS));
    }

    #[test]
    fn claude_setup_token_shows_its_link_and_takes_the_code_and_the_token_goes_to_the_grid() {
        let first = "\u{1b}[2J\u{1b}[1mBrowser didn't open? Use the url below to sign in:\u{1b}[0m\r\n\r\nhttps://claude.ai/oauth/authorize?code=true&client_id=x&state=y\r\n\r\nPaste code here if prompted > ";
        assert_eq!(setup_link(first).as_deref(), Some("https://claude.ai/oauth/authorize?code=true&client_id=x&state=y"));
        assert_eq!(setup_token(first), None);
        let done = "✓ Long-lived authentication token created successfully!\r\n\r\nYour OAuth token (valid for 1 year):\r\n\r\nsk-ant-oat01-AbCdEfGhIjKlMnOpQrStUvWx\r\nYz0123456789_-tail\r\n\r\nStore this token securely.";
        assert_eq!(setup_token(done).as_deref(), Some("sk-ant-oat01-AbCdEfGhIjKlMnOpQrStUvWxYz0123456789_-tail"));
        assert_eq!(setup_link("no link yet"), None);
    }

    #[test]
    fn a_code_claude_refuses_says_why_in_its_own_words_once_it_asks_for_enter() {
        // Claude Code 2.1.334's bytes for a refused code (its words spaced by cursor moves, not spaces)
        let out = "\r\u{1b}[1C\u{1b}[1A\u{2718}\u{1b}[4GOAuth error: That code\u{1b}[27Gwasn't\u{1b}[34Gaccepted.\u{1b}[44GIt\u{1b}[47Gmay\u{1b}[51Gbe\u{1b}[54Gincomplete,\u{1b}[66Gexpired,\r\r\n\u{1b}[4Galready\u{1b}[12Gused,\r\r\n\u{1b}[4Gcode.\r\r\n\r\r\n\u{1b}[2GPress\u{1b}[8GEnter\u{1b}[14Gto\u{1b}[17Gretry\r\r\n";
        assert_eq!(setup_refused(out).as_deref(), Some("That code wasn't accepted. It may be incomplete, expired, already used, code."));
        assert_eq!(setup_refused(&out[..out.find("Press").unwrap_or(0)]), None, "not before it asks for Enter");
        assert_eq!(setup_token(out), None);
        assert_eq!(setup_refused("Paste code here if prompted > "), None);
    }

    #[test]
    fn a_sign_in_finished_in_the_browser_gives_its_token_once_printed_whole_and_its_link_reads_once() {
        // Claude Code 2.1: the link as a hyperlink (OSC 8), its text the same URL
        let url = "https://claude.ai/oauth/authorize?code=true&client_id=x&state=y";
        let out = format!(
            "\u{1b}[1mBrowser didn't open?\u{1b}[0m Use the URL below\r\n\r\n\u{1b}]8;id=mk1;{url}\u{7}{url}\u{1b}]8;;\u{7}\r\n\r\nPaste code here if prompted"
        );
        assert_eq!(setup_link(&out).as_deref(), Some(url));
        let st = format!("\u{1b}]8;id=mk1;{url}\u{1b}\\{url}\u{1b}]8;;\u{1b}\\ next");
        assert_eq!(setup_link(&st).as_deref(), Some(url));
        // the callback on localhost finished it: no code pasted, the token printed, perhaps wrapped
        let half = "Your OAuth token (valid for 1 year):\r\n\r\nsk-ant-oat01-AbCdEfGhIjKlMnOpQrStUvWx";
        assert_eq!(setup_token_whole(half), None, "still coming in");
        let wrapped = format!("{half}\r\nYz0123456789_-tail");
        assert_eq!(setup_token_whole(&wrapped), None, "a wrapped line may go on");
        let whole = format!("{wrapped}\r\n\r\nStore this token securely.");
        assert_eq!(setup_token_whole(&whole).as_deref(), Some("sk-ant-oat01-AbCdEfGhIjKlMnOpQrStUvWxYz0123456789_-tail"));
    }

    #[test]
    fn a_kept_task_reopens_and_no_other_does() {
        assert!(is_kept(Some(&json!({ "kept": { "at": 1 } }))));
        assert!(!is_kept(Some(&json!({ "kept": null }))));
        assert!(!is_kept(Some(&json!({}))));
        assert!(!is_kept(None));
        assert_eq!(kept_destination(Some(&json!({ "kept": { "destination": "aws-work" } }))).as_deref(), Some("aws-work"));
        assert_eq!(kept_destination(Some(&json!({ "kept": { "destination": "" } }))), None);
        assert_eq!(kept_part("task"), Some("task"));
        assert_eq!(kept_part("../etc"), None);
        assert_eq!(safe_key("keep-01a_b").as_deref(), Some("keep-01a_b"));
        assert_eq!(safe_key("a/b"), None);
        assert_eq!(safe_key(""), None);
        assert_eq!(upload_name("k", "task").as_deref(), Some("k.task"));
        assert_eq!(keep_bundle_args("b", "main", true), ["bundle", "create", "b", "HEAD", "main", "--not", "--remotes=origin"]);
        assert_eq!(keep_bundle_args("b", "", false), ["bundle", "create", "b", "HEAD"]);
    }
}
