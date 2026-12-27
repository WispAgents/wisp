//! wisp-channels: the hub every way of reaching wisp from outside goes through (plan §6.11.3). It reads
//! the `channel` and `notification` resources (ADR-0028), gives each transport (`channels.transport@1`:
//! wisp.ntfy, wisp.telegram, …) its config and starts the ones that are on (all off by default), and
//! sends what the notifications ask for: `finished`, `failed` and `asks` to a channel or a webhook.
//! Transports own their wire; every IO they do goes through the hub's handles (`hub.rs`).

mod hub;
mod kept;
mod kinds;
mod report;
mod routed;
mod rows;
mod setup;
mod tested;
mod ws;

use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};

use serde_json::{Value, json};
use wisp_channels_api::views::{Action, ActionKind, Msg, SessionView};
use wisp_channels_api::{
    Act, Extra, HttpOut, Inbound, InboundOpts, Line, Notify, PhoneView, Refresh, Rotate, Routed, SendNotice, Sent, SetupChannel,
    TRANSPORTS, Test, Transport, Update, View,
};
use wisp_kernel::{CancellationToken, Ctx, Manifest, Plugin, Result, Setup, WireError};
use wisp_runtime_api::events::{SessionDeleted, TaskAsked, TurnEnded, TurnFinished};
use wisp_runtime_api::model::TurnStatus;

use crate::hub::{Hub, State};
use crate::kinds::{Channels, Kinds, Notifications, OnChange};

#[derive(Debug, Default)]
pub struct ChannelsPlugin;

/// A transport that's on, and what stops it.
type Running = (Arc<dyn Transport>, CancellationToken);

/// The hub's live parts: the running transports by name, what's declared.
#[derive(Default)]
struct Live {
    st: Arc<State>,
    running: Mutex<HashMap<String, Running>>,
    /// what each running transport was started with (a hash of its declared config): one whose channel didn't change
    /// isn't restarted by another channel's setup
    started: Mutex<HashMap<String, u64>>,
    /// how many times each transport was started, so a setup can tell whether its apply started it again
    starts: Mutex<HashMap<String, u64>>,
    channels: Channels,
    notes: Notifications,
    kinds: OnceLock<Arc<Kinds>>,
    /// asks a channel already said it waits on
    said: report::Said,
    /// one `channels.setup` at a time (setup.rs)
    setup_turn: tokio::sync::Mutex<()>,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A channel's config as its transport reads it: the declared fields, its token read from secrets, and
/// its `routing` object's own settings (ntfy's `server` and `topic`; Slack's tokens as `${secret:}`, read too).
async fn config_of(ctx: &Ctx, c: &kinds::ChannelSpec) -> Value {
    let mut cfg = json!({ "enabled": c.enabled == Some(true), "allow": c.allow, "cap": c.cap });
    if !c.token.is_empty() {
        cfg["token"] = json!(kinds::reveal(ctx, &c.token).await);
    }
    if let Some(Value::Object(r)) = &c.routing {
        for (k, v) in r {
            cfg[k] = match v.as_str() {
                Some(s) if s.contains("${secret:") => json!(kinds::reveal_or_empty(ctx, s).await),
                _ => v.clone(),
            };
        }
    }
    bot_token(&c.transport, &mut cfg);
    cfg
}

/// Slack's bot token is its `botToken`: a formula's `token` (the schema's "its bot token or key") is it when `routing`
/// names none. A team's Slack channel declared with `token:` stayed "incomplete, missing botToken" (found on a hub).
fn bot_token(transport: &str, cfg: &mut Value) {
    if transport == "slack"
        && cfg.get("botToken").and_then(Value::as_str).is_none_or(str::is_empty)
        && let Some(t) = cfg.get("token").and_then(Value::as_str).filter(|t| !t.is_empty())
    {
        cfg["botToken"] = json!(t);
    }
}

/// A declared config's fingerprint, kept in memory only (it holds the revealed token).
fn print_of(cfg: &Value) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    cfg.to_string().hash(&mut h);
    h.finish()
}

/// Which transports an act starts again even when their channel didn't change.
#[derive(Clone, Copy)]
enum Again<'a> {
    /// only the changed ones (an apply)
    Changed,
    /// every one (Refresh, the first act)
    All,
    /// the changed ones and this one (its setup saved again: the person may have fixed its token at the service)
    And(&'a str),
}

/// Re-reads the declared channels: starts the ones that are on and changed (and those `again` names), and stops the
/// rest. A transport whose channel didn't change keeps running, or stays stopped with its error (a refused token is
/// never asked again because another channel was set up: audit E).
async fn act(ctx: &Ctx, live: &Arc<Live>, again: Again<'_>) {
    let Some(k) = live.kinds.get() else { return };
    // before the start read what was kept, an act would start a transport over it
    if !live.st.loaded.load(std::sync::atomic::Ordering::Acquire) {
        return;
    }
    let read = kinds::read(k, &live.channels, &live.notes).await;
    // what ran before: each one kept goes back, the rest are stopped
    let mut was: HashMap<String, Running> = std::mem::take(&mut *lock(&live.running));
    let declared = lock(&live.channels).clone();
    let hub: Arc<dyn wisp_channels_api::ChannelHub> = Arc::new(Hub { ctx: ctx.clone(), st: live.st.clone() });
    for def in ctx.contributions(&TRANSPORTS) {
        let Some((_, c)) = declared.iter().find(|(_, c)| c.transport == def.name()) else {
            // its channel was removed (now, or while wisp was off): what it kept goes too, its secrets with it
            if read.as_ref().is_some_and(|named| !named.iter().any(|t| t == def.name())) {
                kept::drop_kept(ctx, &live.st, def.name(), def.secrets());
            }
            continue;
        };
        let cfg = config_of(ctx, c).await;
        let print = print_of(&cfg);
        {
            let keys: Vec<String> = cfg.as_object().map(|o| o.keys().cloned().collect()).unwrap_or_default();
            let before = lock(&live.st.declared).insert(def.name().to_owned(), keys).unwrap_or_default();
            lock(&live.st.secret_paths).insert(def.name().to_owned(), def.secrets().iter().map(|p| (*p).to_owned()).collect());
            let mut all = lock(&live.st.cfg);
            // the first act after a restart: what the transport kept before it, under the same token
            let kept = all.remove(def.name()).or_else(|| kept::restore(&live.st, def.name(), &cfg)).unwrap_or_default();
            all.insert(def.name().to_owned(), kinds::keep_over(kept, cfg, &before));
        }
        kept::put_kept(ctx, &live.st, def.name());
        if c.enabled != Some(true) {
            continue;
        }
        let forced = match again {
            Again::Changed => false,
            Again::All => true,
            Again::And(t) => t == def.name(),
        };
        let same = !forced && lock(&live.started).get(def.name()) == Some(&print);
        if let Some(r) = was.remove(def.name()) {
            if same {
                lock(&live.running).insert(def.name().to_owned(), r);
                continue;
            }
            // the old one stops before the new one starts (two Telegram polls would answer each other's 409)
            r.1.cancel();
        }
        let t = def.create(hub.clone());
        let stop = ctx.scope().child_token();
        lock(&live.running).insert(def.name().to_owned(), (t.clone(), stop.clone()));
        lock(&live.started).insert(def.name().to_owned(), print);
        *lock(&live.starts).entry(def.name().to_owned()).or_default() += 1;
        ctx.spawn(async move { t.start(stop).await });
    }
    for (name, (_, stop)) in was {
        stop.cancel();
        lock(&live.started).remove(&name);
    }
    rows::poke(ctx, live);
}

/// The task's cwd is in one of `projects` (or there are none).
fn in_projects(projects: &[String], cwd: &str) -> bool {
    projects.is_empty() || projects.iter().any(|p| wisp_runtime_api::paths::is_within(cwd, p))
}

/// The events a notification's `on:` may name; anything else there is a trigger's name.
const EVENTS: [&str; 5] = ["finished", "failed", "asks", "limit", "drain"];

/// The notifications `event` about a task is for, each with whether it named the trigger that started the task (then it
/// says the run's answer). A trigger's name counts only when its run ends: finished or failed.
fn due_for(notes: Vec<kinds::NotificationSpec>, event: &str, trigger: Option<&str>) -> Vec<(kinds::NotificationSpec, bool)> {
    let trigger = trigger.filter(|_| matches!(event, "finished" | "failed"));
    notes
        .into_iter()
        .filter_map(|n| {
            let by_name = trigger.is_some_and(|t| n.on.iter().any(|e| e == t));
            (by_name || n.on.iter().any(|e| e == event)).then_some((n, by_name))
        })
        .collect()
}

/// Where else an event is said.
#[derive(Clone, Copy, Default)]
struct Said {
    /// it goes to the channels the task came from (report.rs), so a notification to one of them is already said
    fanned: bool,
    /// no news by itself (`TurnEnded::untold`): only a notification that names its trigger hears of it
    untold: bool,
}

/// Sends `event` about a task to every notification that asks for it.
async fn notify(ctx: &Ctx, live: &Arc<Live>, event: &str, session: &str, text: &str, actions: Vec<Action>, said: Said) {
    let notes: Vec<kinds::NotificationSpec> = lock(&live.notes).iter().map(|(_, n)| n.clone()).collect();
    // `on:` names an event, or a trigger: that trigger's run finished or failed (a standup digest to Slack)
    let ends = matches!(event, "finished" | "failed");
    if !notes.iter().any(|n| n.on.iter().any(|e| e == event || (ends && !EVENTS.contains(&e.as_str())))) {
        return;
    }
    let Ok(task) = hub::typed::<wisp_runtime_api::commands::Get>(ctx, hub::get(session)).await else { return };
    let trigger = task.pointer("/ext/wisp.automations/trigger").and_then(Value::as_str);
    let mut due = due_for(notes, event, trigger);
    if said.untold {
        due.retain(|(_, by_name)| *by_name);
    }
    if due.is_empty() {
        return;
    }
    let view = hub::session_view(&task);
    let cwd = view.cwd.clone().unwrap_or_default();
    let title = match event {
        // its agent checks back later: not done, so no ✓
        "finished" if wisp_channels_core::report::checks_back(&task) => format!("⏰ {}", view.title),
        "finished" => format!("✓ {}", view.title),
        "failed" => format!("✗ {}", view.title),
        _ => format!("? {}", view.title),
    };
    // a question's options are signed answer buttons, named by its ask, as the channel's own report makes them (v1
    // `message`; audit G GS2). One only wisp can answer (an approval, a clash, a connector's keys) gets none.
    // a setup card (ADR-0113) or a guard question (ADR-0115 §4): where a tap can't be the linked person's it goes without
    // its buttons (audit H HS8, audit I IS1)
    let setup = event == "asks" && task.pointer("/ext/wisp.runtime/ask").is_some_and(wisp_channels_core::answered_in_person);
    let actions = match (event, task.pointer("/ext/wisp.runtime/ask")) {
        ("asks", Some(a)) if actions.is_empty() => serde_json::from_value::<wisp_channels_api::AskView>(a.clone())
            .ok()
            .filter(|a| !a.needs_wisp())
            .map(|a| wisp_channels_core::report::answer_buttons(&a))
            .unwrap_or_default(),
        _ => actions,
    };
    let msg = Msg { title, text: text.to_owned(), actions };
    let mut report: Option<Msg> = None;
    for (n, by_name) in due.into_iter().filter(|(n, _)| in_projects(&n.projects, &cwd)) {
        let msg = if by_name {
            if report.is_none() {
                report = report::report_of(ctx, session).await;
            }
            report.as_ref().unwrap_or(&msg)
        } else {
            &msg
        };
        if let Err(e) = deliver(ctx, live, &n.to, event, msg, &view, said.fanned, setup).await {
            tracing::warn!(to = %n.to, "notification not sent: {}", e.message);
        }
    }
}

/// `channels.send`: a notice to every running transport; about a task, with its view, so a button is signed for it.
async fn send_notice(ctx: &Ctx, live: &Arc<Live>, a: &wisp_channels_api::SendArgs) -> Sent {
    let view = match &a.session_id {
        Some(id) => hub::typed::<wisp_runtime_api::commands::Get>(ctx, hub::get(id)).await.ok().map(|t| hub::session_view(&t)),
        None => None,
    };
    let mut sent = 0;
    for t in running(live) {
        if t.publish(&a.msg, view.as_ref()).await.is_ok() {
            sent += 1;
        }
    }
    Sent { sent }
}

/// To a webhook (`https://…`: the event as JSON) or a declared channel's transport.
#[allow(clippy::too_many_arguments)] // the notification, the message and the task it's about, how it was fanned
async fn deliver(ctx: &Ctx, live: &Arc<Live>, to: &str, event: &str, msg: &Msg, s: &SessionView, fanned: bool, setup: bool) -> Result<()> {
    if to.starts_with("http://") || to.starts_with("https://") {
        let body = json!({ "event": event, "session": { "id": s.id, "title": s.title, "state": s.state, "cwd": s.cwd }, "title": msg.title, "text": msg.text });
        let net = wisp_kernel::services::net(ctx)?;
        let r = net
            .fetch(wisp_kernel::services::NetRequest {
                method: "POST".into(),
                url: to.to_owned(),
                headers: vec![("content-type".into(), "application/json".into())],
                body: body.to_string().into_bytes(),
                timeout_ms: 10_000,
            })
            .await?;
        return if (200..300).contains(&r.status) { Ok(()) } else { Err(WireError::unavailable(format!("{to} answered {}", r.status))) };
    }
    let transport = lock(&live.channels)
        .iter()
        .find(|(n, _)| n == to)
        .map(|(_, c)| c.transport.clone())
        .ok_or_else(|| WireError::invalid(format!("no channel named {to}")))?;
    let t = lock(&live.running)
        .get(&transport)
        .map(|(t, _)| t.clone())
        .ok_or_else(|| WireError::unavailable(format!("the channel {to} is off")))?;
    if fanned && report::covered(live, t.as_ref(), s) {
        return Ok(()); // the task came from there: its report already goes there (report.rs)
    }
    t.publish(&wisp_channels_core::for_channel(msg, &transport, setup), Some(s)).await
}

fn running(live: &Live) -> Vec<Arc<dyn Transport>> {
    lock(&live.running).values().map(|(t, _)| t.clone()).collect()
}

fn transport(live: &Live, name: &str) -> Result<Arc<dyn Transport>> {
    lock(&live.running).get(name).map(|(t, _)| t.clone()).ok_or_else(|| WireError::not_found(format!("the {name} channel isn't on")))
}

fn events(s: &mut Setup, live: &Arc<Live>) {
    let l = live.clone();
    s.on::<TurnEnded, _, _>(move |ctx, e| {
        let (live, e, c) = (l.clone(), e.clone(), ctx.clone());
        let event = match e.status {
            TurnStatus::Done => Some("finished"),
            TurnStatus::Error => Some("failed"),
            _ => None,
        };
        if let Some(event) = event {
            // a subagent's or wisp's own turn (compact) isn't news in the chat a task came from
            let fanned = !e.inner;
            if fanned {
                report::finished(&ctx, &l, e.session_id.as_str(), e.error_text.clone().unwrap_or_default());
            }
            ctx.spawn(async move {
                let why = e.error_text.clone().unwrap_or_else(|| "It's done.".into());
                let acts =
                    vec![Action { label: "Done".into(), kind: ActionKind::Done, reference: e.turn_id.as_str().to_owned(), index: 0 }];
                notify(&c, &live, event, e.session_id.as_str(), &why, acts, Said { fanned, untold: e.untold }).await;
            });
        }
        async {}
    });
    // a task the grid routed here: how it went goes back to that chat (routed.rs)
    let l = live.clone();
    s.on::<TurnFinished, _, _>(move |ctx, e| {
        let thread = hub::routed_thread(&l.st, e.session_id.as_str());
        if let Some(thread) = thread {
            let mark = match e.status {
                TurnStatus::Done => "✓",
                TurnStatus::Error => "✗",
                _ => "■",
            };
            let (title, text, c) = (format!("{mark} {}", e.summary.title), e.summary.preview.clone(), ctx.clone());
            ctx.spawn(async move { routed::report(&c, &thread, &title, &text).await });
        }
        async {}
    });
    let l = live.clone();
    // `task.asked` (runtime more/ask.rs): the one fact every ask raises
    s.on::<TaskAsked, _, _>(move |ctx, e| {
        let (live, e, c) = (l.clone(), e.0.clone(), ctx.clone());
        report::asked(&ctx, &l, e.session_id.as_str());
        ctx.spawn(async move {
            notify(&c, &live, "asks", e.session_id.as_str(), &e.text, Vec::new(), Said { fanned: true, untold: false }).await;
        });
        async {}
    });
    // a deleted task's origin goes with it (`chan_task`)
    let l = live.clone();
    s.on::<SessionDeleted, _, _>(move |_ctx, e| {
        if l.st.forget(e.id.as_str()) {
            kept::drop_task(&l.st, e.id.as_str());
        }
        async {}
    });
}

fn commands(s: &mut Setup, live: &Arc<Live>) {
    let l = live.clone();
    s.command::<View, _, _>(move |_ctx, _call, _a| {
        let live = l.clone();
        async move {
            let st = lock(&live.st.status).clone();
            let list: Vec<Value> = lock(&live.channels).iter().map(|(n, c)| json!({ "name": n, "transport": c.transport, "enabled": c.enabled == Some(true), "running": lock(&live.running).contains_key(&c.transport), "status": st.get(&c.transport) })).collect();
            Ok(json!({ "channels": list }))
        }
    });
    let l = live.clone();
    s.command::<SendNotice, _, _>(move |ctx, _call, a| {
        let live = l.clone();
        async move { Ok(send_notice(&ctx, &live, &a).await) }
    });
    let l = live.clone();
    s.command::<Test, _, _>(move |ctx, _call, a| {
        let live = l.clone();
        async move { tested::test(&ctx, &live, &a).await }
    });
    let l = live.clone();
    s.command::<PhoneView, _, _>(move |ctx, _call, _a| {
        let live = l.clone();
        async move { Ok(setup::phone_status(&ctx, &live).await) }
    });
    let l = live.clone();
    s.command::<SetupChannel, _, _>(move |ctx, call, a| {
        let live = l.clone();
        async move { setup::setup(&ctx, &call, &live, a).await }
    });
    let l = live.clone();
    s.command::<Notify, _, _>(move |ctx, _call, a| {
        let live = l.clone();
        async move {
            let text = a.summary.as_ref().and_then(|s| s.preview.clone()).unwrap_or_default();
            notify(&ctx, &live, "finished", &a.session_id, &text, Vec::new(), Said::default()).await;
            Ok(wisp_channels_api::Empty {})
        }
    });
    s.command::<Act, _, _>(
        |ctx, _call, a| async move { Ok(Line { line: wisp_channels_api::Phone::act(&hub::KPhone(ctx), &a).await?.words }) },
    );
    let l = live.clone();
    s.command::<Refresh, _, _>(move |ctx, _call, _a| {
        let live = l.clone();
        async move {
            act(&ctx, &live, Again::All).await;
            Ok(wisp_channels_api::Empty {})
        }
    });
    more_commands(s, live);
}

fn more_commands(s: &mut Setup, live: &Arc<Live>) {
    let l = live.clone();
    s.command::<Inbound, _, _>(move |ctx, _call, a| {
        let live = l.clone();
        async move {
            use base64::Engine as _;
            let raw = base64::engine::general_purpose::STANDARD.decode(&a.body).map_err(|e| WireError::invalid(e.to_string()))?;
            let r = transport(&live, &a.channel)?.inbound(&raw, &a.headers, InboundOpts { at_ms: a.at, verified: a.verified }).await;
            if let Some(after) = r.after {
                ctx.spawn(after);
            }
            Ok(HttpOut { status: r.status, body: r.body })
        }
    });
    let l = live.clone();
    s.command::<Rotate, _, _>(move |_ctx, _call, a| {
        let live = l.clone();
        async move {
            let r = transport(&live, &a.channel)?.rotate().await;
            Ok(HttpOut { status: r.status, body: r.body })
        }
    });
    let l = live.clone();
    s.command::<Extra, _, _>(move |ctx, _call, a| {
        let live = l.clone();
        async move {
            // off, it still answers what needs no connection (Slack's manifest, the first step of setting it up)
            let t = match transport(&live, &a.channel) {
                Ok(t) => t,
                Err(e) => {
                    let def = ctx.contributions(&TRANSPORTS).into_iter().find(|d| d.name() == a.channel).ok_or(e)?;
                    def.create(Arc::new(Hub { ctx: ctx.clone(), st: live.st.clone() }))
                }
            };
            t.extra(&a.what).await
        }
    });
    let l = live.clone();
    s.command::<Update, _, _>(move |_ctx, _call, a| {
        let live = l.clone();
        async move {
            let name = a.get("channel").and_then(Value::as_str).unwrap_or_default().to_owned();
            transport(&live, &name)?.update(&a).await?;
            Ok(json!({ "ok": true }))
        }
    });
    let l = live.clone();
    s.command::<Routed, _, _>(move |ctx, _call, a| {
        let live = l.clone();
        async move {
            let hub: Arc<dyn wisp_channels_api::ChannelHub> = Arc::new(Hub { ctx: ctx.clone(), st: live.st.clone() });
            routed::handle(&ctx, hub, &a).await
        }
    });
}

impl Plugin for ChannelsPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::embedded(include_str!("../wisp-plugin.json"))
    }

    fn setup(&self, s: &mut Setup) -> Result<()> {
        let live = Arc::new(Live::default());
        let (l, ctx) = (live.clone(), s.ctx());
        let after: OnChange = Arc::new(move || {
            let (l, ctx) = (l.clone(), ctx.clone());
            Box::pin(async move { act(&ctx, &l, Again::Changed).await })
        });
        let k = kinds::register(s, &after);
        let _ = live.kinds.set(k);
        let (weak, ctx) = (Arc::downgrade(&live), s.ctx());
        let _ = live.st.poke.set(Box::new(move || {
            if let Some(l) = weak.upgrade() {
                rows::poke(&ctx, &l);
            }
        }));
        events(s, &live);
        commands(s, &live);
        let l = live;
        s.on_start(move |ctx| async move {
            let secrets = wisp_kernel::services::secrets(&ctx)?;
            let key = if let Ok(Some(k)) = secrets.get("channels/sign").await {
                k
            } else {
                let k =
                    wisp_channels_core::sign::sha256_hex(format!("{}{}", wisp_kernel::ids::uuid7(), wisp_kernel::ids::uuid7()).as_bytes());
                let _ = secrets.set("channels/sign", &k).await;
                k
            };
            *lock(&l.st.key) = key;
            // what the hub kept before a restart: each channel task's origin, each transport's own state
            if let Ok(store) = ctx.service::<wisp_store::Store>() {
                let paths: Vec<(String, Vec<String>)> = ctx
                    .contributions(&TRANSPORTS)
                    .iter()
                    .map(|d| (d.name().to_owned(), d.secrets().iter().map(|p| (*p).to_owned()).collect()))
                    .collect();
                match kept::read_into(&ctx, &l.st, store.as_ref().clone(), &paths).await {
                    Ok(ids) => {
                        let (c, st) = (ctx.clone(), l.st.clone());
                        ctx.spawn(async move { kept::prune_tasks(&c, &st, ids).await });
                    }
                    Err(e) => tracing::warn!("channels: what was kept couldn't be read, so this run keeps it in memory: {e}"),
                }
            } else {
                tracing::warn!("channels: no store, so what a channel keeps lasts until a restart");
            }
            l.st.loaded.store(true, std::sync::atomic::Ordering::Release);
            act(&ctx, &l, Again::All).await;
            Ok(())
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A team's `digest-to-slack: { on: [standup-digest] }` never fired: only `finished`, `failed` and `asks` were
    /// matched, though the schema names a trigger's name.
    #[test]
    fn a_notification_on_a_triggers_name_is_due_when_its_run_ends() {
        let n = |on: &[&str]| kinds::NotificationSpec {
            on: on.iter().map(|s| (*s).to_owned()).collect(),
            to: "slack".into(),
            ..Default::default()
        };
        let notes = || vec![n(&["standup-digest"]), n(&["finished"]), n(&["asks"])];
        let names = |d: Vec<(kinds::NotificationSpec, bool)>| d.into_iter().map(|(n, by)| (n.on[0].clone(), by)).collect::<Vec<_>>();
        assert_eq!(
            names(due_for(notes(), "finished", Some("standup-digest"))),
            [("standup-digest".to_owned(), true), ("finished".to_owned(), false)]
        );
        assert_eq!(names(due_for(notes(), "failed", Some("standup-digest"))), [("standup-digest".to_owned(), true)]);
        assert_eq!(names(due_for(notes(), "asks", Some("standup-digest"))), [("asks".to_owned(), false)], "only its run's end");
        assert_eq!(names(due_for(notes(), "finished", None)), [("finished".to_owned(), false)], "a task no trigger started");
    }

    #[test]
    fn manifest_is_valid() {
        let m = ChannelsPlugin.manifest();
        assert_eq!(m.id, "wisp.channels");
        assert!(m.validate().is_ok());
    }

    #[test]
    fn a_follow_up_keeps_the_tasks_mode_unless_one_is_asked_and_that_one_is_held_to_the_chats_cap() {
        use wisp_channels_api::views::Mode::{Auto, Edits, Plan};
        assert_eq!(hub::follow_up_mode(None, Some(Edits)), None, "the cap alone never raises a Plan task");
        assert_eq!(hub::follow_up_mode(None, Some(Auto)), None, "nor does a private Telegram chat's");
        assert_eq!(hub::follow_up_mode(Some(Auto), Some(Edits)), Some(Edits));
        assert_eq!(hub::follow_up_mode(Some(Plan), Some(Edits)), Some(Plan));
        assert_eq!(hub::follow_up_mode(Some(Auto), None), Some(Auto));
    }

    #[test]
    fn every_channel_task_is_capped_at_edits_or_its_chats_lower_cap() {
        use wisp_channels_api::views::Mode::{Auto, Edits, Plan};
        assert_eq!(hub::channel_cap(None), Edits, "no cap named: Edits");
        assert_eq!(hub::channel_cap(Some(Auto)), Edits, "a private chat's Full auto still starts capped (F-chan-10)");
        assert_eq!(hub::channel_cap(Some(Plan)), Plan, "a lower cap stays");
    }

    #[test]
    fn a_notification_for_projects_only_covers_them() {
        assert!(in_projects(&[], "/any"));
        assert!(in_projects(&["/w/api/".into()], "/w/api/src"));
        assert!(!in_projects(&["/w/api".into()], "/w/apix"));
    }

    /// A Slack channel declared with `token:` (as the schema says: its bot token) is its `botToken`; one `routing` names
    /// wins; another transport's token stays its own.
    #[test]
    fn a_slack_channels_token_is_its_bot_token() {
        let mut c = serde_json::json!({ "token": "xoxb-1", "signingSecret": "s" });
        bot_token("slack", &mut c);
        assert_eq!(c["botToken"], "xoxb-1");
        let mut named = serde_json::json!({ "token": "xoxb-1", "botToken": "xoxb-2" });
        bot_token("slack", &mut named);
        assert_eq!(named["botToken"], "xoxb-2");
        let mut tg = serde_json::json!({ "token": "123:abc" });
        bot_token("telegram", &mut tg);
        assert!(tg.get("botToken").is_none());
    }
}
