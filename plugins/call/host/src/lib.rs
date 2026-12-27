//! wisp.call (ADR-0242): a live voice call with an agent, from the prompt box.
//!
//! The one who answers is an agent of the call's own: a side discussion of the task that only talks (`StartArgs::talk`)
//! and gives every job to a helper, so it is always free; or does the short ones itself, where Settings says so
//! (`StartArgs::works`, ADR-0277). It says what goes in `<say>`; the voice is wisp.voice's.

mod calls;
mod parts;

use std::sync::Arc;

use base64::Engine;
use serde_json::json;
use wisp_call_api::{
    Ack, ENABLED, End, Give, GiveArgs, Hear, Hold, ITSELF, JOBS, MODEL, Mute, PLUGIN_ID, Pick, Sample, SampleArgs, Speak, Start, StartArgs,
    Started, TALK, VOICE, VOICES,
};
use wisp_crew_api::commands as crew;
use wisp_kernel::http::{Response, Route};
use wisp_kernel::{Call, Ctx, Manifest, Plugin, Result, Setup, WireError};
use wisp_runtime_api::SessionId;
use wisp_runtime_api::commands as rt;
use wisp_runtime_api::events::{SessionChanged, TurnEnded, TurnHeld, TurnStarted};
use wisp_runtime_api::model::{SessionState, TurnStatus};
use wisp_stuff_api::commands as stuff;
use wisp_voice_api::{SPOKEN_RATE, VoiceServiceV1};

use calls::{Calls, In, TurnEnd};

/// The largest piece of sound a POST may carry: 2 s, as a dictation's.
const MAX_AUDIO: usize = 64_000;
/// The model on the call when none is picked: quick to its first word, and it only talks (`spikes/call-bench`).
const FAST: [(&str, &str); 1] = [("claude", "sonnet")];

#[derive(Debug, Default)]
pub struct CallPlugin;

/// The model of the call's agent on `harness`: the one picked in Settings where it's one of its own, else its fast one,
/// else the task's.
async fn model(ctx: &Ctx, harness: &str) -> Option<String> {
    let mut picked = ctx.setting(MODEL).and_then(|v| v.as_str().map(str::trim).map(str::to_owned)).filter(|m| !m.is_empty());
    if let Some(m) = &picked {
        let all = ctx.run::<rt::Agents>(&ctx.root_call(), rt::AgentsArgs::default()).await.unwrap_or_else(|e| {
            tracing::warn!("call: which harness has {m} isn't known: {}", e.message);
            Vec::new()
        });
        let has: Vec<_> = all.iter().filter(|a| a.models.iter().any(|x| x.id == *m)).map(|a| a.id.as_str()).collect();
        if !suits(&has, harness) {
            picked = None;
        }
    }
    picked.or_else(|| FAST.iter().find(|f| f.0 == harness).map(|f| f.1.to_owned()))
}

/// How hard the call's agent thinks: as little as its harness offers by that name, for an answer that starts at once. The
/// task's own effort is its helpers'.
const EFFORT: &str = "low";

fn is_on(ctx: &Ctx) -> Result<()> {
    let on = ctx.setting(ENABLED).and_then(|v| v.as_bool()) == Some(true);
    on.then_some(()).ok_or_else(|| WireError::forbidden("Calls are off: Settings, Calls turns them on."))
}

/// The voice of a call: the crew member's own, else the one picked in Settings.
fn speaks_as(own: &str, usual: &str) -> String {
    wisp_call_api::voice_of(if own.is_empty() { usual } else { own }).id.to_owned()
}

/// One of the voices there are. The word goes to the voice's own program, which would fetch any address it is given.
fn known(voice: &str) -> Result<&'static wisp_call_api::Voice> {
    VOICES.iter().find(|v| v.id == voice).ok_or_else(|| {
        let all: Vec<_> = VOICES.iter().map(|v| v.id).collect();
        WireError::invalid(format!("voice is one of: {}", all.join(", ")))
    })
}

async fn sample(ctx: Ctx, a: SampleArgs) -> Result<Sample> {
    is_on(&ctx)?;
    let v = known(&a.voice)?;
    let text = format!("Hi, I'm {}. What shall we work on?", v.name);
    let pcm = ctx.use_service::<VoiceServiceV1>()?.sample(text, v.id).await?;
    Ok(Sample { pcm: base64::engine::general_purpose::STANDARD.encode(pcm), rate: SPOKEN_RATE })
}

async fn start(ctx: Ctx, call: Call, calls: Arc<Calls>, a: StartArgs) -> Result<Started> {
    is_on(&ctx)?;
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
        works: ctx.setting(JOBS).and_then(|v| v.as_str().map(|v| v == ITSELF)).unwrap_or(false),
        worktree: Some(false),
        effort: Some(EFFORT.into()),
        ..rt::StartArgs::default()
    };
    let mut helper = rt::StartArgs::default();
    let mut after = rt::PutToWorkArgs::default();
    let who = match a.member.filter(|m| !m.is_empty()) {
        Some(m) => Some(member(&ctx, &call, m).await?),
        None => None,
    };
    if let Some(w) = &who {
        let m = &w.member;
        first.title = Some(format!("Call with {}", m.name));
        first.agent = Some(m.agent.clone()).filter(|x| !x.is_empty());
        first.model = model(&ctx, &m.agent).await;
        let own = |x: &String| Some(x.clone()).filter(|x| !x.is_empty());
        (after.model, after.effort, after.mode) = (own(&m.model), own(&m.effort), serde_json::from_value(json!(m.mode)).ok());
        // their folder is on the computer they work on
        first.cwd = Some(m.cwd.clone()).filter(|c| !c.is_empty() && m.machine.is_empty());
        // short jobs are done as they would do them, and never here for one who works elsewhere
        first.works &= m.machine.is_empty();
        first.mode = after.mode.filter(|_| first.works);
    } else if let Some(m) = &main {
        first.parent_id = Some(m.id.clone());
        first.agent = Some(m.agent.clone());
        first.model = model(&ctx, &m.agent).await;
        // where and how its own agent works
        if first.works {
            (first.mode, first.cwd, first.account) = (Some(m.mode), Some(m.cwd.clone()), m.account.clone());
        }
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
        first.model = match a.agent.as_deref() {
            Some(h) => model(&ctx, h).await,
            None => None,
        };
        (helper.agent, helper.cwd) = (a.agent.clone(), a.cwd.clone());
    }
    let main = main.map(|m| (m.id.0, m.state == SessionState::Running));
    let cwd = if who.is_some() { first.cwd.clone() } else { a.cwd };
    let usual = ctx.setting(VOICE).and_then(|v| v.as_str().map(str::to_owned)).unwrap_or_default();
    let speaks = speaks_as(who.as_ref().map_or("", |w| w.member.voice.as_str()), &usual);
    let set = calls::Setup {
        id: id.clone(),
        voice: speaks.clone(),
        main,
        who,
        helper,
        agent: a.agent,
        cwd,
        start: first,
        after,
        user: call.caller().clone(),
    };
    // a secret, not the task's id: on a team's hub everyone sees that one
    let line = uuid::Uuid::new_v4().simple().to_string();
    let rx = calls.open(&id, &line);
    ctx.spawn(calls::run(ctx.clone(), calls, voice, set, rx));
    Ok(Started { id, line, voice: speaks })
}

/// The crew member who is called, and their jobs under way on this computer.
async fn member(ctx: &Ctx, call: &Call, id: String) -> Result<calls::Who> {
    let d = ctx.run::<crew::Get>(call, crew::IdArgs { id }).await?;
    let mut at_work = Vec::new();
    for j in d.job_list.iter().filter(|j| j.live() && !j.session_id.contains('|')) {
        if let Ok(s) = ctx.run::<rt::Get>(call, rt::IdArgs { id: SessionId(j.session_id.clone()) }).await {
            at_work.push((s.id.0, s.title));
        }
    }
    Ok(calls::Who { member: d.member.member, at_work })
}

/// Whether a model that the harnesses in `has` list may run on `harness`: one nobody lists is taken as written.
fn suits(has: &[&str], harness: &str) -> bool {
    has.is_empty() || has.contains(&harness)
}

/// Files that went up already, put on the call. Read as the one who gives them: nobody gives what they can't see.
async fn give(ctx: Ctx, call: Call, calls: Arc<Calls>, a: GiveArgs) -> Result<Ack> {
    // asked for none, wisp.stuff answers with all there are
    if a.files.is_empty() {
        return Err(WireError::invalid("files names the uploads to put on the call"));
    }
    let many = a.files.len();
    let files = ctx.run::<stuff::Uploads>(&call, stuff::Ids { ids: a.files }).await?;
    if files.len() < many {
        return Err(WireError::not_found("That file isn't here any more. Add it again."));
    }
    if calls.on_line(&a.line, || In::Give(files)) { Ok(Ack {}) } else { Err(over()) }
}

fn over() -> WireError {
    WireError::not_found("That call is over.")
}

fn routes(s: &mut Setup, calls: &Arc<Calls>) {
    let c = calls.clone();
    s.route(Route {
        method: "GET",
        pattern: "/call/:line",
        permission: TALK,
        doc: true,
        summary: "What happens on a call, as an event stream: its state, the words both ways, the agent's sound, its helpers",
        raw: false,
        max_body: None,
        handler: Arc::new(move |_ctx, _call, req| {
            let c = c.clone();
            Box::pin(async move {
                // the last sentence it played, from a line that was lost: word of it may be lost too
                let played = req.query("played").and_then(|n| n.parse().ok());
                let (out, resp) = Response::sse();
                if c.on_line(req.param("line").unwrap_or_default(), || In::Attach { out, played }) { Ok(resp) } else { Err(over()) }
            })
        }),
    });
    let c = calls.clone();
    s.route(Route {
        method: "POST",
        pattern: "/call/:line/audio",
        permission: TALK,
        doc: true,
        summary: "The microphone of a call: raw 16 kHz mono signed 16-bit little endian, about 100 ms a request",
        raw: false,
        max_body: Some(MAX_AUDIO),
        handler: Arc::new(move |ctx, _call, req| {
            let c = c.clone();
            Box::pin(async move {
                let line = req.param("line").unwrap_or_default();
                let Some(id) = c.of(line) else { return Err(over()) };
                let voice = ctx.use_service::<VoiceServiceV1>()?;
                Response::ok(json!({ "ok": c.hears(line) && voice.audio(&id, &req.body) }))
            })
        }),
    });
    let c = calls.clone();
    s.route(Route {
        method: "POST",
        pattern: "/call/:line/played/:n",
        permission: TALK,
        doc: true,
        summary: "Sentence n of a call was heard to its end",
        raw: false,
        max_body: None,
        handler: Arc::new(move |_ctx, _call, req| {
            let c = c.clone();
            Box::pin(async move {
                let n = req.param("n").and_then(|n| n.parse().ok()).ok_or_else(|| WireError::invalid("n is the sentence's number"))?;
                Response::ok(json!({ "ok": c.on_line(req.param("line").unwrap_or_default(), || In::Played(n)) }))
            })
        }),
    });
}

/// How a turn ended.
fn end(e: &TurnEnded) -> TurnEnd {
    match e.status {
        TurnStatus::Error => TurnEnd::Failed(e.error_text.clone().unwrap_or_else(|| "it stopped with an error".to_owned())),
        TurnStatus::Stopped => TurnEnd::Stopped,
        _ => TurnEnd::Done,
    }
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
            let there = c.on_line(&a.line, || In::Mute(a.on));
            async move { if there { Ok(Ack {}) } else { Err(over()) } }
        });
        let c = calls.clone();
        s.command::<Pick, _, _>(move |_ctx, _call, a| {
            let there = c.on_line(&a.line, || In::Pick(a.option));
            async move { if there { Ok(Ack {}) } else { Err(over()) } }
        });
        let c = calls.clone();
        s.command::<Hold, _, _>(move |_ctx, _call, a| {
            let there = c.hold(&a.line, a.on);
            async move { if there { Ok(Ack {}) } else { Err(over()) } }
        });
        let c = calls.clone();
        s.command::<Speak, _, _>(move |_ctx, _call, a| {
            let there = known(&a.voice).map(|v| c.on_line(&a.line, || In::Voice(v.id.to_owned())));
            async move { if there? { Ok(Ack {}) } else { Err(over()) } }
        });
        s.command::<Hear, _, _>(|ctx, _call, a| sample(ctx, a));
        let c = calls.clone();
        s.command::<Give, _, _>(move |ctx, call, a| give(ctx, call, c.clone(), a));
        let c = calls.clone();
        s.command::<End, _, _>(move |_ctx, _call, a| {
            // one already over is what was asked for
            c.on_line(&a.line, || In::End("You hung up".to_owned()));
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
        s.contribute(&wisp_mcp_api::TOOL_POINT, Arc::new(parts::put(calls.clone())));
        let c = calls.clone();
        s.on::<TurnStarted, _, _>(move |_ctx, e| {
            c.news(&e.session_id.0, || In::Started { session: e.session_id.0.clone(), turn: e.turn_id.0.clone() });
            async {}
        });
        let c = calls.clone();
        s.on::<TurnHeld, _, _>(move |_ctx, e| {
            c.news(&e.session_id.0, || In::Held { session: e.session_id.0.clone(), kind: e.kind.clone() });
            async {}
        });
        let c = calls.clone();
        s.on::<TurnEnded, _, _>(move |ctx, e| {
            // a turn cut short by the next message to the same agent isn't a result
            if c.told(&e.session_id.0) {
                ctx.spawn(calls::forget(ctx.clone(), e.session_id.clone()));
            }
            if !e.interrupted {
                c.news(&e.session_id.0, || In::Ended { session: e.session_id.0.clone(), turn: e.turn_id.0.clone(), end: end(&e) });
            }
            async {}
        });
        let c = calls.clone();
        s.on_start(move |ctx| async move {
            ctx.spawn(calls::left_over(ctx.clone(), c));
            Ok(())
        });
        let c = calls;
        s.on::<SessionChanged, _, _>(move |_ctx, e| {
            c.news(&e.id.0, || In::Changed { session: e.id.0.clone() });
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
    fn a_model_runs_only_on_a_harness_that_has_it() {
        assert!(suits(&["claude"], "claude"));
        assert!(!suits(&["claude"], "codex"));
        assert!(suits(&[], "codex"), "one no list has is the user's own word");
    }

    /// The task's id is on everyone's list: it opens nothing. Only the line does, and only while the call is on.
    #[test]
    fn a_call_is_reached_by_its_line_alone() {
        let c = Calls::default();
        let mut rx = c.open("task", "secret");
        assert!(!c.on_line("task", || In::Mute(true)) && c.of("task").is_none());
        assert!(c.on_line("secret", || In::Mute(true)) && rx.try_recv().is_ok());
        assert_eq!(c.of("secret").as_deref(), Some("task"));
        c.over("task");
        assert!(!c.on_line("secret", || In::Mute(true)) && c.of("secret").is_none());
    }

    /// Sound that comes late to a call on hold was said to another: its agent doesn't hear it, until it's taken up.
    #[test]
    fn a_call_on_hold_hears_nothing() {
        let c = Calls::default();
        let _rx = (c.open("a", "one"), c.open("b", "two"));
        assert!(c.hold("one", true) && !c.hears("one") && c.hears("two"));
        assert!(c.hold("one", false) && c.hears("one"));
        assert!(!c.hold("none", true) && c.hears("none"));
        assert!(c.hold("one", true));
        c.over("a");
        assert!(c.hears("one"), "nothing is kept of a call that's over");
    }

    /// What was put on the screen waits for the answer it's kept with, once; a call that's over keeps none for the next.
    #[test]
    fn what_was_shown_is_kept_with_one_answer() {
        const NONE: [serde_json::Value; 0] = [];
        let c = Calls::default();
        assert!(!c.put("task", vec![json!({ "type": "markdown", "text": "nobody" })]));
        assert_eq!(c.gave("task", "t1").shown, NONE);
        let mut rx = c.open("task", "secret");
        assert!(c.put("task", vec![json!({ "type": "link", "url": "https://a.io", "title": "A" })]));
        assert!(matches!(rx.try_recv(), Ok(In::Screen(b)) if b[0]["type"] == "link"), "the call draws it as a link");
        assert_eq!(c.gave("task", "t1").shown, [json!({ "type": "markdown", "text": "[A](<https://a.io>)" })]);
        assert_eq!(c.gave("task", "t1").shown, NONE);
        c.put("task", vec![json!({ "type": "task", "id": "t" })]);
        c.over("task");
        assert_eq!(c.gave("task", "t1").shown, NONE);
    }

    /// What it wrote is kept with one answer too, whichever pieces it came in.
    #[test]
    fn what_was_written_is_kept_with_one_answer() {
        let c = Calls::default();
        c.writes("task", "t1", "nobody", true);
        assert_eq!(c.gave("task", "t1").words, "");
        let _rx = c.open("task", "secret");
        c.writes("task", "t1", "<say>Hel", false);
        c.writes("task", "t1", "lo.</say>", true);
        c.writes("task", "t1", "Done.", true);
        assert_eq!(c.gave("task", "t1").words, "<say>Hello.</say>\nDone.\n");
        c.writes("task", "t2", "<say>Cut", false);
        c.put("task", vec![json!({ "type": "task", "id": "t" })]);
        c.writes("task", "t3", "<say>New.</say>", true);
        let g = c.gave("task", "t3");
        assert!(g.words == "<say>New.</say>\n" && g.shown.is_empty(), "nothing of the one talked over");
        assert_eq!(c.gave("task", "t1").words, "");
    }

    /// Two people on a call with the same crew member: each hears of the job, and one hanging up takes it from nobody.
    #[test]
    fn a_job_is_heard_on_every_call_it_is_on() {
        let c = Calls::default();
        let (mut ana, mut ben) = (c.open("ana", "a"), c.open("ben", "b"));
        c.helper("job", "ana");
        c.helper("job", "ben");
        let changed = || In::Changed { session: "job".into() };
        c.news("job", changed);
        assert!(ana.try_recv().is_ok() && ben.try_recv().is_ok());
        c.over("ben");
        c.news("job", changed);
        assert!(ana.try_recv().is_ok() && ben.try_recv().is_err());
        c.news("ana", changed);
        assert!(ana.try_recv().is_ok(), "its own agent's news too");
    }

    #[test]
    fn a_member_speaks_as_themselves_and_everyone_else_as_settings_has_it() {
        assert_eq!(speaks_as("eve", "paul"), "eve");
        assert_eq!(speaks_as("", "paul"), "paul");
        assert_eq!(speaks_as("", ""), "marius");
        assert_eq!(speaks_as("one that went", "paul"), "marius");
        assert!(known("eve").is_ok());
        assert!(known("https://example.com/a.wav").is_err() && known("").is_err());
    }

    /// The voice changes under a call that goes on, and only under that one.
    #[test]
    fn a_new_voice_reaches_the_call_it_is_for() {
        let c = Calls::default();
        let (mut mine, mut other) = (c.open("a", "one"), c.open("b", "two"));
        assert!(c.on_line("one", || In::Voice("eve".into())));
        assert!(matches!(mine.try_recv(), Ok(In::Voice(v)) if v == "eve"));
        assert!(other.try_recv().is_err());
    }

    #[test]
    fn the_manifest_is_valid_and_calls_are_on() {
        let m = CallPlugin.manifest();
        assert_eq!(m.id, PLUGIN_ID);
        let v: serde_json::Value = serde_json::from_str(include_str!("../wisp-plugin.json")).unwrap_or_default();
        let of = |key: &str| v["contributes"]["settings"].as_array().into_iter().flatten().find(|s| s["key"] == key).cloned();
        assert_eq!(of(ENABLED).unwrap_or_default()["default"], true);
        assert!(of(MODEL).is_some());
        let voice = of(VOICE).unwrap_or_default();
        let ids: Vec<_> = VOICES.iter().map(|v| v.id).collect();
        assert_eq!(voice["values"], json!(ids), "the setting offers each voice there is");
        assert_eq!(voice["default"], ids[0]);
        let may: Vec<_> = v["permissions"].as_array().into_iter().flatten().filter_map(|p| p.as_str()).collect();
        assert!(may.contains(&"runtime:agents"), "or which harness has the picked model is never known");
    }
}
