//! Design mode's preview (ADR-0182), the host side: each task's preview as its agent (or My Stuff) left it, written
//! on the task's row beside `run` so every open page follows; `wisp_preview` (`terminal.agent.preview`), the agent's
//! hold on it; and `terminal.preview.attach`, a server already running shown in the task's preview.

use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

use serde_json::{Value, json};
use wisp_kernel::{Ctx, Result, WireError};
use wisp_runtime_api::SessionId;
use wisp_runtime_api::commands as rt;
use wisp_terminal_api::{self as api, PreviewState, PreviewSuggest, TermKind};
use wisp_terminal_core::preview::{self as core, Target};

use crate::registry::Registry;

/// Each task's preview state, as the row carries it.
#[derive(Debug, Default)]
pub struct Previews {
    map: Mutex<HashMap<String, PreviewState>>,
}

impl Previews {
    pub fn get(&self, id: &str) -> PreviewState {
        self.map.lock().unwrap_or_else(PoisonError::into_inner).get(id).cloned().unwrap_or_default()
    }

    /// Changes task `id`'s state; what it is now.
    pub fn update(&self, id: &str, f: impl FnOnce(&mut PreviewState)) -> PreviewState {
        let mut m = self.map.lock().unwrap_or_else(PoisonError::into_inner);
        let s = m.entry(id.to_owned()).or_default();
        f(s);
        s.clone()
    }

    /// Whether this wisp has set task `id`'s preview since it started.
    pub fn knows(&self, id: &str) -> bool {
        self.map.lock().unwrap_or_else(PoisonError::into_inner).contains_key(id)
    }

    pub fn ids(&self) -> Vec<String> {
        self.map.lock().unwrap_or_else(PoisonError::into_inner).keys().cloned().collect()
    }

    pub fn forget(&self, id: &str) {
        self.map.lock().unwrap_or_else(PoisonError::into_inner).remove(id);
    }
}

/// The task's row's `ext["wisp.terminal"]`: whether its app runs (the row menu's Run app / Stop app) and its preview
/// (Design mode's pages follow it). set-ext replaces the slot whole, so both always go together. The slot is this
/// plugin's own state, so it writes it as itself (`root_call`), whoever caused the change: an agent's `wisp_preview`
/// runs as `agent:session`, which may not write a task's plugin fields.
///
/// # Errors
/// The row couldn't be written (the task gone): the caller says so, never that it worked.
pub async fn mark(ctx: &Ctx, previews: &Previews, id: &str, running: bool, port: Option<u16>) -> Result<()> {
    // another preview of the task (ADR-0241) is its window's: the row and the agent know the first one
    if wisp_terminal_core::more::task(id) != id {
        return Ok(());
    }
    let port = port.unwrap_or_else(|| wisp_terminal_core::run::port_for(id));
    let preview = previews.get(id);
    let mut value = json!({ "run": { "running": running, "port": port } });
    if preview != PreviewState::default() {
        value["preview"] = serde_json::to_value(&preview).unwrap_or(Value::Null);
    }
    // set-ext: whole the slot is this plugin's own state, rebuilt from its in-memory run and preview on every change
    let a = rt::SetExtArgs { id: SessionId(id.to_owned()), plugin: "wisp.terminal".into(), value, expect: None };
    ctx.run::<rt::SetExt>(&ctx.root_call(), a)
        .await
        .map(|_| ())
        .inspect_err(|err| tracing::warn!(error = %err.message, task = id, "terminal: runtime.setExt"))
}

/// The row again with the preview as it is now, the run as it is.
async fn remark(ctx: &Ctx, r: &Registry, id: &str) -> Result<()> {
    mark(ctx, &r.previews, id, r.live(TermKind::Run, id), r.app_port(id)).await
}

/// The preview the row kept (`slot`: its `ext["wisp.terminal"]`), back in a wisp that restarted since: the page, the
/// size, the agent's last ask, and the server it showed (its proxy started again; a server gone since is let go, and
/// the stage offers to run the app). Once per task per start: what this wisp set since wins.
pub async fn restore(ctx: &Ctx, r: &Arc<Registry>, id: &str, slot: &Value) {
    if r.previews.knows(id) {
        return;
    }
    let Some(kept) = slot.get("preview").and_then(|v| serde_json::from_value::<PreviewState>(v.clone()).ok()) else { return };
    // known from here on: a second read meanwhile (the stage docked and undocked mounting at once) doesn't restart the
    // proxy again while this one waits on the server
    r.previews.update(id, |_| ());
    let had = kept.attached;
    let attached = match had {
        Some(p) if answers(p).await => point(r, id, Some(p)).await.map(|_| p),
        _ => None,
    };
    r.previews.update(id, |s| {
        *s = kept;
        if attached.is_none() {
            s.attached = None;
            s.label.clear();
            s.stuff.clear();
        }
    });
    // the server it showed is gone: the row says so too, so the stage offers to run the app instead of waiting on it
    if had.is_some() && attached.is_none() {
        let _ = remark(ctx, r, id).await;
    }
}

/// The same, reading the row itself: before a state this wisp hasn't seen since it started is changed, or an ask would
/// count from 1 again and look like one already answered.
async fn known(ctx: &Ctx, r: &Arc<Registry>, id: &str) {
    if r.previews.knows(id) {
        return;
    }
    if let Ok(s) = ctx.run::<rt::Get>(&ctx.root_call(), rt::IdArgs { id: SessionId(id.to_owned()) }).await {
        restore(ctx, r, id, s.ext_of("wisp.terminal")).await;
    }
}

/// The user answered ask `seq`. One made since stays.
///
/// # Errors
/// The row couldn't be written.
pub async fn answered(ctx: &Ctx, r: &Arc<Registry>, a: &api::PreviewAnsweredArgs) -> Result<()> {
    known(ctx, r, &a.id).await;
    let mut new = false;
    r.previews.update(&a.id, |s| {
        if let Some(x) = s.suggest.as_mut().filter(|x| x.seq <= a.seq && !x.answered) {
            (x.answered, new) = (true, true);
        }
    });
    if new { remark(ctx, r, &a.id).await } else { Ok(()) }
}

/// Something listens on this port on this computer (a quick connect, given up after a moment).
async fn answers(port: u16) -> bool {
    let connect = tokio::net::TcpStream::connect(("127.0.0.1", port));
    matches!(tokio::time::timeout(std::time::Duration::from_millis(400), connect).await, Ok(Ok(_)))
}

/// Design mode is on (its default, owner 2026-12-08); the proxies put its script in the pages only then (switched
/// off, nothing of it runs).
pub fn on(ctx: &Ctx, r: &Registry) -> bool {
    let on = ctx.setting(api::DESIGN_SETTING).and_then(|v| v.as_bool()).unwrap_or(true);
    r.proxies.set_design(on);
    on
}

const OFF: &str = "Design mode is off on this computer (Settings → General → Design mode). Ask the user to switch it on if they want to see the app with you here; meanwhile describe what to look at in words.";

/// A server already running on this computer in task `id`'s preview (`port` 0: back to the task's own app).
///
/// # Errors
/// The proxy couldn't start (no loopback listener at all).
pub async fn attach(ctx: &Ctx, r: &Arc<Registry>, a: &api::PreviewAttachArgs) -> Result<api::PreviewAttached> {
    if a.port > 0 && !on(ctx, r) {
        return Err(WireError::unavailable("Design mode is off on this computer (Settings → General → Design mode)."));
    }
    // another preview of the task asked for again (its window came back): the page it has goes on
    if a.port > 0 && wisp_terminal_core::more::task(&a.id) != a.id && r.previews.get(&a.id).attached == Some(a.port) {
        let proxy = r.proxies.port(&a.id);
        if proxy.is_some() {
            return Ok(api::PreviewAttached { proxy });
        }
    }
    let proxy = point(r, &a.id, (a.port > 0).then_some(a.port)).await;
    if a.port > 0 && proxy.is_none() {
        return Err(WireError::unavailable("The preview couldn't open a port on this computer."));
    }
    r.previews.update(&a.id, |s| {
        s.attached = (a.port > 0).then_some(a.port);
        s.label = if a.port > 0 { a.label.trim().chars().take(80).collect() } else { String::new() };
        s.stuff = if a.port > 0 { a.stuff.trim().chars().take(80).collect() } else { String::new() };
        if !a.path.is_empty() || a.port == 0 {
            s.path.clone_from(&a.path);
        }
        s.seq += 1;
        s.go += 1;
    });
    remark(ctx, r, &a.id).await?;
    Ok(api::PreviewAttached { proxy })
}

/// Points task `id`'s proxy at `port` (attached), or back at its own app (`None`): the proxy is started again so pages
/// load from the new server, on the same port when it's free (the same origin: the page's storage stays).
async fn point(r: &Arc<Registry>, id: &str, port: Option<u16>) -> Option<u16> {
    r.proxies.stop(id);
    match port {
        Some(p) => r.proxies.start(id, Arc::new(move || p), &r.scope).await,
        None if r.live(TermKind::Run, id) => {
            let given = r.app_port(id).unwrap_or_else(|| wisp_terminal_core::run::port_for(id));
            r.proxies.start(id, crate::run_target(r, id, given), &r.scope).await
        }
        None => None,
    }
}

fn said(text: impl Into<String>) -> api::AgentText {
    api::AgentText { text: Some(text.into()), error: None }
}

fn refused(error: impl Into<String>) -> api::AgentText {
    api::AgentText { text: None, error: Some(error.into()) }
}

/// The preview in a few lines, for the agent: what it shows, where, at what size, and what the page's console said.
fn status(r: &Registry, id: &str) -> String {
    let s = r.previews.get(id);
    let running = r.live(TermKind::Run, id);
    let proxy = r.proxies.port(id);
    let mut out = Vec::new();
    match (s.attached, running) {
        (Some(p), _) => {
            out.push(format!("The preview shows the server on port {p}{}.", if s.label.is_empty() { String::new() } else { format!(" ({})", s.label) }));
            if !s.stuff.is_empty() {
                out.push(format!("It's the My Stuff app {}: read its files with wisp_stuff id={0}, change them, and save with wisp_save id={0} (a new version), then wisp_preview action=reload to show it.", s.stuff));
            }
        }
        (None, true) => out.push(format!("The task's app runs (PORT {}).", r.app_port(id).unwrap_or_else(|| wisp_terminal_core::run::port_for(id)))),
        (None, false) => out.push(
            "Nothing runs in the preview yet: `run` starts the app (the folder's dev command, or `command`), or `attach` shows a server you started (its port)."
                .to_owned(),
        ),
    }
    if let Some(p) = proxy {
        out.push(format!(
            "Its pages load through http://localhost:{p}{} (the user's Design mode shows the same).",
            if s.path.is_empty() { "/" } else { s.path.as_str() }
        ));
    }
    if let Some(v) = &s.viewport {
        out.push(format!("Page size: {}x{}.", v.width, v.height));
    }
    let console = r.proxies.console(id);
    let c = console.lock().unwrap_or_else(PoisonError::into_inner);
    if c.is_empty() {
        out.push("No page has reported to the preview yet (the console fills once the user's preview shows a page).".to_owned());
    } else {
        let n = c.serious();
        out.push(if n == 0 {
            "The page's console has no errors or failed requests.".to_owned()
        } else {
            format!("The page's console has {n} errors or failed requests: `logs` reads them.")
        });
    }
    out.join("\n")
}

/// The page the agent named, in the task's preview: a path of what's there, or another local server (attached).
async fn go(ctx: &Ctx, r: &Arc<Registry>, id: &str, t: &Target) -> std::result::Result<(), String> {
    if let Some(p) = t.port {
        let own = r.live(TermKind::Run, id) && r.local_port(TermKind::Run, id).or_else(|| r.app_port(id)) == Some(p);
        let attached = r.previews.get(id).attached;
        if own && attached.is_some() {
            // the task's own app: what was attached lets go, the proxy back on the app
            point(r, id, None).await;
            r.previews.update(id, |s| {
                s.attached = None;
                s.label.clear();
                s.stuff.clear();
            });
        } else if !own && attached != Some(p) {
            point(r, id, Some(p)).await.ok_or("The preview couldn't open a port on this computer.")?;
            r.previews.update(id, |s| {
                s.attached = Some(p);
                s.label.clear();
                s.stuff.clear();
            });
        }
    }
    r.previews.update(id, |s| {
        if !t.path.is_empty() {
            s.path.clone_from(&t.path);
        }
        s.seq += 1;
        s.go += 1;
    });
    remark(ctx, r, id).await.map_err(|e| e.message)
}

/// One `wisp_preview` call on the agent's own task.
pub async fn agent(ctx: &Ctx, call: &wisp_kernel::Call, r: &Arc<Registry>, a: &api::AgentPreviewArgs) -> api::AgentText {
    if !on(ctx, r) {
        return refused(OFF);
    }
    let id = a.session.as_str();
    known(ctx, r, id).await;
    let action = if a.action.trim().is_empty() { "status" } else { a.action.trim() };
    match action {
        "status" => said(status(r, id)),
        "open" | "go" => {
            let t = match core::target_of(&a.path) {
                Ok(t) => t,
                Err(e) => return refused(e),
            };
            if !a.size.is_empty() {
                match core::size_of(&a.size) {
                    Ok(v) => drop(r.previews.update(id, |s| s.viewport = v)),
                    Err(e) => return refused(e),
                }
            }
            if let Err(e) = go(ctx, r, id, &t).await {
                return refused(e);
            }
            if action == "go" {
                return said(format!(
                    "The user's preview shows {} now (if they have it open).",
                    if t.path.is_empty() { "the page" } else { t.path.as_str() }
                ));
            }
            let note: String = a.note.trim().chars().take(200).collect();
            r.previews.update(id, |s| {
                let seq = s.suggest.as_ref().map_or(0, |x| x.seq) + 1;
                s.suggest = Some(PreviewSuggest { seq, path: t.path.clone(), note, answered: false });
            });
            if let Err(e) = remark(ctx, r, id).await {
                return refused(e.message);
            }
            let nothing = !r.live(TermKind::Run, id) && r.previews.get(id).attached.is_none();
            said(format!(
                "The user sees your ask on this task with Open{}. They can point at things on the page; their notes come back to you as the next message.{}",
                if t.path.is_empty() { String::new() } else { format!(" at {}", t.path) },
                if nothing { " Nothing runs yet: opening it starts the app with the folder's dev command (or call `run`)." } else { "" }
            ))
        }
        "reload" => {
            r.previews.update(id, |s| s.reload += 1);
            match remark(ctx, r, id).await {
                Ok(()) => said("Reloaded the user's preview (if they have it open)."),
                Err(e) => refused(e.message),
            }
        }
        "size" | "viewport" => match core::size_of(&a.size) {
            Ok(v) => {
                let words = v.as_ref().map_or_else(|| "as big as their preview".to_owned(), |v| format!("{}x{}", v.width, v.height));
                r.previews.update(id, |s| {
                    s.viewport = v;
                    s.seq += 1;
                });
                match remark(ctx, r, id).await {
                    Ok(()) => said(format!("The user's preview shows the page at {words}.")),
                    Err(e) => refused(e.message),
                }
            }
            Err(e) => refused(e),
        },
        "logs" => {
            let console = r.proxies.console(id);
            let text = console.lock().unwrap_or_else(PoisonError::into_inner).render(a.level == "all", 60);
            said(if text.is_empty() {
                "Nothing to report: no errors or failed requests since the pages loaded (level=all shows every line).".to_owned()
            } else {
                text
            })
        }
        "run" => run(ctx, call, r, id, &a.command).await,
        "stop" => {
            crate::hang_up(ctx, call, r, TermKind::Run, id, true).await;
            said("Stopped the task's app.")
        }
        "attach" => match a.port {
            Some(p) if p > 0 => match attach(
                ctx,
                r,
                &api::PreviewAttachArgs { id: id.to_owned(), port: p, path: a.path.clone(), label: String::new(), stuff: String::new() },
            )
            .await
            {
                Ok(_) => said(format!("The preview shows the server on port {p} now.")),
                Err(e) => refused(e.message),
            },
            _ => refused("Give the port of a server running on this computer (port: 5173)."),
        },
        other => refused(format!("`{other}` isn't an action: status, open, go, reload, size, logs, run, stop or attach.")),
    }
}

/// `run`: the task's app with `command`, else the folder's own (as Preview guesses it).
async fn run(ctx: &Ctx, call: &wisp_kernel::Call, r: &Arc<Registry>, id: &str, command: &str) -> api::AgentText {
    let command = if command.trim().is_empty() {
        match crate::run_info(ctx, call, r, id).await {
            Ok(i) => i.guess.unwrap_or_default(),
            Err(e) => return refused(e.message),
        }
    } else {
        command.trim().to_owned()
    };
    if command.is_empty() {
        return refused(
            "This folder says nothing about how its app runs (no .wisp/worktree.json run, no dev or start script): give `command`.",
        );
    }
    let args = wisp_terminal_api::RunStartArgs {
        id: id.to_owned(),
        command: command.clone(),
        cols: Some(100.0),
        rows: Some(24.0),
        restart: false,
    };
    match crate::start_run(ctx, call, r, &args).await {
        Ok(s) => {
            // the task's own app again: anything attached lets go
            if r.previews.get(id).attached.is_some() {
                r.previews.update(id, |p| {
                    p.attached = None;
                    p.label.clear();
                    p.stuff.clear();
                    p.seq += 1;
                    p.go += 1;
                });
                if let Err(e) = remark(ctx, r, id).await {
                    return refused(e.message);
                }
            }
            said(format!(
                "{} `{command}` with PORT={}; the preview shows it once it listens.",
                if s.started { "Started" } else { "Already running:" },
                s.port
            ))
        }
        Err(e) => refused(e.message),
    }
}
