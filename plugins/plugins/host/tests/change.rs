//! ADR-0230: a change an agent made to wisp, as its card has it: said in wisp's words from the folder, tried with reads
//! only, kept as it was shown, and changed again.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde_json::{Value, json};
use wisp_kernel::Caller;
use wisp_kernel::services::Paths;
use wisp_testkit::TestApp;

fn write(home: &std::path::Path, version: &str, permissions: &Value, look: &Value) {
    let d = home.join("plugins/calm");
    std::fs::create_dir_all(&d).unwrap();
    let m = json!({ "wispPlugin": 1, "id": "user.calm", "name": "Calm", "version": version, "api": "^1", "permissions": permissions,
        "contributes": { "look": look, "ui": [{ "id": "user.calm.page", "attachTo": { "id": "shell.side", "input": "pane" }, "component": "./ui.js", "title": "Calm" }] } });
    std::fs::write(d.join("wisp-plugin.json"), m.to_string()).unwrap();
    std::fs::write(d.join("ui.js"), "wisp.call('plugins.list', {}).then((l) => wisp.render(String(l.length)));").unwrap();
}

#[tokio::test]
async fn a_change_is_offered_tried_kept_and_changed_again() {
    let home = std::env::temp_dir().join(format!("wisp-change-{}", wisp_kernel::ids::uuid7()));
    std::fs::create_dir_all(&home).unwrap();
    let k = TestApp::new().with(wisp_plugins::PluginsPlugin).service(Paths::new(&home)).start().await;
    let me = Caller::user;
    write(&home, "1.0.0", &json!(["plugins:read"]), &json!({ "rows": "roomy" }));

    // it's only in its folder: the card says what it does, and nothing is on
    let o = k.call(me(), "plugins.offer", json!({ "id": "user.calm" })).await.unwrap();
    assert_eq!((o["name"].clone(), o["on"].clone(), o["problems"].clone()), (json!("Calm"), json!(false), json!([])), "{o}");
    let says: Vec<&str> = o["does"].as_array().unwrap().iter().map(|d| d["text"].as_str().unwrap()).collect();
    assert_eq!(says, ["Rows with more room", "A Calm page in the sidebar", "Reads your plugins. It can't change anything"]);
    assert!(o["ui"][0]["module"].as_str().unwrap().contains("wisp.render"));
    assert_eq!(k.call(me(), "plugins.styles", json!({})).await.unwrap(), json!([]));

    // tried: it reads what it asks for, and nothing else
    let run = |cmd: &str| k.call(me(), "plugins.try", json!({ "id": "user.calm", "cmd": cmd, "args": {} }));
    assert!(run("plugins.list").await.unwrap().is_array());
    assert!(run("plugins.nosuch").await.is_err());
    let no = run("plugins.setEnabled").await.unwrap_err();
    assert!(no.message.contains("may not"), "{}", no.message);
    write(&home, "1.0.0", &json!(["plugins:*"]), &json!({ "rows": "roomy" }));
    let no = run("plugins.setEnabled").await.unwrap_err();
    assert!(no.message.contains("until you keep it"), "{}", no.message);

    // kept: on, and its look worn though it isn't trusted
    k.call(me(), "plugins.setEnabled", json!({ "id": "user.calm", "enabled": true })).await.unwrap();
    let worn = k.call(me(), "plugins.styles", json!({})).await.unwrap();
    assert_eq!(worn, json!([{ "plugin": "user.calm", "partStyles": {}, "look": { "rows": "roomy" } }]));

    // changed again: what's on stays as it was kept until the new one is
    write(&home, "1.1.0", &json!([]), &json!({ "rows": "tight" }));
    let o = k.call(me(), "plugins.offer", json!({ "id": "user.calm" })).await.unwrap();
    assert_eq!((o["on"].clone(), o["newer"].clone()), (json!(false), json!(true)));
    assert_eq!(k.call(me(), "plugins.styles", json!({})).await.unwrap()[0]["look"]["rows"], "roomy");
    k.call(me(), "plugins.setEnabled", json!({ "id": "user.calm", "enabled": true })).await.unwrap();
    assert_eq!(k.call(me(), "plugins.styles", json!({})).await.unwrap()[0]["look"]["rows"], "tight");
    let o = k.call(me(), "plugins.offer", json!({ "id": "user.calm" })).await.unwrap();
    assert_eq!((o["on"].clone(), o["newer"].clone()), (json!(true), json!(false)));

    // an unreadable look is said, not kept
    write(&home, "1.2.0", &json!([]), &json!({ "dark": { "text": "#222222" } }));
    let no = k.call(me(), "plugins.offer", json!({ "id": "user.calm" })).await.unwrap_err();
    assert!(no.message.contains("can't be read"), "{}", no.message);
    assert!(k.call(me(), "plugins.offer", json!({ "id": "wisp.plugins" })).await.is_err());
    let _ = std::fs::remove_dir_all(&home);
}
