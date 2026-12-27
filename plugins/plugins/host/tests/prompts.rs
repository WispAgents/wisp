//! ADR-0288: what a plugin does with a prompt, before a task is made or followed up. Only what a person typed.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde_json::json;
use wisp_kernel::Caller;
use wisp_kernel::services::Paths;
use wisp_runtime_api::commands::{FollowUpArgs, StartArgs};
use wisp_runtime_api::hooks::{BeforeCreate, BeforeFollowUp};
use wisp_testkit::TestApp;

#[tokio::test]
async fn a_rule_changes_or_refuses_what_you_type_and_nothing_else() {
    let home = std::env::temp_dir().join(format!("wisp-prompts-{}", wisp_kernel::ids::uuid7()));
    let d = home.join("plugins/house");
    std::fs::create_dir_all(&d).unwrap();
    let m = json!({ "wispPlugin": 1, "id": "user.house", "name": "House", "version": "1.0.0", "api": "^1",
        "contributes": { "prompts": { "rules": [{ "match": "^ship it$", "replace": "Open a PR" }, { "match": "force push", "refuse": "never" }] } } });
    std::fs::write(d.join("wisp-plugin.json"), m.to_string()).unwrap();
    let k = TestApp::new().with(wisp_plugins::PluginsPlugin).service(Paths::new(&home)).start().await;
    let ctx = k.ctx("wisp.plugins").unwrap();
    let start = |v: serde_json::Value| {
        let (ctx, a) = (ctx.clone(), serde_json::from_value::<StartArgs>(v).unwrap());
        async move { ctx.run_hook::<BeforeCreate>(&ctx.root_call(), a).await.map(|a| a.prompt) }
    };
    let next = |t: &str| {
        let (ctx, a) = (ctx.clone(), serde_json::from_value::<FollowUpArgs>(json!({ "id": "s", "text": t })).unwrap());
        async move { ctx.run_hook::<BeforeFollowUp>(&ctx.root_call(), a).await.map(|a| a.text) }
    };
    assert_eq!(start(json!({ "prompt": "ship it" })).await.unwrap(), "ship it", "it's off");

    k.call(Caller::user(), "plugins.setEnabled", json!({ "id": "user.house", "enabled": true, "mark": "folder" })).await.unwrap();
    assert_eq!(start(json!({ "prompt": "ship it" })).await.unwrap(), "Open a PR");
    assert_eq!(next("Ship it").await.unwrap(), "Open a PR");
    assert!(next("force push main").await.unwrap_err().message.contains("House: never"));
    assert_eq!(start(json!({ "prompt": "ship it", "parentId": "p" })).await.unwrap(), "ship it", "an agent's words are its own");
}
