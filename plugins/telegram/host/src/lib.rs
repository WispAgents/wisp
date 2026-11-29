//! wisp-telegram: the Telegram transport for wisp.channels (v1 `channels/telegram.js`, its classic path): a bot
//! message with signed buttons; reply to it to answer in your own words or follow up. Linked to one chat with a
//! one-time code (`linkCode`, shown in wisp's settings). With `allowStart`, `/new [@project] <task>` starts a task
//! and `/projects` lists where one can run. It long-polls `getUpdates`; the offset outlives restarts, so a
//! `/new` never starts twice. Every request goes through the hub's `Net`; the wire's decisions are
//! `wisp-telegram-core`'s.
//!
//! With `options` on, plain text reads as the launcher's grammar (`conv.rs`, through wisp.channels' flow). On a
//! cloud wisp the bot's webhook points at the grid's inbox, which wakes the box and delivers (`hook.rs`).

use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use serde_json::{Value, json};
use wisp_channels_api::policy::{Gate, GateArgs, RateHit, RateLimit, STALE_S, gate};
use wisp_channels_api::scrub::scrub_out;
use wisp_channels_api::transport::{Headers, InboundOpts, InboundResult};
use wisp_channels_api::views::{ActArgs, ActKind, ActionKind, Mode, Msg, SessionView, Signed};
use wisp_channels_api::{ChannelHub, HttpRequest, Status, TRANSPORTS, Transport, TransportDef, TransportKind};
use wisp_kernel::{CancellationToken, Manifest, Plugin, Result, Setup, WireError};
use wisp_telegram_core::{self as core, Message, Update, encode_tap, forwarded, links_it, parse_tap, publish_text, read_back, truncate};

mod conv;
mod hook;

const MAX_TG_IDS: usize = 20;
const LONG_POLL_S: u64 = 25;

#[derive(Debug, Default)]
pub struct TelegramPlugin;

/// The transport on `hub`, as wisp.channels makes it (tests drive it on the api's test hub).
pub fn transport(hub: Arc<dyn ChannelHub>) -> Arc<dyn Transport> {
    Def.create(hub)
}

struct Def;
impl TransportDef for Def {
    fn name(&self) -> &'static str {
        "telegram"
    }
    fn create(&self, hub: Arc<dyn ChannelHub>) -> Arc<dyn Transport> {
        Arc::new(Telegram {
            hub,
            limit: Mutex::new(RateLimit::default()),
            strangers: Mutex::new(RateLimit::new(3, 60_000)),
            hook_turn: Mutex::new(()),
        })
    }
    fn secrets(&self) -> &'static [&'static str] {
        // the webhook's secret is kept across a restart (the hub's `chan_kept`) in secrets.json, not the store
        &["token", "hook.secret", "linkCode"]
    }
}

struct Telegram {
    hub: Arc<dyn ChannelHub>,
    limit: Mutex<RateLimit>,
    /// codes offered before a chat is linked, by sender: three a minute (as Slack's and Discord's `link`)
    strangers: Mutex<RateLimit>,
    /// held updates' `seen` list, read and written by one delivery at a time (hook.rs)
    hook_turn: Mutex<()>,
}

fn s<'a>(v: &'a Value, k: &str) -> &'a str {
    v.get(k).and_then(Value::as_str).unwrap_or_default()
}

/// Where a refused token is fixed (Slack's and Discord's errors say theirs).
const FIX: &str = "Check the token in wisp → Settings → Phone → Telegram.";

/// Whether `from` is the person who linked this chat (ADR-0113): the id kept at linking, or, linked before that was kept,
/// the chat itself when it's a private one (a private chat's id is its person's).
fn linked_person(cfg: &Value, chat: &str, from: Option<&str>) -> bool {
    let Some(from) = from.filter(|f| !f.is_empty()) else { return false };
    let user = id_text(&cfg["userId"]);
    if user.is_empty() { from == chat } else { from == user }
}

/// A task running in Full auto (or one that's gone): its reply buttons are words instead.
fn full_auto(sv: Option<&SessionView>) -> bool {
    sv.is_none_or(|sv| sv.mode == Some(Mode::Auto))
}

/// A chat id as Telegram sends it (a number) or wisp keeps it (a string).
fn id_text(v: &Value) -> String {
    v.as_str().map_or_else(|| v.as_i64().map(|n| n.to_string()).unwrap_or_default(), str::to_owned)
}

impl Telegram {
    fn cfg(&self) -> Value {
        self.hub.cfg("telegram")
    }
    fn chat(&self) -> String {
        id_text(&self.cfg()["chatId"])
    }
    fn mark(&self, error: Option<String>) {
        self.hub.mark("telegram", Status { ok: Some(error.is_none()), error, at: Some(self.hub.now_ms()), ..Status::default() });
    }

    async fn api(&self, method: &str, body: Value, timeout_ms: u64) -> Result<Value> {
        let cfg = self.cfg();
        let base = std::env::var("WISP_TELEGRAM_API").unwrap_or_else(|_| "https://api.telegram.org".into());
        let url = format!("{}/bot{}/{method}", base.trim_end_matches('/'), s(&cfg, "token"));
        let r = self
            .hub
            .net()
            .fetch(HttpRequest::post_json(url, &body).timeout(timeout_ms))
            .await
            // the token is in the URL, and a net error names its URL: it never goes into what Settings shows
            .map_err(|e| {
                let (e, token) = (e.to_string(), s(&cfg, "token"));
                WireError::unavailable(format!("Telegram: {}", if token.is_empty() { e } else { e.replace(token, "…") }))
            })?;
        let j = r.json();
        // setup audit B12: a refused token says where to fix it, as Slack and Discord do (Telegram answers 401
        // Unauthorized, or 404 for a token that isn't one)
        if j.get("ok") != Some(&Value::Bool(true))
            && matches!(j.get("error_code").and_then(Value::as_u64).unwrap_or(u64::from(r.status)), 401 | 404)
        {
            return Err(WireError::conflict(format!(
                "Telegram: {}. {FIX}",
                j.get("description").and_then(Value::as_str).unwrap_or("Unauthorized")
            )));
        }
        if j.get("ok") != Some(&Value::Bool(true)) {
            return Err(WireError::unavailable(format!(
                "Telegram: {}",
                j.get("description").and_then(Value::as_str).map_or_else(|| r.status.to_string(), str::to_owned)
            )));
        }
        Ok(j.get("result").cloned().unwrap_or(Value::Null))
    }

    async fn say(&self, text: &str, reply_to: Option<i64>) -> Result<Value> {
        let mut body = json!({ "chat_id": self.chat(), "text": truncate(&scrub_out(text, true).text, core::CHUNK_MAX) });
        if let Some(m) = reply_to {
            body["reply_to_message_id"] = json!(m);
            body["allow_sending_without_reply"] = json!(true);
        }
        self.api("sendMessage", body, 15_000).await
    }

    /// A list as it is (only names you gave wisp): no scrubbing of its @names.
    async fn say_raw(&self, text: &str) -> Result<Value> {
        self.api("sendMessage", json!({ "chat_id": self.chat(), "text": truncate(text, core::CHUNK_MAX) }), 15_000).await
    }

    /// `options` on: the message reads as the launcher's grammar, through wisp.channels' flow.
    async fn with_options(&self, m: &Message, text: &str) -> Result<()> {
        let bot = s(&self.cfg(), "botName").to_owned();
        let phone = self.hub.phone();
        let ctx = phone.context().await?;
        let reply_to = m.reply_to();
        let session = reply_to.and_then(|r| self.session_of(r));
        let name = m.from.as_ref().and_then(|f| f.first_name.clone()).unwrap_or_default();
        let c = conv::TgConv { tg: self, phone, ctx, m, name, stale: reply_to.is_some() && session.is_none() };
        let said = conv::text_of(m, if text.starts_with('@') { &bot } else { "" });
        self.hub.converse(&c, &said, session.as_deref(), None).await.map(|_| ())
    }

    /// Replies to this Telegram message reach the task it's about.
    fn link(&self, session: &str, message_id: i64) {
        let mut r = self.hub.remote_of(session).unwrap_or_default();
        let mut ids: Vec<Value> = r.get("tg").and_then(Value::as_array).cloned().unwrap_or_default();
        ids.push(json!(message_id));
        let skip = ids.len().saturating_sub(MAX_TG_IDS);
        r.insert("tg".into(), Value::Array(ids.into_iter().skip(skip).collect()));
        self.hub.set_remote(session, r);
    }

    fn session_of(&self, message_id: i64) -> Option<String> {
        self.hub
            .find_remote(&move |r, _| {
                r.get("tg").and_then(Value::as_array).is_some_and(|a| a.iter().any(|x| x.as_i64() == Some(message_id)))
            })
            .into_iter()
            .next()
    }

    async fn on_update(&self, u: Update) {
        if let Some(q) = u.callback_query {
            return self.on_tap(q).await;
        }
        let Some(m) = u.message else { return };
        if let Err(e) = self.on_message(&m).await {
            self.hub.warn(&format!("telegram: {}", e.message));
        }
    }

    /// A button: signed by this wisp, on a message in the linked chat.
    async fn on_tap(&self, q: core::CallbackQuery) {
        let chat = self.chat();
        if chat.is_empty() || q.chat_id() != Some(chat.as_str()) {
            return;
        }
        let tap = q.data.as_deref().and_then(parse_tap);
        let session = tap.as_ref().and_then(|t| t.session.clone()).or_else(|| q.message_id().and_then(|m| self.session_of(m)));
        // the keyboard goes only once a tap did what it says: a refused one (another person's in a group, a setup card or
        // guard question tapped where it can't be the linked person's, an unknown or stale button) leaves it, so the
        // linked person can still tap (audit I, smaller notes: they could only type)
        let mut took = false;
        let result = match (tap, session) {
            (Some(t), Some(session)) => {
                // a ref that didn't fit in the button is read back from the task (its open ask, its newest turn), as
                // the button's data says: the signature is over it either way (audit H HS13)
                let reference = match t.reference.clone() {
                    Some(r) => Some(r),
                    None => self.hub.phone().session(&session).await.ok().flatten().and_then(|s| read_back(t.kind, &s)),
                };
                let signed = Signed {
                    s: session.clone(),
                    k: t.kind.code().into(),
                    r: reference.clone().unwrap_or_default(),
                    i: t.index,
                    sig: t.sig.clone(),
                };
                if !self.hub.verify(&signed) {
                    wisp_channels_api::OUT_OF_DATE.to_owned()
                } else if t.kind == ActionKind::Reply && full_auto(self.hub.phone().session(&session).await.ok().flatten().as_ref()) {
                    // a button can't say which mode: in Full auto a reply is for words, as on Slack and Discord (doc26a)
                    wisp_channels_api::IN_WORDS.to_owned()
                } else {
                    let a = ActArgs {
                        session_id: session,
                        kind: t.kind.into(),
                        reference,
                        index: Some(t.index),
                        text: None,
                        approvals: false,
                        person: linked_person(&self.cfg(), &chat, q.from.as_ref().and_then(|f| f.id.as_deref())),
                    };
                    match self.hub.act(&a).await {
                        Ok(acted) => {
                            took = acted.done;
                            acted.words
                        }
                        Err(e) => e.message,
                    }
                }
            }
            _ => "Unknown button.".to_owned(),
        };
        let _ = self
            .api(
                "answerCallbackQuery",
                json!({ "callback_query_id": q.id, "text": truncate(&scrub_out(&result, false).text, core::text::TAP_ANSWER_MAX) }),
                15_000,
            )
            .await;
        if took && let Some(mid) = q.message_id() {
            let _ = self
                .api(
                    "editMessageReplyMarkup",
                    json!({ "chat_id": chat, "message_id": mid, "reply_markup": { "inline_keyboard": [] } }),
                    15_000,
                )
                .await;
        }
    }

    async fn on_message(&self, m: &Message) -> Result<()> {
        let Some(text) = m.text.as_deref() else { return Ok(()) };
        let cfg = self.cfg();
        let chat = self.chat();
        if chat.is_empty() {
            // linking: only the chat that sends the code shown in wisp's settings gets attached
            let code = s(&cfg, "linkCode");
            let Some(offered) = links_it(text).filter(|_| !code.is_empty()) else { return Ok(()) };
            // the person who sent the code, by their own id: in a group, only they answer what needs them
            let by = m.from.as_ref().and_then(|f| f.id.clone()).unwrap_or_default();
            // three tries a minute from one sender, past that silence (the right code too)
            let key = if by.is_empty() { m.chat.id.clone() } else { by.clone() };
            if !matches!(self.strangers.lock().unwrap_or_else(PoisonError::into_inner).hit(&key, self.hub.now_ms()), RateHit::Ok) {
                return Ok(());
            }
            if !wisp_telegram_core::secret_ok(Some(offered), code) {
                // counted for everyone: five wrong and the code changes (Settings shows the new one)
                wisp_channels_api::link::miss(self.hub.as_ref(), "telegram");
                return Ok(());
            }
            self.hub.set_cfg(
                "telegram",
                json!({ "chatId": m.chat.id, "chatName": core::chat_name(&m.chat), "userId": by, "linkCode": "", "linkGuess": Value::Null }),
            );
            self.mark(None);
            self.say("✓ Linked to wisp. Questions and finished tasks will show up here.", None).await?;
            return Ok(());
        }
        if m.chat.id != chat {
            return Ok(());
        }
        let (senders, key) = (vec![chat.clone()], m.rate_key());
        let g = {
            let mut limit = self.limit.lock().unwrap_or_else(PoisonError::into_inner);
            gate(GateArgs {
                sender: Some(&m.chat.id),
                senders: &senders,
                limit: Some(&mut limit),
                rate_key: Some(&key),
                now_ms: self.hub.now_ms(),
                ..GateArgs::default()
            })
        };
        if let Gate::Refused { reply, .. } = g {
            if let Some(r) = reply {
                self.say(&r, Some(m.message_id)).await?;
            }
            return Ok(());
        }
        if forwarded(m) {
            self.say("Forwarded, so nothing started. Say it in your own words to run it.", Some(m.message_id)).await?;
            return Ok(());
        }
        if cfg["options"] == true {
            return self.with_options(m, text).await;
        }
        // triggers on chat.message hear what the linked chat says (ADR-0043): a new message, not a reply to a task's
        let taken = if m.reply_to().is_none() && core::slash_command(text).is_none() {
            self.hub.phone().heard("telegram", &m.chat.id, text).await
        } else {
            Vec::new()
        };
        if !taken.is_empty() {
            // the trigger's task answers here (its report goes where it started), and nothing else starts
            for id in &taken {
                self.hub.mark_started(id, "telegram", None);
            }
            self.say(wisp_channels_api::conversation::TAKEN, Some(m.message_id)).await?;
            return Ok(());
        }
        if let Some((cmd, arg)) = core::slash_command(text)
            && ["new", "projects", "help", "start"].contains(&cmd.as_str())
        {
            return self.command(&cmd, arg.trim(), m, &cfg).await;
        }
        let Some(session) = m.reply_to().and_then(|r| self.session_of(r)) else {
            let line = if cfg["allowStart"] == true {
                "Reply to one of wisp’s messages to answer it or follow up, or send /new <task> to start one."
            } else {
                "Reply to one of wisp’s messages to answer it or send a follow-up."
            };
            self.say(line, None).await?;
            return Ok(());
        };
        let said = self
            .hub
            .act(&ActArgs {
                session_id: session,
                kind: ActKind::Text,
                reference: None,
                index: None,
                text: Some(text.to_owned()),
                approvals: false,
                person: linked_person(&cfg, &chat, m.from.as_ref().and_then(|f| f.id.as_deref())),
            })
            .await
            .map_or_else(|e| e.message, |a| a.words);
        self.say(&said, Some(m.message_id)).await?;
        Ok(())
    }

    async fn command(&self, name: &str, arg: &str, m: &Message, cfg: &Value) -> Result<()> {
        let off = "Starting tasks from Telegram is off. Turn it on in wisp → Phone → Telegram.";
        let allow = cfg["allowStart"] == true;
        if name == "help" || name == "start" {
            let line = if allow {
                "Send /new <task> to start a task in your default project, or /new @project <task> to pick one (/projects lists them). Reply to wisp’s messages to answer or follow up.".to_owned()
            } else {
                format!("Reply to wisp’s messages to answer or follow up. {off}")
            };
            self.say(&line, None).await?;
            return Ok(());
        }
        if !allow {
            self.say(off, None).await?;
            return Ok(());
        }
        // Telegram keeps updates for a day: what was sent while wisp was off doesn't start
        if name == "new" && m.date.is_some_and(|d| self.hub.now_ms() / 1000 - d > STALE_S) {
            self.say("That /new arrived while wisp was offline, so it didn’t start. Send it again to run it now.", Some(m.message_id))
                .await?;
            return Ok(());
        }
        let phone = self.hub.phone();
        let projects = phone.projects().await.unwrap_or_default();
        if name == "projects" {
            if projects.is_empty() {
                self.say("No projects yet. Open a folder in wisp first.", None).await?;
                return Ok(());
            }
            let def = self.hub.default_project().await.map(|p| p.id);
            let lines: Vec<String> = projects
                .iter()
                .map(|p| {
                    format!(
                        "• {}{}{}",
                        p.name,
                        p.machine.as_ref().map(|x| format!(" (on {x})")).unwrap_or_default(),
                        if def.as_deref() == Some(p.id.as_str()) { "  ← default" } else { "" }
                    )
                })
                .collect();
            self.say(&format!("Projects:\n{}\n\n/new @name <task> runs in one of them.", lines.join("\n")), None).await?;
            return Ok(());
        }
        let (mut project, mut prompt) = (self.hub.default_project().await, arg.to_owned());
        if let Some(rest) = arg.strip_prefix('@') {
            let (want, task) = rest.split_once(char::is_whitespace).unwrap_or((rest, ""));
            let found = projects.iter().find(|p| p.name.eq_ignore_ascii_case(want) || p.id == want).cloned();
            let Some(p) = found else {
                self.say(&format!("No project matches “{}”. Send /projects to see them.", truncate(want, 60)), None).await?;
                return Ok(());
            };
            (project, prompt) = (Some(p), task.trim().to_owned());
        }
        if prompt.is_empty() {
            self.say("What should it do? Send /new <task>, or /new @project <task>.", None).await?;
            return Ok(());
        }
        let Some(project) = project else {
            self.say("No projects yet. Open a folder in wisp first.", None).await?;
            return Ok(());
        };
        match phone.launch(&project, &prompt).await {
            Err(e) => {
                self.say(&format!("Couldn’t start it: {}", truncate(&e.message, 300)), Some(m.message_id)).await?;
            }
            Ok(task) => {
                let title = task.as_ref().map_or(prompt.as_str(), |t| t.title.as_str()).to_owned();
                let sent = self.say(&format!("▶ Started in {}: {title}\n\nwisp will message you when it needs you or is done. Reply to this message to follow up.", project.name), Some(m.message_id)).await?;
                if let (Some(t), Some(mid)) = (task, sent.get("message_id").and_then(Value::as_i64)) {
                    self.hub.mark_started(&t.id, "telegram", None);
                    self.link(&t.id, mid);
                }
            }
        }
        Ok(())
    }
}

#[async_trait]
impl Transport for Telegram {
    fn name(&self) -> &'static str {
        "telegram"
    }
    fn ready(&self) -> bool {
        let c = self.cfg();
        c["enabled"] == true && !s(&c, "token").is_empty()
    }
    fn sending(&self) -> bool {
        self.ready() && !self.chat().is_empty()
    }
    fn kind(&self) -> TransportKind {
        TransportKind::Phone
    }
    fn layer(&self) -> bool {
        true
    }
    async fn start(&self, stop: CancellationToken) {
        if !self.ready() || self.hooked(&stop).await == hook::Inbound::Hooked {
            return;
        }
        let long = self.hub.tune("tgLongPoll").unwrap_or(LONG_POLL_S);
        while !stop.is_cancelled() && self.ready() {
            let offset = self.cfg()["offset"].as_i64().unwrap_or(0);
            let got = tokio::select! {
                () = stop.cancelled() => return,
                r = self.api("getUpdates", json!({ "offset": offset, "timeout": long, "allowed_updates": core::UPDATES }), (long + 10) * 1000) => r,
            };
            match got {
                Ok(updates) => {
                    self.mark(None);
                    let fresh: Vec<Update> = updates
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|raw| serde_json::to_vec(raw).ok().and_then(|b| Update::parse(&b)))
                        .filter(|u| u.update_id >= offset)
                        .collect();
                    // the offset first, once per poll (each write is a row): a crash while handling never hands the
                    // same /new back, and a burst of updates is one write, not one each
                    if let Some(next) = fresh.iter().map(|u| u.update_id + 1).max() {
                        self.hub.set_cfg("telegram", json!({ "offset": next }));
                    }
                    for u in fresh {
                        self.on_update(u).await;
                    }
                }
                // a refused token won't come back by asking again every 5 s: said, and the poll stops until it's set
                Err(e) if e.message.contains(FIX) => {
                    self.mark(Some(e.message));
                    return;
                }
                Err(e) => {
                    self.mark(Some(e.message));
                    tokio::select! {
                        () = stop.cancelled() => return,
                        () = self.hub.sleep(5000) => {}
                    }
                }
            }
        }
    }
    async fn publish(&self, msg: &Msg, sv: Option<&SessionView>) -> Result<()> {
        if !self.sending() {
            return Err(WireError::unavailable("Telegram isn't linked to a chat"));
        }
        let parts = publish_text(msg, sv.is_some());
        // no reply buttons on a Full auto task: a tap can't say which mode (doc26a, as on Slack and Discord)
        let buttons: Vec<Value> = sv.map_or_else(Vec::new, |sv| msg.actions.iter().filter(|a| a.kind != ActionKind::Reply || !full_auto(Some(sv))).map(|a| json!([{ "text": truncate(&a.label, core::text::LABEL_MAX), "callback_data": encode_tap(a.kind, a.index, &self.hub.sign(&sv.id, a.kind, &a.reference, a.index), &sv.id, &a.reference) }])).collect());
        let n = parts.len();
        for (i, text) in parts.into_iter().enumerate() {
            let mut body = json!({ "chat_id": self.chat(), "text": text });
            if i + 1 == n && !buttons.is_empty() {
                body["reply_markup"] = json!({ "inline_keyboard": buttons });
            }
            let sent = self.api("sendMessage", body, 15_000).await?;
            if let (Some(sv), Some(mid)) = (sv, sent.get("message_id").and_then(Value::as_i64)) {
                self.link(&sv.id, mid);
            }
        }
        Ok(())
    }
    /// an update the grid held for this cloud wisp (`hook.rs`), handled before the grid hears back
    async fn inbound(&self, raw: &[u8], headers: &Headers, opts: InboundOpts) -> InboundResult {
        let (r, u) = self.held(raw, headers, opts);
        if let Some(u) = u {
            self.on_update(u).await;
        }
        r
    }
    async fn dropped(&self, n: u32) {
        if self.sending() {
            let _ = self.say(&core::lost_line(n), None).await;
        }
    }
    fn view(&self) -> Option<Value> {
        let c = self.cfg();
        Some(
            json!({ "enabled": c["enabled"] == true, "token": core::mask(s(&c, "token")), "linked": !self.chat().is_empty(), "chatName": s(&c, "chatName"), "allowStart": c["allowStart"] == true }),
        )
    }
}

impl Plugin for TelegramPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::embedded(include_str!("../wisp-plugin.json"))
    }

    fn setup(&self, s: &mut Setup) -> Result<()> {
        let d: Arc<dyn TransportDef> = Arc::new(Def);
        s.contribute(&TRANSPORTS, d);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_is_valid() {
        assert_eq!(TelegramPlugin.manifest().id, "wisp.telegram");
    }

    #[test]
    fn a_chat_id_reads_as_text_either_way() {
        assert_eq!(
            (id_text(&json!(-1_001_234)), id_text(&json!("42")), id_text(&Value::Null)),
            ("-1001234".to_owned(), "42".to_owned(), String::new())
        );
    }
}
