//! A person's own grid box with sandboxes on (ADR-0192, *The phone starts sandboxes too*): with `sandbox.byoc` on, the
//! box runs `HubPlugins` (ADR-0148 §8: machines, people still denied `machines:*`), so its sandbox plugin keeps the
//! sandboxes it makes as peers and the phone starts them there. A plugin set is chosen at start, so turning the switch
//! either way restarts the box: wisp stops cleanly and exits [`RESTART_EXIT`], which the grid's hostd reads as "start me
//! again now", not as a crash.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use serde_json::Value;
use wisp_kernel::SettingsBackend;

use crate::groups::Group;

/// The switch (wisp.sandbox's `sandbox.byoc`).
pub const BYOC: &str = "sandbox.byoc";

/// `EX_TEMPFAIL`: the grid starts a box that exits with it again at once (apps/grid hostd `asks_restart`).
pub const RESTART_EXIT: i32 = 75;

/// How long a reply to the change has to leave before the box stops.
const SETTLE: Duration = Duration::from_millis(1500);

/// Whether the saved settings have the switch on.
pub fn on(saved: &[(String, Value)]) -> bool {
    saved.iter().any(|(k, v)| k == BYOC && v == &Value::Bool(true))
}

/// The plugin set a wisp starts with when nothing names one (`WISP_PLUGINS`): a box (a grid box, or a BYOC sandbox)
/// runs the box set, a hub's or a person's box with sandboxes on the hub set, anything else everything.
pub fn group(boxed: bool, hub: bool, own_sandboxes: bool) -> Group {
    match (boxed, hub || own_sandboxes) {
        (true, true) => Group::Hub,
        (true, false) => Group::Box,
        _ => Group::Default,
    }
}

/// The settings backend of a person's box: saves as the store's does, and once the switch moves off what the box
/// started with, stops the box (`ending`) to start it again with the other set (`restart`).
pub struct RestartOn {
    inner: Arc<dyn SettingsBackend>,
    started_on: bool,
    ending: Arc<tokio::sync::Notify>,
    restart: Arc<AtomicBool>,
}

impl RestartOn {
    pub fn new(inner: Arc<dyn SettingsBackend>, started_on: bool, ending: Arc<tokio::sync::Notify>, restart: Arc<AtomicBool>) -> Self {
        Self { inner, started_on, ending, restart }
    }
}

impl SettingsBackend for RestartOn {
    fn load(&self) -> Vec<(String, Value)> {
        self.inner.load()
    }

    fn save(&self, key: &str, value: Option<&Value>, device: bool) {
        self.inner.save(key, value, device);
        if key != BYOC || device || (value == Some(&Value::Bool(true))) == self.started_on {
            return;
        }
        // once: a second change before it stops changes nothing more
        if self.restart.swap(true, Ordering::SeqCst) {
            return;
        }
        tracing::info!("{BYOC} changed in this box: restarting it with the plugins that go with it");
        let ending = self.ending.clone();
        match tokio::runtime::Handle::try_current() {
            Ok(rt) => {
                rt.spawn(async move {
                    tokio::time::sleep(SETTLE).await;
                    ending.notify_one();
                });
            }
            Err(_) => ending.notify_one(),
        }
    }

    fn lock(&self, key: &str, lock: Option<(&str, &Value)>) {
        self.inner.lock(key, lock);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use serde_json::json;

    use super::*;

    #[derive(Default)]
    struct Saved(Mutex<Vec<(String, Option<Value>)>>);
    impl SettingsBackend for Saved {
        fn load(&self) -> Vec<(String, Value)> {
            Vec::new()
        }
        fn save(&self, key: &str, value: Option<&Value>, _device: bool) {
            self.0.lock().unwrap().push((key.to_owned(), value.cloned()));
        }
    }

    #[test]
    fn a_persons_box_runs_the_hub_set_only_with_sandboxes_on_and_a_laptop_is_never_a_box() {
        assert_eq!(group(true, false, false), Group::Box, "a person's box, switch off: as before");
        assert_eq!(group(true, false, true), Group::Hub, "switch on: machines, so it keeps its sandboxes");
        assert_eq!(group(true, true, false), Group::Hub, "a team's hub, as before");
        assert_eq!(group(false, false, true), Group::Default, "a laptop has everything whatever the switch");
        assert!(on(&[("sandbox.byoc".into(), json!(true))]));
        assert!(!on(&[("sandbox.byoc".into(), json!(false))]) && !on(&[("other".into(), json!(true))]) && !on(&[]));
    }

    #[tokio::test(start_paused = true)]
    async fn turning_the_switch_either_way_restarts_the_box_once_after_its_reply_and_other_settings_dont() {
        for started_on in [false, true] {
            let inner = Arc::new(Saved::default());
            let ending = Arc::new(tokio::sync::Notify::new());
            let restart = Arc::new(AtomicBool::new(false));
            let s = RestartOn::new(inner.clone(), started_on, ending.clone(), restart.clone());
            s.save("ui.theme", Some(&json!("dark")), false);
            s.save(BYOC, Some(&json!(started_on)), false);
            s.save(BYOC, Some(&json!(!started_on)), true);
            assert!(!restart.load(Ordering::SeqCst), "the same value, another key or a device setting: no restart");
            s.save(BYOC, Some(&json!(!started_on)), false);
            assert!(restart.load(Ordering::SeqCst));
            assert_eq!(inner.0.lock().unwrap().len(), 4, "every save still reaches the store");
            let stopped = tokio::time::timeout(Duration::from_secs(1), ending.notified()).await;
            assert!(stopped.is_err(), "not before its reply has left");
            tokio::time::timeout(Duration::from_secs(2), ending.notified()).await.expect("then it stops");
        }
    }
}
