//! `wisp_plugin_check` (ADR-0048): a plugin validated without installing it, every problem at once.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::collections::BTreeMap;

use serde_json::{Value, json};
use wisp_kernel::CommandInfo;
use wisp_plugins_core::check::{Report, check, entries};

fn cmd(id: &str, permission: &str, read_only: bool) -> CommandInfo {
    CommandInfo {
        id: id.into(),
        plugin: "wisp.plugins".into(),
        title: Some("Which plugins this wisp has".into()),
        read_only,
        permission: permission.into(),
        args: None,
        ui_only: None,
    }
}

fn catalogue() -> Vec<CommandInfo> {
    vec![cmd("plugins.list", "plugins:read", true), cmd("plugins.setEnabled", "plugins:write", false)]
}

fn files(f: &[(&str, &str)]) -> BTreeMap<String, String> {
    f.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect()
}

fn pane(id: &str, perms: &Value) -> Value {
    json!({
        "wispPlugin": 1, "id": id, "name": "Mine", "version": "1.0.0", "api": "^1", "permissions": perms,
        "contributes": { "ui": [{ "id": format!("{id}.pane"), "attachTo": { "id": "shell.settings", "input": "pane" }, "component": "./ui.js#default", "title": "Mine" }] }
    })
}

#[test]
fn a_good_plugin_checks_ok_and_says_what_it_does_in_plain_words() {
    let ui = "wisp.on('go', () => wisp.call('plugins.list', {}).then((r) => wisp.render({ c: 'Text', k: [String(r.length)] })));\nwisp.render({ c: 'Button', p: { label: 'Go' }, on: 'go' });";
    let r = check(&pane("user.mine", &json!(["plugins:read"])), &files(&[("ui.js", ui)]), None, &catalogue());
    assert!(r.ok, "{}", r.text());
    let t = r.text();
    assert!(t.starts_with("ok: Mine (user.mine) would install. What it does:"), "{t}");
    assert!(t.contains("- shows a pane in Settings → Advanced “Mine”, drawn from ui.js"), "{t}");
    assert!(t.contains("- calls plugins.list (Which plugins this wisp has), which only reads"), "{t}");
    assert!(t.contains("- may run 1 command with \"plugins:read\""), "{t}");
}

#[test]
fn code_shows_only_where_its_entry_says_and_draws_with_its_permission() {
    let mut m = pane("user.mine", &json!([]));
    m["contributes"]["ui"][0]["attachTo"]["id"] = json!("shell.run");
    m["contributes"]["ui"][0]["draws"] = json!(["explain"]);
    let ui = "wisp.draw('explain', ({ text }) => text); wisp.foot([{ text: 'up' }]);";
    let all = check(&m, &files(&[("ui.js", ui)]), None, &catalogue()).problems.join("\n");
    assert!(all.contains("which needs \"runtime:turns\""), "{all}");
    assert!(all.contains("calls wisp.foot, which shows nothing until"), "{all}");
    m["permissions"] = json!(["runtime:turns"]);
    m["contributes"]["ui"][0]["shows"] = json!(["foot"]);
    let r = check(&m, &files(&[("ui.js", ui)]), None, &catalogue());
    assert!(r.text().contains("Draws code blocks in answers its own way: explain"), "{}", r.text());
    assert!(!r.problems.iter().any(|p| p.contains("ui.js") || p.contains("runtime:turns")), "{}", r.text());
}

#[test]
fn a_check_lists_every_problem_at_once() {
    let mut m = pane("acme.mine", &json!(["plugins:read"]));
    m["colour"] = json!("red");
    m["contributes"]["ui"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "id": "acme.mine.frame", "attachTo": { "id": "shell.frame", "input": "main" }, "component": "./ui.js#default" }));
    m["contributes"]["ui"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "id": "acme.mine.side", "attachTo": { "id": "shell.side", "input": "view" }, "component": "./side.js#default" }));
    let ui = "document.body.innerHTML = '<b>hi</b>';\nfetch('https://x.test');\nlocalStorage.x = 1;\nwisp.watch('t');\nwisp.render({ c: 'div', k: [{ c: 'Stack' }] });\nwisp.call('plugins.setEnabled', { id: 'x' });\nwisp.call('nope.cmd');";
    let r = check(&m, &files(&[("ui.js", ui)]), None, &catalogue());
    assert!(!r.ok);
    let t = r.text();
    let want = [
        "colour",                                // the kernel's checker: an unknown key, by path
        "id: acme.mine isn't a plugin of yours", // a user. id
        "\"shell.frame\" isn't where an untrusted plugin may show",
        "contributes.ui[2]: side.js isn't given", // a module that isn't passed
        "ui.js uses `document`",
        "ui.js calls fetch",
        "ui.js uses browser storage",
        "ui.js writes HTML",
        "ui.js uses wisp.watch: its wisp has only wisp.render, wisp.call, wisp.on, wisp.open",
        "ui.js names `div`, which isn't a kit component",
        "ui.js calls plugins.setEnabled, which needs \"plugins:write\": add it to permissions",
        "ui.js calls nope.cmd, which isn't a command wisp has",
    ];
    for w in want {
        assert!(t.contains(w), "missing “{w}” in:\n{t}");
    }
    assert!(t.starts_with(&format!("{} problems to fix in Mine (acme.mine):\n1. ", r.problems.len())), "{t}");
}

#[test]
fn a_look_and_blocks_are_checked_and_said() {
    let m = |block: &Value| {
        json!({ "wispPlugin": 1, "id": "user.b", "name": "B", "version": "1.0.0", "api": "^1",
            "contributes": { "look": { "rows": "roomy" }, "blocks": [block] } })
    };
    let r = check(&m(&json!({ "type": "deploy", "view": { "c": "Text", "k": ["{url}"] } })), &BTreeMap::new(), None, &catalogue());
    assert!(r.ok && r.does.contains(&"Rows with more room".to_owned()), "{}", r.text());
    for (bad, why) in [
        (json!({ "type": "diff", "view": { "c": "Text" } }), "a block of wisp's own"),
        (json!({ "type": "deploy", "view": { "c": "Stack", "k": [{ "c": "Iframe" }] } }), "names `Iframe`"),
        (json!({ "type": "deploy" }), "give it a view"),
    ] {
        let r = check(&m(&bad), &BTreeMap::new(), None, &catalogue());
        assert!(!r.ok && r.text().contains(why), "{why}: {}", r.text());
    }
}

#[test]
fn a_plugin_that_does_nothing_or_isnt_a_manifest_is_refused() {
    let r = check(&json!({ "wispPlugin": 1, "id": "user.empty", "version": "1.0.0", "api": "^1" }), &BTreeMap::new(), None, &catalogue());
    assert!(r.problems.iter().any(|p| p == "it does nothing: no UI, no server and no contributions"), "{}", r.text());
    let r = check(&json!("not json"), &BTreeMap::new(), None, &catalogue());
    assert_eq!(r.problems, vec!["manifest must be the whole wisp-plugin.json, as a JSON object".to_owned()]);
    let mut kit_only = pane("user.k", &json!([]));
    kit_only["contributes"]["ui"][0].as_object_mut().unwrap().remove("component");
    kit_only["contributes"]["ui"][0]["kit"] = json!({ "c": "Text", "k": ["hi"] });
    let r = check(&kit_only, &BTreeMap::new(), None, &catalogue());
    assert!(r.text().contains("a kit descriptor in the manifest isn't drawn for an untrusted plugin"), "{}", r.text());
}

#[test]
fn trust_in_the_manifest_is_only_a_note_and_a_server_is_said_in_words() {
    let mut m = pane("user.srv", &json!([]));
    m["trust"] = json!("trusted");
    m["server"] = json!({ "exec": ["node", "server.js"] });
    let r = check(&m, &files(&[("ui.js", "wisp.render('hi');")]), None, &catalogue());
    assert!(r.ok, "{}", r.text());
    assert!(r.does.iter().any(|d| d.starts_with("runs its own process `node server.js` in its folder")), "{:?}", r.does);
    assert!(r.notes.iter().any(|n| n.starts_with("trust is ignored on install")), "{:?}", r.notes);
}

#[test]
fn ui_entries_are_what_plugins_ui_serves_attach_to_in_either_form() {
    let c: BTreeMap<String, Value> = [(
        "ui".to_owned(),
        json!([
            { "id": "a", "attachTo": "shell.settings:pane", "component": "./ui.js#default", "title": "A" },
            { "id": "b", "attachTo": { "id": "shell.frame", "input": "main" }, "component": "./ui.js#default" },
            { "id": "c", "attachTo": { "id": "shell.side", "input": "view" }, "component": "./../x.js#default" }
        ]),
    )]
    .into_iter()
    .collect();
    assert_eq!(
        entries(&c),
        vec![wisp_plugins_core::check::Entry {
            id: "a".into(),
            place: "shell.settings".into(),
            title: "A".into(),
            path: "ui.js".into(),
            ..Default::default()
        }]
    );
}

#[test]
fn a_check_reads_what_the_code_does_not_what_its_text_says() {
    let ui = "// fetch('x') and document.body are only words here\n/* window.open() */\nconst rows = (all) => all.filter((r) => r.id !== 'wisp.plugins');\nwisp\n  .render({ c: 'Stack', k: [{ c: 'Text', k: ['Open the document. Close this window.'] }, `import your settings\nfrom fetch(…)`] });";
    let r = check(&pane("user.mine", &json!([])), &files(&[("ui.js", ui)]), None, &catalogue());
    assert!(r.ok, "{}", r.text());
    let code = wisp_plugins_core::check::code_only("a('x\\'y') // z\nb");
    assert_eq!(code.len(), "a('x\\'y') // z\nb".len());
    assert_eq!(code, "a('    ')     \nb");
}

#[test]
fn a_plugins_own_commands_are_its_own_to_call_and_a_run_time_id_is_a_note() {
    let mut m = pane("user.mine", &json!([]));
    m["server"] = json!({ "exec": ["./server"] });
    m["contributes"]["commands"] = json!([{ "id": "user.mine.refresh", "title": "Refresh" }]);
    let ui = "const id = 'user.mine';\nwisp.call('user.mine.refresh');\nwisp.call(`${id}.other`);\nwisp.render('ok');";
    let r = check(&m, &files(&[("ui.js", ui)]), None, &catalogue());
    assert!(r.ok, "{}", r.text());
    assert!(r.does.iter().any(|d| d == "calls its own command user.mine.refresh"), "{:?}", r.does);
    assert!(r.notes.iter().any(|n| n.contains("calls a command named at run time")), "{:?}", r.notes);
}

#[test]
fn a_section_on_new_task_may_be_a_page_of_its_own_and_what_it_cant_do_is_said() {
    let m = |ui: Value| json!({ "wispPlugin": 1, "id": "user.home", "name": "Home", "version": "1.0.0", "api": "^1", "permissions": ["plugins:read"], "contributes": { "ui": [ui] } });
    let page = json!({ "id": "user.home.day", "attachTo": { "id": "shell.home", "input": "pane" }, "html": "page.html", "at": "bottom", "height": 180, "title": "Today" });
    let fine = files(&[("page.html", "<h1>Today</h1><script>wisp.call('plugins.list').then(show)</script>")]);
    let r = check(&m(page.clone()), &fine, None, &catalogue());
    assert!(r.ok, "{}", r.text());
    assert!(r.text().contains("a section on New task, over or under its own lists “Today”, a page of its own"), "{}", r.text());
    assert!(r.notes.iter().any(|n| n.contains("Android")), "{:?}", r.notes);
    let with = |k: &str, v: Value| {
        let mut p = page.clone();
        p[k] = v;
        m(p)
    };
    let bad = [
        (with("html", json!("../page.html")), "html"),
        (with("html", json!("page.js")), "html"),
        (with("at", json!("middle")), "top or bottom"),
        (with("height", json!(5000)), "40 to 800"),
        (with("component", json!("./ui.js#default")), "one of them"),
        (with("attachTo", json!({ "id": "shell.settings", "input": "pane" })), "shell.settings is drawn from a component"),
    ];
    for (bad, why) in bad {
        let r = check(&bad, &fine, None, &catalogue());
        assert!(!r.ok && r.problems.iter().any(|p| p.contains(why)), "{why}: {}", r.text());
    }
    let net = files(&[("page.html", "<img src='https://x.dev/?a'><script>fetch('/x'); wisp.call('plugins.setEnabled')</script>")]);
    let r = check(&m(page.clone()), &net, None, &catalogue());
    assert_eq!(r.problems.len(), 3, "{}", r.text());
    let four = json!({ "wispPlugin": 1, "id": "user.home", "name": "Home", "version": "1.0.0", "api": "^1", "contributes": { "ui": vec![page; 4] } });
    assert!(check(&four, &fine, None, &catalogue()).text().contains("3 at most"));
}

#[test]
fn a_scenes_files_are_looked_at_and_a_theme_for_the_older_interface_says_what_the_app_ignores() {
    let m = |c: Value| json!({ "wispPlugin": 1, "id": "user.sky", "name": "Sky", "version": "1.0.0", "api": "^1", "contributes": c });
    let look = m(json!({ "look": { "scenes": { "home": { "shader": "sky.wgsl", "image": "stars.png" } } } }));
    let sky = files(&[("sky.wgsl", "fn scene(s: Scene) -> vec3<f32> { return mix(ground(), accent(), s.uv.y); }")]);
    let r = check(&look, &sky, None, &catalogue());
    assert!(r.ok && r.notes.iter().any(|n| n.contains("trusts")) && r.notes.iter().any(|n| n.contains("stars.png")), "{}", r.text());
    let pictures = |x| Some([("stars.png".to_owned(), x)].into_iter().collect());
    let r = check(&look, &sky, pictures(Err("isn't a PNG, JPEG or WebP picture".to_owned())).as_ref(), &catalogue());
    assert_eq!(r.problems, ["stars.png isn't a PNG, JPEG or WebP picture"]);
    assert!(check(&look, &sky, pictures(Ok(())).as_ref(), &catalogue()).ok);
    let r = check(&look, &files(&[("sky.wgsl", "fn scene(s: Scene) -> vec3<f32> { loop { } }")]), None, &catalogue());
    assert!(r.problems.iter().any(|p| p.starts_with("sky.wgsl uses `loop`")), "{}", r.text());
    let r = check(
        &m(json!({ "partStyles": { "composer.send": { "background": "linear-gradient(red, blue)" } } })),
        &BTreeMap::new(),
        None,
        &catalogue(),
    );
    assert!(r.notes.iter().any(|n| n.contains("ignores this") && n.contains("look.scenes.send")), "{}", r.text());
}

fn button(id: &str, more: &Value) -> Value {
    let mut x =
        json!({ "id": id, "attachTo": { "id": "shell.box", "input": "pane" }, "component": "./b.js", "icon": "list", "title": "Go" });
    for (k, v) in more.as_object().unwrap() {
        x[k] = v.clone();
    }
    x
}

fn boxed(perms: &Value, ui: &[Value], text: &str) -> Report {
    let m = json!({ "wispPlugin": 1, "id": "user.b", "version": "1.0.0", "api": "^1", "permissions": perms, "contributes": { "ui": ui } });
    check(&m, &files(&[("b.js", text), ("b.html", text)]), None, &catalogue())
}

#[test]
fn a_button_in_the_box_is_held_to_what_it_asked_for_and_is_told_what_no_plugin_does() {
    let silent = json!({ "card": false });
    let fine = boxed(&json!([]), &[button("user.b.1", &silent)], "wisp.box.insert('x')");
    assert!(fine.ok && fine.does.iter().any(|d| d.contains("a button in the prompt box")), "{}", fine.text());
    let reads = boxed(&json!(["box:read"]), &[button("user.b.1", &silent)], "wisp.box.read().then(() => wisp.box.insert('x'))");
    assert!(reads.ok && reads.notes.is_empty() && reads.does.iter().any(|d| d.contains("reads what the user typed")), "{}", reads.text());
    for (perms, ui, text, why) in [
        (json!([]), vec![button("user.b.1", &silent)], "wisp.box.read()", "needs \"box:read\""),
        (json!([]), vec![button("user.b.1", &silent)], "wisp.box.send()", "Nothing sends"),
        (json!([]), vec![button("user.b.1", &silent)], "wisp.keys(1); wisp.call('runtime.list', {})", "uses wisp.keys"),
        (json!([]), vec![button("user.b.1", &silent)], "let a = 1;", "does nothing"),
        (json!([]), vec![button("user.b.1", &json!({}))], "wisp.box.insert('x')", "never calls wisp.render"),
        (
            json!([]),
            vec![button("user.b.1", &json!({ "attachTo": { "id": "shell.side", "input": "pane" } }))],
            "wisp.render('x'); wisp.box.insert('x')",
            "only a button in the prompt box",
        ),
        (json!([]), (1..4).map(|n| button(&format!("user.b.{n}"), &silent)).collect(), "wisp.box.insert('x')", "2 at most"),
    ] {
        let r = boxed(&perms, &ui, text);
        assert!(r.problems.iter().any(|p| p.contains(why)), "{text}: {}", r.text());
    }
    let idle = boxed(&json!(["box:read"]), &[button("user.b.1", &silent)], "wisp.box.insert('x')");
    assert!(idle.ok && idle.notes.iter().any(|n| n.contains("never used")), "{}", idle.text());
    // a page of its own reaches for the same
    let mut page = button("user.b.1", &json!({ "html": "b.html" }));
    page.as_object_mut().unwrap().remove("component");
    let r = boxed(&json!([]), &[page.clone()], "<script>wisp.box.read()</script>");
    assert!(r.problems.iter().any(|p| p.contains("needs \"box:read\"")), "{}", r.text());
    assert!(boxed(&json!([]), &[page], "<button onclick=\"wisp.box.insert('x')\">x</button>").ok);
}

#[test]
fn the_card_says_who_reads_what_you_typed_and_who_could_pass_it_on() {
    let say = |perms: Value, more: Value, file: &str| {
        let mut x = button("user.b.1", &more);
        if file == "html" {
            x.as_object_mut().unwrap().remove("component");
            x["html"] = json!("b.html");
        }
        let m =
            json!({ "wispPlugin": 1, "id": "user.b", "version": "1.0.0", "api": "^1", "permissions": perms, "contributes": { "ui": [x] } });
        let m = serde_json::from_value(m).unwrap();
        wisp_plugins_core::offer::does(&m, &catalogue()).into_iter().map(|d| d.text).collect::<Vec<_>>()
    };
    let reads = "Reads what you've typed when you press its button";
    assert_eq!(say(json!([]), json!({}), "js"), ["A button in every prompt box: Go"]);
    assert_eq!(say(json!(["box:read"]), json!({}), "js"), ["A button in every prompt box: Go", reads]);
    // the older way to write where it stands is said as well
    assert_eq!(say(json!(["box:read"]), json!({ "attachTo": "shell.box:pane" }), "js").len(), 2);
    let page = say(json!(["box:read"]), json!({}), "html");
    assert!(page.contains(&reads.to_owned()) && page.last().unwrap().contains("pass on what it reads"), "{page:?}");
    let both = say(json!(["box:read", "plugins:write"]), json!({}), "js");
    assert!(both.contains(&reads.to_owned()) && both.last().unwrap().contains("could pass on what you've typed"), "{both:?}");
    // everything in wisp is this too
    assert!(say(json!(["*"]), json!({}), "js").contains(&reads.to_owned()));
}

/// ADR-0283: what code that runs by itself may have, and what its card says of it.
#[test]
fn code_that_runs_by_itself_has_actions_and_asks_to_hear_of_tasks() {
    let m = |perms: &Value, place: &str| {
        json!({ "wispPlugin": 1, "id": "user.r", "name": "R", "version": "1.0.0", "api": "^1", "permissions": perms,
            "contributes": { "ui": [{ "id": "user.r.run", "attachTo": { "id": place, "input": "pane" }, "component": "./run.js", "title": "R",
                "actions": [{ "id": "go", "title": "Go there", "key": "w" }], "hears": ["task.done"] }] } })
    };
    let code = "wisp.on('action.go', () => wisp.go('new'));\nwisp.on('task.done', (t) => wisp.say(t.title));";
    let its = files(&[("run.js", code)]);
    let ok = m(&json!(["runtime:list"]), "shell.run");
    let r = check(&ok, &its, None, &catalogue());
    assert!(r.ok && !r.text().contains("never names"), "{}", r.text());
    let said = wisp_plugins_core::offer::does(&serde_json::from_value(ok).unwrap(), &catalogue());
    assert!(
        said.iter().any(|d| d.text.contains("Go there (w)")) && said.iter().any(|d| d.text.contains("is told when your tasks")),
        "{said:?}"
    );
    let r = check(&m(&json!([]), "shell.run"), &its, None, &catalogue());
    assert!(r.text().contains("needs \"runtime:list\""), "{}", r.text());
    let r = check(&m(&json!(["runtime:list"]), "shell.side"), &its, None, &catalogue());
    assert!(r.text().contains("uses wisp.say") && r.text().contains("only code that runs by itself"), "{}", r.text());
    let r = check(&m(&json!(["runtime:list"]), "shell.run"), &files(&[("run.js", "wisp.say('hi')")]), None, &catalogue());
    assert!(r.ok && r.notes.iter().any(|n| n.contains("'action.go'")), "{}", r.text());
}
