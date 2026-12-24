//! Signing in from wisp (v1 agent-login.js): the CLI's own login (`Harness::login()`), run through the
//! proc service without a terminal, its output read for a link, a one-time code and whether it waits
//! for a code pasted back. One sign-in per harness and account at a time; it gives up after 15
//! minutes. Each change is an `accounts_login` row; a finished one tells the runtime, which runs the
//! turn a sign-in card was waiting on again.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use wisp_accounts_api::{LoginState, LoginStatus, LoginView};
use wisp_accounts_core::login::{MAX_OUT, TIMEOUT_MS, account_key, last_line, parse, tail};
use wisp_accounts_core::{accounts, login};
use wisp_kernel::{Ctx, WireError};
use wisp_proc::{Env, ExecOpts, SpawnOpts, Stream};
use wisp_runtime_api::Harness;
use wisp_runtime_api::harness::HarnessLogin;

use crate::{State, folders, lock, now, store};

#[derive(Debug, Clone)]
struct Flow {
    view: LoginView,
    out: String,
    /// what the CLI said since a code was pasted (None: nothing pasted)
    after: Option<String>,
    handle: Option<wisp_proc::ChildHandle>,
}

#[derive(Debug, Default)]
pub struct Flows(Mutex<HashMap<String, Flow>>);

/// The login row's id: the harness id for the CLI's own login, `agent@account` for another.
pub fn login_id(agent: &str, acc: &str) -> String {
    let acc = account_key(acc);
    if acc.is_empty() { agent.to_owned() } else { format!("{agent}@{acc}") }
}

fn spec(h: &dyn Harness) -> Result<&HarnessLogin, WireError> {
    h.login()
        .ok_or_else(|| WireError::invalid(format!("wisp can’t sign in to {} for you yet: run its login in a terminal.", h.info().name)))
}

fn bin(l: &HarnessLogin) -> String {
    std::env::var(&l.bin_env).ok().filter(|b| !b.is_empty()).unwrap_or_else(|| l.bin.clone())
}

/// The env a sign-in on that account needs ({} for the CLI's own).
async fn env_of(st: &State, h: &dyn Harness, acc: &str) -> Result<Vec<(String, String)>, WireError> {
    let acc = account_key(acc);
    let (Some(spec), false) = (h.accounts(), acc.is_empty()) else { return Ok(Vec::new()) };
    let agent = h.info().id.clone();
    if !lock(&st.accounts).get(&agent).is_some_and(|l| l.iter().any(|a| a.id == acc)) {
        return Err(WireError::not_found("No such account."));
    }
    let dir = folders::prepare(&st.home, &agent, spec, acc).await.map_err(|e| WireError::invalid(e.to_string()))?;
    Ok(vec![(spec.env.clone(), dir.to_string_lossy().into_owned())])
}

/// Saves the login's row (what the Sign-in pane shows) and has Settings → Agents' rows written again: a sign-in moves
/// on its own (its link, its code, its end), with no command after it (the owner's audit, 2026-11-18). The store's
/// error is the caller's to report.
async fn put(st: &State, id: String, v: LoginView) -> Result<(), WireError> {
    let r = st.store.write(move |w| store::put_login(w, &id, &v)).await.map_err(crate::store_err);
    st.changed.notify_one();
    r
}

/// [`put`] from a flow nobody waits on (the CLI's output, its end): a failed save is logged, the flow goes on.
async fn put_or_warn(st: &State, id: String, v: LoginView) {
    let login = id.clone();
    if let Err(e) = put(st, id, v).await {
        tracing::warn!(%login, "couldn't save the sign-in's state: {}", e.message);
    }
}

/// Saves a harness's accounts (who each is signed in as, its cool) as memory holds them (`persist`).
async fn put_accounts(st: &State, agent: &str) -> Result<(), WireError> {
    crate::persist(st, agent).await
}

pub fn view(st: &State, agent: &str, acc: &str) -> LoginView {
    lock(&st.flows.0).get(&login_id(agent, acc)).map_or_else(|| LoginView::idle(agent, account_key(acc)), |f| f.view.clone())
}

/// Every sign-in wisp knows of, by its row id.
pub fn all(st: &State) -> Vec<(String, LoginView)> {
    lock(&st.flows.0).iter().map(|(k, f)| (k.clone(), f.view.clone())).collect()
}

/// A removed account's sign-in and status are forgotten (its row goes from the pane).
pub fn forget(st: &State, agent: &str, acc: &str) {
    let id = login_id(agent, acc);
    lock(&st.flows.0).remove(&id);
    lock(&st.statuses).remove(&id);
}

/// Signed in or not, and as whom; kept on the account for the page.
pub async fn status(ctx: &Ctx, st: &State, h: &dyn Harness, acc: &str) -> Result<LoginStatus, WireError> {
    let out = ask_status(st, h, acc).await?;
    keep_status(st, &out).await;
    let _ = ctx;
    Ok(out)
}

/// What the CLI's own status command says, kept nowhere.
pub(crate) async fn ask_status(st: &State, h: &dyn Harness, acc: &str) -> Result<LoginStatus, WireError> {
    let l = spec(h)?;
    let agent = h.info().id.clone();
    let mut out = LoginStatus { agent: agent.clone(), account: account_key(acc).to_owned(), signed_in: None, email: None, plan: None };
    if l.status.is_empty() {
        return Ok(out);
    }
    let env = env_of(st, h, acc).await?;
    let r = st
        .proc
        .exec(
            &bin(l),
            &l.status,
            ExecOpts {
                env: Env { clear: false, set: env, remove: Vec::new() },
                timeout: Some(std::time::Duration::from_secs(8)),
                ..ExecOpts::default()
            },
        )
        .await;
    let (text, code) = match r {
        Ok(r) => (login::clean(&format!("{}{}", r.stdout_text(), String::from_utf8_lossy(&r.stderr))), r.exit.code),
        Err(e) => (e.to_string(), Some(-1)),
    };
    out.signed_in = h.signed_in(&text, code);
    if out.signed_in == Some(true)
        && let Some((email, plan)) = h.who_is(&text)
    {
        out.email = email;
        out.plan = plan;
    }
    Ok(out)
}

/// Kept on the account, when there are several. Saved only when it says something new: a save publishes the rows, which
/// asks again.
pub(crate) async fn keep_status(st: &State, s: &LoginStatus) {
    if s.signed_in.is_none() {
        return;
    }
    let changed = {
        let mut map = lock(&st.accounts);
        map.get_mut(&s.agent).filter(|l| accounts::multi(l)).is_some_and(|list| {
            let had = list.clone();
            accounts::identify(list, &s.account, s.email.as_deref(), s.plan.as_deref(), s.signed_in);
            *list != had
        })
    };
    // the status is right either way and the pane asks again: a save that failed is logged, not the answer
    if changed && let Err(e) = put_accounts(st, &s.agent).await {
        tracing::warn!(agent = s.agent, account = s.account, "couldn't save who the account is signed in as: {}", e.message);
    }
}

/// The login's command line on this OS (see [`argv_for`]).
fn argv_of(l: &HarnessLogin) -> (String, Vec<String>) {
    argv_for(l, std::env::consts::OS)
}

/// The login's command line on `os`: under script(1) when the CLI only asks on a terminal. util-linux on Linux (v1
/// `loginArgv`): `script -q -f -e -c '<bin> <args…>' /dev/null` (options and the one quoted command first, the typescript
/// file last). BSD's on macOS: `script -q /dev/null <bin> <args…>` (the file, then the command as it is). v1 ran the CLI
/// as it is on macOS, but agy 1.5 refuses a sign-in with no terminal there ("authentication required. Run 'agy' to log
/// in"); on one it prints Google's link and reads the code back. Elsewhere as it is.
fn argv_for(l: &HarnessLogin, os: &str) -> (String, Vec<String>) {
    if l.tty && os == "linux" {
        let q = |s: &str| format!("'{}'", s.replace('\'', "'\\''"));
        let line = std::iter::once(bin(l)).chain(l.args.iter().cloned()).map(|a| q(&a)).collect::<Vec<_>>().join(" ");
        return ("script".into(), ["-q", "-f", "-e", "-c"].iter().map(|s| (*s).to_owned()).chain([line, "/dev/null".into()]).collect());
    }
    if l.tty && os == "macos" {
        return (
            "script".into(),
            ["-q", "/dev/null"].iter().map(|s| (*s).to_owned()).chain(std::iter::once(bin(l))).chain(l.args.iter().cloned()).collect(),
        );
    }
    (bin(l), l.args.clone())
}

/// Starts the CLI's own login (or answers the one already going).
#[allow(clippy::many_single_char_names, clippy::too_many_lines)] // v1 agent-login `start`, one flow
pub async fn start(ctx: &Ctx, st: &Arc<State>, h: Arc<dyn Harness>, acc: &str) -> Result<LoginView, WireError> {
    let l = spec(h.as_ref())?.clone();
    let agent = h.info().id.clone();
    let id = login_id(&agent, acc);
    if let Some(f) = lock(&st.flows.0).get(&id).filter(|f| f.view.state.live()) {
        return Ok(f.view.clone());
    }
    let mut env = env_of(st, h.as_ref(), acc).await?;
    env.extend(l.extra_env.iter().map(|(k, v)| (k.clone(), v.clone())));
    env.extend([("BROWSER", "false"), ("TERM", "dumb"), ("COLUMNS", "400")].map(|(k, v)| (k.to_owned(), v.to_owned())));
    let (program, argv) = argv_of(&l);
    let child = st
        .proc
        .spawn(&program, &argv, SpawnOpts { env: Env { clear: false, set: env, remove: Vec::new() }, ..SpawnOpts::default() })
        .map_err(|e| WireError::invalid(format!("Couldn’t run {}: {e}", l.bin)))?;
    let (handle, mut rx) = child.split();
    let mut v = LoginView::idle(&agent, account_key(acc));
    v.state = LoginState::Running;
    v.started_at = Some(now(ctx));
    lock(&st.flows.0).insert(id.clone(), Flow { view: v.clone(), out: String::new(), after: None, handle: Some(handle.clone()) });
    put_or_warn(st, id.clone(), v.clone()).await;
    let (st2, ctx2, acc2) = (st.clone(), ctx.clone(), acc.to_owned());
    ctx.spawn(async move {
        let deadline = ctx2.clock().map(|c| c.sleep(u64::try_from(TIMEOUT_MS).unwrap_or(u64::MAX)));
        let Ok(deadline) = deadline else { return };
        tokio::pin!(deadline);
        loop {
            tokio::select! {
                o = rx.recv() => match o {
                    Some(o) => {
                        let _ = o.stream == Stream::Stdout;
                        let text = String::from_utf8_lossy(&o.data).into_owned();
                        let changed = {
                            let mut map = lock(&st2.flows.0);
                            let Some(f) = map.get_mut(&id) else { return };
                            f.out.push_str(&text);
                            if f.out.len() > MAX_OUT { f.out = f.out[f.out.len() - MAX_OUT..].to_owned(); }
                            if let Some(a) = f.after.as_mut() { a.push_str(&text); }
                            let p = parse(&f.out);
                            let was = (f.view.url.clone(), f.view.code.clone(), f.view.needs_input);
                            if !p.url.is_empty() { f.view.url = Some(p.url); }
                            if !p.code.is_empty() { f.view.code = Some(p.code); }
                            f.view.needs_input = Some(f.after.as_deref().map_or(p.needs_input, |a| parse(a).needs_input));
                            if f.view.url.is_some() && f.view.state == LoginState::Running { f.view.state = LoginState::Waiting; }
                            f.view.output = Some(tail(&f.out, 6));
                            (was != (f.view.url.clone(), f.view.code.clone(), f.view.needs_input)).then(|| f.view.clone())
                        };
                        if let Some(v) = changed { put_or_warn(&st2, id.clone(), v).await; }
                    }
                    None => break,
                },
                () = &mut deadline => {
                    finish(&ctx2, &st2, &id, &agent, &acc2, LoginState::Failed, Some("Sign-in timed out. Start again.".into())).await;
                    let _ = handle.kill().await;
                    return;
                }
            }
        }
        let exit = handle.exited().await;
        // trust the CLI's own status over its exit code when it has one
        let ok = if l.status.is_empty() {
            exit.code == Some(0)
        } else {
            status(&ctx2, &st2, h.as_ref(), &acc2).await.ok().and_then(|s| s.signed_in) == Some(true)
        };
        let why = (!ok).then(|| {
            let out = lock(&st2.flows.0).get(&id).map(|f| f.out.clone()).unwrap_or_default();
            last_line(&out)
                .unwrap_or_else(|| format!("{} exited ({}).", l.bin, exit.code.map_or_else(|| "signal".into(), |c| c.to_string())))
        });
        if ok {
            signed_in_again(&st2, &agent, &acc2).await;
        }
        finish(&ctx2, &st2, &id, &agent, &acc2, if ok { LoginState::Done } else { LoginState::Failed }, why).await;
    });
    Ok(v)
}

/// A sign-in that finished ends the account's cool, even on an account that was signed in already (signed in again,
/// maybe as someone else or on another plan): `identify` only ends it when the login changed.
async fn signed_in_again(st: &State, agent: &str, acc: &str) {
    let changed = {
        let mut map = lock(&st.accounts);
        map.get_mut(agent).filter(|l| accounts::multi(l)).and_then(|list| accounts::uncool(list, account_key(acc)).then_some(()))
    };
    if changed.is_some()
        && let Err(e) = put_accounts(st, agent).await
    {
        tracing::warn!(agent, account = account_key(acc), "couldn't save the account's end of cool after its sign-in: {}", e.message);
    }
}

async fn finish(ctx: &Ctx, st: &State, id: &str, agent: &str, acc: &str, state: LoginState, error: Option<String>) {
    let v = {
        let mut map = lock(&st.flows.0);
        let Some(f) = map.get_mut(id).filter(|f| f.view.state.live()) else { return };
        f.view.state = state;
        f.view.error = error;
        f.view.checking = None;
        f.handle = None;
        f.view.clone()
    };
    // done is signed in (v1 agent-login): the row says Signed in at once, before the next status asks the CLI
    if state == LoginState::Done {
        crate::signed_out::note(st, id, Some(true));
    }
    put_or_warn(st, id.to_owned(), v).await;
    if state != LoginState::Done {
        never_signed_in(st, agent, acc).await;
    }
    let step = match state {
        LoginState::Done => "done",
        LoginState::Cancelled => "cancelled",
        _ => "failed",
    };
    crate::calls::track(ctx, "agent_login", serde_json::json!({ "agent": agent, "step": step })).await;
    if state == LoginState::Done {
        // the turn a sign-in card waits on runs again
        crate::calls::sign_in_done(ctx, agent, account_key(acc)).await;
        // GitHub: git pushes with gh's login from now on (v1 gitFromGh), off the sign-in's way
        // only with a real git, as the git plugin found it: on a Mac without the developer tools, /usr/bin/git is
        // Apple's shim and running it opens the installer
        let git = lock(&st.tools).as_ref().is_some_and(|t| t.git.installed);
        if agent == crate::gh::ID && git {
            let (p, gh) = (st.proc.clone(), bin(&crate::gh::login()));
            ctx.spawn(async move { crate::gh::after_sign_in(&p, &gh).await });
        }
    }
}

/// The code the sign-in page showed, pasted back into the CLI.
pub async fn input(st: &State, agent: &str, acc: &str, code: &str) -> Result<LoginView, WireError> {
    let v = code.trim();
    if v.is_empty() || v.len() > 4000 || v.contains(['\r', '\n']) {
        return Err(WireError::invalid("Paste the code the sign-in page showed."));
    }
    let id = login_id(agent, acc);
    let view = {
        let mut map = lock(&st.flows.0);
        let f = map.get_mut(&id).filter(|f| f.view.state.live()).ok_or_else(|| WireError::conflict("No sign-in is waiting for a code."))?;
        if let Some(h) = &f.handle {
            h.write(format!("{v}\n").into_bytes()).map_err(|e| WireError::invalid(e.to_string()))?;
        }
        f.view.needs_input = Some(false);
        f.view.checking = Some(true);
        f.after = Some(String::new());
        f.view.clone()
    };
    // the code went to the CLI already: the flow goes on even if its row can't be saved
    put_or_warn(st, id, view.clone()).await;
    Ok(view)
}

pub async fn cancel(ctx: &Ctx, st: &State, agent: &str, acc: &str) -> LoginView {
    let id = login_id(agent, acc);
    let handle = lock(&st.flows.0).get(&id).and_then(|f| f.handle.clone());
    finish(ctx, st, &id, agent, acc, LoginState::Cancelled, None).await;
    if let Some(h) = handle {
        let _ = h.kill().await;
    }
    view(st, agent, acc)
}

/// The CLI's own sign-out. Refused while a key in wisp's environment signs it in.
pub async fn logout(ctx: &Ctx, st: &State, h: &dyn Harness, acc: &str) -> Result<LoginStatus, WireError> {
    let l = spec(h)?;
    // a sign-in still under way ends first: left running, its CLI could sign the account in after this sign-out
    let id = login_id(&h.info().id, acc);
    if lock(&st.flows.0).get(&id).is_some_and(|f| f.view.state.live()) {
        cancel(ctx, st, &h.info().id, acc).await;
    }
    if let Some(k) = l.keys.iter().find(|k| wisp_proc::var(k).is_some_and(|v| !v.is_empty())) {
        return Err(WireError::invalid(format!("{} is signed in with {k}: remove it from wisp's environment to sign out.", l.bin)));
    }
    if l.logout.is_empty() {
        let sys = crate::sys::Sys(st.proc.clone());
        let Some(out) = h.sign_out(&sys) else {
            return Err(WireError::invalid(format!("{} has no sign-out command: run it in a terminal and sign out there.", l.bin)));
        };
        out.await?;
        // gone from where we know to look; if the CLI still says signed in, it kept it elsewhere
        if status(ctx, st, h, acc).await.ok().and_then(|s| s.signed_in) == Some(true) {
            return Err(WireError::invalid(format!("{} is still signed in: run {} in a terminal and type /logout.", h.info().name, l.bin)));
        }
        return Ok(LoginStatus {
            agent: h.info().id.clone(),
            account: account_key(acc).to_owned(),
            signed_in: Some(false),
            email: None,
            plan: None,
        });
    }
    let env = env_of(st, h, acc).await?;
    let r = st
        .proc
        .exec(
            &bin(l),
            &l.logout,
            ExecOpts {
                env: Env { clear: false, set: env, remove: Vec::new() },
                timeout: Some(std::time::Duration::from_secs(15)),
                ..ExecOpts::default()
            },
        )
        .await
        .map_err(|e| WireError::invalid(e.to_string()))?;
    if r.exit.code != Some(0) {
        let out = format!("{}{}", r.stdout_text(), String::from_utf8_lossy(&r.stderr));
        return Err(WireError::invalid(last_line(&out).unwrap_or_else(|| format!("{} exited ({:?}).", l.bin, r.exit.code))));
    }
    // the harness's own sign-in (no added account: its folder or key isn't wisp's to drop): its logout ran, but the
    // CLI may still answer signed in (it keeps the sign-in elsewhere, or a test's stand-in does). Said, as agy's
    // sign-out says it, never a row that reads Signed in with nothing said (audit D10)
    if account_key(acc).is_empty() && !l.status.is_empty() && status(ctx, st, h, acc).await.ok().and_then(|s| s.signed_in) == Some(true) {
        return Err(WireError::invalid(format!(
            "{} is still signed in after `{} {}`: run it in a terminal to sign out there.",
            h.info().name,
            l.bin,
            l.logout.join(" ")
        )));
    }
    let agent = h.info().id.clone();
    signed_out(st, &agent, acc).await?;
    Ok(LoginStatus { agent, account: account_key(acc).to_owned(), signed_in: Some(false), email: None, plan: None })
}

/// An added account whose first sign-in didn't finish (timed out, failed, cancelled) has never been signed in: it's
/// signed out, so its row offers Sign in (v1: the list said `signedOut`). Before, it stayed unknown and its row had no
/// control at all. An account known either way is left as it is.
async fn never_signed_in(st: &State, agent: &str, acc: &str) {
    let key = account_key(acc);
    if key.is_empty() {
        return;
    }
    let changed = {
        let mut map = lock(&st.accounts);
        map.get_mut(agent).filter(|l| accounts::multi(l) && l.iter().any(|a| a.id == key && a.signed_in.is_none())).map(|list| {
            accounts::identify(list, key, None, None, Some(false));
        })
    };
    if changed.is_some()
        && let Err(e) = put_accounts(st, agent).await
    {
        tracing::warn!(%agent, account = key, "couldn't save an account that never signed in as signed out: {}", e.message);
    }
}

/// wisp's side of a sign-out the CLI made: the ended login's row goes idle and the account is marked signed out.
/// A failed save is the user's error (the CLI is signed out, but wisp would show it signed in after a restart).
async fn signed_out(st: &State, agent: &str, acc: &str) -> Result<(), WireError> {
    // memory first, then both saves: one that fails doesn't skip the other
    let id = login_id(agent, acc);
    let ended = lock(&st.flows.0).get(&id).is_some_and(|f| !f.view.state.live());
    if ended {
        lock(&st.flows.0).remove(&id);
    }
    // signed out as last known, at once (the row's Signed in goes before the next status asks)
    crate::signed_out::note(st, &id, Some(false));
    let changed = {
        let mut map = lock(&st.accounts);
        map.get_mut(agent).filter(|l| accounts::multi(l)).map(|list| {
            accounts::identify(list, account_key(acc), None, None, Some(false));
        })
    };
    let row = if ended { put(st, id, LoginView::idle(agent, account_key(acc))).await } else { Ok(()) };
    let saved = match changed {
        Some(()) => put_accounts(st, agent).await,
        None => Ok(()),
    };
    row.and(saved)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| (*s).to_owned()).collect()
    }

    fn agy() -> HarnessLogin {
        HarnessLogin {
            bin: "agy".into(),
            bin_env: "WISP_TEST_NO_AGY_BIN".into(),
            args: v(&["-p", "Reply with OK."]),
            tty: true,
            ..HarnessLogin::default()
        }
    }

    #[test]
    fn a_login_that_asks_on_a_terminal_gets_one_on_linux() {
        let (p, a) = argv_of(&agy());
        assert_eq!((p, a), argv_for(&agy(), std::env::consts::OS));
        assert_eq!(login_id("codex", "default"), "codex");
        assert_eq!(login_id("codex", "w1"), "codex@w1");
    }

    #[test]
    fn signin_argv_on_linux_is_util_linux_script_with_the_quoted_command_before_the_file() {
        let (p, a) = argv_for(&agy(), "linux");
        assert_eq!(p, "script");
        assert_eq!(a, v(&["-q", "-f", "-e", "-c", "'agy' '-p' 'Reply with OK.'", "/dev/null"]));
        let mut l = agy();
        l.args = v(&["it's"]);
        assert_eq!(argv_for(&l, "linux").1[4], "'agy' 'it'\\''s'");
    }

    fn state(store: wisp_store::Store) -> State {
        let two = vec![
            accounts::Stored { id: "default".into(), ..Default::default() },
            accounts::Stored { id: "w1".into(), ..Default::default() },
        ];
        State {
            store,
            proc: wisp_proc::local(),
            home: std::env::temp_dir(),
            accounts: Arc::new(Mutex::new(HashMap::from([("codex".to_owned(), two)]))),
            watch: Mutex::default(),
            settings: Mutex::new(serde_json::Value::Null),
            held: Mutex::default(),
            hashes: Mutex::default(),
            flows: Flows::default(),
            installing: Mutex::default(),
            statuses: Mutex::default(),
            asked: Mutex::default(),
            asking: Mutex::default(),
            latest: Mutex::default(),
            changed: tokio::sync::Notify::new(),
            publishing: tokio::sync::Mutex::new(()),
            tools: Mutex::default(),
        }
    }

    /// A sign-out whose "signed out" can't be saved says so: before, the store's error was dropped and the account
    /// came back signed in after a restart while the user had been told it was signed out.
    #[tokio::test]
    async fn a_sign_out_wisp_cant_save_is_the_users_error() {
        let db = wisp_store::Store::open(wisp_store::Location::Memory, Arc::new(wisp_store::SystemClock)).unwrap();
        store::install(&db).unwrap();
        let st = state(db.clone());
        signed_out(&st, "codex", "w1").await.unwrap();
        let (saved, _, _) = store::load(&db).await.unwrap();
        let codex = saved.iter().find(|(a, _)| a == "codex").map(|(_, l)| l.clone()).unwrap_or_default();
        assert_eq!(codex.iter().find(|a| a.id == "w1").and_then(|a| a.signed_in), Some(false), "saved signed out");
        db.close();
        lock(&st.accounts).get_mut("codex").into_iter().flatten().for_each(|a| a.signed_in = Some(true));
        let e = signed_out(&st, "codex", "w1").await.unwrap_err();
        assert_eq!(e.code, wisp_kernel::Code::Unavailable, "{e:?}");
        let w1 = lock(&st.accounts).get("codex").and_then(|l| l.iter().find(|a| a.id == "w1").and_then(|a| a.signed_in));
        assert_eq!(w1, Some(false), "memory says signed out even when the save failed");
    }

    #[test]
    fn signin_argv_without_tty_runs_the_cli_as_it_is() {
        // a CLI that signs in only on a terminal runs under BSD script(1) on macOS (agy 1.5 refused it without one)
        assert_eq!(argv_for(&agy(), "macos"), ("script".to_owned(), v(&["-q", "/dev/null", "agy", "-p", "Reply with OK."])));
        assert_eq!(argv_for(&agy(), "windows"), ("agy".to_owned(), v(&["-p", "Reply with OK."])));
        let mut l = agy();
        l.tty = false;
        assert_eq!(argv_for(&l, "linux"), ("agy".to_owned(), v(&["-p", "Reply with OK."])));
    }
}
