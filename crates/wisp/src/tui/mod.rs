//! `wisp tui` (ADR-0024, docs/v2-tui-design.md): wisp full-screen in the terminal, a client of the sync protocol like
//! the CLI and the phone, mirroring the GUI. Three zones (the tasks in the GUI's sections, the open task's live
//! transcript, a side pane of changes / files / terminal / setup), a composer with `@` and `/` pickers and the
//! follow-up queue, a status bar, a palette (Ctrl-K), a `?` help generated from the keymap, the mouse, and views
//! (crew, automations, machines, My Stuff, settings, repo history) that are `tui.view@1` tables.
//!
//! The shell is pure and tested on ratatui's test backend: [`app::App`] (state, keys → effects), [`draw::draw`].
//! [`run`] wires them to the terminal (an input thread, a 60 fps redraw cap), the sync stream (the list topic and
//! the open task's topic, nothing polled) and the commands (each in its own task, so no key waits on the network).

pub mod app;
pub mod commands;
pub mod composer;
mod dock;
pub mod draw;
mod feed_draw;
pub mod follow;
pub mod home;
pub mod keys;
pub mod mention;
pub use wisp_view::{model, sections};
pub mod palette;
mod rail;
mod rewind;
pub mod sandbox;
pub mod themed;
pub mod thread;
pub mod views;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use ratatui::crossterm::event::{self, Event, KeyEventKind};
use ratatui::crossterm::execute;
use serde_json::{Value, json};
use tokio::sync::mpsc;

use crate::attach::{Conn, Got};
use crate::client::{CliError, Client, Result};
use app::{App, Effect, Then};

/// What the input thread hands over.
enum Input {
    Key(event::KeyEvent),
    Mouse(event::MouseEvent),
    Paste(String),
    Resize,
}

/// The terminal's events, read on their own thread (so a slow command never eats a key); paused while
/// `$EDITOR` has the terminal.
fn input_thread(tx: mpsc::Sender<Input>, paused: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        loop {
            if paused.load(Ordering::Relaxed) {
                std::thread::sleep(Duration::from_millis(30));
                continue;
            }
            if !event::poll(Duration::from_millis(30)).unwrap_or(false) {
                continue;
            }
            let Ok(ev) = event::read() else { return };
            let msg = match ev {
                Event::Key(k) if k.kind != KeyEventKind::Release => Input::Key(k),
                Event::Mouse(m) => Input::Mouse(m),
                Event::Paste(p) => Input::Paste(p),
                Event::Resize(..) => Input::Resize,
                _ => continue,
            };
            if tx.blocking_send(msg).is_err() {
                return;
            }
        }
    });
}

/// An attachment as runtime takes it, from a pasted path.
fn attachment(path: &str) -> Value {
    let p = std::path::Path::new(path);
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = p.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
    let mime = match ext.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        _ => "application/octet-stream",
    };
    let size = std::fs::metadata(p).map_or(0, |m| m.len());
    json!({ "id": name, "name": name, "mime": mime, "size": size, "path": path })
}

/// The command a send makes, and what its answer does.
/// A command's refusal in words: an answer refused because its ask changed says so plainly (the status is gone once
/// it's a string).
fn refused(then: &Then, e: &CliError) -> String {
    if *then == Then::Answered { crate::attach::answer_refused(e) } else { e.to_string() }
}

fn send_cmd(
    task: Option<String>,
    text: &str,
    attachments: &[String],
    mode: Option<app::Mode>,
    queue: bool,
    local: String,
    cwd: &str,
) -> (String, Value, Then) {
    let att: Vec<Value> = attachments.iter().map(|a| attachment(a)).collect();
    let (id, mut args, then) = match task {
        None => {
            let mut a = json!({ "prompt": text, "cwd": cwd, "attachments": att });
            // on another machine with no project shown, this folder means nothing there: its own default
            if cwd.is_empty()
                && let Some(o) = a.as_object_mut()
            {
                o.remove("cwd");
            }
            ("runtime.create".to_owned(), a, Then::Created(local, text.to_owned(), attachments.to_vec()))
        }
        Some(id) => {
            ("runtime.followUp".to_owned(), json!({ "id": id, "text": text, "queue": queue, "attachments": att }), Then::Sent(local))
        }
    };
    // a follow-up without one keeps the task's mode: one above a cap, sent as the user's, lifts it (runtime's cap::ask)
    if let Some(m) = mode {
        args["mode"] = json!(m.wire());
    }
    (id, args, then)
}

/// `wisp open <task>` as the TUI runs it: on the TUI's own wisp (its port, and its `--on` machine), not whichever one
/// `server.json` names (a TUI on `--port 4800` opened 4477's task, or none).
fn open_args(id: &str, port: Option<u16>, on: Option<&str>) -> Vec<String> {
    let mut a = Vec::new();
    if let Some(p) = port {
        a.extend(["--port".to_owned(), p.to_string()]);
    }
    if let Some(m) = on {
        a.extend(["--on".to_owned(), m.to_owned()]);
    }
    a.extend(["open".to_owned(), id.to_owned()]);
    a
}

/// A private file for `$EDITOR` (0600, a name no one can guess, made only if nothing is there, so never through a
/// link someone left at that path): the composer's text, which can hold secrets, was a world-readable
/// `wisp-tui-<pid>.md` in the shared temp dir.
fn editor_file(dir: &std::path::Path, text: &str) -> std::io::Result<std::path::PathBuf> {
    use std::io::Write as _;
    let path = dir.join(format!("wisp-tui-{}.md", crate::services::hex(&rand::random::<[u8; 12]>())));
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut o, 0o600);
    let mut f = o.open(&path)?;
    f.write_all(text.as_bytes())?;
    Ok(path)
}

/// Whether a send starts a new task: it is then filed under its project, with a worktree of its own in a git repo, as
/// `wisp "task"` from the same folder is (`scripted::in_project`); the TUI's new tasks edited the checkout in place and
/// sat under no project. A follow-up goes as it is.
fn launches(cmd: &str) -> bool {
    cmd == "runtime.create"
}

/// The terminal handed to `cmd` until it ends (the input thread paused), then taken back. Err: why it didn't work
/// (it couldn't start, or it exited non-zero).
fn handed(paused: &AtomicBool, mut cmd: std::process::Command) -> std::result::Result<(), String> {
    paused.store(true, Ordering::Relaxed);
    ratatui::restore();
    let _ = execute!(std::io::stdout(), event::DisableMouseCapture, event::DisableBracketedPaste);
    let got = match cmd.status() {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(s.code().map_or_else(|| "it was stopped".to_owned(), |c| format!("exit {c}"))),
        Err(e) => Err(format!("{}: {e}", cmd.get_program().to_string_lossy())),
    };
    // try_init, never init (it panics): a terminal that can't be taken back fails the next draw, which ends the TUI
    let _ = ratatui::try_init();
    let _ = execute!(std::io::stdout(), event::EnableMouseCapture, event::EnableBracketedPaste);
    paused.store(false, Ordering::Relaxed);
    got
}

/// Open in <harness>: `wisp open <task>` in this terminal (v1's Take over), on this TUI's wisp, the TUI back after.
fn open_in(id: &str, c: &Client, paused: &AtomicBool) -> std::result::Result<(), String> {
    let me = std::env::current_exe().map_or_else(|_| "wisp".into(), std::path::PathBuf::into_os_string);
    let mut cmd = std::process::Command::new(me);
    cmd.args(open_args(id, c.port(), c.on()));
    handed(paused, cmd)
}

/// `$EDITOR` on the composer's text; the terminal is handed over and back. Err: why nothing came back.
fn editor(text: &str, paused: &AtomicBool) -> std::result::Result<String, String> {
    let path = editor_file(&std::env::temp_dir(), text).map_err(|e| format!("no temp file: {e}"))?;
    let ed = std::env::var("VISUAL").or_else(|_| std::env::var("EDITOR")).unwrap_or_else(|_| "vi".into());
    let mut parts = ed.split_whitespace();
    let ran = match parts.next() {
        Some(bin) => {
            // the file goes in with the rest: on Windows a `.cmd` editor's whole line is escaped as one
            let mut args: Vec<String> = parts.map(str::to_owned).collect();
            args.push(path.display().to_string());
            handed(paused, crate::repo_cli::terminal(bin, &args))
        }
        None => Err("$EDITOR is empty".to_owned()),
    };
    let out = ran.and_then(|()| std::fs::read_to_string(&path).map_err(|e| e.to_string()));
    let _ = std::fs::remove_file(&path);
    out
}

/// The repo's files for `@` mentions (tracked and untracked, ignored ones left out), off the UI loop.
fn list_files(dir: String, tx: mpsc::Sender<(Then, std::result::Result<Value, String>)>) {
    tokio::spawn(async move {
        let out = tokio::process::Command::new("git")
            .args(["ls-files", "--cached", "--others", "--exclude-standard"])
            .current_dir(dir)
            .env("GIT_OPTIONAL_LOCKS", "0")
            .output()
            .await;
        let files: Vec<Value> = out
            .map(|o| String::from_utf8_lossy(&o.stdout).lines().take(20_000).map(|l| Value::String(l.to_owned())).collect())
            .unwrap_or_default();
        let _ = tx.send((Then::Mentions("file".into()), Ok(Value::Array(files)))).await;
    });
}

/// The list's two streams on `c`'s machine: the tasks (the list topic) and the projects (the `config` topic's
/// `project` rows), which the sidebar files tasks under.
fn streams(c: &Client) -> (Conn, Conn) {
    (Conn::new(c, &[wisp_runtime_api::TOPIC_LIST.to_owned()]), Conn::new(c, &["config".to_owned()]))
}

fn fold_config(app: &mut App, got: Vec<Got>) {
    fold_config_on(app, None, got);
}

fn fold_config_on(app: &mut App, on: Option<&str>, got: Vec<Got>) {
    for g in got {
        match g {
            Got::Snapshot(rows) => {
                if on.is_none() {
                    app.tasks.fold_task_order(Some(&rows), &[]);
                }
                app.tasks.projects.fold_on(on, Some(rows), Vec::new());
            }
            Got::Ops(ops) => {
                if on.is_none() {
                    app.tasks.fold_task_order(None, &ops);
                }
                app.tasks.projects.fold_on(on, None, ops);
            }
        }
    }
    if on.is_none() {
        app.th = themed::themed(app.tasks.theme(), &|k| std::env::var(k).ok());
    }
}

/// A followed machine's list or projects came (All computers): folded in as that machine's. A stream that stopped
/// says so once; its rows stay as they were.
fn came(app: &mut App, c: follow::Came) -> Vec<Effect> {
    match (c.topic, c.got) {
        (follow::Topic::List, Ok(got)) => {
            let mut changed = Vec::new();
            for g in got {
                changed.extend(match g {
                    Got::Snapshot(rows) => app.tasks.fold_on(Some(&c.on), Some(rows), Vec::new()),
                    Got::Ops(ops) => app.tasks.fold_on(Some(&c.on), None, ops),
                });
            }
            app.listed(&changed)
        }
        (follow::Topic::Config, Ok(got)) => {
            fold_config_on(app, Some(&c.on), got);
            Vec::new()
        }
        (follow::Topic::List, Err(e)) => {
            app.toast(format!("{}: {e}", app.machine_name(&c.on)), true);
            Vec::new()
        }
        // no projects from it: its tasks show without them
        (follow::Topic::Config, Err(_)) => Vec::new(),
    }
}

/// The client for a command on task `id` (All computers: the machine it runs on), else the TUI's.
fn client_for<'a>(c: &'a Client, followers: &'a follow::Followers, app: &App, id: Option<&str>) -> &'a Client {
    if !app.all {
        return c;
    }
    id.and_then(|id| app.machine_of(id)).and_then(|m| followers.client(&m)).unwrap_or(c)
}

/// The TUI moved to another machine: its list and projects, from the streams just made there. A machine that
/// doesn't answer says so; the stream retries.
/// At startup (`start_list` false) the list has started already, and its failure ended the TUI.
async fn moved_to(app: &mut App, list: &mut Conn, config: &mut Conn, start_list: bool) -> Vec<Effect> {
    let mut changed = Vec::new();
    if start_list {
        match list.start().await {
            Ok(got) => changed = fold_list(app, got),
            Err(e) => app.toast(e.to_string(), true),
        }
    }
    let fx = app.listed(&changed);
    // no projects (an older wisp, a refusal): the list shows without them
    if let Ok(got) = config.start().await {
        fold_config(app, got);
    }
    fx
}

/// A command, in its own task: its answer comes back on `tx`, so no key waits on the network.
fn spawn_cmd(c: &Client, id: String, mut args: Value, then: Then, tx: mpsc::Sender<(Then, std::result::Result<Value, String>)>) {
    let c = c.clone();
    tokio::spawn(async move {
        // in the command's own task: reading the projects never holds up a key
        if launches(&id) {
            crate::scripted::in_project(&c, &mut args).await;
        }
        let r = c.cmd(&id, args).await.map_err(|e| refused(&then, &e));
        let _ = tx.send((then, r)).await;
    });
}

/// A send's command: [`send_cmd`]'s, with the New task page's agent.
#[allow(clippy::too_many_arguments)] // an `Effect::Send`'s fields, as it has them
fn send_effect(
    task: Option<String>,
    text: &str,
    attachments: &[String],
    mode: Option<app::Mode>,
    queue: bool,
    local: String,
    agent: Option<String>,
    cwd: &str,
) -> Effect {
    let (id, mut args, then) = send_cmd(task, text, attachments, mode, queue, local, cwd);
    if let Some(a) = agent {
        args["agent"] = json!(a);
    }
    Effect::Cmd { id, args, then }
}

/// The TUI's state with its first list (the list topic and the projects, on `--on`'s machine if any), and what it does
/// first: the catalogue for the palette and the `/` menu, the harnesses for New task. No list: the TUI doesn't start.
async fn first_list(c: &Client, cwd: &str) -> Result<(App, Conn, Conn, Vec<Effect>)> {
    let th = wisp_tui_api::theme::from_env(&|k| std::env::var(k).ok());
    let mut app = App::new(views::registry(), th, cwd);
    // `--on box`: the TUI starts there (named as typed until `machines.list` says its name)
    app.machine = c.on().map(|m| (m.to_owned(), m.to_owned()));
    // on Home, as the app opens: what needs you before anything else
    (app.screen, app.focus) = (Some(app::HOME.to_owned()), app::Zone::Task);
    let (mut list, mut config) = streams(c);
    fold_list(&mut app, list.start().await?);
    let mut fx = moved_to(&mut app, &mut list, &mut config, false).await;
    fx.extend([("cli.catalogue", Then::Catalogue), ("runtime.agents", Then::Agents)].map(|(id, then)| Effect::Cmd {
        id: id.into(),
        args: json!({}),
        then,
    }));
    Ok((app, list, config, fx))
}

/// `wisp tui`.
pub async fn run(c: &Client, cwd: &str) -> Result<i32> {
    let (mut app, mut list, mut config, mut pending) = first_list(c, cwd).await?;
    // the machine the TUI is on: `/machine` in the palette moves it (commands, the list, the open task go there)
    let mut c = c.clone();
    let mut task: Option<Conn> = None;
    let mut followers = follow::Followers::default();
    let (done_tx, mut done) = mpsc::channel::<(Then, std::result::Result<Value, String>)>(64);
    let (tx, mut inputs) = mpsc::channel::<Input>(64);
    let paused = Arc::new(AtomicBool::new(false));
    input_thread(tx, paused.clone());
    let mut term = start_screen(&mut app)?;
    let mut frame = tokio::time::interval(Duration::from_millis(16));
    frame.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    let mut dirty = true;
    let out: Result<i32> = 'run: loop {
        for e in std::mem::take(&mut pending) {
            match e {
                Effect::Quit => break 'run Ok(0),
                Effect::Watch(id) => task = watch(client_for(&c, &followers, &app, id.as_deref()), &mut app, id).await,
                Effect::Follow(ids) => followers.set(&c, &ids),
                Effect::Machine(on) => {
                    c = c.with_on(on.as_deref());
                    followers.stop();
                    task = None;
                    (list, config) = streams(&c);
                    pending.extend(moved_to(&mut app, &mut list, &mut config, true).await);
                }
                // a command on a task (its `id`) goes to the machine the task runs on
                Effect::Cmd { id, args, then } => {
                    let to = client_for(&c, &followers, &app, task_of(&args));
                    spawn_cmd(to, id, args, then, done_tx.clone());
                }
                Effect::Send { task: t, text, attachments, mode, queue, local, agent } => {
                    pending.push(send_effect(t, &text, &attachments, mode, queue, local, agent, &app.launch_cwd()));
                }
                Effect::Files => list_files(cwd.to_owned(), done_tx.clone()),
                Effect::OpenIn(id) => {
                    let got = open_in(&id, client_for(&c, &followers, &app, Some(&id)), &paused);
                    app.opened_in(&id, got);
                    let _ = term.clear();
                }
                Effect::Editor(text) => {
                    let got = editor(&text, &paused);
                    app.edited(got);
                    let _ = term.clear();
                }
            }
            dirty = true;
        }
        if !pending.is_empty() {
            continue;
        }
        tokio::select! {
            i = inputs.recv() => {
                let Some(i) = i else { break Ok(0) };
                pending = match i {
                    Input::Key(k) => app.key(k),
                    Input::Mouse(m) => app.mouse(m),
                    Input::Paste(p) => { app.paste(&p); Vec::new() }
                    Input::Resize => Vec::new(),
                };
                dirty = true;
            }
            Some(got) = followers.rx.recv() => { pending = came(&mut app, got); dirty = true; },
            got = config.next() => {
                // the projects are extra: a dropped stream reconnects, a refusal leaves the list without them
                if let Ok(got) = got { fold_config(&mut app, got); dirty = true; }
            },
            got = list.next() => match got {
                Ok(got) => {
                    let changed = fold_list(&mut app, got);
                    pending = app.listed(&changed);
                    app.online = !list.reconnecting();
                    dirty = true;
                }
                Err(e) => break Err(e),
            },
            got = async { match task.as_mut() { Some(t) => t.next().await, None => std::future::pending().await } } => match got {
                Ok(got) => {
                    let live = task.as_mut().map(Conn::take_live).unwrap_or_default();
                    fold_task(&mut app, got, live);
                    dirty = true;
                }
                Err(e) => { app.toast(e.to_string(), true); task = None; }
            },
            d = done.recv() => if let Some((then, r)) = d {
                pending = app.done(then, r);
                dirty = true;
            },
            _ = frame.tick() => {
                if ticked(&mut app) || dirty {
                    if let Err(e) = paint(&mut term, &mut app) {
                        break Err(e);
                    }
                    dirty = false;
                }
            }
        }
    };
    let _ = execute!(std::io::stdout(), event::DisableMouseCapture, event::DisableBracketedPaste);
    ratatui::restore();
    out
}

/// The terminal, full-screen, on a clean screen (what the shell printed before never shows through a cell the TUI
/// draws), with the mouse and bracketed paste on, and the glyphs it can show.
fn start_screen(app: &mut App) -> Result<ratatui::DefaultTerminal> {
    needs_terminal()?;
    let mut term = ratatui::try_init().map_err(|e| CliError::said(format!("wisp tui couldn't take the terminal: {e}")))?;
    let _ = term.clear();
    let _ = execute!(std::io::stdout(), event::EnableMouseCapture, event::EnableBracketedPaste);
    app.ascii = std::env::var("TERM").is_ok_and(|t| t == "dumb");
    Ok(term)
}

const NO_TERMINAL: &str = "wisp tui needs a terminal: try wisp ls --watch or wisp attach <id>";

/// `wisp tui` in a pipe or CI (stdin or stdout not a terminal): the line that says what works there, exit 2, never
/// ratatui's panic on a terminal it can't set up.
fn terminal_guard(stdin_tty: bool, stdout_tty: bool) -> Result<()> {
    if stdin_tty && stdout_tty { Ok(()) } else { Err(CliError::Usage(NO_TERMINAL.to_owned())) }
}

pub fn needs_terminal() -> Result<()> {
    use std::io::IsTerminal;
    terminal_guard(std::io::stdin().is_terminal(), std::io::stdout().is_terminal())
}

/// The task a command is about: its `id`, or the `session` a pull request's commands name.
fn task_of(args: &Value) -> Option<&str> {
    args.get("id").or_else(|| args.get("session")).and_then(Value::as_str)
}

/// A frame went by: the clock and the light on the open task's live line move. → whether what's on the screen changed by
/// it: the light stays [`draw::LIGHT_TICKS`] frames where it is, and drawing the same picture on the ones between took a
/// third of a core for as long as the task ran. A mark at work on the screen turns over: two frames every 2.4 s (ADR-0240).
fn ticked(app: &mut App) -> bool {
    app.frame();
    app.now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(0));
    // and once a minute, so the list's "5m" ages while nothing happens
    app.tick.is_multiple_of(3750)
        || draw::turns_at(app.tick) && app.at_work.load(Ordering::Relaxed)
        || app.tick.is_multiple_of(draw::LIGHT_TICKS) && (app.running() || !app.toasts.is_empty())
}

/// The open task's topic, watched (a task still being created has none yet).
async fn watch(c: &Client, app: &mut App, id: Option<String>) -> Option<Conn> {
    let id = id.filter(|id| !id.starts_with("local-"))?;
    // the task's own topic is a window (older turns as stubs, v1 #788); the TUI draws every turn's steps, so it
    // also reads every turn whole once (`/all`), and the window's live changes keep it current
    let topics = [wisp_runtime_api::session_topic(&id), format!("{}/all", wisp_runtime_api::session_topic(&id))];
    let mut conn = Conn::new(c, &topics);
    match conn.start().await {
        Ok(got) => fold_task(app, got, conn.take_live()),
        Err(e) => app.toast(e.to_string(), true),
    }
    Some(conn)
}

/// One frame (ratatui diffs it against the last, so only what changed is written).
fn paint(term: &mut ratatui::DefaultTerminal, app: &mut App) -> Result<()> {
    let mut hit = None;
    app.at_work.store(false, Ordering::Relaxed);
    term.draw(|f| hit = Some(draw::draw(f, app))).map_err(|e| CliError::said(format!("the terminal: {e}")))?;
    if let Some(h) = hit {
        app.hit = h;
    }
    Ok(())
}

fn fold_list(app: &mut App, got: Vec<Got>) -> Vec<String> {
    let mut changed = Vec::new();
    for g in got {
        changed.extend(match g {
            Got::Snapshot(rows) => app.tasks.fold(Some(rows), Vec::new()),
            Got::Ops(ops) => app.tasks.fold(None, ops),
        });
    }
    changed
}

/// The open task's rows, and the text its harness is writing now (`live`: its `live` notices' data, ADR-0221 §2).
fn fold_task(app: &mut App, got: Vec<Got>, live: Vec<serde_json::Value>) {
    let Some(t) = app.open.as_mut() else { return };
    for g in got {
        match g {
            Got::Snapshot(rows) => t.snapshot(rows),
            Got::Ops(ops) => t.ops(ops),
        }
    }
    for d in live {
        t.live = wisp_runtime_api::feed_words::LiveText::frames(t.live.take(), &d, &t.task);
    }
    app.task_mode_came();
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
