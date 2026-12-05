//! Signing an ACP agent in without leaving wisp (ADR-0164), one way per kind of `authMethods` entry:
//!
//! - `agent`: the agent is started as a run would start it and asked to `authenticate` with the method; it does the
//!   rest (most open their sign-in page in the browser). Any link it prints is on the row, for a browser it couldn't
//!   open. A `session/new` after it proves it took.
//! - `key`: the values go to secrets.json as the agent's env, then a Test.
//! - `terminal`: its login command runs here on a terminal (wisp-proc's pty), its link and one-time code read from
//!   what it prints and a code typed back through `acp.signInInput`; a Test once it ends.
//!
//! One sign-in per agent at a time; it gives up after [`SIGN_IN_MS`]. A sign-in that took tells the runtime
//! (`runtime.signInDone`), which runs again the turn a signed-out card was waiting on.

use std::sync::{Arc, PoisonError};
use std::time::Duration;

use wisp_acp_api::{AgentRow, AuthKind, AuthMethod, EnvSet, SignInArgs, Signing, env_plan};
use wisp_acp_core::auth::{AUTH_KEY_SECRET, Outcome, SignIn, said};
use wisp_acp_core::{AgentSpec, SpecAuth};
use wisp_kernel::{Result, WireError};
use wisp_proc::{ChildHandle, Output, PtySize, SpawnOpts, Stream};
use wisp_resources_api::OpKind;

use crate::{State, ops, store};

/// How long a sign-in waits for the user (a browser page, a code).
const SIGN_IN_MS: u64 = 10 * 60_000;
/// What's kept of a login's output to find its link and code in.
const MAX_OUT: usize = 64 * 1024;

/// A sign-in under way: what the row shows, and the process to stop.
#[derive(Debug, Default)]
pub(crate) struct Flow {
    pub(crate) view: Signing,
    handle: Option<ChildHandle>,
}

/// The row's sign-in, if any.
pub(crate) fn view_of(st: &State, id: &str) -> Option<Signing> {
    st.signing.lock().unwrap_or_else(PoisonError::into_inner).get(id).map(|f| f.view.clone())
}

fn set(st: &State, id: &str, f: impl FnOnce(&mut Flow)) {
    let mut m = st.signing.lock().unwrap_or_else(PoisonError::into_inner);
    f(m.entry(id.to_owned()).or_default());
}

fn now(st: &State) -> i64 {
    st.ctx.clock().map_or(0, |c| c.now_ms())
}

/// `acp.signIn`.
pub(crate) async fn start(st: &Arc<State>, a: SignInArgs) -> Result<AgentRow> {
    let spec = st.spec(&a.id).await?;
    if view_of(st, &a.id).is_some_and(|v| v.live) {
        return ops::row_now(st, &a.id).await;
    }
    let method = method_of(st, &a.id, &a.method).await?;
    match method.kind {
        AuthKind::Key => keys(st, &a.id, &spec, &method, &a.values).await,
        AuthKind::Agent | AuthKind::Terminal => {
            begin(st, &a.id, &spec, method).await?;
            ops::row_now(st, &a.id).await
        }
    }
}

/// The method as the last Test listed it (tested again first when it isn't there: an agent added before ADR-0164).
async fn method_of(st: &Arc<State>, id: &str, method: &str) -> Result<AuthMethod> {
    let find = |t: Option<wisp_acp_api::TestResult>| t.and_then(|t| t.methods.into_iter().find(|m| m.id == method));
    let last = match st.store() {
        Ok(s) => store::test_of(&s, id).await,
        Err(_) => None,
    };
    if let Some(m) = find(last) {
        return Ok(m);
    }
    find(Some(ops::test(st, id).await?))
        .ok_or_else(|| WireError::invalid(format!("It doesn't offer \"{method}\" to sign in: Test it again.")))
}

/// A key method: the values kept as the agent's secrets, then a Test says whether they work.
async fn keys(st: &Arc<State>, id: &str, spec: &AgentSpec, m: &AuthMethod, values: &[EnvSet]) -> Result<AgentRow> {
    let given: Vec<&str> = values.iter().filter(|x| !x.value.trim().is_empty()).map(|x| x.key.as_str()).collect();
    if let Some(groups) = wisp_acp_core::auth::unfilled(m, &given) {
        return Err(WireError::invalid(format!("Fill in the {groups} to sign in.")));
    }
    // Vertex AI with a project and no key reads Google Cloud's sign-in: its login runs here when there's none
    let gcloud_login =
        m.gcloud && !given.contains(&"GOOGLE_API_KEY") && !has_google_credentials(&ops::reveal(&st.ctx, id, &spec.env).await);
    if gcloud_login && st.ctx.service::<wisp_proc::Proc>()?.which("gcloud", None).await.is_none() {
        return Err(WireError::invalid(
            "Vertex AI with a project reads Google Cloud's sign-in, and this computer has none. Install the Google Cloud CLI \
             (cloud.google.com/sdk/docs/install) and save again, or use an API key (express mode)."
                .to_owned(),
        ));
    }
    let mut sets = Vec::new();
    for v in &m.vars {
        let value = values.iter().find(|x| x.key == v.name).map(|x| x.value.trim().to_owned()).unwrap_or_default();
        if value.is_empty() {
            if v.optional {
                continue;
            }
            let what = if v.label.is_empty() { v.name.as_str() } else { v.label.as_str() };
            return Err(WireError::invalid(format!("{what} is needed to sign in.")));
        }
        sets.push(EnvSet { key: v.name.clone(), value, secret: v.secret });
    }
    let mut next = spec.clone();
    let (put, drop) = if m.in_authenticate {
        // its one key, kept as a secret the spec names; runs and the Test send it in `authenticate` (ADR-0166)
        let name = format!("acp:{id}:{AUTH_KEY_SECRET}");
        let key = sets.into_iter().next().map(|s| s.value).unwrap_or_default();
        next.auth = Some(SpecAuth { method: m.id.clone(), key: format!("${{secret:{name}}}") });
        (vec![(name, key)], Vec::new())
    } else {
        let (env, put, drop) = env_plan(id, &sets, &spec.env);
        next.env = env;
        // signed in another way: the key sent in `authenticate` no longer is; a method the agent keeps one of in its own
        // settings is chosen before every session instead (ADR-0167)
        next.auth = m.select.then(|| SpecAuth { method: m.id.clone(), key: String::new() });
        // a method's other boxes left empty: values from an earlier sign-in with it no longer apply
        for v in &m.vars {
            if !sets.iter().any(|s| s.key == v.name) {
                next.env.remove(&v.name);
            }
        }
        (put, drop)
    };
    ops::write_secrets(&st.ctx, &put, &drop).await?;
    ops::apply(st, OpKind::Update, id, &next, Some(spec)).await?;
    if gcloud_login {
        let login = AuthMethod {
            id: m.id.clone(),
            name: m.name.clone(),
            kind: AuthKind::Terminal,
            command: "gcloud".into(),
            args: vec!["auth".into(), "application-default".into(), "login".into()],
            ..AuthMethod::default()
        };
        begin(st, id, &next, login).await?;
        return ops::row_now(st, id).await;
    }
    let r = ops::test(st, id).await?;
    if r.ok && !r.signed_out {
        signed_in(st, id).await;
    }
    ops::row_now(st, id).await
}

/// Google Cloud's sign-in on this computer (application default credentials): `GOOGLE_APPLICATION_CREDENTIALS` (the
/// agent's env, else wisp's) naming a file, or gcloud's own file (`$CLOUDSDK_CONFIG`, else `~/.config/gcloud`, or
/// `%APPDATA%\\gcloud` on Windows).
fn has_google_credentials(env: &crate::Env) -> bool {
    let var = |k: &str| env.get(k).cloned().filter(|v| !v.is_empty()).or_else(|| std::env::var(k).ok().filter(|v| !v.is_empty()));
    if var("GOOGLE_APPLICATION_CREDENTIALS").is_some_and(|f| std::path::Path::new(&f).is_file()) {
        return true;
    }
    let dir = var("CLOUDSDK_CONFIG").map(std::path::PathBuf::from).or_else(|| {
        if cfg!(windows) {
            std::env::var("APPDATA").ok().map(|a| std::path::Path::new(&a).join("gcloud"))
        } else {
            std::env::var("HOME").ok().map(|h| std::path::Path::new(&h).join(".config").join("gcloud"))
        }
    });
    dir.is_some_and(|d| d.join("application_default_credentials.json").is_file())
}

/// An agent or terminal method: start it, keep its handle on the row, follow it in the background.
async fn begin(st: &Arc<State>, id: &str, spec: &AgentSpec, m: AuthMethod) -> Result<()> {
    let proc = st.ctx.service::<wisp_proc::Proc>()?;
    let env = ops::reveal(&st.ctx, id, &spec.env).await;
    let at = now(st);
    let dir = std::env::temp_dir().join(format!("wisp-acp-signin-{id}-{at}"));
    tokio::fs::create_dir_all(&dir).await.map_err(|e| WireError::internal(format!("A folder for the sign-in: {e}")))?;
    let terminal = m.kind == AuthKind::Terminal;
    let (program, args) = launch_of(spec, &m);
    let mut penv = wisp_proc::Env::default();
    for (k, v) in env.iter().chain(m.env.iter()) {
        penv = penv.with(k.clone(), v.clone());
    }
    let opts = SpawnOpts {
        env: penv,
        cwd: Some(dir.clone()),
        scope: Some(st.ctx.scope().clone()),
        pty: terminal.then_some(PtySize { cols: 100, rows: 30 }),
        ..SpawnOpts::default()
    };
    let child = match proc.spawn(&program, &args, opts) {
        Ok(c) => c,
        Err(e) => {
            let _ = tokio::fs::remove_dir_all(&dir).await;
            return Err(WireError::invalid(format!("It wouldn't start: {e}")));
        }
    };
    let (handle, out) = child.split();
    set(st, id, |f| {
        f.view = Signing { method: m.id.clone(), at, input: terminal, live: true, ..Signing::default() };
        f.handle = Some(handle.clone());
    });
    ops::publish(st).await;
    let (st2, id2) = (st.clone(), id.to_owned());
    st.ctx.spawn(async move {
        let ended = if terminal {
            follow_terminal(&st2, &id2, &handle, out).await
        } else {
            follow_agent(&st2, &id2, &m.id, &dir, &handle, out).await
        };
        let _ = handle.kill().await;
        let _ = handle.exited().await;
        let _ = tokio::fs::remove_dir_all(&dir).await;
        finish(&st2, &id2, ended).await;
    });
    Ok(())
}

/// What a terminal method runs: its own command, else the agent's command with the method's args after the agent's.
fn launch_of(spec: &AgentSpec, m: &AuthMethod) -> (String, Vec<String>) {
    if m.kind == AuthKind::Terminal && !m.command.is_empty() {
        return (m.command.clone(), m.args.clone());
    }
    if m.kind == AuthKind::Terminal {
        return (spec.command.clone(), spec.args.iter().chain(m.args.iter()).cloned().collect());
    }
    (spec.command.clone(), spec.args.clone())
}

/// How a followed sign-in ended: Ok (it says it took; a Test checks) or why not. None: cancelled.
type Ended = Option<std::result::Result<(), String>>;

/// The link and code it printed, on the row.
fn show(st: &State, id: &str, text: &str) -> bool {
    let s = said(text);
    let mut changed = false;
    set(st, id, |f| {
        if !s.link.is_empty() && f.view.link != s.link {
            f.view.link = s.link;
            changed = true;
        }
        if !s.code.is_empty() && f.view.code != s.code {
            f.view.code = s.code;
            changed = true;
        }
    });
    changed
}

fn cancelled(st: &State, id: &str) -> bool {
    !view_of(st, id).is_some_and(|v| v.live)
}

async fn follow_agent(
    st: &Arc<State>,
    id: &str,
    method: &str,
    dir: &std::path::Path,
    handle: &ChildHandle,
    mut out: tokio::sync::mpsc::Receiver<Output>,
) -> Ended {
    let _ = handle.write(SignIn::first());
    let mut talk = SignIn::new(method, &dir.to_string_lossy());
    let (mut buf, mut said_text) = (Vec::<u8>::new(), String::new());
    let run = async {
        while let Some(o) = out.recv().await {
            if cancelled(st, id) {
                return None;
            }
            if o.stream == Stream::Stderr {
                keep(&mut said_text, &String::from_utf8_lossy(&o.data));
                if show(st, id, &said_text) {
                    ops::publish(st).await;
                }
                continue;
            }
            buf.extend_from_slice(&o.data);
            while let Some(i) = buf.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = buf.drain(..=i).collect();
                let line = String::from_utf8_lossy(&line).trim_end().to_owned();
                let step = talk.on_line(&line);
                if !wisp_acp_core::probe::is_protocol(&line) {
                    keep(&mut said_text, &line);
                    if show(st, id, &said_text) {
                        ops::publish(st).await;
                    }
                }
                for s in step.send {
                    let _ = handle.write(s);
                }
                match step.done {
                    Some(Outcome::SignedIn) => return Some(Ok(())),
                    Some(Outcome::Failed(why)) => return Some(Err(why)),
                    None => {}
                }
            }
        }
        if cancelled(st, id) {
            return None;
        }
        let last = said_text.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("It stopped before it signed in.");
        Some(Err(last.trim().to_owned()))
    };
    match tokio::time::timeout(Duration::from_millis(SIGN_IN_MS), run).await {
        Ok(e) => e,
        Err(_) => Some(Err("The sign-in wasn't finished in 10 minutes.".into())),
    }
}

async fn follow_terminal(st: &Arc<State>, id: &str, handle: &ChildHandle, mut out: tokio::sync::mpsc::Receiver<Output>) -> Ended {
    let mut text = String::new();
    let run = async {
        while let Some(o) = out.recv().await {
            if cancelled(st, id) {
                return None;
            }
            keep(&mut text, &String::from_utf8_lossy(&o.data));
            if show(st, id, &text) {
                ops::publish(st).await;
            }
        }
        if cancelled(st, id) {
            return None;
        }
        let exit = handle.exited().await;
        if exit.code == Some(0) {
            return Some(Ok(()));
        }
        let clean = wisp_acp_core::auth::strip_escapes(&text);
        let last = clean.lines().rev().find(|l| !l.trim().is_empty()).map(str::trim).unwrap_or_default().to_owned();
        Some(Err(if last.is_empty() {
            format!("The login ended (code {}).", exit.code.map_or_else(|| "none".into(), |c| c.to_string()))
        } else {
            last
        }))
    };
    match tokio::time::timeout(Duration::from_millis(SIGN_IN_MS), run).await {
        Ok(e) => e,
        Err(_) => Some(Err("The sign-in wasn't finished in 10 minutes.".into())),
    }
}

fn keep(text: &mut String, more: &str) {
    text.push_str(more);
    text.push('\n');
    if text.len() > MAX_OUT {
        let cut = text.len() - MAX_OUT;
        let cut = (cut..text.len()).find(|&i| text.is_char_boundary(i)).unwrap_or(text.len());
        text.drain(..cut);
    }
}

/// A sign-in ended: a Test says whether it took; a good one clears the row and reruns the waiting turn.
async fn finish(st: &Arc<State>, id: &str, ended: Ended) {
    let Some(ended) = ended else { return };
    if ended.is_ok() {
        let method = view_of(st, id).map(|v| v.method).unwrap_or_default();
        forget_key(st, id, &method).await;
    }
    let why = match ended {
        Ok(()) => match ops::test(st, id).await {
            Ok(r) if r.ok && !r.signed_out => {
                st.signing.lock().unwrap_or_else(PoisonError::into_inner).remove(id);
                ops::publish(st).await;
                signed_in(st, id).await;
                return;
            }
            Ok(r) if r.signed_out => "It still asks for a sign-in.".to_owned(),
            Ok(r) => r.error.unwrap_or_else(|| "The Test after the sign-in failed.".into()),
            Err(e) => e.message,
        },
        Err(why) => why,
    };
    set(st, id, |f| {
        f.view.live = false;
        f.view.error = Some(why);
        f.handle = None;
    });
    ops::publish(st).await;
}

/// Signed in another way: runs stop sending the key a method took in `authenticate` (its secret stays, for a sign-in
/// with that method again).
async fn forget_key(st: &Arc<State>, id: &str, method: &str) {
    let Ok(spec) = st.spec(id).await else { return };
    // none, or the one this sign-in was for (Vertex AI's Google Cloud login keeps it chosen)
    if spec.auth.as_ref().is_none_or(|a| a.method == method) {
        return;
    }
    let mut next = spec.clone();
    next.auth = None;
    if let Err(e) = ops::apply(st, OpKind::Update, id, &next, Some(&spec)).await {
        tracing::warn!(agent = %id, error = %e.message, "acp: dropping the saved authenticate key");
    }
}

/// The runtime runs the turns a signed-out card armed for this agent again.
async fn signed_in(st: &State, id: &str) {
    let args = wisp_runtime_api::commands::SignInDoneArgs { agent: id.to_owned(), account: String::new() };
    if let Err(e) = st.ctx.run::<wisp_runtime_api::commands::SignInDone>(&st.ctx.root_call(), args).await {
        tracing::debug!(agent = %id, error = %e.message, "acp: runtime.signInDone");
    }
}

/// `acp.signInInput`: a code typed back to a terminal login.
pub(crate) async fn input(st: &Arc<State>, id: &str, text: &str) -> Result<AgentRow> {
    let handle = st
        .signing
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .get(id)
        .filter(|f| f.view.live && f.view.input)
        .and_then(|f| f.handle.clone());
    let h = handle.ok_or_else(|| WireError::invalid("No sign-in is waiting for a code."))?;
    h.write(format!("{}\r", text.trim()).into_bytes()).map_err(|e| WireError::internal(format!("Typing the code: {e}")))?;
    ops::row_now(st, id).await
}

/// A removed agent's sign-in stops with it.
pub(crate) async fn drop_flow(st: &State, id: &str) {
    let flow = st.signing.lock().unwrap_or_else(PoisonError::into_inner).remove(id);
    if let Some(h) = flow.and_then(|f| f.handle) {
        let _ = h.kill().await;
    }
}

/// `acp.signInCancel`: the sign-in under way stopped, its row cleared.
pub(crate) async fn cancel(st: &Arc<State>, id: &str) -> Result<AgentRow> {
    drop_flow(st, id).await;
    ops::publish(st).await;
    ops::row_now(st, id).await
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    /// ADR-0167: Vertex AI with a project reads Google Cloud's sign-in: found from the agent's env (a key file, or
    /// gcloud's folder), so a login runs only when there's none.
    #[test]
    fn google_credentials_are_found_from_the_agents_env() {
        let dir = std::env::temp_dir().join(format!("wisp-acp-adc-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("application_default_credentials.json");
        let _ = std::fs::write(&file, "{}");
        let env = |k: &str, v: &std::path::Path| BTreeMap::from([(k.to_owned(), v.to_string_lossy().into_owned())]);
        assert!(has_google_credentials(&env("GOOGLE_APPLICATION_CREDENTIALS", &file)));
        assert!(has_google_credentials(&env("CLOUDSDK_CONFIG", &dir)));
        let none = dir.join("none");
        assert!(!has_google_credentials(&BTreeMap::from([
            ("GOOGLE_APPLICATION_CREDENTIALS".to_owned(), none.to_string_lossy().into_owned()),
            ("CLOUDSDK_CONFIG".to_owned(), none.to_string_lossy().into_owned()),
        ])));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_terminal_method_runs_its_own_command_or_the_agents_with_its_args() {
        let spec = AgentSpec { command: "npx".into(), args: vec!["-y".into(), "a@1".into()], ..AgentSpec::default() };
        let m = AuthMethod { kind: AuthKind::Terminal, args: vec!["login".into()], ..AuthMethod::default() };
        assert_eq!(launch_of(&spec, &m), ("npx".to_owned(), vec!["-y".to_owned(), "a@1".to_owned(), "login".to_owned()]));
        let m = AuthMethod {
            kind: AuthKind::Terminal,
            command: "node".into(),
            args: vec!["cli.js".into(), "/login".into()],
            env: BTreeMap::new(),
            ..AuthMethod::default()
        };
        assert_eq!(launch_of(&spec, &m), ("node".to_owned(), vec!["cli.js".to_owned(), "/login".to_owned()]));
        let m = AuthMethod { kind: AuthKind::Agent, ..AuthMethod::default() };
        assert_eq!(launch_of(&spec, &m).1, spec.args);
    }

    #[test]
    fn a_long_login_keeps_its_last_output() {
        let mut t = String::new();
        keep(&mut t, &"é".repeat(MAX_OUT));
        keep(&mut t, "https://x.y/z");
        assert!(t.len() <= MAX_OUT + 4 && t.contains("https://x.y/z"));
    }
}
