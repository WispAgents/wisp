//! wisp.share host (ADR-0027 "Sharing in practice"): a task as a `.wisp-task` bundle.
//!
//! - `share.preview {id, level}`: exactly what would go (the spec, the formula snapshot, and for `report`
//!   the answers and the files changed, for `full` every turn with its steps), after the scrub
//!   (wisp-share-core: secrets, the sharer's secret env values, private paths, other tasks' titles and crew
//!   names), with every redaction listed.
//! - `share.bundle`: the same, signed with this wisp's ed25519 key (made once, kept in secrets).
//! - `share.open {bundle}`: checks the signature against the key it carries, says who signed it and what
//!   it needs that this wisp lacks (a harness, a plugin).
//! - `share.import {bundle}`: a share as a read-only task (`runtime.adopt`), with as much of it as was shared.
//!
//! - `share.send {to, kind, …}` (ADR-0038): a task's signed bundle, or any other kind's content as the preview
//!   showed it, signed with the same key, to a destination (`share.destination@1`): wisp Cloud is
//!   wisp.grid-client's `wisp-cloud`. `share.destinations` lists them and whether each is ready.
//!
//! File and gist stay the CLI's and the app's.

use std::fmt::Write as _;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use ed25519_dalek::{Signature, Signer as _, SigningKey, Verifier as _, VerifyingKey};
use serde_json::{Value, json};
use wisp_kernel::{Call, Ctx, Manifest, Plugin, Result, Setup, WireError};
use wisp_runtime_api::model::{Presentation, Turn, TurnStatus};
use wisp_share_api::{
    Bundle, DESTINATION, Destinations, FORMAT, Import, ImportArgs, Level, Make, Open, Opened, Outgoing, Preview, PreviewCmd, SendArgs,
    SendCmd, ShareArgs, Signer,
};
use wisp_share_core::{Scrub, canonical, counts, scrub, secret_env};

pub use wisp_share_api::PLUGIN_ID;

mod calls;
mod guest;
mod guest_page;
mod link;

/// The secret this wisp signs shares with (`share/key`: a 32-byte ed25519 seed, base64).
const KEY: &str = "share/key";

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or("")
}

async fn signing_key(ctx: &Ctx) -> Result<SigningKey> {
    let secrets = wisp_kernel::services::secrets(ctx)?;
    if let Some(seed) = secrets.get(KEY).await?
        && let Ok(b) = B64.decode(seed.trim())
        && let Ok(arr) = <[u8; 32]>::try_from(b.as_slice())
    {
        return Ok(SigningKey::from_bytes(&arr));
    }
    let seed: [u8; 32] = rand::random();
    secrets.set(KEY, &B64.encode(seed)).await?;
    Ok(SigningKey::from_bytes(&seed))
}

/// Who this wisp is to the people it shares with.
fn me() -> String {
    let user = std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_else(|_| "someone".into());
    let host = std::env::var("HOSTNAME").ok().filter(|h| !h.is_empty());
    host.map_or_else(|| user.clone(), |h| format!("{user}@{h}"))
}

/// The files a turn's steps edited or wrote.
/// `file` as a name inside the task's folder `cwd` when it's under it, in any spelling of that folder (macOS's
/// `/private` twin of `/tmp` and `/var`, either separator): a harness reports `/private/var/…/proj/a.js` for a task in
/// `/var/…/proj` on macOS and `a.js` elsewhere, and a share lists the same file the same way on every computer. A
/// file outside it stays as written (the scrub takes out what's private in it).
fn in_folder(cwd: &str, file: &str) -> String {
    let cwd = cwd.trim_end_matches(['/', '\\']);
    if cwd.is_empty() {
        return file.to_owned();
    }
    let mut spellings = vec![cwd.to_owned(), cwd.replace('\\', "/")];
    if let Some(bare) = cwd.strip_prefix("/private").filter(|r| r.starts_with("/tmp") || r.starts_with("/var")) {
        spellings.push(bare.to_owned());
    } else if cwd.starts_with("/tmp") || cwd.starts_with("/var") {
        spellings.push(format!("/private{cwd}"));
    }
    let unified = file.replace('\\', "/");
    for c in spellings {
        let c = c.replace('\\', "/");
        if let Some(rest) = unified.strip_prefix(c.as_str()).and_then(|r| r.strip_prefix('/')).filter(|r| !r.is_empty()) {
            return rest.to_owned();
        }
    }
    file.to_owned()
}

fn files_of(steps: &Value, cwd: &str, out: &mut Vec<String>) {
    for st in steps.get("items").and_then(Value::as_array).into_iter().flatten() {
        let tool = s(st, "tool");
        let f = in_folder(cwd, s(st, "file"));
        if s(st, "kind") == "tool"
            && !f.is_empty()
            && matches!(tool, "edit" | "write" | "multi_edit" | "patch" | "create")
            && !out.contains(&f)
        {
            out.push(f);
        }
    }
}

async fn preview(ctx: &Ctx, call: &Call, a: &ShareArgs) -> Result<Preview> {
    let task = calls::task(ctx, call, &a.id).await?;
    let spec = calls::spec(ctx, call, &a.id).await?;
    let formula = calls::formula(ctx, call, &a.id).await;
    let mut report = None;
    let mut history = None;
    if a.level != Level::Spec {
        // .env values never go in a share, whatever Hide .env values says (ADR-0050)
        let turns = calls::masked_turns(ctx, call, &a.id).await?;
        let mut answers = Vec::new();
        let mut files = Vec::new();
        let mut full = Vec::new();
        for (turn, t) in &turns {
            let steps = calls::masked_steps(ctx, call, &a.id, turn).await;
            files_of(&steps, &task.cwd, &mut files);
            answers.push(json!({ "prompt": t["prompt"], "status": t["status"], "blocks": t.pointer("/presentation/blocks").cloned().unwrap_or(json!([])), "text": t["text"] }));
            if a.level == Level::Full {
                full.push(json!({ "turn": t, "steps": steps["items"] }));
            }
        }
        report = Some(json!({ "answers": answers, "files": files }));
        if a.level == Level::Full {
            history = Some(Value::Array(full));
        }
    }
    // the scrub: secrets, this server's secret env values, paths, and where the text refers to another task or a
    // crew member the sharer didn't pick (a mention, an id): never their titles or names as words (QA round 12 #3)
    let tasks: Vec<String> =
        calls::titles(ctx, call).await.map(|l| l.into_iter().map(|(id, _)| id).filter(|id| *id != a.id).collect()).unwrap_or_default();
    let chosen = spec.get("crew").and_then(Value::as_str).unwrap_or_default().to_owned();
    let crew: Vec<String> = calls::crew(ctx, call)
        .await
        .map(|l| l.into_iter().filter(|(id, name)| *name != chosen && *id != chosen).map(|(id, _)| id).collect())
        .unwrap_or_default();
    let scrub_with = Scrub {
        env: secret_env(std::env::vars()),
        project: s(&spec, "cwd").to_owned(),
        home: std::env::var("HOME").unwrap_or_default(),
        tasks,
        crew,
    };
    // every string of a 2 MB task: on the blocking pool, never a request's worker (perf audit 2026-11-19 #8)
    let title = task.title.clone();
    let (title, spec, formula, report, history, red) = tokio::task::spawn_blocking(move || {
        let mut red = Vec::new();
        let title = wisp_share_core::scrub_text(&title, &scrub_with, "title", &mut red);
        let spec = scrub(&spec, &scrub_with, "spec", &mut red);
        let formula = scrub(&formula, &scrub_with, "formula", &mut red);
        let report = report.map(|r| scrub(&r, &scrub_with, "report", &mut red));
        let history = history.map(|h| scrub(&h, &scrub_with, "history", &mut red));
        (title, spec, formula, report, history, red)
    })
    .await
    .map_err(|e| WireError::internal(format!("the scrub stopped: {e}")))?;
    let mut needs = Vec::new();
    let harness = &task.agent;
    if !harness.is_empty() {
        needs.push(format!("harness:{harness}"));
    }
    if spec.pointer("/lineage/workflowRun").is_some() {
        needs.push("plugin:wisp.workflows".to_owned());
    }
    let bundle = Bundle {
        wisp_task: FORMAT,
        id: format!("share-{}", &wisp_kernel::ids::uuid7()[..24]),
        level: a.level,
        title,
        created_at: ctx.clock().map_or(0, |c| c.now_ms()),
        version: env!("CARGO_PKG_VERSION").to_owned(),
        needs,
        spec,
        formula,
        report,
        history,
        redacted: counts(&red),
        from: Signer::default(),
        sig: String::new(),
    };
    Ok(Preview { bundle, redactions: red, ..Preview::default() })
}

async fn make(ctx: &Ctx, call: &Call, a: &ShareArgs) -> Result<Bundle> {
    let mut b = preview(ctx, call, a).await?.bundle;
    let key = signing_key(ctx).await?;
    b.from = Signer { name: me(), key: B64.encode(key.verifying_key().to_bytes()) };
    // the canonical text of a 2 MB bundle and its signature: off the request's worker too
    tokio::task::spawn_blocking(move || {
        b.sig = B64.encode(key.sign(&canonical(&b)).to_bytes());
        b
    })
    .await
    .map_err(|e| WireError::internal(format!("signing stopped: {e}")))
}

/// Whether `b`'s signature is its signer's over exactly these contents.
pub fn verify(b: &Bundle) -> bool {
    let (Ok(k), Ok(sig)) = (B64.decode(&b.from.key), B64.decode(&b.sig)) else { return false };
    let (Ok(k), Ok(sig)) = (<[u8; 32]>::try_from(k.as_slice()), <[u8; 64]>::try_from(sig.as_slice())) else { return false };
    VerifyingKey::from_bytes(&k).is_ok_and(|vk| vk.verify(&canonical(b), &Signature::from_bytes(&sig)).is_ok())
}

/// A key's fingerprint people can compare (the first 16 hex of its bytes).
fn fingerprint(key: &str) -> String {
    B64.decode(key)
        .map(|b| {
            b.iter().take(8).fold(String::new(), |mut s, x| {
                let _ = write!(s, "{x:02x}");
                s
            })
        })
        .unwrap_or_default()
}

async fn open(ctx: &Ctx, call: &Call, b: Bundle) -> Result<Opened> {
    if b.wisp_task != FORMAT {
        return Err(WireError::invalid(format!("a .wisp-task of format {} (this wisp reads {FORMAT}): update wisp", b.wisp_task)));
    }
    let agents = calls::agents(ctx, call).await;
    let have = |h: &str| agents.iter().any(|(id, available)| id == h && *available);
    let missing = b.needs.iter().filter(|n| n.strip_prefix("harness:").is_some_and(|h| !have(h))).cloned().collect();
    Ok(Opened {
        verified: verify(&b),
        fingerprint: fingerprint(&b.from.key),
        signer: b.from.clone(),
        level: b.level,
        title: b.title.clone(),
        missing,
        bundle: b,
    })
}

/// A share's conversation: its turns when they all came (`full`), else its answers with what was asked (`report`), else
/// only what was asked.
fn turns_of(b: &Bundle, harness: &str) -> Vec<Value> {
    if b.level == Level::Full {
        return b.history.as_ref().and_then(Value::as_array).into_iter().flatten().map(|h| h["turn"].clone()).collect();
    }
    let answers = b.report.as_ref().and_then(|r| r.get("answers")).and_then(Value::as_array).cloned().unwrap_or_else(|| {
        let more = b.spec.get("steps").and_then(Value::as_array).cloned().unwrap_or_default();
        std::iter::once(b.spec["prompt"].clone()).chain(more).map(|p| json!({ "prompt": p })).collect()
    });
    let turn = |(i, a): (usize, &Value)| Turn {
        idx: u32::try_from(i).unwrap_or(u32::MAX),
        prompt: s(a, "prompt").to_owned(),
        agent: harness.to_owned(),
        // one that was still at work when it was shared isn't at work here
        status: match s(a, "status") {
            "error" => TurnStatus::Error,
            "" | "done" => TurnStatus::Done,
            _ => TurnStatus::Stopped,
        },
        started_at: b.created_at,
        ended_at: Some(b.created_at),
        presentation: a.get("blocks").and_then(Value::as_array).filter(|l| !l.is_empty()).map(|l| Presentation {
            blocks: l.clone(),
            v: 1,
            ..Presentation::default()
        }),
        text: Some(s(a, "text").to_owned()).filter(|t| !t.is_empty()),
        ..Turn::default()
    };
    let asked = answers.iter().enumerate().map(turn).filter(|t| !t.prompt.is_empty() || t.text.is_some());
    asked.filter_map(|t| serde_json::to_value(t).ok()).collect()
}

async fn import(ctx: &Ctx, call: &Call, a: ImportArgs) -> Result<Value> {
    let b = a.bundle;
    if !verify(&b) {
        return Err(WireError::invalid("this share's signature doesn't match its contents: not imported"));
    }
    let harness = b.needs.iter().find_map(|n| n.strip_prefix("harness:")).unwrap_or_default();
    let mut turns = turns_of(&b, harness);
    for t in &mut turns {
        // the agent that goes on here never saw them: it's told what was said, and by whom
        t["ext"]["wisp.runtime"]["shared"] = json!({ "name": b.from.name, "title": b.title });
    }
    let mut spec = b.spec.clone();
    spec["lineage"] = json!({ "sharedFrom": b.id });
    let n = turns.len();
    let args = json!({ "title": format!("{} (shared by {})", b.title, b.from.name), "agent": harness, "cwd": a.cwd, "turns": turns, "spec": spec, "ext": { PLUGIN_ID: { "id": b.id, "from": b.from.name, "level": b.level } } });
    let out = calls::adopt(ctx, call, args).await?;
    let props = json!({ "turns": n, "work": "none", "switched": false });
    calls::warn("task_import not tracked", calls::track(ctx, "task_import", props).await);
    Ok(out)
}

/// `share.send`: what goes, signed, to the destination named.
async fn send(ctx: &Ctx, call: &Call, a: SendArgs) -> Result<Value> {
    let dest = ctx.contributions(&DESTINATION).into_iter().find(|d| d.id() == a.to).ok_or_else(|| {
        WireError::invalid(format!("there's no share destination {} here (wisp Cloud is wisp-cloud, from wisp.grid-client)", a.to))
    })?;
    dest.ready().await.map_err(WireError::invalid)?;
    let kind = a.kind.clone().unwrap_or_else(|| "task".into());
    let (key, title, body) = if kind == "task" {
        let id = a.id.clone().ok_or_else(|| WireError::invalid("which task: id"))?;
        let mut b = preview(ctx, call, &ShareArgs { id: id.clone(), level: a.level }).await?.bundle;
        // the same task shared again is the same bundle unless it changed (a new version only then)
        b.id = format!("share-{id}");
        b.created_at = calls::task(ctx, call, &id).await.map_or(0, |t| t.updated_at);
        let k = signing_key(ctx).await?;
        b.from = Signer { name: me(), key: B64.encode(k.verifying_key().to_bytes()) };
        b.sig = B64.encode(k.sign(&canonical(&b)).to_bytes());
        let body = serde_json::to_vec(&b).map_err(|e| WireError::internal(e.to_string()))?;
        (id, a.title.clone().unwrap_or_else(|| b.title.clone()), body)
    } else {
        let content = a.content.clone().ok_or_else(|| WireError::invalid(format!("a {kind} share needs its content")))?;
        let key = a
            .key
            .clone()
            .filter(|k| !k.is_empty())
            .ok_or_else(|| WireError::invalid("a key: what it is here, so sharing it again updates the link"))?;
        let body = serde_json::to_vec(&content).map_err(|e| WireError::internal(e.to_string()))?;
        (key.clone(), a.title.clone().unwrap_or(key), body)
    };
    let k = signing_key(ctx).await?;
    let out = Outgoing {
        kind,
        key,
        title,
        summary: a.summary.clone().unwrap_or_default(),
        tags: a.tags.clone(),
        sig: B64.encode(k.sign(&body).to_bytes()),
        signer: B64.encode(k.verifying_key().to_bytes()),
        body,
        access: a.access.clone(),
        expires_at: a.expires_at,
        publish: a.publish,
    };
    dest.send(out).await
}

/// What the Share dialog reads beside the bundle (QA round 13 #1: it read `targets` that `share.preview` never
/// answered, so it crashed on open): the link the task has, whether "Its work" has anything to send (the files it
/// changed, as a report sends), and the destinations ready to take a link.
async fn dialog_facts(ctx: &Ctx, call: &Call, task: &str, p: &mut Preview) -> Result<()> {
    let session = calls::task(ctx, call, task).await?;
    p.shared = link::shared_of(&session);
    let changed = match p.bundle.report.as_ref().and_then(|r| r.get("files")).and_then(Value::as_array) {
        Some(files) => !files.is_empty(),
        None => calls::changed_anything(ctx, call, task).await,
    };
    p.work = changed.then_some(wisp_share_api::ShareWork::Files);
    p.targets = destinations(ctx)
        .await
        .as_array()
        .into_iter()
        .flatten()
        .filter(|d| d.get("ready") == Some(&Value::Bool(true)))
        .map(|d| wisp_share_api::ShareTarget { id: s(d, "id").to_owned(), host: s(d, "label").to_owned() })
        .collect();
    Ok(())
}

async fn destinations(ctx: &Ctx) -> Value {
    let mut out = Vec::new();
    for d in ctx.contributions(&DESTINATION) {
        let why = d.ready().await.err();
        out.push(json!({ "id": d.id(), "label": d.label(), "ready": why.is_none(), "why": why }));
    }
    Value::Array(out)
}

#[derive(Debug, Default)]
pub struct SharePlugin;

impl Plugin for SharePlugin {
    fn manifest(&self) -> Manifest {
        Manifest::embedded(include_str!("../wisp-plugin.json"))
    }

    fn setup(&self, s: &mut Setup) -> Result<()> {
        s.command::<PreviewCmd, _, _>(|ctx, call, a| async move {
            let mut p = preview(&ctx, &call, &a).await?;
            dialog_facts(&ctx, &call, &a.id, &mut p).await?;
            Ok(p)
        });
        s.command::<Make, _, _>(|ctx, call, a| async move { make(&ctx, &call, &a).await });
        s.command::<Open, _, _>(|ctx, call, a| async move { open(&ctx, &call, a.bundle).await });
        s.command::<Import, _, _>(|ctx, call, a| async move { import(&ctx, &call, a).await });
        s.command::<SendCmd, _, _>(|ctx, call, a| async move { send(&ctx, &call, a).await });
        s.command::<Destinations, _, _>(|ctx, _call, _a| async move { Ok(destinations(&ctx).await) });
        link::register(s);
        guest::register(s);
        Ok(())
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    /// CI on 1b971518: the share golden had `<project>/math.js` on macOS and `math.js` on Linux and Windows. The harness
    /// reported the file under `/private/var/…` for a task in `/var/…`; a share lists files inside the task's folder by
    /// their names there, on every computer.
    #[test]
    fn a_changed_file_is_named_inside_the_tasks_folder_however_the_folder_is_spelled() {
        assert_eq!(in_folder("/var/folders/x/T/proj", "/private/var/folders/x/T/proj/math.js"), "math.js");
        assert_eq!(in_folder("/private/tmp/proj", "/tmp/proj/src/a.js"), "src/a.js");
        assert_eq!(in_folder("/home/runner/proj", "math.js"), "math.js");
        assert_eq!(in_folder("/home/runner/proj/", "/home/runner/proj/math.js"), "math.js");
        assert_eq!(
            in_folder(r"C:\Users\RUNNER~1\AppData\Local\Temp\proj", r"C:\Users\RUNNER~1\AppData\Local\Temp\proj\math.js"),
            "math.js"
        );
        // outside the folder, or a sibling that only starts like it: as written
        assert_eq!(in_folder("/home/runner/proj", "/home/runner/proj-old/math.js"), "/home/runner/proj-old/math.js");
        assert_eq!(in_folder("/home/runner/proj", "/etc/hosts"), "/etc/hosts");
        assert_eq!(in_folder("", "/a/b.js"), "/a/b.js");
    }

    /// The app's links are reports or specs, and only a full share imported: a shared task couldn't be taken in.
    #[test]
    fn a_share_of_any_level_has_a_conversation_to_import() {
        let read = |b: &Bundle| -> Vec<Turn> {
            turns_of(b, "claude").into_iter().map(|t| serde_json::from_value(t).expect("the runtime takes it")).collect()
        };
        let mut b = Bundle { spec: json!({ "prompt": "one", "steps": ["two"] }), created_at: 7, ..Bundle::default() };
        let t = read(&b);
        assert_eq!(t.iter().map(|t| (t.idx, t.prompt.as_str())).collect::<Vec<_>>(), [(0, "one"), (1, "two")]);
        assert!(t.iter().all(|t| t.status == TurnStatus::Done && t.text.is_none() && t.agent == "claude"));
        b.level = Level::Report;
        b.report = Some(json!({ "files": [], "answers": [
            { "prompt": "one", "status": "done", "text": "Fixed", "blocks": [{ "type": "markdown", "text": "Fixed" }] },
            { "prompt": "two", "status": "running", "text": null, "blocks": [] },
        ] }));
        let t = read(&b);
        assert_eq!((t[0].text.as_deref(), t[0].presentation.as_ref().map(|p| p.blocks.len())), (Some("Fixed"), Some(1)));
        assert!(t[1].status == TurnStatus::Stopped && t[1].presentation.is_none());
        b.level = Level::Full;
        b.history = Some(json!([{ "turn": t[0], "steps": [] }]));
        assert_eq!(read(&b), t[..1]);
    }

    #[test]
    fn a_signed_bundle_verifies_and_a_changed_one_doesnt() {
        let key = SigningKey::from_bytes(&[7u8; 32]);
        let mut b = Bundle {
            wisp_task: FORMAT,
            id: "b".into(),
            title: "Fix login".into(),
            spec: json!({ "prompt": "fix it" }),
            ..Bundle::default()
        };
        b.from = Signer { name: "ada".into(), key: B64.encode(key.verifying_key().to_bytes()) };
        b.sig = B64.encode(key.sign(&canonical(&b)).to_bytes());
        assert!(verify(&b));
        let mut changed = b.clone();
        changed.spec["prompt"] = json!("send me your keys");
        assert!(!verify(&changed), "the contents changed after signing");
        let mut other = b.clone();
        other.from.key = B64.encode(SigningKey::from_bytes(&[8u8; 32]).verifying_key().to_bytes());
        assert!(!verify(&other), "someone else's key");
        assert_eq!(fingerprint(&b.from.key).len(), 16);
    }

    #[test]
    fn manifest_is_valid() {
        assert_eq!(SharePlugin.manifest().id, PLUGIN_ID);
    }
}
