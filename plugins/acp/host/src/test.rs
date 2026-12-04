//! Test: start the agent as a run would (its command, args and env), speak the ACP handshake in a temporary folder
//! through `wisp-acp-core`'s probe, then stop it (ADR-0158 §5). No prompt is sent.

use std::time::Duration;

use wisp_acp_api::TestResult;
use wisp_acp_core::AgentSpec;
use wisp_acp_core::auth::KeyAuth;
use wisp_acp_core::fix::{Failure, diagnose};
use wisp_acp_core::probe::{Probe, is_protocol};
use wisp_kernel::Ctx;

use crate::Env;

/// An npx agent's first start downloads its package: the test waits that long.
const TEST_MS: u64 = 120_000;
/// Once it has written text that isn't ACP, and nothing that is, the test waits only this long more (ADR-0164).
const NOISE_MS: u64 = 8_000;

pub(crate) async fn run(ctx: &Ctx, spec: &AgentSpec, env: &Env, auth: Option<KeyAuth>, at: i64) -> TestResult {
    let failed = |why: String| TestResult { ok: false, at, error: Some(why), ..TestResult::default() };
    let Ok(proc) = ctx.service::<wisp_proc::Proc>() else {
        return failed("wisp can't start programs here".into());
    };
    if proc.which(&spec.command, None).await.is_none() {
        let mut r = failed(format!("{} isn't on this computer's PATH", spec.command));
        r.fix = diagnose(spec, Failure::Missing, std::env::consts::OS);
        return r;
    }
    let dir = std::env::temp_dir().join(format!("wisp-acp-test-{at}"));
    if let Err(e) = tokio::fs::create_dir_all(&dir).await {
        return failed(format!("A folder for the test: {e}"));
    }
    let mut penv = wisp_proc::Env::default();
    for (k, v) in env {
        penv = penv.with(k.clone(), v.clone());
    }
    let opts =
        wisp_proc::SpawnOpts { env: penv, cwd: Some(dir.clone()), scope: Some(ctx.scope().clone()), ..wisp_proc::SpawnOpts::default() };
    let child = match proc.spawn(&spec.command, &spec.args, opts) {
        Ok(c) => c,
        Err(e) => {
            let _ = tokio::fs::remove_dir_all(&dir).await;
            return failed(format!("It wouldn't start: {e}"));
        }
    };
    let (handle, mut out) = child.split();
    let _ = handle.write(Probe::first());
    let mut probe = Probe::new(&dir.to_string_lossy(), at).with_auth(auth);
    let (mut buf, mut stderr) = (Vec::<u8>::new(), String::new());
    // a program that writes plain text (a chat prompt, a usage line) and nothing in ACP isn't waited on for long
    let mut deadline = tokio::time::Instant::now() + Duration::from_millis(TEST_MS);
    let mut spoke = false;
    let finished: Result<bool, ()> = loop {
        let o = match tokio::time::timeout_at(deadline, out.recv()).await {
            Err(_) => break Err(()),
            Ok(None) => break Ok(false),
            Ok(Some(o)) => o,
        };
        if o.stream == wisp_proc::Stream::Stderr {
            stderr.push_str(&String::from_utf8_lossy(&o.data));
            continue;
        }
        buf.extend_from_slice(&o.data);
        let mut done = false;
        while let Some(i) = buf.iter().position(|&b| b == b'\n') {
            let line: Vec<u8> = buf.drain(..=i).collect();
            let line = String::from_utf8_lossy(&line);
            let line = line.trim_end();
            if is_protocol(line) {
                spoke = true;
            } else if !spoke && !line.trim().is_empty() {
                deadline = deadline.min(tokio::time::Instant::now() + Duration::from_millis(NOISE_MS));
            }
            let step = probe.on_line(line);
            for s in step.send {
                let _ = handle.write(s);
            }
            if step.done {
                done = true;
                break;
            }
        }
        if done {
            break Ok(true);
        }
    };
    let _ = handle.kill().await;
    let exit = handle.exited().await;
    let _ = tokio::fs::remove_dir_all(&dir).await;
    let noise = probe.noise().to_owned();
    let (mut r, handshook, timed_out) = match finished {
        Ok(true) => (probe.finish(None, false), true, false),
        Ok(false) => (probe.finish(Some((&stderr, exit.code)), false), false, false),
        Err(()) => (probe.finish(None, true), false, true),
    };
    if !r.ok {
        // what's wrong, and the one button that fixes it (ADR-0164)
        let failure = if handshook {
            Failure::Refused(r.error.as_deref().unwrap_or_default())
        } else {
            Failure::NoHandshake { stderr: &stderr, stdout: &noise, timed_out }
        };
        r.fix = diagnose(spec, failure, std::env::consts::OS);
    }
    r
}
