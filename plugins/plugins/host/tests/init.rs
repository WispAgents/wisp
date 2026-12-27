//! ADR-0287: what a plugin keeps is its own, and `init.js` is a plugin made from one file.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::sync::Arc;

use serde_json::{Value, json};
use wisp_kernel::Caller;
use wisp_kernel::services::Paths;
use wisp_store::{Location, Store, SystemClock};
use wisp_testkit::TestApp;

fn plugin(id: &str) -> Caller {
    Caller { set: format!("plugin:{id}"), session: None, plugin: Some(id.to_owned()), surface: None }
}

#[tokio::test]
async fn init_js_is_loaded_changed_and_keeps_its_own_things() {
    let home = std::env::temp_dir().join(format!("wisp-init-{}", wisp_kernel::ids::uuid7()));
    std::fs::create_dir_all(&home).unwrap();
    let store = Store::open(Location::Memory, Arc::new(SystemClock)).unwrap();
    let k = TestApp::new().service(store).with(wisp_plugins::PluginsPlugin).service(Paths::new(&home)).start().await;
    let load = || k.call(Caller::user(), "plugins.init", json!({}));

    // none yet: it's made, and it runs
    assert_eq!(load().await.unwrap()["created"], json!(true));
    let ui = k.call(Caller::user(), "plugins.ui", json!({})).await.unwrap();
    assert_eq!(
        (ui[0]["plugin"].clone(), ui[0]["place"].clone(), ui[0]["adds"].clone()),
        (json!("user.init"), json!("shell.run"), json!(true))
    );
    assert!(ui[0]["module"].as_str().unwrap().contains("wisp.action("));

    // what it keeps
    let me = || plugin("user.init");
    let kept = |c: Caller| k.call(c, "plugins.kept", json!({ "name": "notes" }));
    assert_eq!(kept(me()).await.unwrap(), Value::Null);
    k.call(me(), "plugins.keep", json!({ "name": "notes", "value": ["a"] })).await.unwrap();
    assert_eq!(kept(me()).await.unwrap(), json!(["a"]));
    let big = "x".repeat(wisp_plugins::keep::LARGEST + 1);
    assert!(k.call(me(), "plugins.keep", json!({ "name": "big", "value": big })).await.is_err());
    // it's no one else's: not yours, not another plugin's
    assert_eq!(kept(Caller::user()).await.unwrap(), Value::Null);
    assert!(kept(plugin("user.other")).await.is_err());

    // changed, it's what runs next; a mistake in what it asks for leaves the one that runs
    std::fs::write(home.join("init.js"), "// may: runtime:create\nwisp.draw('csv', (b) => b.text);").unwrap();
    let got = load().await.unwrap();
    assert_eq!((got["created"].clone(), got["permissions"][4].clone()), (json!(false), json!("runtime:create")));
    std::fs::write(home.join("init.js"), "// may: everything\n").unwrap();
    assert!(load().await.is_err());
    let ui = k.call(Caller::user(), "plugins.ui", json!({})).await.unwrap();
    assert_eq!(ui[0]["draws"], json!(["csv"]));
    assert_eq!(kept(me()).await.unwrap(), json!(["a"]), "a new one still has what it kept");

    k.call(Caller::user(), "plugins.uninstall", json!({ "id": "user.init" })).await.unwrap();
    load().await.unwrap_err();
    std::fs::remove_file(home.join("init.js")).unwrap();
    load().await.unwrap();
    assert_eq!(kept(me()).await.unwrap(), Value::Null, "taken out, what it kept went too");
}
