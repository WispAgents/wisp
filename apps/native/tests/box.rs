//! The prompt box as a plugin has it (ADR-0237): every shape on every page and size keeps what the app holds itself to,
//! menus stand on the box, and a plugin's buttons take only the room that's left.

#![allow(clippy::unwrap_used, clippy::panic)]

use rune::{Env, Runtime};
use serde_json::{Value, json};
use wisp_native::link::{Link, News};
use wisp_native::state::{App, Page, Pop};
use wisp_native::ui;
use wisp_protocol::Row;

const SIZES: [(f32, f32); 4] = [(1280.0, 800.0), (900.0, 700.0), (390.0, 844.0), (320.0, 640.0)];

fn slim() -> Value {
    json!({ "corners": 0, "border": { "width": 0 }, "shadow": "none", "padding": 4, "width": "narrow", "lines": 1, "letters": { "size": 12 } })
}

fn tall() -> Value {
    json!({ "corners": 24, "border": { "width": 3, "light": "accent", "dark": "accent" }, "shadow": "deep", "padding": 24, "width": "full", "lines": 6,
        "letters": { "size": 22, "font": "serif" }, "hints": { "new": "a".repeat(60), "follow": "b".repeat(60) } })
}

fn button(n: usize, title: &str) -> Value {
    let plugin = format!("user.p{}", n / 2);
    json!({ "plugin": plugin, "id": format!("{plugin}.{n}"), "place": "shell.box", "title": title, "icon": if n == 0 { json!("clock") } else { json!({ "path": "M4 12h16" }) }, "module": "1" })
}

fn open(size: (f32, f32), text: f32, look: &Value, buttons: Vec<Value>, page: Page) -> Runtime<App> {
    let mut rt = Runtime::new(App::with(Link::offline()), ui::view, size, Env::new(true, 2.0));
    rt.set_system_text_scale(text);
    let styles = json!([{ "plugin": "user.a", "look": { "box": look } }]);
    let row = json!({ "id": "t", "agent": "claude", "state": "review", "title": "Fix the login", "created_at": 1, "updated_at": 2,
        "body": { "cwd": "/code/web" }, "summary": { "project": "web", "status": "review" } });
    rt.update(move |s, _| {
        s.hear(vec![News::Snapshot("list".to_owned(), vec![Row { e: "session".to_owned(), id: "t".to_owned(), v: row }])]);
        s.change.styles = styles;
        s.change.drawn = buttons;
        s.dress();
        s.go(page);
    });
    settle(&mut rt);
    rt
}

fn settle(rt: &mut Runtime<App>) {
    for _ in 0..60 {
        rt.frame(1.0 / 60.0);
    }
}

/// `[x, y, w, h]` of what has this key.
fn at(rt: &Runtime<App>, key: &str) -> [f32; 4] {
    find(rt, key).unwrap_or_else(|| panic!("no {key}"))
}

fn find(rt: &Runtime<App>, key: &str) -> Option<[f32; 4]> {
    rt.elements().iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting).map(|e| e.rect)
}

fn inside(a: [f32; 4], b: [f32; 4]) -> bool {
    a[0] >= b[0] - 1.0 && a[1] >= b[1] - 1.0 && a[0] + a[2] <= b[0] + b[2] + 1.0 && a[1] + a[3] <= b[1] + b[3] + 1.0
}

#[test]
fn every_shape_keeps_the_box_and_its_controls_in_the_window_at_every_size() {
    for size in SIZES {
        for text in [1.0, 2.0] {
            for (name, look) in [("own", json!({})), ("slim", slim()), ("tall", tall())] {
                for page in [Page::New, Page::Task("t".to_owned())] {
                    let rt = open(size, text, &look, vec![button(0, "Checklist"), button(1, "Count words")], page.clone());
                    let said = format!("{name} on {page:?} at {size:?}, text {text}");
                    let b = at(&rt, "box");
                    let page_is = at(&rt, "page");
                    assert!(inside(b, page_is), "{said}: the box {b:?} in {page_is:?}");
                    for key in ["prompt", "plus", "pick-agent", "pick-mode", "send"] {
                        let r = at(&rt, key);
                        assert!(r[2] > 0.0 && r[0] >= b[0] - 6.0 && r[0] + r[2] <= b[0] + b[2] + 6.0, "{said}: {key} {r:?} in {b:?}");
                    }
                    let (agent, mode, send) = (at(&rt, "pick-agent"), at(&rt, "pick-mode"), at(&rt, "send"));
                    assert!(
                        agent[0] + agent[2] <= mode[0] + 1.0 && mode[0] + mode[2] <= send[0] + 7.0,
                        "{said}: {agent:?} {mode:?} {send:?}"
                    );
                }
            }
        }
    }
}

#[test]
fn what_opens_over_the_box_stands_right_on_it_whatever_its_shape() {
    for size in [SIZES[0], SIZES[2]] {
        for look in [json!({}), slim(), tall()] {
            for words in ["", "one\ntwo\nthree\nfour"] {
                for (pop, key) in [(Pop::Mode, "pick-mode"), (Pop::Agent, "pick-agent"), (Pop::Plus, "plus")] {
                    let mut rt = open(size, 1.0, &look, Vec::new(), Page::New);
                    rt.update(|s, _| s.write(words));
                    settle(&mut rt);
                    rt.update(move |s, tx| s.open_pop(pop, tx));
                    settle(&mut rt);
                    let (menu, b, own) = (at(&rt, "pop"), at(&rt, "box"), at(&rt, key));
                    let gap = b[1] - (menu[1] + menu[3]);
                    assert!((0.0..=14.0).contains(&gap), "{key} at {size:?} over {look}, {words:?}: {gap} from the box ({menu:?} {b:?})");
                    assert!(menu[0] <= own[0] + 1.0 && menu[1] >= 0.0, "{menu:?} {own:?}");
                }
            }
        }
    }
}

#[test]
fn a_box_is_as_tall_as_its_lines_and_grows_only_when_there_are_more() {
    let high = |rt: &Runtime<App>| at(rt, "box")[3];
    for (lines, look) in [
        (1, json!({})),
        (1, json!({ "lines": 1, "hints": { "new": "¿Qué hacemos hoy con todo esto que queda por hacer?" } })),
        (4, json!({ "lines": 4 })),
        (3, json!({ "lines": 3, "letters": { "size": 20 } })),
    ] {
        for size in [SIZES[0], SIZES[2], SIZES[3]] {
            let mut rt = open(size, 1.0, &look, Vec::new(), Page::New);
            let was = high(&rt);
            for n in 1..=lines {
                rt.update(move |s, _| s.write(&vec!["word"; n].join("\n")));
                settle(&mut rt);
                assert!((high(&rt) - was).abs() < 1.1, "{look} at {size:?}, {n} lines: {} then {}", was, high(&rt));
            }
            rt.update(move |s, _| s.write(&vec!["word"; lines + 1].join("\n")));
            settle(&mut rt);
            assert!(high(&rt) > was + 10.0, "{look} at {size:?}");
        }
    }
}

#[test]
fn it_says_the_looks_words_but_wisps_own_when_it_asks_or_changes_wisp() {
    let look = json!({ "hints": { "new": "¿Qué hacemos?", "follow": "¿Algo más?" } });
    let says = |rt: &Runtime<App>| {
        rt.elements().iter().find(|e| e.key.as_deref() == Some("prompt")).and_then(|e| e.label.clone()).unwrap_or_default()
    };
    let mut rt = open(SIZES[0], 1.0, &look, Vec::new(), Page::New);
    assert_eq!(says(&rt), "¿Qué hacemos?");
    rt.update(|s, _| s.ask_change());
    settle(&mut rt);
    assert_eq!(says(&rt), "Say what wisp should look like or do");
    rt.update(|s, _| s.go(Page::Crew));
    settle(&mut rt);
    assert_eq!(says(&rt), "Give the crew a job. @ picks who");
    rt.update(|s, _| s.go(Page::Task("t".to_owned())));
    settle(&mut rt);
    assert_eq!(says(&rt), "¿Algo más?");
}

#[test]
fn buttons_are_named_then_marks_then_in_the_menu() {
    let two = || vec![button(0, "Checklist"), button(1, "Count words")];
    let there = |rt: &Runtime<App>, n: usize| find(rt, &format!("box-user.p{}.{n}", n / 2));
    let rt = open(SIZES[0], 1.0, &json!({}), two(), Page::New);
    let (a, b, mode) = (there(&rt, 0).unwrap(), there(&rt, 1).unwrap(), at(&rt, "pick-mode"));
    assert!(a[2] > 80.0 && b[2] > 80.0, "by name: {a:?} {b:?}");
    assert!(mode[0] + mode[2] <= a[0] && a[0] + a[2] <= b[0], "after the mode");
    // five in all, of three plugins: four in the box, the last one in the menu
    let five: Vec<Value> = (0..5).map(|n| button(n, "Checklist")).collect();
    let mut rt = open(SIZES[0], 1.0, &json!({}), five, Page::New);
    assert!(there(&rt, 3).is_some() && there(&rt, 4).is_none());
    rt.update(|s, tx| s.open_pop(Pop::Plus, tx));
    settle(&mut rt);
    assert!(rt.element_details("add-user.p2.4").is_some() && rt.element_details("add-user.p1.3").is_none());
    // a phone has no room for any of them, and none is lost
    let mut rt = open(SIZES[3], 1.0, &json!({}), two(), Page::New);
    assert!(there(&rt, 0).is_none() && there(&rt, 1).is_none());
    rt.update(|s, tx| s.open_pop(Pop::Plus, tx));
    settle(&mut rt);
    assert!(rt.element_details("add-user.p0.0").is_some() && rt.element_details("add-user.p0.1").is_some());
}

#[test]
fn a_buttons_card_stands_over_the_box_and_goes_the_way_a_menu_does() {
    for size in [SIZES[0], SIZES[2], SIZES[3]] {
        for look in [json!({}), slim(), tall()] {
            let mut rt = open(size, 1.0, &look, vec![button(0, "Checklist")], Page::Task("t".to_owned()));
            rt.update(|s, _| s.press_box("user.p0.0", false));
            settle(&mut rt);
            let (card, b) = (at(&rt, "box-card"), at(&rt, "box"));
            assert!(card[1] + card[3] <= b[1] + 1.0 && card[0] >= 0.0 && card[0] + card[2] <= size.0, "{size:?} {card:?} {b:?}");
            assert!(rt.state.goes_back(), "Back puts it away");
            rt.update(|s, tx| {
                s.step_back(tx);
            });
            settle(&mut rt);
            assert!(rt.element_details("box-card").is_none() && rt.state.pieces.is_empty());
        }
    }
}

/// A browser on a computer's grid address showed that address over the box, and the project was cut to "No pr…" for it.
#[test]
fn the_computer_gives_way_to_the_project_over_the_box() {
    let long = "mokhless-macbook-pro--m0xoo.grid.trywisp.dev";
    for (size, project) in [
        ((390.0, 844.0), ""),
        ((360.0, 800.0), ""),
        ((360.0, 800.0), "storefront-checkout"),
        ((320.0, 640.0), "a-project-with-a-long-name-too"),
    ] {
        let mut rt = open(size, 1.0, &json!({}), vec![], Page::New);
        let wide = |rt: &mut Runtime<App>, name: &str| {
            let name = name.to_owned();
            rt.update(move |s, _| {
                s.pick.project = project.to_owned();
                s.here.url = format!("https://{long}");
                s.hear(vec![News::Named(name)]);
            });
            settle(rt);
            (at(rt, "pick-project"), at(rt, "pick-place"))
        };
        let (alone, _) = wide(&mut rt, "Mac");
        let (beside, place) = wide(&mut rt, long);
        assert!((alone[2] - beside[2]).abs() < 1.0, "{size:?} {project}: {alone:?} {beside:?}");
        assert!(place[0] + place[2] <= size.0 && place[2] >= 32.0, "{size:?} {project}: {place:?}");
    }
}

#[test]
fn a_computer_seen_from_elsewhere_goes_by_its_own_name() {
    let mut rt = open((390.0, 844.0), 1.0, &json!({}), vec![], Page::New);
    rt.update(|s, _| {
        s.here.url = "https://studio--ada.grid.example".to_owned();
        assert_eq!(s.home_name(), "studio--ada.grid.example", "until it has said it");
        s.hear(vec![News::Named("Ada's Studio".to_owned())]);
        assert_eq!(s.home_name(), "Ada's Studio");
        s.here.url = "http://127.0.0.1:4477".to_owned();
        assert_eq!(s.home_name(), "This computer");
    });
}

/// New task over the project `web`, whose own word on worktrees is `says`.
fn in_web(size: (f32, f32), says: &Value) -> Runtime<App> {
    let mut rt = open(size, 1.0, &json!({}), vec![], Page::New);
    let v = json!({ "id": "web", "body": { "path": "/code/web", "worktree": { "enabled": says } } });
    rt.update(move |s, _| {
        s.hear(vec![News::Snapshot("config".to_owned(), vec![Row { e: "project".to_owned(), id: "web".to_owned(), v }])]);
        s.pick.project = "web".to_owned();
        s.pop = Some(Pop::Place);
    });
    settle(&mut rt);
    rt
}

fn press(rt: &mut Runtime<App>, key: &str) {
    let r = at(rt, key);
    let (x, y) = (r[0] + r[2] / 2.0, r[1] + r[3] / 2.0);
    rt.pointer_move(x, y);
    rt.pointer_down(x, y);
    rt.pointer_up(x, y);
    settle(rt);
}

/// The menu said "Own worktree" and nothing asked for one, so tasks worked in the project's own folder.
#[test]
fn a_new_task_asks_for_the_worktree_the_menu_says() {
    for size in SIZES {
        let mut rt = in_web(size, &Value::Null);
        assert_eq!(rt.state.new_args("x")["worktree"], json!(true), "{size:?}");
        press(&mut rt, "tree-project");
        assert_eq!(rt.state.new_args("x")["worktree"], json!(false), "{size:?}");
        assert!(rt.state.conf_is("worktrees.worktree", "off"), "kept for the next ones");
        assert!(find(&rt, "tree-own").is_some(), "the menu stays open");
        press(&mut rt, "tree-own");
        assert_eq!(rt.state.new_args("x")["worktree"], json!(true), "{size:?}");
        assert!(rt.state.conf_is("worktrees.worktree", "on"));
    }
}

#[test]
fn what_a_project_says_of_worktrees_stands_until_you_pick_for_one_task() {
    let mut rt = in_web(SIZES[0], &json!(false));
    assert_eq!(rt.state.new_args("x")["worktree"], json!(false));
    press(&mut rt, "tree-own");
    assert_eq!(rt.state.new_args("x")["worktree"], json!(true));
    assert!(!rt.state.conf_is("worktrees.worktree", "on"), "Settings are for the other projects");
    rt.update(|s, _| s.extra = wisp_native::compose::Extra::default());
    assert_eq!(rt.state.new_args("x")["worktree"], json!(false), "the next one is as the project says");
}

#[test]
fn where_it_works_is_asked_only_where_there_is_a_choice() {
    use wisp_native::compose::Place;
    let mut rt = in_web(SIZES[0], &Value::Null);
    rt.update(|s, _| s.extra.also.push(("codex".to_owned(), String::new())));
    settle(&mut rt);
    assert!(find(&rt, "trees").is_none(), "side by side, each has its own");
    rt.update(|s, _| {
        s.set("worktrees.worktree", &json!("off"));
        assert_eq!(s.new_args("x")["worktree"], json!(true));
        s.extra.also.clear();
        s.place = Place::Sandbox(String::new());
    });
    settle(&mut rt);
    assert!(find(&rt, "trees").is_none() && rt.state.new_args("x").get("worktree").is_none(), "a sandbox is a copy");
    rt.update(|s, _| {
        s.place = Place::Here;
        s.pick.project.clear();
    });
    settle(&mut rt);
    assert!(find(&rt, "trees").is_none() && rt.state.new_args("x").get("worktree").is_none(), "no project, no folder");
}

#[test]
fn while_you_dictate_the_bar_is_cancel_the_wave_and_done_at_every_size() {
    for size in SIZES {
        for text in [1.0, 2.0] {
            for page in [Page::New, Page::Task("t".to_owned())] {
                let mut rt = open(size, text, &json!({}), vec![button(0, "Checklist")], page.clone());
                let said = format!("{page:?} at {size:?}, text {text}");
                let was = at(&rt, "box");
                rt.update(|s, _| {
                    let key = s.draft_key().to_owned();
                    s.mic = true;
                    s.voice = Some(wisp_native::voice::Voice::test(&key));
                });
                settle(&mut rt);
                let (b, bar) = (at(&rt, "box"), at(&rt, "dictating"));
                assert_eq!(b, was, "{said}: nothing moves");
                let (no, wave, yes) = (at(&rt, "undictate"), at(&rt, "dictating-wave"), at(&rt, "dictated"));
                assert!(inside(no, b) && inside(yes, b), "{said}: {no:?} {yes:?} in {b:?}");
                assert!(no[0] + no[2] <= wave[0] + 1.0 && wave[0] + wave[2] <= yes[0] + 1.0, "{said}: {no:?} {wave:?} {yes:?}");
                assert!((yes[0] + yes[2] - bar[0] - bar[2]).abs() < 1.0, "{said}: Done at the end, {yes:?} {bar:?}");
                for gone in ["plus", "pick-agent", "pick-mode", "mic", "send"] {
                    assert!(find(&rt, gone).is_none(), "{said}: {gone}");
                }
                rt.update(|s, _| s.dictated(1, wisp_native::voice::Heard::Words("fix the login".to_owned(), 1)));
                settle(&mut rt);
                rt.update(|s, _| s.undictate());
                settle(&mut rt);
                assert!(find(&rt, "dictating").is_none() && find(&rt, "send").is_some(), "{said}");
                let undo = at(&rt, "untake");
                assert!(inside(undo, at(&rt, "page")) && undo[1] + undo[3] <= at(&rt, "box")[1] + 1.0, "{said}: {undo:?}");
            }
        }
    }
}

#[test]
fn undo_in_the_box_brings_back_what_a_cancel_took_out() {
    let mut rt = open(SIZES[0], 1.0, &json!({}), Vec::new(), Page::New);
    rt.update(|s, tx| {
        s.write("Hi.");
        let key = s.draft_key().to_owned();
        s.voice = Some(wisp_native::voice::Voice::test(&key));
        s.dictated(1, wisp_native::voice::Heard::Words("fix the login".to_owned(), 1));
        tx.focus("prompt", false);
    });
    settle(&mut rt);
    let text = |rt: &mut Runtime<App>| rt.state.draft().unwrap().text.clone();
    rt.update(|s, tx| {
        s.undictate();
        tx.focus("prompt", false);
    });
    settle(&mut rt);
    assert_eq!(text(&mut rt), "Hi.");
    rt.key(rune::KeyEvent { key: rune::Key::Command('z'), mods: rune::Mods { cmd: true, ..rune::Mods::default() } });
    settle(&mut rt);
    assert_eq!(text(&mut rt), "Hi. fix the login");
}
