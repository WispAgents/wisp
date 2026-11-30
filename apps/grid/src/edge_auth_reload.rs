//! The grid's sign-in settings as code (ADR-0152): grid.json's `auth` is read again, without a restart, on SIGHUP
//! (`systemctl reload wisp-grid`, which `wisp-grid auth apply` asks for), and put in force whole: its providers (their
//! secrets read again), `signup`, `allow`, `admins`, `teamSso`. A sign-in already on its way finishes with what it
//! started with. A file that doesn't load is refused and the settings in force stay.
//!
//! After each reload, and every hour, the offboarding sweep (`offboard.rs`) signs out whoever `allow` no longer lets in.
use std::sync::Arc;
use std::sync::atomic::Ordering;

use tokio_util::sync::CancellationToken;

use super::Grid;
use super::signin::AuthLive;
use crate::config::{AuthConfig, GridConfig, LoadOptions};
use crate::error::Result;

/// How often the sweep runs when nothing changed.
const SWEEP_EVERY: std::time::Duration = std::time::Duration::from_secs(3600);

impl Grid {
    /// `auth` (and its providers, from `cfg`) in force from now on, then the sweep: the handles it signed out.
    pub fn put_auth(&self, cfg: &GridConfig) -> Result<Vec<String>> {
        let providers = crate::auth::providers(cfg)?;
        self.teams.sso_on.store(cfg.auth.team_sso, Ordering::Relaxed);
        self.signin.swap(AuthLive { cfg: cfg.auth.clone(), providers });
        self.sweep_now(&cfg.auth)
    }

    /// grid.json read again (its folder, the environment): the handles the sweep signed out.
    pub fn reload_auth(&self) -> Result<Vec<String>> {
        let cfg = crate::config::load(LoadOptions { data_dir: Some(self.cfg.data_dir.clone()), ..LoadOptions::default() })?;
        let gone = self.put_auth(&cfg)?;
        tracing::info!(
            "grid: sign-in settings reloaded ({} providers, teamSso {}); {} signed out",
            self.signin.live().providers.len(),
            cfg.auth.team_sso,
            gone.len()
        );
        Ok(gone)
    }

    fn sweep_now(&self, auth: &AuthConfig) -> Result<Vec<String>> {
        let (gone, computers) = crate::offboard::sweep(&self.db, auth, self.clock.now_ms())?;
        for c in &computers {
            self.tunnels.close(c);
        }
        if !gone.is_empty() {
            tracing::info!("grid: signed out {} the allow list no longer lets in", gone.len());
        }
        Ok(gone)
    }

    /// SIGHUP reloads the sign-in settings; the sweep runs at start and every hour. Until `stop`.
    /// `stop` is borrowed: only unix moves a clone into the SIGHUP task, so a by-value token is
    /// unused on Windows and clippy's `needless_pass_by_value` fails the build there.
    pub(super) fn auth_loops(self: &Arc<Self>, stop: &CancellationToken) {
        let g = self.clone();
        let s = stop.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(SWEEP_EVERY);
            loop {
                tokio::select! {
                    () = s.cancelled() => return,
                    _ = tick.tick() => {
                        if let Err(e) = g.sweep_now(&g.signin.live().cfg) {
                            tracing::warn!("grid: the offboarding sweep failed: {e}");
                        }
                        // the audit log keeps `audit.keepDays` days (ADR-0153)
                        let keep = g.cfg.audit.as_ref().and_then(|a| a.keep_days).unwrap_or(crate::audit_log::KEEP_DAYS);
                        if let Err(e) = crate::audit_log::prune(&g.db, keep, g.clock.now_ms()) {
                            tracing::warn!("grid: pruning the audit log failed: {e}");
                        }
                    }
                }
            }
        });
        #[cfg(unix)]
        {
            let g = self.clone();
            let stop = stop.clone();
            tokio::spawn(async move {
                let Ok(mut hup) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::hangup()) else { return };
                loop {
                    tokio::select! {
                        () = stop.cancelled() => return,
                        got = hup.recv() => {
                            if got.is_none() {
                                return;
                            }
                            if let Err(e) = g.reload_auth() {
                                tracing::error!("grid: grid.json not reloaded, the settings in force stay: {e}");
                            }
                        }
                    }
                }
            });
        }
    }
}
