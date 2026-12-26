//! wisp.acp (ADR-0158): any agent that speaks the Agent Client Protocol as a harness, behind `acp.enabled` (off by
//! default, D-0023).
//!
//! - The `acp` resource kind (`acp:` in wisp.yml), kept as declared: name, command, args, env (secrets as
//!   `${secret:acp:<id>:<KEY>}`), where to get it, on or off.
//! - `runtime.harnesses@1`: each agent on is a harness (`harness.rs`) while the switch is on; a change asks the runtime
//!   to detect it again, so the picker and Settings → Agents show it at once.
//! - Settings → Agents' commands (`acp.*`): the registry, add (then a test), change, remove, test; and the rows it reads
//!   on `plugin:wisp.acp:agents`.
//! - Signing an agent in from wisp (`signin.rs`, ADR-0164): its own `authMethods`, without a terminal.

mod harness;
mod ops;
mod signin;
mod store;
mod test;

use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

use wisp_acp_api::{Add, List, PLUGIN, RESOURCE, Registry, Remove, SETTING, SignIn, SignInCancel, SignInInput, Test, Update};
use wisp_acp_core::AgentSpec;
use wisp_kernel::{BoxFuture, Call, Ctx, Manifest, Plugin, Result, Setup, WireError};
use wisp_resources_api::{KindInfo, Op, RESOURCE_KIND, Resource, ResourceKind, StoredKind, schema_of};
use wisp_runtime_api::events::TurnEnded;
use wisp_runtime_api::model::TurnStatus;
use wisp_runtime_api::{HARNESS_SOURCE, Harness, HarnessSource};

pub use harness::AcpHarness;

/// What the plugin holds while it runs.
pub(crate) struct State {
    pub(crate) ctx: Ctx,
    pub(crate) kind: Arc<StoredKind>,
    /// the harnesses as runs get them (secrets read), rebuilt on every apply
    pub(crate) harnesses: Mutex<Vec<Arc<AcpHarness>>>,
    /// agents being tested now
    pub(crate) testing: Mutex<std::collections::BTreeSet<String>>,
    /// the registry's last copy and when it was read
    pub(crate) registry: Mutex<Option<(i64, serde_json::Value)>>,
    /// sign-ins under way, or the last one that failed, by agent (ADR-0164)
    pub(crate) signing: Mutex<BTreeMap<String, signin::Flow>>,
}

impl State {
    pub(crate) fn on(&self) -> bool {
        self.ctx.setting(SETTING).and_then(|v| v.as_bool()).unwrap_or(false)
    }

    pub(crate) fn store(&self) -> Result<wisp_store::Store> {
        Ok(self.ctx.service::<wisp_store::Store>()?.as_ref().clone())
    }

    /// Every declared agent, as declared (secrets as written).
    pub(crate) async fn specs(&self) -> Vec<(String, AgentSpec)> {
        self.kind
            .specs()
            .await
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(id, v)| serde_json::from_value::<AgentSpec>(v).ok().map(|s| (id, s)))
            .collect()
    }

    pub(crate) async fn spec(&self, id: &str) -> Result<AgentSpec> {
        self.specs()
            .await
            .into_iter()
            .find(|(i, _)| i == id)
            .map(|(_, s)| s)
            .ok_or_else(|| WireError::not_found(format!("No ACP agent {id}")))
    }

    /// The harnesses read again from what's declared (secrets read, last tests): after an apply, a test, at start.
    pub(crate) async fn rebuild(&self) {
        let store = self.store().ok();
        let mut list = Vec::new();
        for (id, spec) in self.specs().await {
            if !spec.on() {
                continue;
            }
            let env = ops::reveal(&self.ctx, &id, &spec.env).await;
            let auth = ops::reveal_auth(&self.ctx, &id, &spec).await;
            let test = match &store {
                Some(s) => store::test_of(s, &id).await,
                None => None,
            };
            list.push(Arc::new(AcpHarness::new(&id, spec, env, test).with_auth(auth)));
        }
        *self.harnesses.lock().unwrap_or_else(PoisonError::into_inner) = list;
    }

    /// The runtime detects `id` (or every harness) again, so the picker and Settings → Agents show the change.
    pub(crate) fn redetect(&self, id: Option<&str>) {
        let ctx = self.ctx.clone();
        let fresh = Some(id.unwrap_or("all").to_owned());
        self.ctx.spawn(async move {
            let call = ctx.root_call();
            if let Err(e) = ctx
                .run::<wisp_runtime_api::commands::Agents>(
                    &call,
                    wisp_runtime_api::commands::AgentsArgs { fresh, ..wisp_runtime_api::commands::AgentsArgs::default() },
                )
                .await
            {
                tracing::warn!(error = %e.message, "acp: runtime.agents after a change");
            }
        });
    }
}

struct Source(Arc<State>);

impl HarnessSource for Source {
    fn harnesses(&self) -> Vec<Arc<dyn Harness>> {
        if !self.0.on() {
            return Vec::new();
        }
        self.0.harnesses.lock().unwrap_or_else(PoisonError::into_inner).iter().map(|h| h.clone() as Arc<dyn Harness>).collect()
    }
}

/// The `acp` kind: stored as declared; every apply rebuilds the harnesses and the rows.
struct AgentKind(Arc<State>);

impl ResourceKind for AgentKind {
    fn info(&self) -> KindInfo {
        self.0.kind.info()
    }
    fn read<'a>(&'a self, call: &'a Call) -> BoxFuture<'a, Result<Vec<Resource>>> {
        self.0.kind.read(call)
    }
    fn apply<'a>(&'a self, call: &'a Call, op: &'a Op) -> BoxFuture<'a, Result<()>> {
        Box::pin(async move {
            if let Some(p) = wisp_acp_core::spec::id_problem(&op.name) {
                return Err(WireError::invalid(p));
            }
            self.0.kind.apply(call, op).await?;
            self.0.rebuild().await;
            ops::test_untested(&self.0).await;
            ops::publish(&self.0).await;
            self.0.redetect(Some(&op.name));
            Ok(())
        })
    }
}

#[derive(Debug, Default)]
pub struct AcpPlugin;

impl Plugin for AcpPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::embedded(include_str!("../wisp-plugin.json"))
    }

    fn setup(&self, s: &mut Setup) -> Result<()> {
        let kind = Arc::new(StoredKind::new(
            KindInfo::new(RESOURCE, "acp", PLUGIN, schema_of::<AgentSpec>())
                .order(19)
                // a key belongs in secrets: `${env:…}` isn't filled into the stored row
                .secret_field("env"),
            s.ctx(),
        ));
        let st = Arc::new(State {
            ctx: s.ctx(),
            kind,
            harnesses: Mutex::default(),
            testing: Mutex::default(),
            registry: Mutex::default(),
            signing: Mutex::default(),
        });
        s.contribute(&RESOURCE_KIND, Arc::new(AgentKind(st.clone())) as Arc<dyn ResourceKind>);
        s.contribute(&HARNESS_SOURCE, Arc::new(Source(st.clone())) as Arc<dyn HarnessSource>);

        let c = st.clone();
        s.command::<List, _, _>(move |_ctx, _call, _a| {
            let st = c.clone();
            async move { Ok(ops::view(&st).await) }
        });
        let c = st.clone();
        s.command::<Registry, _, _>(move |_ctx, _call, a| {
            let st = c.clone();
            async move { Ok(ops::registry(&st, a.fresh == Some(true)).await) }
        });
        let c = st.clone();
        s.command::<Add, _, _>(move |_ctx, _call, a| {
            let st = c.clone();
            async move { ops::add(&st, a).await }
        });
        let c = st.clone();
        s.command::<Update, _, _>(move |_ctx, _call, a| {
            let st = c.clone();
            async move { ops::update(&st, a).await }
        });
        let c = st.clone();
        s.command::<Remove, _, _>(move |_ctx, _call, a| {
            let st = c.clone();
            async move { ops::remove(&st, &a.id).await }
        });
        let c = st.clone();
        s.command::<Test, _, _>(move |_ctx, _call, a| {
            let st = c.clone();
            async move { ops::test(&st, &a.id).await }
        });

        let c = st.clone();
        s.command::<SignIn, _, _>(move |_ctx, _call, a| {
            let st = c.clone();
            async move { signin::start(&st, a).await }
        });
        let c = st.clone();
        s.command::<SignInInput, _, _>(move |_ctx, _call, a| {
            let st = c.clone();
            async move { signin::input(&st, &a.id, &a.text).await }
        });
        let c = st.clone();
        s.command::<SignInCancel, _, _>(move |_ctx, _call, a| {
            let st = c.clone();
            async move { signin::cancel(&st, &a.id).await }
        });

        // a turn of one of its agents that failed (signed out since its last Test, or it wouldn't start): Test it again,
        // so its detail shows Sign in, or the fix, where the turn's card sends you (ADR-0164)
        let c = st.clone();
        s.on::<TurnEnded, _, _>(move |_ctx, e| {
            let st = c.clone();
            async move {
                if !retest_after(&e) || !st.on() {
                    return;
                }
                let ours = st.specs().await.iter().any(|(id, _)| *id == e.agent);
                if !ours || st.testing.lock().unwrap_or_else(PoisonError::into_inner).contains(&e.agent) {
                    return;
                }
                let st2 = st.clone();
                st.ctx.spawn(async move {
                    if let Err(err) = ops::test(&st2, &e.agent).await {
                        tracing::debug!(agent = %e.agent, error = %err.message, "acp: the test after a failed turn");
                    }
                });
            }
        });

        let start = st;
        s.on_start(move |ctx| async move {
            let store = ctx.service::<wisp_store::Store>()?.as_ref().clone();
            store::install(&store).map_err(WireError::from)?;
            start.kind.ensure()?;
            start.rebuild().await;
            ops::test_untested(&start).await;
            ops::publish(&start).await;
            // the switch: its harnesses come and go with it
            let w = start.clone();
            ctx.watch_setting(SETTING, move |_| {
                let st = w.clone();
                w.ctx.spawn(async move {
                    ops::test_untested(&st).await;
                    ops::publish(&st).await;
                    st.redetect(None);
                });
            });
            Ok(())
        });
        Ok(())
    }
}

/// A turn that ended in an error of its own (not stopped, not wisp's inner round) is worth a Test.
fn retest_after(e: &TurnEnded) -> bool {
    e.status == TurnStatus::Error && !e.interrupted && !e.inner
}

/// `${secret:…}` names an agent may read: its own (`acp:<id>:…`) or a formula's (`wisp secret set` names).
pub(crate) fn may_read(id: &str, name: &str) -> bool {
    name.strip_prefix(&format!("acp:{id}:")).is_some_and(|k| !k.is_empty()) || wisp_resources_api::secret_name_ok(name)
}

/// An agent's env, as the Test and a run get it.
pub(crate) type Env = BTreeMap<String, String>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_is_valid() {
        let m = AcpPlugin.manifest();
        assert_eq!(m.id, "wisp.acp", "{:?}", m.description);
    }

    #[test]
    fn only_a_turn_that_failed_by_itself_is_tested_again() {
        let ended = |status: &str, interrupted: bool, inner: bool| -> TurnEnded {
            serde_json::from_value(serde_json::json!({ "sessionId": "s", "turnId": "t", "status": status, "interrupted": interrupted,
                "inner": inner, "agent": "fakeacp", "model": "" }))
            .unwrap_or_else(|e| panic!("{e}"))
        };
        assert!(retest_after(&ended("error", false, false)));
        assert!(!retest_after(&ended("done", false, false)));
        assert!(!retest_after(&ended("error", true, false)), "stopped by the user");
        assert!(!retest_after(&ended("error", false, true)), "wisp's own inner round");
    }

    #[test]
    fn an_agent_reads_only_its_own_secrets_or_a_formulas() {
        assert!(may_read("gemini", "acp:gemini:GEMINI_API_KEY"));
        assert!(!may_read("gemini", "acp:goose:GOOSE_KEY"));
        assert!(!may_read("gemini", "connector:linear:token"));
    }
}
