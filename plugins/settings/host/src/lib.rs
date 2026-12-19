//! wisp.settings: the user's way into the kernel's settings registry (`settings.list`, `.get`, `.set`).
//! It keeps nothing itself: values live in the registry, saved through the store. A v1 install's settings
//! come in through `wisp import` (ADR-0031), not here.

mod kind;
mod ui;

use std::sync::Arc;

use serde_json::Value;
use wisp_kernel::{Ctx, Manifest, Plugin, Result, Setup, WireError};
use wisp_settings_api::{self as api, key_of};

/// The user's change is committed before the answer: the store runs writes in order, so an awaited
/// empty write lands after the settings' own.
async fn durable(ctx: &Ctx) {
    if let Ok(store) = ctx.service::<wisp_store::Store>() {
        // write: best-effort an empty write as a barrier; it writes nothing, and the settings' own write reported its error
        let _ = store.write(|_| Ok(())).await;
    }
}

#[derive(Debug, Default)]
pub struct SettingsPlugin;

/// The retired Tool calls in chat setting: no plugin declares it any more, its saved value still reads.
const OLD_TOOL_CALLS: &str = "settings.chatToolCalls";
const CHAT_FEED: &str = "settings.chatFeed";

/// The feed's density a saved Tool calls value asks for: Detailed for Show all, when the feed was never set (the rest,
/// and no saved value, are Quiet: the default, nothing to write).
fn feed_from_tool_calls(old: Option<&Value>, feed: Option<&Value>) -> Option<&'static str> {
    (feed.is_none_or(Value::is_null) && old.and_then(Value::as_str) == Some("showAll")).then_some("detailed")
}

impl Plugin for SettingsPlugin {
    fn manifest(&self) -> Manifest {
        Manifest::embedded(include_str!("../wisp-plugin.json"))
    }

    fn setup(&self, s: &mut Setup) -> Result<()> {
        crate::ui::register(s);
        let k: Arc<dyn wisp_resources_api::ResourceKind> = Arc::new(kind::SettingKind { ctx: s.ctx() });
        s.contribute(&wisp_resources_api::RESOURCE_KIND, k);
        s.command::<api::List, _, _>(|ctx, _call, _a| async move { ctx.settings_list() });
        // a key no plugin declares and nothing holds is said, as Set says it (audit D5: `wisp settings get nope.key`
        // printed an empty line); a switched-off plugin's key (undeclared while it's off) still reads its value
        s.command::<api::Get, _, _>(|ctx, _call, a| async move {
            let key = key_of(&a.key).to_owned();
            match ctx.setting(&key) {
                Some(v) => Ok(v),
                None if ctx.settings_list()?.iter().any(|s| s.key == key) => Ok(Value::Null),
                None => Err(WireError::not_found(format!("no plugin declares the setting {key}"))),
            }
        });
        // Tool calls in chat (`settings.chatToolCalls`) gave way to the feed's density (ADR-0221, owner 2026-12-18): a
        // saved Show all reads as Detailed, the rest as Quiet (the default). Once: only while the feed is unset
        s.on_start(|ctx| async move {
            if let Some(v) = feed_from_tool_calls(ctx.setting(OLD_TOOL_CALLS).as_ref(), ctx.setting(CHAT_FEED).as_ref()) {
                ctx.set_setting(CHAT_FEED, Some(Value::from(v)))?;
                durable(&ctx).await;
            }
            Ok(())
        });
        s.command::<api::Set, _, _>(|ctx, _call, a| async move {
            let key = key_of(&a.key).to_owned();
            ctx.set_setting(&key, (!a.value.is_null()).then_some(a.value))?;
            durable(&ctx).await;
            ctx.settings_list()?.into_iter().find(|s| s.key == key).ok_or_else(|| WireError::not_found("No such setting."))
        });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_show_all_reads_as_detailed_once_the_rest_as_quiet() {
        let v = |s: &str| Value::from(s);
        assert_eq!(feed_from_tool_calls(Some(&v("showAll")), None), Some("detailed"));
        for quiet in ["hideSuccessful", "hideAll", "zen"] {
            assert_eq!(feed_from_tool_calls(Some(&v(quiet)), None), None, "{quiet}: Quiet, the default");
        }
        assert_eq!(feed_from_tool_calls(None, None), None, "never set: Quiet");
        assert_eq!(feed_from_tool_calls(Some(&v("showAll")), Some(&v("quiet"))), None, "the feed set since: never again");
    }

    #[test]
    fn manifest_is_valid() {
        assert_eq!(SettingsPlugin.manifest().id, "wisp.settings");
        assert_eq!(key_of("timeZone"), api::TIME_ZONE);
        assert_eq!(key_of("review.harness"), "review.harness");
    }
}
