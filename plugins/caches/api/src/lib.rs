//! wisp.caches contract (ADR-0219): the caches your tools make again when they need them (cargo's build output and
//! registry, pnpm's store, npm, Yarn, Gradle, Go, Playwright and Puppeteer browsers, Xcode's `DerivedData`, pip) as a
//! group in This computer → Space → Free up space, behind `caches.enabled` (off by default). The group is a
//! `machine.reclaim@1` pick group; Free runs `caches.clean`.

use serde::{Deserialize, Serialize};
use ts_rs::TS;
use wisp_kernel::Command;
use wisp_machine_api::this_mac::Freed;

pub const PLUGIN_ID: &str = "wisp.caches";
/// `caches.enabled`: off, nothing is measured and the group only offers its switch.
pub const SETTING: &str = "caches.enabled";
/// The reclaim group's kind.
pub const KIND: &str = "cache";

/// `caches.clean {ids}`: frees the caches named, each checked again now (a cache whose tool is running stays).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export, export_to = "caches/")]
pub struct CleanArgs {
    pub ids: Vec<String>,
}

#[derive(Debug)]
pub struct Clean;
impl Command for Clean {
    const ID: &'static str = "caches.clean";
    const PERMISSION: Option<&'static str> = Some("caches:clean");
    type Args = CleanArgs;
    type Out = Freed;
    fn args_ts() -> Option<String> {
        Some(<CleanArgs as ::ts_rs::TS>::inline(&::ts_rs::Config::default()))
    }
}
