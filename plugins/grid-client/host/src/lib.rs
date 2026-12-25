//! wisp.grid-client (plan §7.2.2, ADR-0010, 0038, 0041): wisp and a wisp Grid.
//!
//! - **Sign in** (`signin.rs`): RFC 8628's device flow; the token in secrets; the cloud box as a machine.
//! - **Accounts** (`accounts.rs`, ADR-0061): several (grid, account) sign-ins, one current; switch, sign out of one.
//! - **Transports** (`transport.rs`): `grid` (a cloud box: watched without waking, woken by real use) and
//!   `grid-tunnel` (another of your computers, through the tunnel it holds), for wisp.machines.
//! - **This computer** (`computer.rs`): `wisp computer on|off|status`, the tunnel it holds open, redials.
//! - **wisp Cloud** (`cloud.rs`): the `wisp-cloud` share destination, my shares, fetching links, imports
//!   and "update available".
//!
//! It reaches other plugins only through their api crates and commands (machines.*, share.destination@1).
//! The grid's HTTP goes through its own client (`net.rs`, as wisp.machines does): it streams (the sync
//! stream through a box) and upgrades (the tunnel), which the kernel's whole-body net service doesn't.
//!
//! resources: data-only (the account signed in to and what was imported: a sign-in is the device flow,
//! never declared in a formula; a box or computer as code is wisp.machine's `machine` kind (ADR-0028)).

// `Failing<T>` is the transport contract's result (machines-api): a failure carries its hint; rare, never hot
#![allow(clippy::result_large_err)]

mod accounts;
mod calls;
mod cloud;
pub mod computer;
mod github_token;
mod hooks;
mod hub_peers;
mod hubs;
mod keys;
mod net;
mod page_socket;
mod peers;
mod phone;
pub mod preview;
mod publish;
mod sandboxes;
mod signin;
mod state;
mod transport;
mod view;

use std::sync::{Arc, OnceLock};

use wisp_grid_client_api as api;
use wisp_kernel::{Manifest, Plugin, Result, Setup, WireError};
use wisp_machines_api::{TRANSPORT, Transport};
use wisp_share_api::{DESTINATION, ShareDestination};
use wisp_store::Store;

pub use state::St;
pub use transport::GridTransport;

type Slot = Arc<OnceLock<Arc<St>>>;

fn st(slot: &Slot) -> Result<Arc<St>> {
    slot.get().cloned().ok_or_else(|| WireError::unavailable("wisp.grid-client is starting"))
}

/// A destination that waits for the plugin to start.
struct LazyCloud(Slot);

impl ShareDestination for LazyCloud {
    fn id(&self) -> &'static str {
        "wisp-cloud"
    }
    fn label(&self) -> &'static str {
        "wisp Cloud"
    }
    fn ready(&self) -> wisp_kernel::BoxFuture<'static, std::result::Result<(), String>> {
        match self.0.get() {
            Some(s) => cloud::Cloud(s.clone()).ready(),
            None => Box::pin(async { Err("wisp Cloud is starting".to_owned()) }),
        }
    }
    fn send(&self, out: wisp_share_api::Outgoing) -> wisp_kernel::BoxFuture<'static, Result<serde_json::Value>> {
        match self.0.get() {
            Some(s) => cloud::Cloud(s.clone()).send(out),
            None => Box::pin(async { Err(WireError::unavailable("wisp Cloud is starting")) }),
        }
    }
}

#[derive(Debug, Default)]
pub struct GridClientPlugin;

macro_rules! on {
    ($s:expr, $slot:expr, $cmd:ty, |$st:ident, $a:ident| $body:expr) => {{
        let slot = $slot.clone();
        $s.command::<$cmd, _, _>(move |_ctx, _call, $a| {
            let slot = slot.clone();
            async move {
                let $st = st(&slot)?;
                let kept = $st.clone();
                let out = $body.await;
                // Settings → Cloud's row follows every change
                if !<$cmd as wisp_kernel::Command>::READ_ONLY {
                    crate::view::publish(&kept);
                }
                out
            }
        });
    }};
}

impl Plugin for GridClientPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::embedded(include_str!("../wisp-plugin.json"))
    }

    fn setup(&self, s: &mut Setup) -> Result<()> {
        let slot: Slot = Arc::new(OnceLock::new());
        let client = net::client(false);
        for tunnel in [false, true] {
            let t: Arc<dyn Transport> = Arc::new(transport::GridTransport { tunnel, client: client.clone() });
            s.contribute(&TRANSPORT, t);
        }
        let d: Arc<dyn ShareDestination> = Arc::new(LazyCloud(slot.clone()));
        s.contribute(&DESTINATION, d);
        publish::provide(s, &slot);
        on!(s, slot, api::SignInCmd, |st, a| signin::start(&st, &a));
        on!(s, slot, api::SignInGet, |st, a| async move { signin::get(&st, &a.id) });
        on!(s, slot, api::SignInCancel, |st, a| async move { signin::cancel(&st, &a.id) });
        on!(s, slot, api::StatusCmd, |st, _a| async move { Ok(status(&st)) });
        on!(s, slot, api::SignOut, |st, _a| async move {
            signin::sign_out(&st).await?;
            Ok(status(&st))
        });
        on!(s, slot, api::AccountList, |st, _a| async move { Ok::<_, WireError>(st.accounts().infos()) });
        on!(s, slot, api::AccountSwitch, |st, a| async move {
            accounts::switch(&st, &a.key).await?;
            Ok(status(&st))
        });
        on!(s, slot, api::AccountRemove, |st, a| async move {
            accounts::remove(&st, &a.key).await?;
            Ok(status(&st))
        });
        on!(s, slot, api::Computer, |st, a| computer::set(&st, a.on, a.name));
        on!(s, slot, api::Shares, |st, _a| async move { cloud::mine(&st).await });
        on!(s, slot, api::Access, |st, a| async move { cloud::access(&st, &a).await });
        on!(s, slot, api::Revoke, |st, a| async move { cloud::revoke(&st, &a.id).await });
        on!(s, slot, api::Fetch, |st, a| async move { cloud::fetch(&st, &a.link, a.password.as_deref()).await });
        on!(s, slot, api::Imported, |st, a| async move { cloud::imported(&st, &a.link, a.version).await });
        on!(s, slot, api::Updates, |st, _a| async move { cloud::updates(&st).await });
        on!(s, slot, api::SandboxNew, |st, a| async move { sandboxes::create(&st, &a.name).await });
        on!(s, slot, api::SandboxList, |st, _a| async move { sandboxes::list(&st).await });
        on!(s, slot, api::SandboxRemove, |st, a| async move { sandboxes::remove(&st, &a.id).await });
        on!(s, slot, api::SandboxInfo, |st, _a| async move { sandboxes::info(&st).await });
        on!(s, slot, api::SandboxLogin, |st, a| async move { sandboxes::login(&st, &a).await });
        on!(s, slot, api::SandboxLogout, |st, a| async move { sandboxes::logout(&st, &a).await });
        on!(s, slot, api::SandboxEnv, |st, a| async move { sandboxes::env(&st, &a).await });
        on!(s, slot, api::Teams, |st, a| async move {
            let v = sandboxes::teams(&st, &a).await?;
            // a new team has a hub; one you left (rm yourself) doesn't: the machines list follows
            if matches!(a.op.as_str(), "new" | "create" | "rm" | "remove") {
                calls::warn("the hubs of your teams", hub_peers::sync_hubs(&st).await);
            }
            Ok::<_, WireError>(v)
        });
        on!(s, slot, api::Hubs, |st, _a| async move { hubs::list(&st).await });
        on!(s, slot, api::Hub, |st, a| async move { hubs::hub(&st, &a).await });
        on!(s, slot, api::HubInvite, |st, a| async move { hubs::invite(&st, &a).await });
        on!(s, slot, api::HubKeyCreate, |st, a| async move { hubs::key_create(&st, &a).await });
        on!(s, slot, api::HubSecretSet, |st, a| async move { hubs::secret_set(&st, &a).await });
        on!(s, slot, api::HubCall, |st, a| async move { hubs::call(&st, &a).await });
        on!(s, slot, api::HubHookCreate, |st, a| async move { hubs::hook_create(&st, &a).await });
        on!(s, slot, api::HubSsoSet, |st, a| async move { hubs::sso_set(&st, &a).await });
        on!(s, slot, api::HubScimToken, |st, a| async move { hubs::scim_token(&st, &a).await });
        on!(s, slot, api::GridUsers, |st, _a| async move { hubs::users(&st).await });
        on!(s, slot, api::GridUserSet, |st, a| async move { hubs::user_set(&st, &a).await });
        on!(s, slot, api::GridAudit, |st, a| async move { hubs::audit(&st, &a).await });
        on!(s, slot, api::KeyList, |st, _a| async move { keys::list(&st).await });
        on!(s, slot, api::KeyCreate, |st, a| async move { keys::create(&st, &a.name).await });
        on!(s, slot, api::KeyRevoke, |st, a| async move { keys::revoke(&st, &a.id).await });
        on!(s, slot, api::PhonePairCmd, |st, _a| async move { keys::phone_pair(&st).await });
        on!(s, slot, api::HookList, |st, a| async move { hooks::list(&st, &a.trigger).await });
        on!(s, slot, api::HookCreate, |st, a| async move { hooks::create(&st, &a.trigger).await });
        on!(s, slot, api::HookRevoke, |st, a| async move { hooks::revoke(&st, &a.id).await });
        on!(s, slot, api::GuestList, |st, _a| async move { hooks::guests(&st).await });
        on!(s, slot, api::GuestCreate, |st, a| async move { hooks::guest_create(&st, &a.task).await });
        on!(s, slot, api::GuestRevoke, |st, a| async move { hooks::guest_revoke(&st, &a.id).await });
        on!(s, slot, api::PhoneAppGet, |st, _a| async move { phone::get(&st).await });
        on!(s, slot, api::PhoneAppJoin, |st, a| async move { phone::join(&st, &a).await });
        on!(s, slot, api::Reply, |st, a| async move { Ok::<_, WireError>(computer::reply(&st, &a).await) });
        s.on_start(move |ctx| async move {
            let store = ctx.service::<Store>()?.as_ref().clone();
            state::install(&store).map_err(|e| WireError::internal(e.to_string()))?;
            view::install(&store).map_err(|e| WireError::internal(e.to_string()))?;
            let st = St::load(ctx, store).await?;
            let _ = slot.set(st.clone());
            computer::resume(&st).await;
            view::publish(&st);
            // a team hub's box keeps its GitHub App token fresh for gh and git (ADR-0148 §8e)
            github_token::start(&st);
            let st2 = st.clone();
            st.ctx.spawn(async move {
                calls::warn("the account's computers", peers::sync_computers(&st2).await);
                calls::warn("the hubs of your teams", hub_peers::sync_hubs(&st2).await);
                calls::warn("telling the grid of a sign-out", accounts::tell_pending(&st2).await);
                peers::keep_in_sync(&st2).await;
            });
            Ok(())
        });
        Ok(())
    }
}

/// The current account (signed in, where, as whom), this computer on its grid, and every account.
pub(crate) fn status(st: &St) -> api::Status {
    let all = st.accounts();
    let a = all.current();
    api::Status {
        signed_in: a.is_some(),
        grid: a.map(|a| a.grid.clone()).unwrap_or_default(),
        handle: a.map(|a| a.handle.clone()).unwrap_or_default(),
        machine: a.map(|a| a.machine.clone()).unwrap_or_default(),
        computer: computer::view(st),
        accounts: all.infos(),
        preview: st.preview.clone(),
        home: st.home.clone(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manifest_is_valid() {
        assert_eq!(GridClientPlugin.manifest().id, api::PLUGIN);
    }
}
