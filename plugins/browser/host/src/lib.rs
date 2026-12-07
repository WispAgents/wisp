//! wisp.browser (ADR-0189): wisp for Chrome. A browser extension points at something on any web page and starts a
//! task from it. Behind `browser.enabled` (off by default, D-0023).
//!
//! - Pairing (`pair.rs`): the open routes the extension asks and collects its key with; Allow / Deny at wisp's screen;
//!   each paired browser speaks with `custom:browser-<id>` and its own key (`secrets.json`).
//! - What a paired browser calls (`compose.rs`): `browser.compose`, `browser.start`, `browser.task`.
//! - The rows Settings → Chrome and the pairing card read, on `plugin:wisp.browser:pairs` (`store.rs`).

mod compose;
mod pair;
mod store;

use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use wisp_browser_api::{Allow, ComposeCmd, Deny, Empty, PLUGIN_ID, Pairs, PairsCmd, Revoke, SETTING_ON, Start, Task};
use wisp_kernel::http::{OPEN, Route};
use wisp_kernel::{Ctx, Manifest, Plugin, Result, Setup, WireError};
use wisp_runtime_api::events::{SessionDeleted, TurnActivity};
use wisp_runtime_api::model::Activity;

pub(crate) fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the plugin holds while it runs.
pub(crate) struct State {
    ctx: OnceLock<Ctx>,
    /// each asking browser's own secret, by request id (memory only: a restart ends the request)
    pub(crate) claims: Mutex<HashMap<String, String>>,
    /// a pairing changed: long polls for the answer wake
    pub(crate) changed: tokio::sync::Notify,
    /// tasks started from a browser: only their cards may be read
    pub(crate) started: Mutex<HashSet<String>>,
    /// what each of those is doing now (its last tool step)
    pub(crate) doing: Mutex<HashMap<String, String>>,
    /// one of those changed: card waits wake
    pub(crate) task_changed: tokio::sync::Notify,
}

impl State {
    fn ctx(&self) -> Result<&Ctx> {
        self.ctx.get().ok_or_else(|| WireError::unavailable("wisp for Chrome is starting"))
    }
    pub(crate) fn on(&self) -> bool {
        self.ctx()
            .ok()
            .and_then(|c| c.setting(SETTING_ON))
            .and_then(|v| v.as_bool().or_else(|| v.as_str().map(|s| s == "on")))
            .unwrap_or(false)
    }
    pub(crate) fn store(&self) -> Result<wisp_store::Store> {
        Ok(self.ctx()?.service::<wisp_store::Store>()?.as_ref().clone())
    }
    pub(crate) fn now(&self) -> i64 {
        self.ctx().ok().and_then(|c| c.clock().ok()).map_or(0, |c| c.now_ms())
    }
}

/// The paired browser a call speaks for (`custom:browser-<id>`), if any.
fn pair_of(call: &wisp_kernel::Call) -> Option<String> {
    call.caller().set.strip_prefix("custom:browser-").map(str::to_owned)
}

/// A browser's calls refuse while the switch is off (its set stays, so turning it on again needs no new pairing).
fn must_be_on(st: &State) -> Result<()> {
    if st.on() { Ok(()) } else { Err(WireError::forbidden("wisp for Chrome is off: turn it on in wisp, Settings → Chrome.")) }
}

/// What a tool step says on the card: its label and file ("Edit src/pricing/Card.tsx"). A label that quotes a .env value
/// (its `hide` ranges, ADR-0050) never leaves: the file alone then.
fn step_words(a: &Activity) -> Option<String> {
    let Activity::Tool { label, file, hide, .. } = a else { return None };
    let label = if hide.get("label").is_some_and(|r| !r.is_empty()) { "" } else { label.as_str() };
    let words = match file {
        Some(f) if !label.contains(f.as_str()) => format!("{label} {f}"),
        _ => label.to_owned(),
    };
    let words = wisp_browser_core::part(&words, 90);
    (!words.is_empty()).then_some(words)
}

#[derive(Debug, Default)]
pub struct BrowserPlugin;

impl Plugin for BrowserPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::embedded(include_str!("../wisp-plugin.json"))
    }

    #[allow(clippy::too_many_lines)] // one registration per command and route, read top to bottom
    fn setup(&self, s: &mut Setup) -> Result<()> {
        let st = Arc::new(State {
            ctx: OnceLock::new(),
            claims: Mutex::default(),
            changed: tokio::sync::Notify::new(),
            started: Mutex::default(),
            doing: Mutex::default(),
            task_changed: tokio::sync::Notify::new(),
        });
        let _ = st.ctx.set(s.ctx());

        let a = st.clone();
        s.route(Route {
            method: "POST",
            pattern: "/browser/pair",
            permission: OPEN,
            doc: true,
            summary: "wisp for Chrome asks to pair (an extension's Origin only; the person at wisp allows it)",
            raw: false,
            max_body: Some(4096),
            handler: Arc::new(move |ctx, _call, req| {
                let st = a.clone();
                Box::pin(async move { pair::ask(ctx, st, req).await })
            }),
        });
        let c = st.clone();
        s.route(Route {
            method: "GET",
            pattern: "/browser/pair/:id",
            permission: OPEN,
            doc: true,
            summary: "Where a pairing request stands; its key once allowed (x-wisp-pair-secret; ?wait=1 waits up to 25 s)",
            raw: false,
            max_body: None,
            handler: Arc::new(move |ctx, _call, req| {
                let st = c.clone();
                Box::pin(async move { pair::claim(ctx, st, req).await })
            }),
        });

        let x = st.clone();
        s.command::<ComposeCmd, _, _>(move |ctx, _call, a| {
            let st = x.clone();
            async move {
                must_be_on(&st)?;
                compose::compose(ctx, st, a.url).await
            }
        });
        let x = st.clone();
        s.command::<Start, _, _>(move |ctx, call, a| {
            let st = x.clone();
            async move {
                must_be_on(&st)?;
                touch(&st, &call).await;
                compose::start(ctx, st, &call, pair_of(&call), a).await
            }
        });
        let x = st.clone();
        s.command::<Task, _, _>(move |ctx, _call, a| {
            let st = x.clone();
            async move {
                must_be_on(&st)?;
                compose::task(ctx, st, a.id, a.after).await
            }
        });
        let x = st.clone();
        s.command::<PairsCmd, _, _>(move |_ctx, _call, _a| {
            let st = x.clone();
            async move {
                let now = st.now();
                let pairs = store::pairs(&st.store()?)
                    .await
                    .map_err(|e| WireError::internal(e.to_string()))?
                    .into_iter()
                    .filter(|p| !wisp_browser_core::stale(p, now))
                    .collect();
                Ok(Pairs { enabled: st.on(), pairs })
            }
        });
        let x = st.clone();
        s.command::<Allow, _, _>(move |ctx, call, a| pair::allow(ctx, x.clone(), call, a.id));
        let x = st.clone();
        s.command::<Deny, _, _>(move |_ctx, call, a| {
            let st = x.clone();
            async move {
                pair::deny(st, call, a.id).await?;
                Ok(Empty {})
            }
        });
        let x = st.clone();
        s.command::<Revoke, _, _>(move |ctx, call, a| {
            let st = x.clone();
            async move {
                // a paired browser removes itself (Disconnect in Chrome), never another
                if let Some(me) = pair_of(&call)
                    && me != a.id
                {
                    return Err(WireError::forbidden("A browser can only disconnect itself."));
                }
                pair::revoke(&ctx, &st, &a.id).await?;
                Ok(Empty {})
            }
        });

        // a card's words: the task's last tool step; any change wakes the cards waiting
        let x = st.clone();
        s.on::<TurnActivity, _, _>(move |_ctx, e| {
            let st = x.clone();
            async move {
                let id = e.session_id.as_str();
                if !lock(&st.started).contains(id) {
                    return;
                }
                if let Some(w) = e.items.iter().rev().find_map(|step| step_words(&step.activity)) {
                    lock(&st.doing).insert(id.to_owned(), w);
                }
                st.task_changed.notify_waiters();
            }
        });
        let x = st.clone();
        s.on::<wisp_runtime_api::events::SessionChanged, _, _>(move |_ctx, e| {
            let st = x.clone();
            async move {
                if lock(&st.started).contains(e.id.as_str()) {
                    st.task_changed.notify_waiters();
                }
            }
        });
        let x = st.clone();
        s.on::<SessionDeleted, _, _>(move |_ctx, e| {
            let st = x.clone();
            async move {
                lock(&st.started).remove(e.id.as_str());
                lock(&st.doing).remove(e.id.as_str());
                st.task_changed.notify_waiters();
            }
        });

        let x = st.clone();
        s.on_start(move |ctx| async move {
            let store = ctx.service::<wisp_store::Store>()?.as_ref().clone();
            store::install(&store).map_err(|e| WireError::internal(e.to_string()))?;
            pair::load(&ctx, &x).await?;
            tracing::debug!(plugin = PLUGIN_ID, "browser: ready");
            Ok(())
        });
        Ok(())
    }
}

/// A browser's last call, for Settings → Chrome (at most once a minute per browser).
async fn touch(st: &State, call: &wisp_kernel::Call) {
    let Some(id) = pair_of(call) else { return };
    let Ok(store) = st.store() else { return };
    let now = st.now();
    if let Ok(rows) = store::pairs(&store).await
        && let Some(mut p) = rows.into_iter().find(|p| p.id == id)
        && now - p.last_used > 60_000
    {
        p.last_used = now;
        let _ = store::put(&store, &p).await;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn manifest_is_valid() {
        let m = BrowserPlugin.manifest();
        assert_eq!(m.id, PLUGIN_ID);
        assert!(m.validate().is_ok(), "{:?}", m.validate());
    }

    #[test]
    fn a_card_says_the_tool_and_its_file_once_and_never_a_hidden_label() {
        let tool = serde_json::to_value(wisp_runtime_api::model::ToolKind::default()).unwrap();
        let step = |v: serde_json::Value| -> Activity {
            let mut o = serde_json::json!({ "kind": "tool", "tool": tool });
            o.as_object_mut().unwrap().extend(v.as_object().unwrap().clone());
            serde_json::from_value(o).unwrap()
        };
        assert_eq!(step_words(&step(serde_json::json!({ "label": "Edit", "file": "src/a.ts" }))).as_deref(), Some("Edit src/a.ts"));
        assert_eq!(
            step_words(&step(serde_json::json!({ "label": "Read src/a.ts", "file": "src/a.ts" }))).as_deref(),
            Some("Read src/a.ts")
        );
        let hidden = step(serde_json::json!({ "label": "echo sk-live-123", "file": "run.sh", "hide": { "label": [[5, 16]] } }));
        assert_eq!(step_words(&hidden).as_deref(), Some("run.sh"));
        assert_eq!(step_words(&Activity::Text { text: "hi".into(), hide: vec![] }), None);
    }
}
