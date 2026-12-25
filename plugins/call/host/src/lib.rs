//! wisp.call (ADR-0242): a live voice call with an agent, from the prompt box.
//!
//! The one who answers is an agent of the call's own: a side discussion of the task that only talks (`StartArgs::talk`)
//! and gives every job to a helper, so it is always free. It says what goes in `<say>`; the voice is wisp.voice's.

mod calls;
mod parts;

use std::sync::Arc;

use serde_json::json;
use wisp_call_api::{Ack, ENABLED, End, MODEL, Mute, PLUGIN_ID, Start, StartArgs, Started, TALK};
use wisp_kernel::http::{Response, Route};
use wisp_kernel::{Call, Ctx, Manifest, Plugin, Result, Setup, WireError};
use wisp_runtime_api::SessionId;
use wisp_runtime_api::commands as rt;
use wisp_runtime_api::events::{SessionChanged, TurnEnded, TurnStarted};
use wisp_runtime_api::model::{SessionState, TurnStatus};
use wisp_voice_api::VoiceServiceV1;

use calls::{Calls, In};

/// The largest piece of sound a POST may carry: 2 s, as a dictation's.
const MAX_AUDIO: usize = 64_000;
/// The model on the call when none is picked: quick to its first word, and it only talks (`spikes/call-bench`).
const FAST: [(&str, &str); 1] = [("claude", "sonnet")];

#[derive(Debug, Default)]
pub struct CallPlugin;

/// The model of the call's agent on `harness`: the one picked in Settings, else its fast one, else the task's.
fn model(ctx: &Ctx, harness: &str) -> Option<String> {
    let picked = ctx.setting(MODEL).and_then(|v| v.as_str().map(str::trim).map(str::to_owned)).filter(|m| !m.is_empty());
    picked.or_else(|| FAST.iter().find(|f| f.0 == harness).map(|f| f.1.to_owned()))
}

/// How hard the call's agent thinks: as little as its harness offers by that name, for an answer that starts at once. The
/// task's own effort is its helpers'.
const EFFORT: &str = "low";

async fn start(ctx: Ctx, call: Call, calls: Arc<Calls>, a: StartArgs) -> Result<Started> {
    if ctx.setting(ENABLED).and_then(|v| v.as_bool()) != Some(true) {
        return Err(WireError::forbidden("Calls are off: Settings, Calls turns them on."));
    }
    let voice = ctx.use_service::<VoiceServiceV1>()?;
    let id = wisp_kernel::ids::uuid7();
    let task = a.task.filter(|t| !t.is_empty());
    let main = match &task {
        Some(t) => Some(ctx.run::<rt::Get>(&call, rt::IdArgs { id: SessionId(t.clone()) }).await?),
        None => None,
    };
    let mut first = rt::StartArgs {
        title: Some("Call".into()),
        talk: true,
        worktree: Some(false),
        effort: Some(EFFORT.into()),
        ..rt::StartArgs::default()
    };
    let mut helper = rt::StartArgs::default();
    if let Some(m) = &main {
        first.parent_id = Some(m.id.clone());
        first.agent = Some(m.agent.clone());
        first.model = model(&ctx, &m.agent);
        helper = rt::StartArgs {
            agent: Some(m.agent.clone()),
            model: Some(m.model.clone()),
            effort: Some(m.effort.clone()),
            mode: Some(m.mode),
            cwd: Some(m.cwd.clone()),
            account: m.account.clone(),
            ..helper
        };
    } else {
        (first.agent, first.cwd) = (a.agent.clone(), a.cwd.clone());
        first.model = a.agent.as_deref().and_then(|h| model(&ctx, h));
        (helper.agent, helper.cwd) = (a.agent.clone(), a.cwd.clone());
    }
    let main = main.map(|m| (m.id.0, m.state == SessionState::Running));
    let set = calls::Setup { id: id.clone(), main, helper, agent: a.agent, cwd: a.cwd, start: first, user: call.caller().clone() };
    let rx = calls.open(&id);
    ctx.spawn(calls::run(ctx.clone(), calls, voice, set, rx));
    Ok(Started { id })
}

fn over() -> WireError {
    WireError::not_found("That call is over.")
}

fn routes(s: &mut Setup, calls: &Arc<Calls>) {
    let c = calls.clone();
    s.route(Route {
        method: "GET",
        pattern: "/call/:id",
        permission: TALK,
        doc: true,
        summary: "What happens on a call, as an event stream: its state, the words both ways, the agent's sound, its helpers",
        raw: false,
        max_body: None,
        handler: Arc::new(move |_ctx, _call, req| {
            let c = c.clone();
            Box::pin(async move {
                let (out, resp) = Response::sse();
                if c.tell(req.param("id").unwrap_or_default(), || In::Attach(out)) { Ok(resp) } else { Err(over()) }
            })
        }),
    });
    s.route(Route {
        method: "POST",
        pattern: "/call/:id/audio",
        permission: TALK,
        doc: true,
        summary: "The microphone of a call: raw 16 kHz mono signed 16-bit little endian, about 100 ms a request",
        raw: false,
        max_body: Some(MAX_AUDIO),
        handler: Arc::new(move |ctx, _call, req| {
            Box::pin(async move {
                let voice = ctx.use_service::<VoiceServiceV1>()?;
                Response::ok(json!({ "ok": voice.audio(req.param("id").unwrap_or_default(), &req.body) }))
            })
        }),
    });
    let c = calls.clone();
    s.route(Route {
        method: "POST",
        pattern: "/call/:id/played/:n",
        permission: TALK,
        doc: true,
        summary: "Sentence n of a call was heard to its end",
        raw: false,
        max_body: None,
        handler: Arc::new(move |_ctx, _call, req| {
            let c = c.clone();
            Box::pin(async move {
                let n = req.param("n").and_then(|n| n.parse().ok()).ok_or_else(|| WireError::invalid("n is the sentence's number"))?;
                Response::ok(json!({ "ok": c.tell(req.param("id").unwrap_or_default(), || In::Played(n)) }))
            })
        }),
    });
}

/// Why a turn failed, when it did.
fn failed(e: &TurnEnded) -> Option<String> {
    (e.status == TurnStatus::Error).then(|| e.error_text.clone().unwrap_or_else(|| "it stopped with an error".to_owned()))
}

impl Plugin for CallPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::embedded(include_str!("../wisp-plugin.json"))
    }

    fn setup(&self, s: &mut Setup) -> Result<()> {
        let calls = Arc::new(Calls::default());
        let c = calls.clone();
        s.command::<Start, _, _>(move |ctx, call, a| start(ctx, call, c.clone(), a));
        let c = calls.clone();
        s.command::<Mute, _, _>(move |_ctx, _call, a| {
            let there = c.tell(&a.id, || In::Mute(a.on));
            async move { if there { Ok(Ack {}) } else { Err(over()) } }
        });
        let c = calls.clone();
        s.command::<End, _, _>(move |_ctx, _call, a| {
            // one already over is what was asked for
            c.tell(&a.id, || In::End("You hung up".to_owned()));
            async move { Ok(Ack {}) }
        });
        routes(s, &calls);
        let part = || Arc::new(parts::Part(calls.clone()));
        s.contribute(&wisp_runtime_api::points::PROMPT, part());
        s.contribute(&wisp_runtime_api::points::OUTCOME, part());
        s.contribute(&wisp_runtime_api::points::SUMMARY, part());
        s.contribute(&wisp_runtime_api::points::LIVE, part());
        s.contribute(&wisp_mcp_api::SESSION_POINT, part());
        s.contribute(&wisp_mcp_api::TOOL_POINT, Arc::new(parts::tool(calls.clone())));
        let c = calls.clone();
        s.on::<TurnStarted, _, _>(move |_ctx, e| {
            c.tell(&e.session_id.0, || In::Started { session: e.session_id.0.clone() });
            async {}
        });
        let c = calls.clone();
        s.on::<TurnEnded, _, _>(move |_ctx, e| {
            // a turn cut short by the next message to the same agent isn't a result
            if !e.interrupted {
                c.tell(&e.session_id.0, || In::Ended { session: e.session_id.0.clone(), turn: e.turn_id.0.clone(), failed: failed(&e) });
            }
            async {}
        });
        let c = calls;
        s.on::<SessionChanged, _, _>(move |_ctx, e| {
            c.tell(&e.id.0, || In::Changed { session: e.id.0.clone() });
            async {}
        });
        let _ = PLUGIN_ID;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_manifest_is_valid_and_calls_are_off() {
        let m = CallPlugin.manifest();
        assert_eq!(m.id, PLUGIN_ID);
        let v: serde_json::Value = serde_json::from_str(include_str!("../wisp-plugin.json")).unwrap_or_default();
        assert_eq!(v["contributes"]["settings"][0]["key"], ENABLED);
        assert_eq!(v["contributes"]["settings"][0]["default"], false);
        assert_eq!(v["contributes"]["settings"][1]["key"], MODEL);
    }
}
