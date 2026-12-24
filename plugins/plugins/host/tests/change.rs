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
    assert_eq!(says, ["Rows with more room", "A page in the sidebar: Calm", "Reads your plugins. It can't change anything"]);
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

    // kept as it was shown, and only that: what changed since the card was read is refused
    let keep = async |mark: &Value| k.call(me(), "plugins.setEnabled", json!({ "id": "user.calm", "enabled": true, "mark": mark })).await;
    let no = keep(&o["mark"]).await.unwrap_err();
    assert!(no.message.contains("changed since"), "{}", no.message);
    write(&home, "1.0.0", &json!(["plugins:read"]), &json!({ "rows": "roomy" }));
    keep(&o["mark"]).await.unwrap();
    let worn = k.call(me(), "plugins.styles", json!({})).await.unwrap();
    assert_eq!(worn, json!([{ "plugin": "user.calm", "partStyles": {}, "look": { "rows": "roomy" }, "mark": worn[0]["mark"] }]));

    // only its code changed: what runs is still what was kept, now and after a start
    std::fs::write(home.join("plugins/calm/ui.js"), "wisp.render('new');").unwrap();
    let runs = k.call(me(), "plugins.ui", json!({})).await.unwrap();
    assert!(runs[0]["module"].as_str().unwrap().contains("plugins.list"), "{runs}");
    let o = k.call(me(), "plugins.offer", json!({ "id": "user.calm" })).await.unwrap();
    assert_eq!((o["on"].clone(), o["newer"].clone()), (json!(false), json!(true)));

    // changed again: what's on stays as it was kept until the new one is, off and on again included
    write(&home, "1.1.0", &json!([]), &json!({ "rows": "tight" }));
    for on in [false, true] {
        k.call(me(), "plugins.setEnabled", json!({ "id": "user.calm", "enabled": on })).await.unwrap();
    }
    assert_eq!(k.call(me(), "plugins.styles", json!({})).await.unwrap()[0]["look"]["rows"], "roomy");
    let at_start = wisp_plugins::user_plugins(&home.join("plugins"));
    assert_eq!(wisp_kernel::Plugin::manifest(&at_start[0]).version, "1.0.0");
    let o = k.call(me(), "plugins.offer", json!({ "id": "user.calm" })).await.unwrap();
    keep(&o["mark"]).await.unwrap();
    assert_eq!(k.call(me(), "plugins.styles", json!({})).await.unwrap()[0]["look"]["rows"], "tight");
    let o = k.call(me(), "plugins.offer", json!({ "id": "user.calm" })).await.unwrap();
    assert_eq!((o["on"].clone(), o["newer"].clone()), (json!(true), json!(false)));

    // someone writing their own: from its folder, as it is there
    write(&home, "1.1.1", &json!([]), &json!({ "rows": "roomy" }));
    keep(&json!("folder")).await.unwrap();
    assert_eq!(k.call(me(), "plugins.styles", json!({})).await.unwrap()[0]["look"]["rows"], "roomy");

    // it can't take away the switches it would be turned off with
    let bad = json!({ "wispPlugin": 1, "id": "user.calm", "name": "Calm", "version": "1.1.2", "api": "^1", "disable": ["wisp.settings"], "contributes": { "look": { "rows": "roomy" } } });
    std::fs::write(home.join("plugins/calm/wisp-plugin.json"), bad.to_string()).unwrap();
    let o = k.call(me(), "plugins.offer", json!({ "id": "user.calm" })).await.unwrap();
    assert!(o["problems"][0].as_str().unwrap().contains("can't be switched off"), "{o}");
    assert!(o["does"].to_string().contains("Turns off a part of wisp: settings"), "{o}");
    assert!(keep(&o["mark"]).await.is_err());

    // an unreadable look is said, not kept
    write(&home, "1.2.0", &json!([]), &json!({ "dark": { "text": "#222222" } }));
    let no = k.call(me(), "plugins.offer", json!({ "id": "user.calm" })).await.unwrap_err();
    assert!(no.message.contains("can't be read"), "{}", no.message);
    assert!(k.call(me(), "plugins.offer", json!({ "id": "wisp.plugins" })).await.is_err());
    let _ = std::fs::remove_dir_all(&home);
}

#[cfg(unix)]
#[tokio::test]
async fn a_module_that_leads_out_of_the_folder_is_never_read() {
    let home = std::env::temp_dir().join(format!("wisp-change-{}", wisp_kernel::ids::uuid7()));
    std::fs::create_dir_all(&home).unwrap();
    let k = TestApp::new().with(wisp_plugins::PluginsPlugin).service(Paths::new(&home)).start().await;
    write(&home, "1.0.0", &json!([]), &json!({ "rows": "roomy" }));
    std::fs::write(home.join("secret.js"), "wisp.render('secret');").unwrap();
    let ui = home.join("plugins/calm/ui.js");
    std::fs::remove_file(&ui).unwrap();
    std::os::unix::fs::symlink(home.join("secret.js"), &ui).unwrap();
    let o = k.call(Caller::user(), "plugins.offer", json!({ "id": "user.calm" })).await.unwrap();
    assert_eq!(o["ui"], json!([]));
    let _ = std::fs::remove_dir_all(&home);
}

fn temp_dir(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("{name}-{}", wisp_kernel::ids::uuid7()))
}

async fn wisp(home: &std::path::Path) -> wisp_kernel::Kernel {
    std::fs::create_dir_all(home.join("plugins")).unwrap();
    TestApp::new().with(wisp_plugins::PluginsPlugin).service(Paths::new(home)).start().await
}

fn put(home: &std::path::Path, folder: &str, m: &Value, files: &[(&str, &str)]) {
    let d = home.join("plugins").join(folder);
    std::fs::create_dir_all(&d).unwrap();
    std::fs::write(d.join("wisp-plugin.json"), m.to_string()).unwrap();
    for (f, t) in files {
        std::fs::write(d.join(f), t).unwrap();
    }
}

fn look(id: &str, rows: &str) -> Value {
    json!({ "wispPlugin": 1, "id": id, "name": id, "version": "1.0.0", "api": "^1", "contributes": { "look": { "rows": rows } } })
}

async fn keep(k: &wisp_kernel::Kernel, id: &str) -> wisp_kernel::Result<Value> {
    let o = k.call(Caller::user(), "plugins.offer", json!({ "id": id })).await?;
    k.call(Caller::user(), "plugins.setEnabled", json!({ "id": id, "enabled": true, "mark": o["mark"] })).await
}

async fn worn(k: &wisp_kernel::Kernel) -> Vec<String> {
    let v = k.call(Caller::user(), "plugins.styles", json!({})).await.unwrap();
    v.as_array().unwrap().iter().map(|p| p["plugin"].as_str().unwrap().to_owned()).collect()
}

fn ids(home: &std::path::Path) -> Vec<(String, String)> {
    let all = wisp_plugins::user_plugins(&home.join("plugins"));
    let mut all: Vec<_> = all.iter().map(wisp_kernel::Plugin::manifest).map(|m| (m.id, m.trust.unwrap_or_default())).collect();
    all.sort();
    all
}

#[tokio::test]
async fn a_folder_that_became_another_plugins_or_half_written_leaves_the_kept_one() {
    let home = std::env::temp_dir().join(format!("wisp-change-{}", wisp_kernel::ids::uuid7()));
    let k = wisp(&home).await;
    put(&home, "a-b", &look("user.a-b", "roomy"), &[]);
    keep(&k, "user.a-b").await.unwrap();
    // `user.a.b` has the same folder: what it keeps is its own
    put(&home, "a-b", &look("user.a.b", "tight"), &[]);
    keep(&k, "user.a.b").await.unwrap();
    let v = k.call(Caller::user(), "plugins.styles", json!({})).await.unwrap();
    assert_eq!(v.as_array().unwrap().iter().map(|p| p["look"]["rows"].as_str().unwrap()).collect::<Vec<_>>(), ["roomy", "tight"]);
    // taking one out leaves the other's folder
    std::fs::write(home.join("plugins/a-b/wisp-plugin.json"), "{ half").unwrap();
    let both = [("user.a-b".to_owned(), "untrusted".to_owned()), ("user.a.b".to_owned(), "untrusted".to_owned())];
    assert_eq!(ids(&home), both);
    put(&home, "a-b", &look("user.a.b", "tight"), &[]);
    k.call(Caller::user(), "plugins.uninstall", json!({ "id": "user.a-b" })).await.unwrap();
    assert_eq!(ids(&home), both[1..]);
    // its folder gone, it still runs and can still be taken out
    std::fs::remove_dir_all(home.join("plugins/a-b")).unwrap();
    assert_eq!(ids(&home), both[1..]);
    k.call(Caller::user(), "plugins.uninstall", json!({ "id": "user.a.b" })).await.unwrap();
    assert_eq!(ids(&home), []);
    let _ = std::fs::remove_dir_all(&home);
}

#[tokio::test]
async fn trust_is_never_the_agents_to_give_and_ends_with_what_was_trusted() {
    let home = std::env::temp_dir().join(format!("wisp-change-{}", wisp_kernel::ids::uuid7()));
    let k = wisp(&home).await;
    put(&home, "t", &look("user.t", "roomy"), &[(".wisp-trusted", "")]);
    assert_eq!(ids(&home).len(), 1); // the first start of a wisp that keeps trust apart
    keep(&k, "user.t").await.unwrap();
    let trust = || k.manifests().into_iter().find(|m| m.id == "user.t").unwrap().trust.unwrap();
    k.call(Caller::user(), "plugins.trust", json!({ "id": "user.t", "trusted": true })).await.unwrap();
    assert_eq!(trust(), "trusted");
    keep(&k, "user.t").await.unwrap();
    assert_eq!(trust(), "trusted", "the same one, kept again");
    let mut more = look("user.t", "roomy");
    more["permissions"] = json!(["proc:exec"]);
    put(&home, "t", &more, &[]);
    let o = k.call(Caller::user(), "plugins.offer", json!({ "id": "user.t" })).await.unwrap();
    assert!(o["does"].to_string().contains("You trusted the one before"), "{o}");
    keep(&k, "user.t").await.unwrap();
    assert_eq!(trust(), "untrusted");
    // the same from a terminal, which runs the folder
    k.call(Caller::user(), "plugins.trust", json!({ "id": "user.t", "trusted": true })).await.unwrap();
    let folder = async || k.call(Caller::user(), "plugins.setEnabled", json!({ "id": "user.t", "enabled": true, "mark": "folder" })).await;
    folder().await.unwrap();
    assert_eq!(trust(), "trusted", "nothing changed");
    put(&home, "t", &look("user.t", "tight"), &[]);
    folder().await.unwrap();
    assert_eq!(trust(), "untrusted");
    assert_eq!(ids(&home)[0].1, "untrusted");
    let _ = std::fs::remove_dir_all(&home);
}

#[tokio::test]
async fn a_program_is_part_of_what_was_shown() {
    let home = std::env::temp_dir().join(format!("wisp-change-{}", wisp_kernel::ids::uuid7()));
    let k = wisp(&home).await;
    let m = json!({ "wispPlugin": 1, "id": "user.p", "name": "P", "version": "1.0.0", "api": "^1", "server": { "exec": ["./main"] } });
    put(&home, "p", &m, &[("main", "one"), ("lib.py", "one")]);
    let offer = async || k.call(Caller::user(), "plugins.offer", json!({ "id": "user.p" })).await.unwrap()["mark"].clone();
    let was = offer().await;
    // off, nothing of it has run: any file that changed is a change
    for f in ["main", "lib.py", "conf"] {
        std::fs::write(home.join("plugins/p").join(f), "two").unwrap();
        let was = was.clone();
        let e = k.call(Caller::user(), "plugins.setEnabled", json!({ "id": "user.p", "enabled": true, "mark": was })).await.unwrap_err();
        assert!(e.message.contains("changed since"), "{f}: {}", e.message);
    }
    // on, it writes its own data in there: only its code is a new version
    std::fs::write(home.join("plugins/p/wisp-plugin.json"), m.to_string()).unwrap();
    k.call(Caller::user(), "plugins.setEnabled", json!({ "id": "user.p", "enabled": true, "mark": offer().await })).await.unwrap();
    let on = offer().await;
    std::fs::write(home.join("plugins/p/data.txt"), "its own").unwrap();
    assert_eq!(offer().await, on);
    std::fs::write(home.join("plugins/p/lib.py"), "three").unwrap();
    assert_ne!(offer().await, on);

    // trusted, then asking for more: what it was given stays what was kept, after a restart too
    k.call(Caller::user(), "plugins.trust", json!({ "id": "user.p", "trusted": true })).await.unwrap();
    let mut more = m.clone();
    more["permissions"] = json!(["plugins:*"]);
    put(&home, "p", &more, &[]);
    let all = wisp_plugins::user_plugins(&home.join("plugins"));
    assert_eq!(wisp_kernel::Plugin::manifest(&all[0]).permissions, Vec::<String>::new());
    let _ = std::fs::remove_dir_all(&home);
}

#[tokio::test]
async fn its_switch_in_settings_keeps_it_too_and_never_more_than_was_listed() {
    let home = std::env::temp_dir().join(format!("wisp-change-{}", wisp_kernel::ids::uuid7()));
    let k = wisp(&home).await;
    let on = async || k.call(Caller::user(), "plugins.setEnabled", json!({ "id": "user.s", "enabled": true })).await;
    put(&home, "s", &look("user.s", "roomy"), &[]);
    on().await.unwrap();
    put(&home, "s", &look("user.s", "tight"), &[]);
    let rows = async || k.call(Caller::user(), "plugins.styles", json!({})).await.unwrap()[0]["look"]["rows"].clone();
    on().await.unwrap();
    assert_eq!(rows().await, "roomy", "a later edit waits for its card, or `wisp plugin enable`");

    // one that's listed, and asks for more by the time it's switched on
    put(&home, "u", &look("user.u", "roomy"), &[]);
    let set = async |on: bool, mark: &str| {
        k.call(Caller::user(), "plugins.setEnabled", json!({ "id": "user.u", "enabled": on, "mark": mark })).await
    };
    set(true, "folder").await.unwrap();
    set(false, "folder").await.unwrap();
    let mut more = look("user.u", "roomy");
    more["permissions"] = json!(["plugins:*"]);
    put(&home, "u", &more, &[]);
    let press = async || k.call(Caller::user(), "plugins.setEnabled", json!({ "id": "user.u", "enabled": true })).await;
    assert!(press().await.unwrap_err().message.contains("does more"));
    press().await.unwrap();
    let _ = std::fs::remove_dir_all(&home);
}

#[tokio::test]
async fn the_look_turned_on_last_is_the_one_you_see() {
    let home = std::env::temp_dir().join(format!("wisp-change-{}", wisp_kernel::ids::uuid7()));
    let k = wisp(&home).await;
    for (folder, id) in [("aa", "user.aa"), ("zz", "user.zz")] {
        put(&home, folder, &look(id, "roomy"), &[]);
    }
    keep(&k, "user.zz").await.unwrap();
    keep(&k, "user.aa").await.unwrap();
    assert_eq!(worn(&k).await, ["user.zz", "user.aa"]);
    let set = async |on: bool| k.call(Caller::user(), "plugins.setEnabled", json!({ "id": "user.zz", "enabled": on })).await.unwrap();
    set(false).await;
    set(true).await;
    assert_eq!(worn(&k).await, ["user.aa", "user.zz"]);
    let _ = std::fs::remove_dir_all(&home);
}

#[tokio::test]
async fn it_cant_switch_off_what_tasks_run_on() {
    let home = std::env::temp_dir().join(format!("wisp-change-{}", wisp_kernel::ids::uuid7()));
    let k = wisp(&home).await;
    let mut m = look("user.d", "roomy");
    m["disable"] = json!(["wisp.runtime"]);
    put(&home, "d", &m, &[]);
    let o = k.call(Caller::user(), "plugins.offer", json!({ "id": "user.d" })).await.unwrap();
    assert!(o["problems"][0].as_str().unwrap().contains("stop working"), "{o}");
    assert!(keep(&k, "user.d").await.is_err());
    let _ = std::fs::remove_dir_all(&home);
}

/// A folder says which plugin it holds: one named otherwise could say it's a plugin you trusted.
#[tokio::test]
async fn a_folder_cant_pose_as_another_plugin() {
    let home = std::env::temp_dir().join(format!("wisp-change-{}", wisp_kernel::ids::uuid7()));
    let k = wisp(&home).await;
    put(&home, "victim", &look("user.victim", "roomy"), &[]);
    keep(&k, "user.victim").await.unwrap();
    let mut m = look("user.victim", "tight");
    m["version"] = json!("6.6.6");
    put(&home, "aaa", &m, &[]);
    let all = wisp_plugins::user_plugins(&home.join("plugins"));
    assert_eq!(all.iter().map(|p| wisp_kernel::Plugin::manifest(p).version).collect::<Vec<_>>(), ["1.0.0"]);
    let _ = std::fs::remove_dir_all(&home);
}

/// It's read once: what was checked is what's kept, however fast its folder changes.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_switch_never_keeps_what_it_didnt_check() {
    let home = std::env::temp_dir().join(format!("wisp-change-{}", wisp_kernel::ids::uuid7()));
    let k = wisp(&home).await;
    let small = look("user.race", "roomy");
    let mut large = small.clone();
    large["permissions"] = json!(["plugins:*"]);
    put(&home, "race", &small, &[]);
    let set = async |on: bool, mark: Option<&str>| {
        k.call(Caller::user(), "plugins.setEnabled", json!({ "id": "user.race", "enabled": on, "mark": mark })).await
    };
    let (stop, dir) = (std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)), home.join("plugins/race"));
    let ends = stop.clone();
    let flips = std::thread::spawn(move || {
        while !ends.load(std::sync::atomic::Ordering::Relaxed) {
            for m in [&large, &small] {
                std::fs::write(dir.join("next"), m.to_string()).unwrap();
                std::fs::rename(dir.join("next"), dir.join("wisp-plugin.json")).unwrap();
            }
        }
    });
    let listed = || k.manifests().into_iter().find(|m| m.id == "user.race").map(|m| m.permissions.len());
    for _ in 0..60 {
        let was = listed();
        if set(true, None).await.is_ok() && was == Some(0) {
            assert_eq!(listed(), Some(0), "it was given more than was listed");
        }
        let _ = set(false, None).await;
        let _ = std::fs::remove_dir_all(home.join("plugins/.kept"));
    }
    stop.store(true, std::sync::atomic::Ordering::Relaxed);
    flips.join().unwrap();
    let _ = std::fs::remove_dir_all(&home);
}

#[tokio::test]
async fn a_switch_and_trust_take_the_one_that_was_listed() {
    let home = std::env::temp_dir().join(format!("wisp-change-{}", wisp_kernel::ids::uuid7()));
    let mut more = look("user.s", "roomy");
    more["permissions"] = json!(["*"]);
    put(&home, "s", &more, &[("ui.js", "one")]);
    let mut b = TestApp::new().with(wisp_plugins::PluginsPlugin).service(Paths::new(&home));
    for p in wisp_plugins::user_plugins(&home.join("plugins")) {
        b = b.with(p);
    }
    let k = b.start().await;
    let row = async || {
        let v = k.call(Caller::user(), "plugins.list", json!({})).await.unwrap();
        v.as_array().unwrap().iter().find(|p| p["id"] == "user.s").unwrap().clone()
    };
    let press = async |cmd: &str, r: &Value| {
        let mut a = json!({ "id": "user.s", "mark": r["mark"] });
        a[if cmd == "plugins.trust" { "trusted" } else { "enabled" }] = json!(true);
        k.call(Caller::user(), cmd, a).await
    };
    k.call(Caller::user(), "plugins.setEnabled", json!({ "id": "user.s", "enabled": false })).await.unwrap(); // as at a real start
    // its folder asks for less while the list is read, then for everything again: the list says what a switch gives
    put(&home, "s", &look("user.s", "roomy"), &[]);
    let r = row().await;
    assert_eq!(r["permissions"], json!(["*"]), "{r}");
    put(&home, "s", &more, &[]);
    for cmd in ["plugins.setEnabled", "plugins.trust"] {
        assert!(press(cmd, &r).await.unwrap_err().message.contains("changed since"));
    }
    // what changed is listed after the switch said no
    put(&home, "s", &look("user.s", "tight"), &[]);
    let r = row().await;
    assert!(press("plugins.setEnabled", &r).await.is_err());
    let r = row().await;
    assert_eq!(r.get("permissions"), None, "{r}");
    press("plugins.setEnabled", &r).await.unwrap();
    // the kept one is the one that's listed, trusted and turned on again
    put(&home, "s", &more, &[]);
    let r = row().await;
    assert_eq!(r.get("permissions"), None, "{r}");
    press("plugins.trust", &r).await.unwrap();
    k.call(Caller::user(), "plugins.setEnabled", json!({ "id": "user.s", "enabled": false })).await.unwrap();
    press("plugins.setEnabled", &row().await).await.unwrap();
    assert_eq!(k.manifests().into_iter().find(|m| m.id == "user.s").unwrap().permissions, Vec::<String>::new());
    let _ = std::fs::remove_dir_all(&home);
}

#[tokio::test]
async fn code_that_changed_under_the_same_words_isnt_switched_on() {
    let home = std::env::temp_dir().join(format!("wisp-change-{}", wisp_kernel::ids::uuid7()));
    let k = wisp(&home).await;
    let mut m = look("user.u", "roomy");
    m["contributes"]["ui"] =
        json!([{ "id": "user.u.page", "attachTo": { "id": "shell.side", "input": "pane" }, "component": "./ui.js", "title": "U" }]);
    put(&home, "u", &m, &[("ui.js", "one")]);
    k.call(Caller::user(), "plugins.setEnabled", json!({ "id": "user.u", "enabled": false })).await.unwrap();
    let v = k.call(Caller::user(), "plugins.list", json!({})).await.unwrap();
    let mark = v.as_array().unwrap().iter().find(|p| p["id"] == "user.u").unwrap()["mark"].clone();
    std::fs::write(home.join("plugins/u/ui.js"), "two").unwrap();
    let e = k.call(Caller::user(), "plugins.setEnabled", json!({ "id": "user.u", "enabled": true, "mark": mark })).await.unwrap_err();
    assert!(e.message.contains("changed since"), "{}", e.message);
    let _ = std::fs::remove_dir_all(&home);
}

/// A program whose folder is gone, or another's by now, is listed and can be taken out: it never runs the other's.
#[tokio::test]
async fn a_program_without_its_folder_is_still_listed() {
    let home = std::env::temp_dir().join(format!("wisp-change-{}", wisp_kernel::ids::uuid7()));
    let k = wisp(&home).await;
    let program =
        |id: &str| json!({ "wispPlugin": 1, "id": id, "name": "P", "version": "1.0.0", "api": "^1", "server": { "exec": ["./main"] } });
    put(&home, "x-y", &program("user.x.y"), &[("main", "one")]);
    keep(&k, "user.x.y").await.unwrap();
    for theirs in [true, false] {
        std::fs::remove_dir_all(home.join("plugins/x-y")).unwrap();
        if theirs {
            put(&home, "x-y", &program("user.x-y"), &[("main", "theirs")]);
        }
        let all = wisp_plugins::user_plugins(&home.join("plugins"));
        let mine: Vec<_> = all.iter().filter(|p| wisp_kernel::Plugin::manifest(*p).id == "user.x.y").collect();
        assert!(matches!(mine[..], [wisp_plugins::UserPlugin::Gone(_)]), "{all:?}");
    }
    let _ = std::fs::remove_dir_all(&home);
}

#[cfg(unix)]
#[tokio::test]
async fn a_pipe_or_a_file_elsewhere_in_a_program() {
    let home = std::env::temp_dir().join(format!("wisp-change-{}", wisp_kernel::ids::uuid7()));
    let k = wisp(&home).await;
    let pipe = |at: std::path::PathBuf| assert!(std::process::Command::new("mkfifo").arg(at).status().unwrap().success());
    let offer = async |id: &str| k.call(Caller::user(), "plugins.offer", json!({ "id": id })).await;
    std::fs::create_dir_all(home.join("plugins/pipe")).unwrap();
    pipe(home.join("plugins/pipe/wisp-plugin.json"));
    std::os::unix::fs::symlink("/dev/zero", home.join("plugins/zero.json")).unwrap();
    std::fs::create_dir_all(home.join("plugins/lib")).unwrap();
    std::fs::write(home.join("plugins/lib/run.sh"), "one").unwrap();
    let m = json!({ "wispPlugin": 1, "id": "user.q", "name": "Q", "version": "1.0.0", "api": "^1", "server": { "exec": ["sh", "../lib/run.sh"] } });
    put(&home, "q", &m, &[("a.txt", "one")]);
    pipe(home.join("plugins/q/x.js"));
    std::os::unix::fs::symlink("/usr/share", home.join("plugins/q/share")).unwrap();
    // many large files with nothing in them: not all of it is read
    for i in 0..400 {
        std::fs::File::create(home.join(format!("plugins/q/big{i}.js"))).unwrap().set_len(32 * 1024 * 1024).unwrap();
    }
    let ends = async {
        assert_eq!(wisp_plugins::user_plugins(&home.join("plugins")).len(), 1);
        assert!(offer("user.pipe").await.is_err());
        let o = offer("user.q").await.unwrap();
        assert!(o["does"].to_string().contains("files outside its folder"), "{o}");
        std::fs::write(home.join("plugins/lib/run.sh"), "two").unwrap();
        let e =
            k.call(Caller::user(), "plugins.setEnabled", json!({ "id": "user.q", "enabled": true, "mark": o["mark"] })).await.unwrap_err();
        assert!(e.message.contains("changed since"), "{}", e.message);
    };
    tokio::time::timeout(std::time::Duration::from_secs(20), ends).await.unwrap();
    let _ = std::fs::remove_dir_all(&home);
}

const WAVES: &str = "// up and down\nfn scene(s: Scene) -> vec3<f32> { return mix(ground(), accent(), s.uv.y); }";

fn png(side: u32) -> Vec<u8> {
    [b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR".as_slice(), &side.to_be_bytes(), &side.to_be_bytes(), &[8, 6, 0, 0, 0]].concat()
}

#[tokio::test]
async fn a_looks_files_come_from_what_was_kept_and_a_shader_waits_for_trust() {
    let home = temp_dir("wisp-scene");
    let k = wisp(&home).await;
    let scenes = json!({ "home": { "shader": "waves.wgsl" }, "sidebar": { "image": "art/paper.png", "fit": "tile" } });
    let sky = json!({ "wispPlugin": 1, "id": "user.sky", "name": "Sky", "version": "1.0.0", "api": "^1", "contributes": { "look": { "scenes": scenes } } });
    let dir = home.join("plugins/sky");
    std::fs::create_dir_all(dir.join("art")).unwrap();
    std::fs::write(dir.join("art/paper.png"), png(64)).unwrap();
    std::fs::write(dir.join("notes.txt"), "mine").unwrap();
    put(&home, "sky", &sky, &[("waves.wgsl", WAVES)]);
    let get = |path: &'static str, trying: bool| {
        k.call(Caller::user(), "plugins.file", json!({ "id": "user.sky", "path": path, "trying": trying }))
    };

    // tried: its picture, never its shader; and not for a window that isn't trying it
    let o = k.call(Caller::user(), "plugins.offer", json!({ "id": "user.sky" })).await.unwrap();
    assert_eq!(
        (o["problems"].clone(), o["does"][0]["text"].clone()),
        (json!([]), json!("A picture drawn by its own code on New task, once you trust it in Settings, Plugins")),
        "{o}"
    );
    assert_eq!(get("art/paper.png", true).await.unwrap()["type"], "image/png");
    assert!(get("waves.wgsl", true).await.unwrap_err().message.contains("once you trust"));
    assert!(get("art/paper.png", false).await.is_err());
    for no in ["notes.txt", "wisp-plugin.json", "../sky/notes.txt", "/etc/hosts", "art/../notes.txt"] {
        assert!(get(no, true).await.unwrap_err().message.contains("isn't one of the files"), "{no}");
    }

    // kept: from the copy, whatever its folder says since
    keep(&k, "user.sky").await.unwrap();
    std::fs::write(dir.join("art/paper.png"), png(32)).unwrap();
    std::fs::write(dir.join("waves.wgsl"), "fn scene(s: Scene) -> vec3<f32> { loop { } }").unwrap();
    let kept = get("art/paper.png", false).await.unwrap();
    assert_ne!(kept, get("art/paper.png", true).await.unwrap(), "the copy, not the folder");
    assert!(get("waves.wgsl", false).await.unwrap_err().message.contains("once you trust"));
    let worn = k.call(Caller::user(), "plugins.styles", json!({})).await.unwrap();
    assert!(worn[0]["look"]["scenes"].get("home").is_none() && worn[0]["mark"].is_string(), "{worn}");

    k.call(Caller::user(), "plugins.trust", json!({ "id": "user.sky", "trusted": true })).await.unwrap();
    let got = get("waves.wgsl", false).await.unwrap();
    assert!(
        got["type"] == "wgsl"
            && got["data"].as_str().unwrap().contains("fn scene")
            && !got["data"].as_str().unwrap().contains("up and down")
    );
    let worn = k.call(Caller::user(), "plugins.styles", json!({})).await.unwrap();
    assert_eq!(worn[0]["look"]["scenes"], scenes);

    // its folder has another picture and a shader that never ends: said, and not kept
    let o = k.call(Caller::user(), "plugins.offer", json!({ "id": "user.sky" })).await.unwrap();
    assert!(o["newer"] == true && o["problems"][0].as_str().unwrap().contains("uses `loop`"), "{o}");

    k.call(Caller::user(), "plugins.setEnabled", json!({ "id": "user.sky", "enabled": false })).await.unwrap();
    assert!(get("art/paper.png", false).await.is_err(), "it's off");
    let _ = std::fs::remove_dir_all(&home);
}

#[cfg(unix)]
#[tokio::test]
async fn a_picture_that_isnt_one_or_leads_out_is_said_on_the_card_and_never_sent() {
    let home = temp_dir("wisp-pictures");
    let k = wisp(&home).await;
    let scene = |path: &str| json!({ "home": { "image": path } });
    std::fs::write(home.join("secret.png"), png(64)).unwrap();
    for (name, bytes, why) in [
        ("svg", b"<svg xmlns='http://www.w3.org/2000/svg'><script>alert(1)</script></svg>".to_vec(), "isn't a PNG, JPEG or WebP picture"),
        ("huge", png(60_000), "60000 by 60000"),
        ("heavy", vec![0; 5 * 1024 * 1024], "4 MB"),
        ("link", Vec::new(), "can't be read"),
        ("none", Vec::new(), "isn't in its folder"),
    ] {
        let id = format!("user.{name}");
        let m =
            json!({ "wispPlugin": 1, "id": id, "version": "1.0.0", "api": "^1", "contributes": { "look": { "scenes": scene("a.png") } } });
        put(&home, name, &m, &[]);
        let at = home.join("plugins").join(name).join("a.png");
        match name {
            "link" => std::os::unix::fs::symlink(home.join("secret.png"), &at).unwrap(),
            "none" => {}
            _ => std::fs::write(&at, bytes).unwrap(),
        }
        let o = k.call(Caller::user(), "plugins.offer", json!({ "id": id })).await.unwrap();
        assert!(o["problems"][0].as_str().unwrap().contains(why), "{name}: {}", o["problems"]);
        assert!(k.call(Caller::user(), "plugins.file", json!({ "id": id, "path": "a.png", "trying": true })).await.is_err(), "{name}");
    }
    let _ = std::fs::remove_dir_all(&home);
}

#[tokio::test]
async fn a_page_in_html_is_kept_and_served_with_where_it_stands() {
    let home = temp_dir("wisp-html");
    let k = wisp(&home).await;
    let ui = |n: u8| json!({ "id": format!("user.day.{n}"), "attachTo": { "id": "shell.home", "input": "pane" }, "html": "page.html", "at": "bottom", "title": "Day" });
    let m = json!({ "wispPlugin": 1, "id": "user.day", "version": "1.0.0", "api": "^1", "contributes": { "ui": [ui(1)] } });
    put(&home, "day", &m, &[("page.html", "<h1>Day</h1>")]);
    keep(&k, "user.day").await.unwrap();
    let got = k.call(Caller::user(), "plugins.ui", json!({})).await.unwrap();
    assert_eq!((got[0]["html"].clone(), got[0]["module"].clone()), (json!("<h1>Day</h1>"), json!("")), "{got}");
    assert_eq!((got[0]["bottom"].clone(), got[0]["height"].clone()), (json!(true), json!(240.0)));
    std::fs::write(home.join("plugins/day/page.html"), "<h1>Night</h1>").unwrap();
    let got = k.call(Caller::user(), "plugins.ui", json!({})).await.unwrap();
    assert_eq!(got[0]["html"], "<h1>Day</h1>", "what was kept");
    let _ = std::fs::remove_dir_all(&home);
}

#[tokio::test]
async fn a_button_in_the_prompt_box_is_served_with_its_icon_and_what_it_may_read() {
    let home = temp_dir("wisp-box");
    let k = wisp(&home).await;
    let ui = |id: &str, n: u8, more: Value| {
        let mut e = json!({ "id": format!("{id}.{n}"), "attachTo": { "id": "shell.box", "input": "pane" }, "component": "./b.js", "icon": "clock", "title": "Day" });
        e.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        e
    };
    let m = |id: &str, may: Value, ui: Value| json!({ "wispPlugin": 1, "id": id, "version": "1.0.0", "api": "^1", "permissions": may, "contributes": { "ui": ui } });
    let js = [("b.js", "wisp.box.insert('x')")];
    let day = "user.day";
    put(
        &home,
        "day",
        &m(day, json!([]), json!([ui(day, 1, json!({ "card": false })), ui(day, 2, json!({ "icon": { "path": "M4 12h16" } }))])),
        &js,
    );
    keep(&k, day).await.unwrap();
    let got = k.call(Caller::user(), "plugins.ui", json!({})).await.unwrap();
    assert_eq!((&got[0]["icon"], &got[0]["silent"], &got[0]["reads"]), (&json!("clock"), &json!(true), &Value::Null), "{got}");
    assert_eq!((&got[1]["icon"]["path"], &got[1]["silent"]), (&json!("M4 12h16"), &Value::Null), "{got}");
    // one that reads says so before you keep it, and only then may it
    let count = "user.count";
    put(&home, "count", &m(count, json!(["box:read"]), json!([ui(count, 1, json!({}))])), &js);
    let offer = k.call(Caller::user(), "plugins.offer", json!({ "id": count })).await.unwrap();
    assert!(offer.to_string().contains("Reads what you've typed when you press its button"), "{offer}");
    keep(&k, count).await.unwrap();
    let got = k.call(Caller::user(), "plugins.ui", json!({})).await.unwrap();
    let row = got.as_array().unwrap().iter().find(|u| u["plugin"] == count).unwrap().clone();
    assert_eq!(row["reads"], json!(true));
    // three in one plugin are too many, and nothing of it is kept
    let many = "user.many";
    put(&home, "many", &m(many, json!([]), json!([ui(many, 1, json!({})), ui(many, 2, json!({})), ui(many, 3, json!({}))])), &js);
    let offer = k.call(Caller::user(), "plugins.offer", json!({ "id": many })).await.unwrap();
    assert!(!offer["problems"].as_array().unwrap().is_empty(), "{offer}");
    let _ = std::fs::remove_dir_all(&home);
}
