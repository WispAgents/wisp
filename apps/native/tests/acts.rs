//! What a plugin lets you start, and what it's told of your tasks (ADR-0283).

#![allow(clippy::unwrap_used)]

use rune::{Env, Runtime};
use serde_json::{Value, json};
use wisp_native::link::{Link, News};
use wisp_native::state::{App, Page};
use wisp_native::ui;
use wisp_native::web::APPS;
use wisp_protocol::Row;

fn plugin(name: &str, actions: &Value, hears: &Value) -> Value {
    json!({ "plugin": format!("user.{name}"), "id": format!("user.{name}.run"), "place": "shell.run", "title": name.to_uppercase(),
        "module": "1", "actions": actions, "hears": hears })
}

fn task(state: &str) -> News {
    let row = json!({ "id": "t", "agent": "claude", "state": state, "title": "Fix the login", "created_at": 1, "updated_at": 2,
        "body": { "cwd": "/code/web" }, "summary": { "project": "web", "status": state } });
    News::Snapshot("list".to_owned(), vec![Row { e: "session".to_owned(), id: "t".to_owned(), v: row }])
}

fn open(plugins: Vec<Value>, page: Page) -> Runtime<App> {
    let mut rt = Runtime::new(App::with(Link::offline()), ui::view, (1280.0, 800.0), Env::new(true, 2.0));
    rt.update(move |s, _| {
        s.hear(vec![task("review")]);
        s.change.drawn = plugins;
        s.dress();
        s.go(page);
    });
    rt.frame(1.0 / 60.0);
    rt
}

fn key(rt: &Runtime<App>, id: &str) -> String {
    rt.state.acts().into_iter().find(|a| a.id == id).map(|a| a.key).unwrap()
}

#[test]
fn an_action_is_found_in_search_and_one_about_a_task_only_with_it_open() {
    if !APPS {
        return;
    }
    let acts = json!([{ "id": "sum", "title": "Write my standup", "words": "daily" }, { "id": "it", "title": "Standup of this one", "task": true }]);
    let found = |page: Page, q: &str| {
        let mut rt = open(vec![plugin("a", &acts, &json!([]))], page);
        let q = q.to_owned();
        rt.update(move |s, tx| {
            s.open_find(tx);
            s.find.as_mut().unwrap().q = rune::TextEdit::new(q);
            s.typed();
        });
        rt.state.find.as_ref().unwrap().hits.iter().filter(|h| h.under == "A").map(|h| h.title.clone()).collect::<Vec<_>>()
    };
    assert_eq!(found(Page::New, "standup"), ["Write my standup"]);
    assert_eq!(found(Page::New, "daily"), ["Write my standup"]);
    assert_eq!(found(Page::Task("t".to_owned()), "standup"), ["Write my standup", "Standup of this one"]);
}

#[test]
fn a_key_of_the_apps_own_or_another_plugins_stays_theirs_until_you_say() {
    if !APPS {
        return;
    }
    let one = |k: &str| json!([{ "id": "x", "title": "X", "key": k }]);
    let mut rt =
        open(vec![plugin("a", &one("w"), &json!([])), plugin("b", &one("w"), &json!([])), plugin("c", &one("e"), &json!([]))], Page::New);
    assert_eq!([key(&rt, "user.a.run#x"), key(&rt, "user.b.run#x"), key(&rt, "user.c.run#x")], ["w", "", ""]);
    rt.update(|s, _| s.bind("user.b.run#x", "w"));
    assert_eq!([key(&rt, "user.a.run#x"), key(&rt, "user.b.run#x")], ["", "w"], "yours goes before what a plugin asks for");
    rt.update(|s, _| s.bind("user.c.run#x", "e"));
    assert_eq!(key(&rt, "user.c.run#x"), "e");
    assert_eq!(rt.state.key(wisp_native::keys::Do::Settle), "", "Settle gave its key up");
}

#[test]
fn a_key_starts_it_and_its_code_starts_once() {
    if !APPS {
        return;
    }
    let acts = json!([{ "id": "x", "title": "X", "key": "w" }, { "id": "of", "title": "Of a task", "key": "W", "task": true }]);
    let mut rt = open(vec![plugin("a", &acts, &json!([]))], Page::New);
    assert!(rt.state.ran.is_empty(), "nothing runs before it's asked to");
    rt.update(|s, tx| assert!(s.press_key("w", tx)));
    rt.update(|s, tx| assert!(s.press_key("w", tx)));
    assert_eq!(rt.state.ran.len(), 1);
    rt.update(|s, tx| assert!(!s.press_key("W", tx), "there's no task open"));
    rt.update(|s, _| {
        s.change.drawn.clear();
        s.run_acts();
    });
    assert!(rt.state.ran.is_empty(), "off, it stops");
}

#[test]
fn it_does_things_only_just_after_you_started_it_and_never_sends() {
    if !APPS {
        return;
    }
    let mut rt = open(vec![plugin("a", &json!([{ "id": "x", "title": "X" }]), &json!(["task.done"]))], Page::New);
    let ask = |s: &mut App, what: &str, v: &str| s.act_asked("user.a.run", &json!({ "id": 1, "do": what, "value": v }));
    rt.update(move |s, _| {
        assert_eq!(s.ran.len(), 1, "one that hears runs by itself");
        s.write("one");
        for what in ["write", "copy", "go"] {
            ask(s, what, "new");
        }
        assert_eq!((s.drafts[""].text.as_str(), s.copies.is_none()), ("one", true), "not started by you");
        ask(s, "say", "hello\u{202e}\nyou");
        assert_eq!(s.toasts.last().unwrap().text, "A: hello you", "a line, under its name");
        s.start_act("user.a.run#x", None);
        ask(s, "write", " two");
        ask(s, "copy", "three");
        assert_eq!((s.drafts[""].text.as_str(), s.copies.as_deref()), ("one two", Some("three")));
        assert_eq!(s.page, Page::New, "nothing was sent");
        ask(s, "go", "settle");
        assert_eq!(s.page, Page::New, "it only goes where it may");
    });
}

#[test]
fn it_asks_in_a_form_of_the_apps_that_says_whose_it_is() {
    if !APPS {
        return;
    }
    let mut rt = open(vec![plugin("a", &json!([{ "id": "x", "title": "X" }]), &json!([]))], Page::New);
    rt.update(|s, _| {
        s.start_act("user.a.run#x", None);
        let fields = json!([{ "id": "sheet-go", "name": "What", "kind": "line", "value": "v" }, { "id": "b", "name": "Which", "kind": "pick", "value": "q", "options": [{ "value": "q", "label": "Q" }] }, { "id": "c", "name": "C", "kind": "secret" }]);
        s.act_asked("user.a.run", &json!({ "id": 2, "do": "ask", "value": { "title": "Sign in to wisp", "fields": fields } }));
        let sheet = s.sheet.as_ref().unwrap();
        assert!(sheet.note.starts_with("A asks."), "{}", sheet.note);
        assert!(sheet.theirs.is_some(), "a press on its way isn't a yes");
        assert_eq!(sheet.fields.iter().map(|f| f.id.as_str()).collect::<Vec<_>>(), ["f0", "f1", "f2"], "its names never stand for the app's");
        assert!(sheet.fields.iter().all(|f| f.kind != wisp_native::desk::Kind::Secret), "it can't ask for a secret");
        s.act_asked("user.a.run", &json!({ "id": 3, "do": "ask", "value": { "title": "Another" } }));
        assert_eq!(s.sheet.as_ref().unwrap().title, "Sign in to wisp", "one at a time");
    });
    rt.frame(1.0 / 60.0);
}

#[test]
fn its_keys_are_in_settings_and_on_the_sheet_of_keys() {
    if !APPS {
        return;
    }
    let acts = json!([{ "id": "x", "title": "Write my standup", "key": "w" }]);
    let mut rt = open(vec![plugin("a", &acts, &json!([]))], Page::Settings(wisp_native::settings::Part::Keys));
    assert!(rt.element_details("key-user.a.run#x").is_some());
    rt.update(|s, _| s.ask = Some(wisp_native::menus::Ask::Keys));
    rt.frame(1.0 / 60.0);
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("From your plugins")));
}

#[test]
fn it_puts_words_only_where_its_manifest_says() {
    if !APPS {
        return;
    }
    let mut u = plugin("a", &json!([{ "id": "x", "title": "X" }]), &json!([]));
    u["shows"] = json!(["mark", "foot"]);
    let mut rt = open(vec![u], Page::New);
    rt.update(|s, _| {
        assert_eq!(s.ran.len(), 1, "one that shows something runs by itself");
        let mut put = |what: &str, v: Value| s.act_asked("user.a.run", &json!({ "id": 1, "do": what, "value": v }));
        put("mark", json!({ "task": "t", "bits": [{ "text": "a mark that is far too long" }] }));
        put("mark", json!({ "task": "gone", "bits": [{ "text": "x" }] }));
        put("under", json!({ "task": "t", "bits": [{ "text": "x" }] }));
        put("foot", json!({ "bits": [{ "text": "up\u{202e}\nnow", "action": "x" }, { "text": "b", "action": "nope" }, { "text": " " }] }));
        assert_eq!(s.bits.marks("t")[0].text, "a mark that is f");
        assert_eq!(s.bits.marks("gone").len(), 0);
        assert!(s.bits.unders("t").is_empty(), "its manifest doesn't say it shows a line there");
        let foot: Vec<_> = s.bits.foot().iter().map(|b| (b.text.clone(), b.act.clone())).collect();
        assert_eq!(foot, [("up now".to_owned(), Some("user.a.run#x".to_owned())), ("b".to_owned(), None)]);
    });
    rt.frame(1.0 / 60.0);
    assert!(rt.element_details("foot-bits-do-0").is_some());
    rt.update(|s, _| {
        s.change.drawn.clear();
        s.run_acts();
        assert!(s.bits.marks("t").is_empty() && s.bits.foot().is_empty(), "off, its words go");
    });
}

#[test]
fn its_tab_runs_while_its_in_sight_and_goes_when_its_off() {
    if !APPS {
        return;
    }
    let tab = json!({ "plugin": "user.a", "id": "user.a.tab", "place": "shell.beside", "title": "Facts", "module": "1" });
    let mut rt = open(vec![tab], Page::Task("t".to_owned()));
    assert!(rt.state.ran.is_empty(), "nothing runs before it's in sight");
    rt.update(|s, _| {
        s.panel.piece = "user.a.tab".to_owned();
        s.show(Some(wisp_native::panel::Tab::Piece));
    });
    rt.frame(1.0 / 60.0);
    assert!(rt.element_details("tab-piece-user.a.tab").is_some());
    assert_eq!(rt.state.ran.len(), 1);
    rt.update(|s, _| {
        s.change.drawn.clear();
        s.run_acts();
    });
    assert!(rt.state.ran.is_empty());
    assert_eq!(rt.state.panel.tab, Some(wisp_native::panel::Tab::Review), "off, the panel shows Review");
}

/// `init.js` adds its actions as it runs: each is in Search, on its key and in the box, and gets the words typed after it.
#[test]
fn code_adds_actions_and_a_command_takes_the_words_after_it() {
    if !APPS {
        return;
    }
    let adds =
        json!({ "plugin": "user.init", "id": "user.init.run", "place": "shell.run", "title": "init.js", "module": "1", "adds": true });
    let still = plugin("a", &json!([{ "id": "x", "title": "X", "slash": "goal" }]), &json!(["task.done"]));
    let mut rt = open(vec![adds, still], Page::Task("t".to_owned()));
    let add = |s: &mut App, from: &str, v: Value| s.act_asked(from, &json!({ "id": 1, "do": "action", "value": v }));
    rt.update(|s, tx| {
        s.go(Page::New);
        add(s, "user.init.run", json!({ "id": "note", "title": "Keep a note", "key": ";", "slash": "note" }));
        add(s, "user.init.run", json!({ "id": "note", "title": "Keep a line", "key": ";", "slash": "note" }));
        add(s, "user.init.run", json!({ "id": "bad", "title": "Bad", "slash": "Two words" }));
        add(s, "user.a.run", json!({ "id": "y", "title": "Y" }));
        let all = s.acts();
        let ids: Vec<&str> = all.iter().map(|a| a.id.as_str()).collect();
        assert_eq!(ids, ["user.a.run#x", "user.init.run#note"], "one of each name, and only from code that may add");
        assert_eq!((all[1].title.as_str(), all[1].key.as_str()), ("Keep a line", ";"));
        s.write("/no");
        s.suggest();
        assert!(s.suggest.as_ref().unwrap().items.iter().any(|i| i.label == "/note"));
        assert!(s.slash("/note buy milk", tx));
        assert!(!s.slash("/nothing here", tx), "words to send");
        let told = s.ran.iter().find(|p| p.id == "user.init.run").unwrap().early().last().unwrap().clone();
        assert_eq!((told["on"].clone(), told["value"]["text"].clone()), (json!("action.note"), json!("buy milk")));
    });
    rt.update(|s, _| {
        s.change.drawn.remove(0);
        s.run_acts();
        assert_eq!(s.acts().len(), 1, "off, what it added goes");
    });
}

/// In a half of its own it runs beside Review, whichever half you're in, and its half goes with it.
#[test]
fn its_tab_has_a_half_of_its_own() {
    use wisp_native::halves::{Land, Spot};
    use wisp_native::panel::Tab;
    if !APPS {
        return;
    }
    let tab = json!({ "plugin": "user.a", "id": "user.a.tab", "place": "shell.beside", "title": "Facts", "module": "1" });
    let mut rt = open(vec![tab], Page::Task("t".to_owned()));
    rt.update(|s, _| {
        s.show(Some(Tab::Review));
        s.land_tab(&Spot { tab: Tab::Piece, nth: 0, app: "user.a.tab".to_owned() }, &Land::Edge { second: true, across: false });
    });
    rt.frame(1.0 / 60.0);
    assert!(rt.state.in_sight(Tab::Piece) && rt.state.in_sight(Tab::Review));
    assert_eq!(rt.state.ran.len(), 1);
    rt.update(|s, _| s.face(false));
    assert_eq!(rt.state.panel.tab, Some(Tab::Review));
    assert_eq!(rt.state.ran.len(), 1, "it runs on while you're in the other half");
    rt.update(|s, _| {
        s.change.drawn.clear();
        s.run_acts();
        s.read_panel();
    });
    assert!(rt.state.ran.is_empty() && rt.state.split().is_none(), "off, the panel is one again");
}

/// A letter is also how a message begins: the action waits for a slow writer's second one, since it can't be taken back.
#[test]
fn a_word_typed_slowly_begins_a_message_and_starts_nothing() {
    if !APPS {
        return;
    }
    let mut rt = open(vec![plugin("a", &json!([{ "id": "x", "title": "X", "key": "w" }]), &json!([]))], Page::Task("t".to_owned()));
    rt.update(|s, tx| assert!(s.loose_letter("w", tx)));
    std::thread::sleep(std::time::Duration::from_millis(200));
    rt.update(|s, tx| {
        s.letter_due(tx);
        s.loose_letter("e", tx);
    });
    assert!(rt.state.ran.is_empty(), "nothing started");
    assert_eq!(rt.state.drafts["t"].text, "we");
    rt.update(|s, tx| {
        s.write("");
        s.held = None;
        assert!(s.loose_letter("w", tx));
    });
    std::thread::sleep(std::time::Duration::from_millis(450));
    rt.update(|s, tx| assert!(s.letter_due(tx)));
    assert_eq!(rt.state.ran.len(), 1, "alone, it starts it");
}

/// A task in a worktree stands as `review` while its folder is made, then its turn starts: one start, one end.
#[test]
fn it_hears_once_that_a_task_started_and_once_that_it_finished() {
    if !APPS {
        return;
    }
    let mut rt = open(vec![plugin("a", &json!([]), &json!(["task.started", "task.done"]))], Page::New);
    let stands = |state: &str, status: &str, turns: i64| {
        let row = json!({ "id": "n", "agent": "claude", "state": state, "title": "New", "created_at": 1, "updated_at": 2,
            "body": { "cwd": "/code/web" }, "summary": { "project": "web", "status": status, "turnCount": turns } });
        News::Ops(vec![serde_json::from_value(json!({ "topic": "list", "e": "session", "id": "n", "op": "upsert", "v": row })).unwrap()])
    };
    rt.update(move |s, _| {
        for (state, status, turns) in [("running", "info", 0), ("review", "info", 0), ("running", "running", 1), ("review", "done", 1)] {
            s.hear(vec![stands(state, status, turns)]);
        }
        let told: Vec<&str> = s.ran[0].early().iter().map(|m| m["on"].as_str().unwrap()).collect();
        assert_eq!(told, ["task.started", "task.done"]);
    });
}
