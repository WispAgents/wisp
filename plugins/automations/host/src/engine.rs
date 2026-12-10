//! The one trigger engine (ADR-0043), wired: triggers come from the `trigger` kind and from `trigger.provider@1`
//! (the crew's wakes); events come from the durable log (`on: <type>`), the tick (`schedule`, `once`, polled
//! sources), `automations.trigger.push` (push sources), the webhook route and `wisp trigger fire`. The decisions
//! are `wisp_automations_core::engine`'s; this file runs them: it starts the target, stops a replaced run,
//! keeps each trigger's state row (`automations_trigger_state`, v1's `TriggerBase` bookkeeping) and emits
//! `trigger.fired`.

use std::sync::{Arc, Mutex};

use serde_json::{Value, json};
use wisp_automations_api::commands::{self as c, FireOut, LogLine, SourceRow, Tried, TriggerRow};
use wisp_automations_api::{PROVIDERS, Polled, Provided, SOURCE, Target, TriggerEvent, TriggerFired, TriggerSpec, Zone};
use wisp_automations_core::engine::{self as core, Decision, Job, Outcome, PollOutcome, State, World};
use wisp_kernel::{Call, Ctx, EventEnvelope, Result, WireError};
use wisp_runtime_api::commands as rt;
use wisp_runtime_api::spec::Lineage;
use wisp_store::{Col, EntityDef, Query, Row, Store};

fn topics(_: &Row) -> Vec<String> {
    vec!["plugin:wisp.automations:triggers".into()]
}

pub const STATE: EntityDef = EntityDef {
    kind: "automations_trigger_state",
    table: "automations_trigger_state",
    key: "id",
    columns: &[("id", Col::Text), ("body", Col::Text)],
    json_columns: &["body"],
    parent: None,
    seq: None,
    topics,
};

/// The source names the engine itself offers (listed in its manifest's `triggerSources` too).
const OWN: [&str; 4] = ["schedule", "once", "webhook", "manual"];

/// A trigger the engine runs: declared, or provided by a plugin.
#[derive(Debug, Clone)]
pub struct Live {
    pub name: String,
    pub spec: TriggerSpec,
    /// `trigger` or the providing plugin
    pub from: String,
    pub paused: bool,
    pub full_auto: bool,
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Engine").field("declared", &lock(&self.declared).len()).finish_non_exhaustive()
    }
}

pub struct Engine {
    store: std::sync::OnceLock<Store>,
    pub declared: Mutex<Vec<(String, TriggerSpec)>>,
    /// one decision at a time: a state row is read, decided on and written back whole
    pub(crate) gate: tokio::sync::Mutex<()>,
    /// the runs whose trigger row says held for the plan: `turn.started` looks one up here and touches no row for the
    /// others, so a turn start costs a set lookup
    pub(crate) plan_runs: Mutex<std::collections::BTreeSet<String>>,
    /// one load of the declared triggers at a time (`trigger::refresh`): a slow one never writes over a newer one
    pub(crate) loading: tokio::sync::Mutex<()>,
    /// a trigger's `project:` named a project that wasn't there at the last load: the tick loads again
    pub(crate) unread: std::sync::atomic::AtomicBool,
    /// a declared trigger's `project:` as written (a project's name), where the engine reads its folder: what
    /// `trigger.ls` says, so the app's Edit and switch send it back as written (audit H4)
    pub(crate) written: Mutex<std::collections::BTreeMap<String, String>>,
    /// the earliest moment a live trigger needs the tick (a poll, a schedule's minute, a one-off, a batch closing), as
    /// of the last tick; 0: none. What `GET /api/status` says as `nextWakeAt`, so a grid box asleep wakes for it
    /// (ADR-0148: a team hub's polled and scheduled triggers run while nobody has it open)
    pub(crate) next_wake: std::sync::atomic::AtomicI64,
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

#[allow(clippy::needless_pass_by_value)] // for map_err
fn store_err(e: wisp_store::StoreError) -> WireError {
    WireError::internal(format!("store: {e}"))
}

/// The machine's zone, or a named one (`Europe/Zurich`).
#[derive(Debug, Clone)]
pub struct Tz(jiff::tz::TimeZone);
impl Zone for Tz {
    fn offset_ms(&self, utc_ms: i64) -> i64 {
        jiff::Timestamp::from_millisecond(utc_ms).map_or(0, |ts| i64::from(self.0.to_offset(ts).seconds()) * 1_000)
    }
}
pub fn zone(name: &str) -> Tz {
    Tz((!name.is_empty()).then(|| jiff::tz::TimeZone::get(name).ok()).flatten().unwrap_or_else(jiff::tz::TimeZone::system))
}

/// Whether trigger `on` takes event `ty` (`pr.*` takes `pr.opened`).
pub(crate) fn takes(on: &str, ty: &str) -> bool {
    core::glob(on, ty)
}

impl Engine {
    #[allow(clippy::new_without_default)]
    pub fn new() -> Self {
        Self {
            store: std::sync::OnceLock::new(),
            declared: Mutex::default(),
            written: Mutex::default(),
            gate: tokio::sync::Mutex::new(()),
            plan_runs: Mutex::default(),
            loading: tokio::sync::Mutex::new(()),
            unread: std::sync::atomic::AtomicBool::new(false),
            next_wake: std::sync::atomic::AtomicI64::new(0),
        }
    }

    /// When the tick next has work for a live trigger (ms), as of the last tick; None: nothing scheduled.
    pub fn next_wake_at(&self) -> Option<i64> {
        Some(self.next_wake.load(std::sync::atomic::Ordering::Relaxed)).filter(|at| *at > 0)
    }

    /// Set once, at start (the store is a service then).
    pub fn open(&self, store: Store) {
        let _ = self.store.set(store);
    }

    fn store(&self) -> Result<&Store> {
        self.store.get().ok_or_else(|| WireError::unavailable("the trigger engine hasn't started"))
    }

    /// Every trigger, declared first; a provided one that's switched off isn't listed.
    pub fn all(&self, ctx: &Ctx) -> Vec<Live> {
        let mut out: Vec<Live> = lock(&self.declared)
            .iter()
            .map(|(n, s)| Live { name: n.clone(), spec: s.clone(), from: "trigger".into(), paused: false, full_auto: s.mode == "auto" })
            .collect();
        for (owner, p) in ctx.contributions_by(&PROVIDERS) {
            for Provided { name, spec, paused, full_auto } in p.triggers() {
                if !out.iter().any(|l| l.name == name) {
                    out.push(Live { name, spec, from: owner.clone(), paused, full_auto });
                }
            }
        }
        out
    }

    pub async fn load(&self, name: &str) -> State {
        let id = name.to_owned();
        let Ok(store) = self.store() else { return State::default() };
        store
            .read_async(move |r| r.get(STATE.kind, id.as_str()))
            .await
            .ok()
            .flatten()
            .and_then(|r| serde_json::from_value(r.get("body")?.clone()).ok())
            .unwrap_or_default()
    }

    pub async fn save(&self, name: &str, st: &State) -> Result<()> {
        let body = serde_json::to_value(st).map_err(|e| WireError::internal(e.to_string()))?;
        let id = name.to_owned();
        self.store()?
            .write(move |w| {
                let mut r = Row::new();
                r.insert("id".into(), json!(id));
                r.insert("body".into(), body);
                w.upsert(STATE.kind, r).map(|_| ())
            })
            .await
            .map_err(store_err)
    }

    pub async fn states(&self) -> Vec<(String, State)> {
        let Ok(store) = self.store() else { return Vec::new() };
        let rows = store.read_async(|r| r.query(STATE.kind, &Query::new())).await.unwrap_or_default();
        rows.into_iter()
            .filter_map(|r| Some((r.get("id")?.as_str()?.to_owned(), serde_json::from_value(r.get("body")?.clone()).ok()?)))
            .collect()
    }

    fn world(t: &Live, now: i64) -> World {
        let in_window = t.spec.when.as_ref().is_none_or(|w| {
            let z = zone(if w.tz.is_empty() { &t.spec.tz } else { &w.tz });
            core::in_window(w, now + z.offset_ms(now))
        });
        World { now, full_auto: t.full_auto, member_paused: t.paused, in_window }
    }

    /// An event for every trigger on it (or only `only`): each decides, and what's decided runs.
    pub async fn dispatch(&self, ctx: &Ctx, call: &Call, ev: &TriggerEvent, only: Option<&str>, now: i64) -> Vec<(String, FireOut)> {
        let mine: Vec<Live> = self.all(ctx).into_iter().filter(|t| only.is_none_or(|o| o == t.name) && takes(&t.spec.on, &ev.on)).collect();
        let mut out = Vec::new();
        for t in mine {
            let _one = self.gate.lock().await;
            let mut st = self.load(&t.name).await;
            let d = core::admit(&t.name, &t.spec, &mut st, ev.clone(), &Self::world(&t, now));
            if d == Decision::Nothing {
                continue;
            }
            let o = self.act(ctx, call, &t, &mut st, d, ev.depth, now).await;
            if let Err(e) = self.save(&t.name, &st).await {
                tracing::warn!(trigger = %t.name, "state not saved: {}", e.message);
            }
            out.push((t.name.clone(), o));
        }
        out
    }

    /// Runs a decision: starts, replaces, or says why not (`trigger.fired`, one cause deeper than what it decided on:
    /// its job's events, else `depth`, the event's).
    #[allow(clippy::too_many_arguments)] // the trigger, its state, the decision, and how deep what it decided on is
    async fn act(&self, ctx: &Ctx, call: &Call, t: &Live, st: &mut State, d: Decision, depth: u32, now: i64) -> FireOut {
        let key = match &d {
            Decision::Start(j) | Decision::Awaiting(j) | Decision::Replace { job: j, .. } => {
                j.events.first().map(|e| e.key.clone()).unwrap_or_default()
            }
            _ => st.deliveries.back().map(|l| l.key.clone()).unwrap_or_default(),
        };
        let cause = match &d {
            Decision::Start(j) | Decision::Awaiting(j) | Decision::Replace { job: j, .. } => {
                j.events.iter().map(|e| e.depth).max().unwrap_or(0)
            }
            _ => depth,
        };
        let (word, why) = core::word(&d);
        let mut out = FireOut { result: word.into(), why, session: None };
        let job = match d {
            Decision::Start(j) => Some(j),
            Decision::Replace { stop, job } => {
                for id in stop {
                    if let Err(e) = ctx.run::<rt::Stop>(call, rt::StopArgs { id: id.as_str().into(), clear_queue: false }).await {
                        tracing::warn!(trigger = %t.name, "couldn't stop {id}: {}", e.message);
                    }
                    st.running.retain(|r| *r != id);
                    st.log(now, "replaced", "a newer event replaced it", &key, Some(id));
                }
                Some(job)
            }
            _ => None,
        };
        if let Some(job) = job {
            let made = match self.store() {
                Ok(store) => start(ctx, call, store, t, &job).await,
                Err(e) => Err(e),
            };
            match made {
                Ok(sid) => {
                    core::started(st, &job, &sid, now);
                    out.session = Some(sid);
                }
                Err(e) if e.message.starts_with(QUEUED) => {
                    let why = queued_words(&t.spec.crew, &e.message);
                    st.log(now, "queued", &why, &key, None);
                    out = FireOut { result: "queued".into(), why, session: None };
                }
                Err(e) => {
                    st.log(now, "failed", &format!("didn't start: {}", e.message), &key, None);
                    out = FireOut { result: "failed".into(), why: e.message, session: None };
                }
            }
        }
        crate::usage::fired(ctx, call, &t.spec, &out.result);
        // a loop cut here (its event as deep as a chain goes) says so in its log only: a `trigger.fired` for the cut would
        // be one more event for the other trigger of the loop to decide on, and so on without end
        if out.result == "started" || cause < core::MAX_DEPTH {
            ctx.emit(
                call,
                &TriggerFired {
                    trigger: t.name.clone(),
                    on: t.spec.on.clone(),
                    key,
                    result: out.result.clone(),
                    why: out.why.clone(),
                    session: out.session.clone(),
                    depth: cause + 1,
                },
            );
        }
        out
    }

    /// A run a trigger started ended: its outcome counts (a quiet member's answer is a skip, not a failure).
    pub async fn ended(&self, ctx: &Ctx, session: &str, o: Outcome, via: Via, now: i64) {
        let all = self.all(ctx);
        // its row stops saying held below (`core::ended`); its start can't come any more
        self.plan_runs().remove(session);
        for (name, st) in self.states().await {
            if !st.running.iter().any(|s| s == session) {
                continue;
            }
            let Some(t) = all.iter().find(|t| t.name == name) else { continue };
            // a member's run ends with its report (which says whether it was quiet), not with its turn; stopped or
            // deleted, any run ends
            if via != Via::Any && matches!(t.spec.target(), Target::Crew(_)) != (via == Via::Crew) {
                continue;
            }
            let _one = self.gate.lock().await;
            // read again under the gate: the row read above may be older than a dispatch or tick that held it,
            // and saving it whole would drop what they wrote (seen keys: an event fired again)
            let mut st = self.load(&name).await;
            if !st.running.iter().any(|s| s == session) {
                continue;
            }
            if let Some(why) = core::ended(&t.spec, &mut st, session, &o, now) {
                notify(ctx, &name, &why);
            }
            let call = ctx.root_call();
            for d in core::drain(&t.spec, &mut st, &Self::world(t, now)) {
                self.act(ctx, &call, t, &mut st, d, 0, now).await;
            }
            if let Err(e) = self.save(&name, &st).await {
                tracing::warn!(automation = %name, "couldn't save the automation's state: {}", e.message);
            }
        }
    }

    /// Whether a task still has a turn running, waiting or queued (unheld): a stopped turn then isn't its run's end.
    /// A read error other than not found counts as going (the tick heals it if it ended).
    pub async fn still_going(&self, ctx: &Ctx, id: &str) -> bool {
        let got = ctx.run::<rt::Get>(&ctx.root_call(), rt::IdArgs { id: id.into() }).await;
        match got {
            Ok(t) => {
                use wisp_runtime_api::model::SessionState;
                matches!(t.state, SessionState::Running | SessionState::Waiting) || (!t.queue.is_empty() && !t.queue_held)
            }
            Err(e) => e.code != wisp_kernel::Code::NotFound,
        }
    }

    /// The tick: availability, schedules, one-offs, closed debounce windows, the queues, the polls.
    pub async fn tick(&self, ctx: &Ctx, now: i64) {
        let call = ctx.root_call();
        let owners = owners_of(ctx);
        let mut wake: Option<i64> = None;
        for t in self.all(ctx) {
            let _one = self.gate.lock().await;
            let mut st = self.load(&t.name).await;
            let before = st.clone();
            let list: Vec<(String, bool)> = owners
                .iter()
                .filter(|(on, _, _)| takes(&t.spec.on, on) || takes(on, &t.spec.on))
                .map(|(_, p, up)| (p.clone(), *up))
                .collect();
            st.unavailable = core::availability(&t.spec.on, &list);
            self.heal(ctx, &call, &t, &mut st, now).await;
            let w = Self::world(&t, now);
            let mut decisions = Vec::new();
            if let Some(ev) = due_event(&t, &st, now) {
                if t.spec.on == "schedule" {
                    st.last_minute = ev.payload.get("minute").and_then(Value::as_i64);
                }
                decisions.push(core::admit(&t.name, &t.spec, &mut st, ev, &w));
            }
            decisions.extend(core::flush(&t.spec, &mut st, &w));
            if !st.queue.is_empty() {
                decisions.extend(core::drain(&t.spec, &mut st, &w));
            }
            for d in decisions.into_iter().filter(|d| *d != Decision::Nothing) {
                self.act(ctx, &call, &t, &mut st, d, 0, now).await;
            }
            if st.unavailable.is_none() && st.next_poll_at.is_none_or(|at| at <= now) {
                self.poll(ctx, &call, &t, &mut st, now).await;
            }
            if off_words(&t.name, &t).is_none() && st.unavailable.is_none() {
                wake = [wake, wakes_at(&t, &st, now)].into_iter().flatten().min();
            }
            if st != before
                && let Err(e) = self.save(&t.name, &st).await
            {
                tracing::warn!(automation = %t.name, "couldn't save the automation's state: {}", e.message);
            }
        }
        self.next_wake.store(wake.unwrap_or(0), std::sync::atomic::Ordering::Relaxed);
    }

    /// The runs it thinks are going that aren't: a task that's gone, or one idle on two ticks in a row (an end it never
    /// heard: wisp restarted between the turn's end and its fact, a target whose end says nothing). Each ends as
    /// stopped, so `concurrency` stops counting it ("skipped: already running" forever after).
    async fn heal(&self, ctx: &Ctx, call: &Call, t: &Live, st: &mut State, now: i64) {
        let mut idle = Vec::new();
        for id in st.running.clone() {
            match run_look(ctx, call, &id).await {
                RunLook::Going => {}
                RunLook::Gone => {
                    core::ended(&t.spec, st, &id, &Outcome { stopped: true, ..Outcome::default() }, now);
                }
                // a crew member's run ends with its report, which may come a little after its turn
                RunLook::Idle if matches!(t.spec.target(), Target::Crew(_)) => {}
                RunLook::Idle if st.idle.contains(&id) => {
                    core::ended(&t.spec, st, &id, &Outcome { stopped: true, ..Outcome::default() }, now);
                }
                RunLook::Idle => idle.push(id),
            }
        }
        st.idle = idle;
    }

    async fn poll(&self, ctx: &Ctx, call: &Call, t: &Live, st: &mut State, now: i64) {
        let find = || ctx.contributions(&SOURCE).into_iter().find(|s| s.ons().iter().any(|o| o.mode == "poll" && o.on == t.spec.on));
        // its plugin is lazy and asleep (nobody listed issues here yet): woken for the trigger, then asked again
        let src = match find() {
            Some(s) => Some(s),
            None if ctx.wake(&format!("onTriggerSource:{}", t.spec.on)).await > 0 => find(),
            None => None,
        };
        let Some(src) = src else {
            return;
        };
        let every = src.ons().iter().find(|o| o.on == t.spec.on).and_then(|o| o.every).unwrap_or(5);
        let every_ms = i64::from(t.spec.every.unwrap_or(every).max(1)) * 60_000;
        let spec = serde_json::to_value(&t.spec).unwrap_or_default();
        let (outcome, events) = match src.poll(&t.spec.on, &spec, st.cursor.clone()).await {
            Ok(Polled { events, cursor, retry_at: None }) => {
                st.cursor = cursor;
                (PollOutcome::Ok, events)
            }
            Ok(Polled { retry_at: Some(reset_at), .. }) => (PollOutcome::RateLimited { reset_at }, Vec::new()),
            Err(e) => {
                tracing::warn!(trigger = %t.name, "poll failed: {}", e.message);
                (PollOutcome::Failed, Vec::new())
            }
        };
        let (next, f) = core::next_poll(every_ms, now, st.poll_failures, outcome);
        st.next_poll_at = Some(next);
        st.poll_failures = f;
        let w = Self::world(t, now);
        for mut ev in events {
            from_its_project(&t.spec, &mut ev);
            let depth = ev.depth;
            let d = core::admit(&t.name, &t.spec, st, ev, &w);
            if d != Decision::Nothing {
                self.act(ctx, call, t, st, d, depth, now).await;
            }
        }
    }

    /// `automations.trigger.ls`
    pub async fn rows(&self, ctx: &Ctx) -> Vec<TriggerRow> {
        let mut out = Vec::new();
        for t in self.all(ctx) {
            let st = self.load(&t.name).await;
            let (state, why) = if !t.spec.on() {
                ("off", String::new())
            } else if let Some(w) = &st.unavailable {
                ("unavailable", w.clone())
            } else if let Some(w) = &st.paused {
                ("paused", w.clone())
            } else if let Some(w) = &st.plan {
                ("held", w.why.clone())
            } else {
                ("on", String::new())
            };
            let mut spec = serde_json::to_value(&t.spec).unwrap_or_default();
            if t.from == "trigger"
                && let Some(p) = lock(&self.written).get(&t.name)
            {
                spec["project"] = json!(p);
            }
            out.push(TriggerRow {
                name: t.name.clone(),
                spec,
                from: t.from.clone(),
                state: state.into(),
                why,
                last_run_at: st.last_run_at,
                runs: st.runs_total,
                queued: u32::try_from(st.queue.len()).unwrap_or(u32::MAX),
                awaiting: u32::try_from(st.awaiting.len()).unwrap_or(u32::MAX),
            });
        }
        out
    }

    pub fn find(&self, ctx: &Ctx, name: &str) -> Result<Live> {
        self.all(ctx)
            .into_iter()
            .find(|t| t.name == name)
            .ok_or_else(|| WireError::not_found(format!("no trigger named {name} (wisp trigger ls lists them)")))
    }

    /// `wisp trigger fire`: an event by hand. Its filters, `if` and hours don't apply (you asked for it); its
    /// rate, concurrency, budget and approval do.
    pub async fn fire(
        &self,
        ctx: &Ctx,
        call: &Call,
        name: &str,
        payload: Option<Value>,
        summary: Option<String>,
        now: i64,
    ) -> Result<FireOut> {
        let mut t = self.find(ctx, name)?;
        t.spec.filters.clear();
        // the project it watches doesn't filter a hand-fired event, but it's still the folder the task runs in
        let folder = std::mem::take(&mut t.spec.project);
        t.spec.branch.clear();
        t.spec.label.clear();
        t.spec.users = vec!["anyone".into()];
        t.spec.cond.clear();
        t.spec.when = None;
        t.spec.debounce.clear();
        let ev = TriggerEvent {
            on: t.spec.on.clone(),
            key: format!("manual:{now}"),
            at: now,
            payload: payload.unwrap_or_else(|| json!({})),
            summary: summary.unwrap_or_else(|| format!("{name}, fired by hand")),
            ..TriggerEvent::default()
        };
        let _one = self.gate.lock().await;
        let mut st = self.load(name).await;
        let d = core::admit(name, &t.spec, &mut st, ev, &Self::world(&t, now));
        t.spec.project = folder;
        let out = self.act(ctx, call, &t, &mut st, d, 0, now).await;
        self.save(name, &st).await?;
        Ok(out)
    }

    /// `automations.trigger.approve`: a yes starts the waiting job, a no drops it (said in the log).
    pub async fn approve(&self, ctx: &Ctx, call: &Call, name: &str, job: &str, yes: bool, now: i64) -> Result<FireOut> {
        let t = self.find(ctx, name)?;
        let _one = self.gate.lock().await;
        let mut st = self.load(name).await;
        let Some(i) = st.awaiting.iter().position(|j| j.id == job) else {
            return Err(WireError::not_found(format!("{name} has no job {job} waiting for a yes")));
        };
        let j = st.awaiting.remove(i);
        let key = j.events.first().map(|e| e.key.clone()).unwrap_or_default();
        let out = if yes {
            st.runs.push_back(now);
            st.last_run_at = Some(now);
            st.runs_total += 1;
            self.act(ctx, call, &t, &mut st, Decision::Start(j), 0, now).await
        } else {
            st.log(now, "declined", "you said no", &key, None);
            FireOut { result: "declined".into(), why: "you said no".into(), session: None }
        };
        self.save(name, &st).await?;
        Ok(out)
    }

    /// `automations.trigger.resume`: a paused trigger runs again, and its held jobs go.
    pub async fn resume(&self, ctx: &Ctx, name: &str, now: i64) -> Result<()> {
        let t = self.find(ctx, name)?;
        let _one = self.gate.lock().await;
        let mut st = self.load(name).await;
        st.paused = None;
        st.failures = 0;
        st.cooldown_until = None;
        let call = ctx.root_call();
        for d in core::drain(&t.spec, &mut st, &Self::world(&t, now)) {
            self.act(ctx, &call, &t, &mut st, d, 0, now).await;
        }
        self.save(name, &st).await
    }

    /// `wisp trigger test`: the dry run, over the given event or its `on`'s last N durable events.
    pub async fn test(&self, ctx: &Ctx, call: &Call, name: &str, event: Option<TriggerEvent>, last: u32, now: i64) -> Result<Vec<Tried>> {
        let t = self.find(ctx, name)?;
        let events = if let Some(e) = event {
            vec![e]
        } else if let Some(e) = own_next(&t, now) {
            // what it makes itself never reaches the event log: its next run is the one to try (audit A #15)
            vec![e]
        } else {
            let a = wisp_events_api::TailArgs {
                ty: Some(t.spec.on.clone()),
                limit: Some(last.clamp(1, 50)),
                ..wisp_events_api::TailArgs::default()
            };
            let rows = ctx.run::<wisp_events_api::Tail>(call, a).await.unwrap_or_else(|err| {
                tracing::warn!(error = %err.message, trigger = %name, "automations: events.tail");
                Value::Null
            });
            rows.as_array().into_iter().flatten().filter_map(from_row).collect()
        };
        let st = self.load(name).await;
        Ok(core::dry_run(name, &t.spec, &st, events, &Self::world(&t, now))
            .into_iter()
            .map(|x| {
                let (w, why) = core::word(&x.decision);
                // not for it: which part of it turned the event away (it said nothing; ADR-0204)
                let why = if w == "nothing" { core::why_not(&t.spec, &st, &x.event).unwrap_or(why) } else { why };
                // what it would do, when nothing else is said ("would start" alone said nothing; a real check)
                let why = if why.is_empty() && matches!(w, "started" | "queued" | "awaiting") { target_words(&t.spec) } else { why };
                let result = match w {
                    "started" => "would start",
                    "queued" => "would queue",
                    "held" => "would hold",
                    "skipped" => "would skip",
                    "batched" => "would batch",
                    "awaiting" => "would wait for a yes",
                    _ => "not for it",
                };
                Tried { key: x.event.key, summary: x.event.summary, result: result.into(), why, prompt: x.prompt }
            })
            .map(|mut x| {
                // an off trigger answers what it would do, and says it's off (audit I15: "its next run, Fri … 21:01" for
                // a trigger switched off)
                if let Some(off) = off_words(name, &t) {
                    x.summary = format!("{} ({off})", x.summary);
                }
                x
            })
            .collect())
    }

    /// `wisp trigger why`: one event through every trigger (ADR-0204). A trigger listening to another type says so
    /// without a dry run.
    pub async fn why(&self, ctx: &Ctx, call: &Call, a: c::WhyArgs, now: i64) -> Result<Vec<c::TriggerWhy>> {
        let ev = match (a.event, a.seq) {
            (Some(e), _) => event_of(e)?,
            (None, Some(seq)) => {
                let tail = wisp_events_api::TailArgs {
                    since: Some(seq.saturating_sub(1)),
                    limit: Some(1),
                    ..wisp_events_api::TailArgs::default()
                };
                let rows = ctx.run::<wisp_events_api::Tail>(call, tail).await?;
                rows.as_array()
                    .and_then(|r| r.iter().find(|x| x.get("seq").and_then(Value::as_u64) == Some(seq)))
                    .and_then(from_row)
                    .ok_or_else(|| WireError::not_found(format!("event {seq} isn't kept (wisp events tail lists them)")))?
            }
            (None, None) => return Err(WireError::invalid("give an event's seq (wisp events tail), or the event")),
        };
        let mut out = Vec::new();
        for t in self.all(ctx) {
            let st = self.load(&t.name).await;
            let listens = t.spec.on == ev.on || t.spec.on.strip_suffix('*').is_some_and(|p| ev.on.starts_with(p));
            let (result, why) = if listens {
                let tried = core::dry_run(&t.name, &t.spec, &st, vec![ev.clone()], &Self::world(&t, now));
                let Some(x) = tried.into_iter().next() else { continue };
                let (w, why) = core::word(&x.decision);
                let result = match w {
                    "started" => "would start",
                    "queued" => "would queue",
                    "held" => "would hold",
                    "skipped" => "would skip",
                    "batched" => "would batch",
                    "awaiting" => "would wait for a yes",
                    _ => "not for it",
                };
                let why = if w == "nothing" { core::why_not(&t.spec, &st, &x.event).unwrap_or(why) } else { why };
                // what it would do, when nothing else is said ("would start" alone said nothing; a real check)
                let why = if why.is_empty() && matches!(w, "started" | "queued") { target_words(&t.spec) } else { why };
                (result.to_owned(), why)
            } else {
                ("not for it".to_owned(), format!("it listens to {}, not {}", t.spec.on, ev.on))
            };
            let why = match off_words(&t.name, &t) {
                Some(off) if why.is_empty() => off,
                // said once (a paused member's wake said "paused" twice)
                Some(off) if why.contains("paused") && off.contains("paused") => why,
                Some(off) => format!("{why} ({off})"),
                None => why,
            };
            out.push(c::TriggerWhy { name: t.name.clone(), on: t.spec.on.clone(), from: t.from.clone(), result, why });
        }
        // the ones that would act first
        out.sort_by_key(|x| (x.result == "not for it", x.name.clone()));
        Ok(out)
    }

    pub async fn log(&self, name: &str) -> Vec<LogLine> {
        self.load(name)
            .await
            .deliveries
            .into_iter()
            .rev()
            .map(|d| LogLine { at: d.at, result: d.result, why: d.why, key: d.key, session: d.session })
            .collect()
    }
}

/// Every `on` some plugin offers, its plugin, and whether that's on: durable event types and `triggerSources`
/// in the manifests (so a source whose plugin is off is still known by name).
pub fn owners_of(ctx: &Ctx) -> Vec<(String, String, bool)> {
    let up: Vec<String> = ctx.plugin_status().into_iter().filter(|s| s.state == "active" || s.state == "resolved").map(|s| s.id).collect();
    let mut out = Vec::new();
    for m in ctx.manifests() {
        let on = up.contains(&m.id);
        for e in m.contributes.get("events").and_then(Value::as_array).into_iter().flatten() {
            if e.get("durable").and_then(Value::as_bool) == Some(true)
                && let Some(t) = e.get("type").and_then(Value::as_str)
            {
                out.push((t.to_owned(), m.id.clone(), on));
            }
        }
        for t in m.contributes.get("triggerSources").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str) {
            out.push((t.to_owned(), m.id.clone(), on));
        }
    }
    if !out.iter().any(|(t, _, _)| t == "schedule") {
        out.extend(OWN.iter().map(|t| ((*t).to_owned(), wisp_automations_api::PLUGIN_ID.to_owned(), true)));
    }
    out
}

/// `automations.sources`: what each source offers, and whether its plugin is on.
pub fn sources(ctx: &Ctx) -> Vec<SourceRow> {
    let mut out: Vec<SourceRow> = ctx
        .contributions_by(&SOURCE)
        .into_iter()
        .flat_map(|(c, s)| s.ons().into_iter().map(move |on| SourceRow { plugin: c.clone(), available: true, on }))
        .collect();
    for (on, plugin, up) in owners_of(ctx) {
        if !out.iter().any(|r| r.on.on == on) {
            out.push(SourceRow {
                plugin,
                available: up,
                on: wisp_automations_api::SourceOn { title: on.clone(), on, fields: json!({}), mode: "event".into(), every: None },
            });
        }
    }
    out.sort_by(|a, b| a.on.on.cmp(&b.on.on));
    out
}

/// The schedule's or the one-off's event, when it's due.
/// The words a queued crew job's answer starts with, between `start` and `act` (never shown as they are).
const QUEUED: &str = "queued:";

/// What a queued job's log line says: `waits in triager's queue (#2 in line)`.
pub(crate) fn queued_words(crew: &str, answer: &str) -> String {
    let at = answer.rsplit_once('|').map(|(_, p)| p).filter(|p| !p.is_empty());
    at.map_or_else(|| format!("waits in {crew}'s queue"), |p| format!("waits in {crew}'s queue (#{p} in line)"))
}

/// A polled event came from the project its trigger watches (the source polled there: an issue, a PR, a CI run of
/// that repo): its payload says so as `cwd` when it names no project of its own. Before, `project:` (a filter on these
/// events) looked for a project the issue and PR events never carried, and every event of a trigger with a project was
/// dropped without a word (found on a team hub, ADR-0148).
pub(crate) fn from_its_project(spec: &TriggerSpec, ev: &mut TriggerEvent) {
    let names_one = ev.payload.get("project").is_some_and(|p| !p.is_null()) || ev.payload.get("cwd").is_some_and(|p| !p.is_null());
    if spec.project.trim().is_empty() || names_one {
        return;
    }
    if let Some(p) = ev.payload.as_object_mut() {
        p.insert("cwd".into(), json!(spec.project));
    }
}

/// When trigger `t` next needs the tick after `now`: its next poll, a schedule's next minute, a one-off's time, a batch
/// window closing; the earliest of them. None: nothing on a clock (a webhook, an event the feed brings).
pub(crate) fn wakes_at(t: &Live, st: &State, now: i64) -> Option<i64> {
    let schedule = (t.spec.on == "schedule")
        .then(|| wisp_automations_api::schedule_of(&t.spec.cron).ok())
        .flatten()
        .and_then(|c| wisp_automations_api::cron::next_run(&c, now, &zone(&t.spec.tz)));
    let once = (t.spec.on == "once").then_some(t.spec.at).flatten().filter(|at| *at > now);
    [st.next_poll_at, schedule, once, st.batch_due].into_iter().flatten().min()
}

fn due_event(t: &Live, st: &State, now: i64) -> Option<TriggerEvent> {
    match t.spec.on.as_str() {
        "schedule" => {
            let c = wisp_automations_api::schedule_of(&t.spec.cron).ok()?;
            let z = zone(&t.spec.tz);
            let d = wisp_automations_core::schedule::due(&c, &z, st.last_minute, now)?;
            let summary =
                if d.late { format!("{} (missed while this computer was off: run once now)", t.spec.cron) } else { t.spec.cron.clone() };
            Some(TriggerEvent {
                on: "schedule".into(),
                key: format!("schedule:{}", d.minute),
                at: now,
                payload: json!({ "minute": d.minute, "late": d.late }),
                summary,
                ..TriggerEvent::default()
            })
        }
        "once" => t.spec.at.filter(|at| *at <= now).map(|at| TriggerEvent {
            on: "once".into(),
            key: format!("once:{at}"),
            at: now,
            payload: json!({ "at": at }),
            summary: "its time came".into(),
            ..TriggerEvent::default()
        }),
        _ => None,
    }
}

/// Why a trigger won't fire while it's like this: switched off, or its crew member paused. None: it's on.
pub(crate) fn off_words(name: &str, t: &Live) -> Option<String> {
    if !t.spec.on() {
        return Some(format!("it's off: it won't fire until wisp trigger on {name}"));
    }
    t.paused.then(|| "its crew member is paused: it won't fire until they're resumed".to_owned())
}

/// The next event a trigger makes itself, for a dry run: a schedule's next minute, a one-off's time, a hand fire.
/// None of them is in the event log, so `wisp trigger test` on a schedule tried nothing and printed "(none)".
fn own_next(t: &Live, now: i64) -> Option<TriggerEvent> {
    let at = match t.spec.on.as_str() {
        "schedule" => {
            let z = zone(&t.spec.tz);
            let at = wisp_automations_api::next_run(&wisp_automations_api::schedule_of(&t.spec.cron).ok()?, now, &z)?;
            let when = jiff::Timestamp::from_millisecond(at)
                .map_or_else(|_| at.to_string(), |ts| ts.to_zoned(z.0.clone()).strftime("%a %Y-%m-%d %H:%M %Z").to_string());
            let minute = wisp_automations_core::schedule::local_minute(at, &z);
            return Some(TriggerEvent {
                on: "schedule".into(),
                key: format!("schedule:{minute}"),
                at,
                payload: json!({ "minute": minute, "late": false }),
                summary: format!("its next run, {when}"),
                ..TriggerEvent::default()
            });
        }
        "once" => t.spec.at?,
        "manual" => now,
        _ => return None,
    };
    let (key, summary) = if t.spec.on == "once" { (format!("once:{at}"), "its time") } else { (format!("manual:{now}"), "fired by hand") };
    Some(TriggerEvent { on: t.spec.on.clone(), key, at, payload: json!({ "at": at }), summary: summary.into(), ..TriggerEvent::default() })
}

/// A durable event as a trigger sees it.
pub fn from_envelope(env: &EventEnvelope, by: Option<String>, depth: u32) -> TriggerEvent {
    let data = env.data();
    TriggerEvent {
        on: env.ty.clone(),
        key: env.key.clone().unwrap_or_else(|| format!("{}#{}", env.ty, env.durable_seq.unwrap_or(env.seq))),
        at: env.at,
        summary: summary_of(&env.ty, &data),
        subject: env.subject.clone(),
        by,
        depth: env.depth.max(depth),
        payload: data,
    }
}

/// A row of `events.tail` as a trigger event (the dry run reads the log).
/// An event `trigger why` was given: the trigger's shape (`{ on, payload }`, key and time made up when left out), or a
/// row as `wisp events tail --json` prints it (`{ type, data }`), which is what you'd paste.
fn event_of(v: Value) -> Result<TriggerEvent> {
    if v.get("on").is_none()
        && let Some(mut e) = from_row(&v)
    {
        // `{ type, payload }`, written by hand: its payload (from_row reads a row's `data`)
        if e.payload.is_null()
            && let Some(p) = v.get("payload")
        {
            e.payload = p.clone();
        }
        return Ok(e);
    }
    let mut v = v;
    if let Some(o) = v.as_object_mut() {
        o.entry("key").or_insert_with(|| json!("why"));
        o.entry("at").or_insert_with(|| json!(0));
        o.entry("payload").or_insert_with(|| json!({}));
    }
    serde_json::from_value(v)
        .map_err(|e| WireError::invalid(format!("event: {e} (give {{ on, payload }}, or an event from wisp events tail --json)")))
}

/// What a trigger does when it fires, in words.
fn target_words(s: &wisp_automations_api::TriggerSpec) -> String {
    use wisp_automations_api::Target;
    match s.target() {
        Target::Task(t) => format!("it starts the task {t}"),
        Target::Prompt(p) => format!("it starts a task: {}", p.chars().take(120).collect::<String>()),
        Target::Crew(m) => format!("it wakes {m}"),
        Target::Workflow(w) => format!("it runs the workflow {w}"),
        Target::FollowUp => "it follows up the event's task".to_owned(),
    }
}

pub fn from_row(v: &Value) -> Option<TriggerEvent> {
    let ty = v.get("type").or_else(|| v.get("ty")).and_then(Value::as_str)?.to_owned();
    let data = v.get("data").cloned().unwrap_or_default();
    let seq = v.get("seq").and_then(Value::as_u64).unwrap_or(0);
    Some(TriggerEvent {
        key: v.get("key").and_then(Value::as_str).map_or_else(|| format!("{ty}#{seq}"), str::to_owned),
        at: v.get("at").and_then(Value::as_i64).unwrap_or(0),
        summary: summary_of(&ty, &data),
        subject: v.get("subject").and_then(Value::as_str).map(str::to_owned),
        on: ty,
        payload: data,
        ..TriggerEvent::default()
    })
}

fn summary_of(ty: &str, data: &Value) -> String {
    let s = |k: &str| data.get(k).and_then(Value::as_str).filter(|s| !s.trim().is_empty());
    let what = s("summary").or_else(|| s("title")).or_else(|| s("text")).or_else(|| s("goal")).or_else(|| s("member")).unwrap_or("");
    let one: String = what.lines().next().unwrap_or("").chars().take(160).collect();
    if one.is_empty() { ty.to_owned() } else { format!("{ty}: {one}") }
}

/// Starts a job's target → the task (or run) it made.
async fn start(ctx: &Ctx, call: &Call, store: &Store, t: &Live, job: &Job) -> Result<String> {
    let by = format!("trigger:{}", t.name);
    let first = job.events.first().cloned().unwrap_or_default();
    let cwd = if t.spec.project.is_empty() {
        first.payload.get("cwd").and_then(Value::as_str).unwrap_or_default().to_owned()
    } else {
        t.spec.project.clone()
    };
    let text = |fallback: &str| {
        let p = if t.spec.prompt.trim().is_empty() { fallback.to_owned() } else { t.spec.prompt.clone() };
        core::fill(&p, job)
    };
    let id_of =
        |v: &Value| v.get("id").and_then(Value::as_str).or_else(|| v.pointer("/session/id").and_then(Value::as_str)).map(str::to_owned);
    let made = match t.spec.target() {
        Target::Task(task) => crate::run_by(ctx, call, store, task, &cwd, &by).await?,
        Target::Prompt(_) => {
            // never the server's own folder (v1 triggers.js: "Not a project folder: (none)")
            if cwd.is_empty() {
                return Err(WireError::invalid(format!(
                    "Not a project folder: (none). Trigger {} starts a task, so it needs spec.project, the folder it runs in",
                    t.name
                )));
            }
            let opt = |s: &str| (!s.is_empty()).then(|| s.to_owned());
            let mode = crate::mode_of(&t.spec.mode)?;
            // a worktree of its own, as v1 started every task (audit B #7: a trigger's runs edited your checkout)
            let set = ctx.setting(rt::WORKTREE_SETTING);
            let worktree = Some(rt::worktree_by_default(set.as_ref(), mode == Some(wisp_runtime_api::model::Mode::Plan)));
            let mut a = rt::StartArgs {
                prompt: text("{event.summary}"),
                // titled by what it does, as any task is (audit I15: every run of `tick` was "tick"); the trigger that
                // started it is the task's lineage and its ext
                title: None,
                cwd: Some(cwd.clone()),
                agent: opt(&t.spec.agent),
                model: opt(&t.spec.model),
                factory: opt(&t.spec.factory),
                mode,
                worktree,
                lineage: Lineage { triggered_by: Some(by.clone()), ..Lineage::default() },
                ext: [(wisp_automations_api::PLUGIN_ID.to_owned(), json!({ "trigger": t.name, "event": first.key }))].into_iter().collect(),
                ..rt::StartArgs::default()
            };
            crate::recurring_tree(&mut a, &by);
            let made = ctx.run::<rt::Create>(call, a).await?;
            serde_json::to_value(made).map_err(|e| WireError::internal(e.to_string()))?
        }
        Target::Crew(member) => wake(ctx, call, member, text("{event.summary}"), &cwd, &by).await?,
        Target::Workflow(w) => run_workflow(ctx, call, w, &first, &cwd, &by).await?,
        Target::FollowUp => {
            let Some(id) = first.subject.clone() else {
                return Err(WireError::invalid(format!("{} follows up the event's task, and {} names none", t.name, first.on)));
            };
            ctx.run::<rt::FollowUp>(
                call,
                rt::FollowUpArgs {
                    id: id.as_str().into(),
                    text: text("{event.summary}"),
                    queue: Some(true),
                    ..rt::FollowUpArgs::default()
                },
            )
            .await?;
            json!({ "id": id })
        }
    };
    if let Some(sid) = id_of(&made) {
        return Ok(sid);
    }
    // a crew member whose hands are full takes the job later, in their queue: not a failure (found on a team hub, ADR-0148)
    if let Some(q) = made.get("queued").and_then(Value::as_str) {
        let at = made.get("position").and_then(Value::as_u64).map_or_else(String::new, |p| p.to_string());
        return Err(WireError::new(wisp_kernel::Code::Conflict, format!("{QUEUED}{q}|{at}")));
    }
    Err(WireError::internal(format!("{} started, but its answer names no task: {made}", t.name)))
}

/// `crew.wake`: the member's job, in the trigger's folder when it has one, as the trigger's answer (`session.id` names its
/// task).
async fn wake(ctx: &Ctx, call: &Call, member: &str, why: String, cwd: &str, by: &str) -> Result<Value> {
    // the trigger's project, when it has one, is where the job works (ADR-0148): a hub's triager in the repo it names
    let cwd = (!cwd.is_empty()).then(|| cwd.to_owned());
    let a = wisp_crew_api::commands::WakeArgs { id: member.to_owned(), why, source: Some(by.to_owned()), cwd };
    let started = ctx.run::<wisp_crew_api::commands::Wake>(call, a).await?;
    serde_json::to_value(started).map_err(|e| WireError::internal(e.to_string()))
}

/// `workflows.run`: the event as its `event` input, in the trigger's folder when it has one (`id` names its task).
async fn run_workflow(ctx: &Ctx, call: &Call, name: &str, first: &TriggerEvent, cwd: &str, by: &str) -> Result<Value> {
    let inputs = [("event".to_owned(), core::event_scope(first)["event"].clone())].into_iter().collect();
    let a = wisp_workflows_api::RunArgs {
        name: name.to_owned(),
        inputs,
        project: (!cwd.is_empty()).then(|| cwd.to_owned()),
        // its run's task and steps carry the trigger: their own events never fire it again
        triggered_by: Some(by.to_owned()),
        ..Default::default()
    };
    let started = ctx.run::<wisp_workflows_api::Run>(call, a).await?;
    serde_json::to_value(started).map_err(|e| WireError::internal(e.to_string()))
}

/// Three failures in a row paused it: say so where you'll see it.
fn notify(ctx: &Ctx, name: &str, why: &str) {
    tracing::warn!(trigger = %name, "paused: {why}");
    if let Ok(n) = wisp_kernel::services::notify(ctx) {
        n.notice("toast", json!({ "kind": "trigger.paused", "trigger": name, "title": format!("Trigger {name} paused"), "body": format!("{why}. wisp trigger log {name} says what happened; wisp trigger resume {name} runs it again.") }), None);
    }
}

/// What says a run a trigger started ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Via {
    /// its task's fact (`task.finished`, a stopped turn) or its workflow's (`workflow.ended`)
    Turn,
    /// a crew member's report
    Crew,
    /// it's gone, whatever its target: its task was deleted
    Any,
}

/// How a run a trigger started looks at a tick.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RunLook {
    Going,
    /// its task is gone
    Gone,
    /// nothing runs, waits or is held on it
    Idle,
}

/// A task as a run: gone when there's no such task (any other read error: going, looked at again next tick), idle when
/// nothing runs, waits or is queued on it and its last turn isn't held (a turn waiting for the plan, a limit, trust).
pub(crate) fn look_of(
    t: std::result::Result<&wisp_runtime_api::model::Session, &WireError>,
    last: Option<&wisp_runtime_api::model::Turn>,
) -> RunLook {
    use wisp_runtime_api::model::SessionState;
    let t = match t {
        Ok(t) => t,
        Err(e) if e.code == wisp_kernel::Code::NotFound => return RunLook::Gone,
        Err(_) => return RunLook::Going,
    };
    let busy = matches!(t.state, SessionState::Running | SessionState::Waiting) || !t.queue.is_empty();
    if busy || last.is_some_and(|l| l.status.is_live()) { RunLook::Going } else { RunLook::Idle }
}

/// A run on another machine (a crew job in its sandbox: `<machine>|<task>`): `(machine, task)`. This wisp has no such
/// task, so a look here said "gone" and a tick logged a team's Linear triage "stopped before it finished" seconds after
/// it started (and its report, when it came, counted for nothing). It's read on its machine, as the crew reads its jobs.
pub(crate) fn on_other_machine(id: &str) -> Option<(&str, &str)> {
    id.split_once('|').filter(|(m, t)| !m.is_empty() && !t.is_empty())
}

/// `cmd` for `task` on `machine` (`machines.route`; a sandbox asleep is woken for it).
async fn routed<C: wisp_kernel::Command>(ctx: &Ctx, call: &Call, machine: &str, args: Value) -> Result<C::Out> {
    let r = wisp_machines_api::RouteArgs {
        id: Some(machine.to_owned()),
        cmd: C::ID.to_owned(),
        args,
        mid: format!("automations-{}", wisp_kernel::ids::uuid7()),
    };
    let v = ctx.run::<wisp_machines_api::Route>(call, r).await?;
    serde_json::from_value(v).map_err(|e| WireError::internal(format!("{}: {e}", C::ID)))
}

async fn run_look(ctx: &Ctx, call: &Call, id: &str) -> RunLook {
    let (got, turns) = if let Some((machine, task)) = on_other_machine(id) {
        let got = routed::<rt::Get>(ctx, call, machine, json!({ "id": task })).await;
        if look_of(got.as_ref(), None) != RunLook::Idle {
            return look_of(got.as_ref(), None);
        }
        (got, routed::<rt::Turns>(ctx, call, machine, json!({ "id": task, "limit": 1 })).await)
    } else {
        let got = ctx.run::<rt::Get>(call, rt::IdArgs { id: id.into() }).await;
        if look_of(got.as_ref(), None) != RunLook::Idle {
            return look_of(got.as_ref(), None);
        }
        let turns = ctx.run::<rt::Turns>(call, rt::TurnsArgs { id: id.into(), before: None, limit: Some(1), masked: None }).await;
        (got, turns)
    };
    // idle by its state: its last turn says whether it's held
    match turns {
        Ok(turns) => look_of(got.as_ref(), turns.last()),
        Err(_) => RunLook::Going,
    }
}

/// The run's outcome from a `task.finished` / `task.failed` payload.
pub fn outcome_of(ty: &str, data: &Value) -> Outcome {
    Outcome {
        failed: ty == "task.failed" || data.get("status").and_then(Value::as_str) == Some("error"),
        why: if ty == "task.failed" { data.get("text").and_then(Value::as_str).unwrap_or_default().to_owned() } else { String::new() },
        quiet: data.get("quiet").and_then(Value::as_bool).unwrap_or(false),
        // a turn stopped (`turn.ended`, status stopped) ends its run, and isn't a failure
        stopped: ty == "turn.ended" && data.get("status").and_then(Value::as_str) == Some("stopped"),
        cost: data.get("costUsd").and_then(Value::as_f64).unwrap_or(0.0),
    }
}

pub type Shared = Arc<Engine>;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod wake_tests {
    use super::*;

    fn live(on: &str, cron: &str, at: Option<i64>) -> Live {
        let spec = TriggerSpec { on: on.into(), cron: cron.into(), tz: "UTC".into(), at, ..TriggerSpec::default() };
        Live { name: "t".into(), spec, from: "trigger".into(), paused: false, full_auto: false }
    }

    /// ADR-0148: what a grid box asleep wakes for. A polled trigger's next poll, a schedule's next minute, a one-off still
    /// to come, a batch window closing: the earliest. A webhook (or an event the feed brings) is on no clock.
    #[test]
    fn a_trigger_wakes_the_box_for_its_poll_its_schedule_its_one_off_or_its_batch() {
        let now = 1_795_000_000_000; // a minute's start is :00
        let st = State::default();
        assert_eq!(wakes_at(&live("webhook", "", None), &st, now), None);
        let polled = State { next_poll_at: Some(now + 60_000), ..State::default() };
        assert_eq!(wakes_at(&live("issue.opened", "", None), &polled, now), Some(now + 60_000));
        let hourly = wakes_at(&live("schedule", "0 * * * *", None), &st, now).unwrap();
        assert!(hourly > now && hourly <= now + 3_600_000 && hourly % 3_600_000 == 0, "{hourly}");
        assert_eq!(wakes_at(&live("once", "", Some(now + 5_000)), &st, now), Some(now + 5_000));
        assert_eq!(wakes_at(&live("once", "", Some(now - 5_000)), &st, now), None, "a one-off gone by");
        let batched = State { next_poll_at: Some(now + 60_000), batch_due: Some(now + 10_000), ..State::default() };
        assert_eq!(wakes_at(&live("issue.opened", "", None), &batched, now), Some(now + 10_000), "the earliest");
    }

    /// A crew wake that queues is logged as queued, with its place in line, never as a failure.
    #[test]
    fn a_queued_crew_job_says_where_it_waits() {
        assert_eq!(queued_words("triager", "queued:job1|2"), "waits in triager's queue (#2 in line)");
        assert_eq!(queued_words("triager", "queued:job1|"), "waits in triager's queue");
    }

    /// An issue (or PR, CI) event polled for a trigger with a project passes its `project` filter: it came from there.
    /// One that names a project of its own keeps it, and is filtered as it says.
    #[test]
    fn a_polled_event_comes_from_its_triggers_project() {
        let spec = TriggerSpec { on: "issue.opened".into(), project: "/hub/repos/app/api".into(), ..TriggerSpec::default() };
        let issue = || TriggerEvent {
            on: "issue.opened".into(),
            key: "issue:1:opened".into(),
            payload: json!({ "number": 1 }),
            ..TriggerEvent::default()
        };
        assert!(!core::filters_pass(&spec, &issue()), "as the source says it, the project filter refuses it");
        let mut ev = issue();
        from_its_project(&spec, &mut ev);
        assert!(core::filters_pass(&spec, &ev));
        let mut elsewhere = TriggerEvent { payload: json!({ "cwd": "/elsewhere" }), ..issue() };
        from_its_project(&spec, &mut elsewhere);
        assert!(!core::filters_pass(&spec, &elsewhere), "its own folder stands");
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod why_tests {
    use super::*;

    /// ADR-0204, a real check: `trigger why --event` refused an event pasted from `wisp events tail --json`
    /// ("missing field `on`") and one written `{ on, payload }` ("missing field `key`").
    #[test]
    fn why_takes_an_event_as_the_log_prints_it_or_written_short() {
        let row = json!({ "type": "task.finished", "seq": 22, "data": { "status": "done", "cwd": "/r" }, "subject": "T1" });
        let e = event_of(row).unwrap();
        assert_eq!((e.on.as_str(), e.payload["status"].as_str(), e.subject.as_deref()), ("task.finished", Some("done"), Some("T1")));
        let mixed = event_of(json!({ "type": "task.finished", "payload": { "status": "done" } })).unwrap();
        assert_eq!(mixed.payload["status"], "done");
        let short = event_of(json!({ "on": "pr.opened", "payload": { "branch": "main" } })).unwrap();
        assert_eq!((short.on.as_str(), short.payload["branch"].as_str()), ("pr.opened", Some("main")));
        assert!(event_of(json!({ "payload": {} })).unwrap_err().message.contains("events tail --json"));
        let s = TriggerSpec { on: "task.finished".into(), prompt: "Review it".into(), ..TriggerSpec::default() };
        assert_eq!(target_words(&s), "it starts a task: Review it");
    }
}
