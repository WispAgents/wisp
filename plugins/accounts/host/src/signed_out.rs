//! `runtime.signedOut`: which harnesses a run would find signed out, told to `runtime.agents` so every picker (the app,
//! the browser, the terminal, an agent's `wisp_available`) offers Sign in before a turn fails for it. Outside users
//! moved a task to Claude or Codex on a grid box where neither had ever signed in: the picker showed both as ready, and
//! the turn's error was the first word of it (2026-12-24).
//!
//! The CLI's own status command says it. What it said stands for a while (`keep`), so opening a picker costs nothing;
//! a sign-in or sign-out from here is known at once.

use std::sync::Arc;
use std::time::{Duration, Instant};

use wisp_accounts_core::accounts;
use wisp_kernel::{BoxFuture, Ctx};
use wisp_runtime_api::Harness;
use wisp_runtime_api::points::SignedOut;

use crate::{Slot, State, lock, now};

/// How long an answer stands. Signed out is asked again soon: a sign-in made in a terminal must open the picker.
fn keep(on: Option<bool>) -> Duration {
    Duration::from_secs(match on {
        Some(true) => 600,
        Some(false) => 3,
        None => 30,
    })
}

/// What the default login of `agent` is, as its CLI, or a sign-in from here, just said.
pub(crate) fn note(st: &State, agent: &str, on: Option<bool>) {
    lock(&st.asked).insert(agent.to_owned(), (on, Instant::now()));
    // an answer only: a timeout or an output it can't read keeps what's known (a sign-in that ended done)
    if let Some(on) = on {
        let had = lock(&st.statuses).insert(agent.to_owned(), Some(on));
        if had != Some(Some(on)) {
            st.changed.notify_one();
        }
    }
}

/// Is the default login signed in: the kept answer, else its CLI asked now (once, however many ask).
pub(crate) async fn ask(st: &State, h: &dyn Harness, fresh: bool) -> Option<bool> {
    let agent = h.info().id.clone();
    let kept = |after: Option<Instant>| {
        let (on, at) = lock(&st.asked).get(&agent).copied()?;
        after.map_or_else(|| at.elapsed() < keep(on), |t| at >= t).then_some(on)
    };
    let came = Instant::now();
    if !fresh && let Some(on) = kept(None) {
        return on;
    }
    let turn = lock(&st.asking).entry(agent.clone()).or_default().clone();
    let _turn = turn.lock().await;
    // someone else's answer landed while this waited
    if let Some(on) = kept(Some(came)) {
        return on;
    }
    let said = crate::signin::ask_status(st, h, "").await.ok();
    let on = said.as_ref().and_then(|s| s.signed_in);
    // a sign-in or sign-out from here that ended while the CLI was answering is the newer word
    if let Some(on) = kept(Some(came)) {
        return on;
    }
    if let Some(s) = &said {
        crate::signin::keep_status(st, s).await;
    }
    note(st, &agent, on);
    on
}

/// A key in wisp's environment (a sandbox's are handed to it, not in the process's own) signs the CLI in without a login.
fn has_key(keys: &[String]) -> bool {
    keys.iter().any(|k| wisp_proc::var(k).is_some_and(|v| !v.is_empty()))
}

pub(crate) struct Logins {
    pub ctx: Ctx,
    pub slot: Slot,
}

impl SignedOut for Logins {
    fn turn_failed(&self, agent: &str) {
        if let Some(st) = self.slot.get() {
            lock(&st.asked).remove(agent);
        }
    }

    fn signed_out(&self, h: Arc<dyn Harness>, fresh: bool) -> BoxFuture<'static, bool> {
        let (ctx, st) = (self.ctx.clone(), self.slot.get().cloned());
        Box::pin(async move {
            let Some(st) = st else { return false };
            let Some(l) = h.login().filter(|l| !l.status.is_empty()) else { return false };
            if h.keys().is_some() || has_key(&l.keys) {
                return false;
            }
            // several accounts: a run you start takes one that works, and the picker shows each one's state
            let list = lock(&st.accounts).get(&h.info().id).cloned().unwrap_or_default();
            if !matches!(accounts::pick(&list, "", true, now(&ctx)).as_str(), "" | accounts::DEFAULT) {
                return false;
            }
            ask(&st, h.as_ref(), fresh).await == Some(false)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signed_out_is_asked_again_soon_and_signed_in_is_not() {
        assert!(keep(Some(false)) < Duration::from_secs(5), "a terminal sign-in shows at the next look");
        assert!(keep(Some(true)) > keep(None), "opening a picker doesn't start every CLI");
    }

    #[test]
    fn only_a_key_that_says_something_counts() {
        assert!(!has_key(&["WISP_TEST_NO_SUCH_KEY".to_owned()]));
        assert!(has_key(&["WISP_TEST_NO_SUCH_KEY".to_owned(), "PATH".to_owned()]));
        // a sandbox's keys are handed to its wisp, never in the process's own environment
        wisp_proc::set_env(vec![("WISP_TEST_HANDED_KEY".to_owned(), "k".to_owned())]);
        assert!(has_key(&["WISP_TEST_HANDED_KEY".to_owned()]));
    }
}
