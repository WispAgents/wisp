//! Test: start the agent as a run would (its command, args and env), speak the ACP handshake in a temporary folder
//! through `wisp-acp-core`'s probe, then stop it (ADR-0158 §5). No prompt is sent.

use std::time::Duration;

use wisp_acp_api::TestResult;
use wisp_acp_core::AgentSpec;
use wisp_acp_core::probe::Probe;
use wisp_kernel::Ctx;

use crate::Env;

/// An npx agent's first start downloads its package: the test waits that long.
const TEST_MS: u64 = 120_000;

pub(crate) async fn run(ctx: &Ctx, spec: &AgentSpec, env: &Env, at: i64) -> TestResult {
    let failed = |why: String| TestResult { ok: false, at, error: Some(why), ..TestResult::default() };
    let Ok(proc) = ctx.service::<wisp_proc::Proc>() else {
        return failed("wisp can't start programs here".into());
    };
    if proc.which(&spec.command, None).await.is_none() {
        return failed(format!("{} isn't on this computer's PATH", spec.command));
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
    let mut probe = Probe::new(&dir.to_string_lossy(), at);
    let (mut buf, mut stderr) = (Vec::<u8>::new(), String::new());
    let talk = async {
        while let Some(o) = out.recv().await {
            if o.stream == wisp_proc::Stream::Stderr {
                stderr.push_str(&String::from_utf8_lossy(&o.data));
                continue;
            }
            buf.extend_from_slice(&o.data);
            while let Some(i) = buf.iter().position(|&b| b == b'\n') {
                let line: Vec<u8> = buf.drain(..=i).collect();
                let step = probe.on_line(String::from_utf8_lossy(&line).trim_end());
                for s in step.send {
                    let _ = handle.write(s);
                }
                if step.done {
                    return true;
                }
            }
        }
        false
    };
    let finished = tokio::time::timeout(Duration::from_millis(TEST_MS), talk).await;
    let _ = handle.kill().await;
    let exit = handle.exited().await;
    let _ = tokio::fs::remove_dir_all(&dir).await;
    match finished {
        Ok(true) => probe.finish(None, false),
        Ok(false) => probe.finish(Some((&stderr, exit.code)), false),
        Err(_) => probe.finish(None, true),
    }
}
