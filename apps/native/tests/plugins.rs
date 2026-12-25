//! What a plugin adds to the window (ADR-0234): a scene under each part, that stops when nobody looks, and sections of New
//! task that run only while it's open.

use std::sync::atomic::{AtomicUsize, Ordering};

use rune::{Env, Runtime};
use serde_json::{Value, json};
use wisp_native::link::{Link, News};
use wisp_native::state::{App, Page, Pop};
use wisp_native::ui;
use wisp_native::web::APPS;
use wisp_protocol::Row;

const DESK: (f32, f32) = (1280.0, 800.0);
const PHONE: (f32, f32) = (390.0, 844.0);

fn task(id: &str) -> Row {
    let v: Value = json!({ "id": id, "agent": "claude", "state": "review", "title": "Fix the login", "created_at": 1, "updated_at": 2,
        "body": { "cwd": "/code/web" }, "summary": { "project": "web", "status": "review" } });
    Row { e: "session".to_owned(), id: id.to_owned(), v }
}

fn open(size: (f32, f32), dark: bool, scenes: &Value, page: Page) -> Runtime<App> {
    let mut rt = Runtime::new(App::with(Link::offline()), ui::view, size, Env::new(dark, 2.0));
    let styles = json!([{ "plugin": "user.a", "mark": "m", "look": { "scenes": scenes } }]);
    rt.update(move |s, _| {
        s.hear(vec![News::Snapshot("list".to_owned(), vec![task("t"), task("o")])]);
        s.change.styles = styles;
        s.dress();
        s.go(page);
    });
    for _ in 0..90 {
        rt.frame(1.0 / 60.0);
    }
    rt
}

fn gradient(motion: &str) -> Value {
    json!({ "gradient": "linear", "stops": [["#17203f", 0], ["#111111", 1]], "motion": motion, "strength": 0.2 })
}

#[test]
fn each_part_has_its_scene_under_it_and_nothing_without_one() {
    let on_task = Page::Task("t".to_owned());
    // where it's seen: on New task, on a task
    let all = [("home", [1, 0]), ("page", [1, 1]), ("sidebar", [1, 1]), ("box", [1, 1])];
    for size in [DESK, PHONE] {
        for dark in [false, true] {
            for (i, page) in [Page::New, on_task.clone()].into_iter().enumerate() {
                let none = open(size, dark, &json!({}), page.clone()).element_shaders().len();
                assert_eq!(none, 0, "a look with no scene costs nothing: {page:?} {size:?}");
                for (name, seen) in all {
                    // the sidebar of a phone is away until it's asked for
                    let want = if name == "sidebar" && size == PHONE { 0 } else { seen[i] };
                    let rt = open(size, dark, &json!({ name: gradient("still") }), page.clone());
                    assert_eq!(rt.element_shaders().len(), want, "{name} on {page:?} at {size:?}, dark {dark}");
                }
            }
        }
    }
}

#[test]
fn the_send_button_has_its_own() {
    let mut rt = open(DESK, true, &json!({ "send": { "gradient": "linear", "stops": [["#ededed", 0], ["#d8d8ff", 1]] } }), Page::New);
    rt.update(|s, _| s.write("hello"));
    for _ in 0..30 {
        rt.frame(1.0 / 60.0);
    }
    assert_eq!(rt.element_shaders().len(), 1);
}

#[test]
fn a_moving_one_rests_when_the_window_isnt_the_one_in_use_or_it_isnt_in_sight() {
    let mut rt = open(DESK, true, &json!({ "home": gradient("drift") }), Page::New);
    rt.window_focus(true);
    rt.frame(0.02);
    assert!(rt.state.scenes.clock.running(), "it moves");
    let at = rt.state.scenes.clock.seconds();
    rt.window_focus(false);
    rt.frame(0.02);
    assert!(!rt.state.scenes.clock.running(), "it rests behind other windows");
    rt.window_focus(true);
    rt.frame(0.02);
    assert!(rt.state.scenes.clock.running() && rt.state.scenes.clock.seconds() - at < 1.0, "and goes on from there");
    rt.update(|s, _| s.go(Page::Crew));
    rt.frame(0.02);
    assert!(!rt.state.scenes.clock.running(), "another page has none");
    rt.set_system_reduced_motion(true);
    rt.update(|s, _| s.go(Page::New));
    rt.frame(0.02);
    assert!(!rt.state.scenes.clock.running(), "less motion was asked for");
    assert_eq!(rt.element_shaders().len(), 1, "it's still drawn");
}

/// The shader's clock is all that moves: the page isn't made again for it.
#[test]
fn a_moving_one_never_makes_the_page_again() {
    static MADE: AtomicUsize = AtomicUsize::new(0);
    fn counted(app: &App, cx: &mut rune::Cx<App>) -> rune::El {
        MADE.fetch_add(1, Ordering::Relaxed);
        ui::view(app, cx)
    }
    let mut rt = Runtime::new(App::with(Link::offline()), counted, DESK, Env::new(true, 2.0));
    rt.update(|s, _| {
        s.change.styles = json!([{ "plugin": "user.a", "look": { "scenes": { "home": gradient("drift") } } }]);
        s.dress();
    });
    rt.window_focus(true);
    for _ in 0..90 {
        rt.frame(1.0 / 60.0);
    }
    let made = MADE.load(Ordering::Relaxed);
    let at = rt.state.scenes.clock.seconds();
    for _ in 0..20 {
        std::thread::sleep(std::time::Duration::from_millis(20));
        rt.frame(1.0 / 60.0);
    }
    assert!(rt.state.scenes.clock.seconds() > at);
    assert_eq!(MADE.load(Ordering::Relaxed), made);
}

fn section(id: &str, more: &Value) -> Value {
    let mut u = json!({ "plugin": "user.a", "id": id, "place": "shell.home", "title": "Today", "module": "wisp.render('hi')" });
    u.as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
    u
}

fn ids(rt: &Runtime<App>) -> Vec<String> {
    rt.state.pieces.iter().map(|p| p.id.clone()).collect()
}

#[test]
fn a_section_runs_while_new_task_is_open_and_no_longer() {
    let mut rt = open(DESK, true, &json!({}), Page::Task("t".to_owned()));
    let own = section("user.a.two", &json!({ "module": "", "html": "<p>hi</p>", "bottom": true, "height": 90 }));
    let more: Vec<Value> = (3..6).map(|n| section(&format!("user.a.{n}"), &json!({}))).collect();
    rt.update(move |s, _| {
        s.change.drawn = [vec![section("user.a.one", &json!({})), own], more].concat();
        s.dress();
    });
    assert_eq!(ids(&rt), Vec::<String>::new(), "a task has none");
    rt.update(|s, _| s.go(Page::New));
    rt.frame(0.1);
    if !APPS {
        assert_eq!(ids(&rt), Vec::<String>::new(), "nothing runs where there's no place for it");
        return;
    }
    assert_eq!(ids(&rt), ["user.a.one", "user.a.two", "user.a.3"], "three of one plugin at most");
    assert!(rt.element_details("sections-over").is_some() && rt.element_details("sections-under").is_some());
    // another look leaves what runs alone
    let slot = rt.state.pieces[0].web.slot.id();
    rt.update(|s, _| s.dress());
    assert_eq!(rt.state.pieces[0].web.slot.id(), slot);
    // asking for a change is another page
    rt.update(|s, _| s.ask_change());
    assert_eq!(ids(&rt), Vec::<String>::new());
    rt.update(|s, _| s.ask_task());
    assert_eq!(ids(&rt).len(), 3);
    // off
    rt.update(|s, _| {
        s.change.drawn.retain(|u| u["id"] == "user.a.two");
        s.dress();
    });
    assert_eq!(ids(&rt), ["user.a.two"]);
    rt.update(|s, _| s.go(Page::Crew));
    assert_eq!(ids(&rt), Vec::<String>::new());
}

#[test]
fn the_pages_own_lists_stay_whatever_a_look_says_and_only_its_title_changes() {
    let mut rt = open(DESK, true, &json!({}), Page::New);
    rt.update(|s, _| {
        s.change.styles = json!([{ "plugin": "user.a", "look": { "title": "Good evening", "hide": ["crew", "tasks", "lists"] } }]);
        s.dress();
    });
    rt.frame(0.1);
    let said = rt.element_details("line").unwrap().displayed_text().unwrap_or_default().to_owned();
    // two tasks wait: that's said first
    assert!(said == "Good evening" || said.contains("need"), "{said}");
    assert!(rt.element_details("asks").is_some() || rt.element_details("new").is_some());
}

/// Where the web view of a page in HTML goes: what the window is told each frame, which no test here can see drawn.
#[test]
fn an_html_sections_web_view_is_in_its_place_and_never_over_what_opens() {
    // Linux shows no page inside the window: the section says so instead, and there's no web view to place
    if !APPS {
        return;
    }
    let settle = |rt: &mut Runtime<App>| {
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
    };
    let twice = |r: [f32; 4]| r.map(|x| x * 2.0);
    for size in [DESK, PHONE] {
        let mut rt = open(size, true, &json!({}), Page::New);
        // many of them, and taller than the window: it scrolls
        rt.update(|s, _| {
            s.change.drawn = (0..3)
                .map(|n| section(&format!("user.a.{n}"), &json!({ "module": "", "html": "<p>hi</p>", "bottom": n > 0, "height": 400 })))
                .collect();
            s.dress();
        });
        settle(&mut rt);
        let place =
            |rt: &Runtime<App>, key: &str| rt.elements().iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting).map(|e| e.rect);
        let right = |rt: &Runtime<App>, when: &str| {
            let seen: Vec<[f32; 4]> = rt.native_views().iter().map(|d| d.rect).collect();
            assert!(!seen.is_empty(), "{size:?} {when}: one is in sight");
            for d in rt.native_views() {
                let p = rt.state.pieces.iter().find(|p| p.web.slot.id() == d.view_id).unwrap();
                let whole = twice(place(rt, &format!("piece-{}", p.id)).unwrap());
                let shown = d.clip.unwrap_or(d.rect);
                assert!(
                    (d.rect[0] - whole[0]).abs() < 2.0 && (d.rect[1] - whole[1]).abs() < 2.0 && (d.rect[2] - whole[2]).abs() < 2.0,
                    "{when}: {:?} in {whole:?}",
                    d.rect
                );
                assert!((d.rect[3] - 800.0).abs() < 2.0, "{when}: {:?}", d.rect);
                assert!(
                    shown[1] >= -1.0
                        && shown[1] + shown[3] <= size.1 * 2.0 + 1.0
                        && shown[0] >= -1.0
                        && shown[0] + shown[2] <= size.0 * 2.0 + 1.0,
                    "{when}: {shown:?}"
                );
                assert!((d.opacity - 1.0).abs() < 0.01, "{when}");
            }
            seen
        };
        let was = right(&rt, "at rest");
        rt.wheel_xy(size.0 * 0.6, size.1 * 0.5, 0.0, -120.0);
        settle(&mut rt);
        assert_ne!(right(&rt, "scrolled"), was, "it went with the page");
        rt.wheel_xy(size.0 * 0.6, size.1 * 0.5, 0.0, -4000.0);
        settle(&mut rt);
        // a web view is drawn over the window: while a menu or Search is open it's taken out, so it can't hide one or take its
        // press, and it comes back where it was
        let was = right(&rt, "at the end");
        for menu in [true, false] {
            rt.update(|s, tx| if menu { s.open_pop(Pop::Agent, tx) } else { s.open_find(tx) });
            settle(&mut rt);
            assert!(place(&rt, if menu { "pop" } else { "find" }).is_some() && rt.native_views().is_empty(), "{size:?}, a menu: {menu}");
            rt.update(|s, _| {
                s.pop = None;
                s.find = None;
            });
            settle(&mut rt);
            assert_eq!(right(&rt, "after"), was);
        }
        // the card of a button isn't a menu: its page is whole inside it, and the ones under it have the card cut out of them
        rt.update(|s, _| {
            s.change.drawn.push(json!({ "plugin": "user.a", "id": "user.a.b", "place": "shell.box", "title": "Go", "icon": "clock", "module": "", "html": "<p>hi</p>", "height": 200 }));
            s.dress();
            s.press_box("user.a.b", false);
        });
        settle(&mut rt);
        let card = twice(place(&rt, "box-card").unwrap());
        let own = rt.state.pieces.iter().find(|p| p.id == "user.a.b").unwrap().web.slot.id();
        let mut under = 0;
        for d in rt.native_views() {
            let shown = d.clip.unwrap_or(d.rect);
            if d.view_id == own {
                assert_eq!((d.clip, d.occluders.len()), (None, 0), "{size:?}: whole");
                assert!(
                    shown[0] >= card[0]
                        && shown[1] >= card[1]
                        && shown[0] + shown[2] <= card[0] + card[2]
                        && shown[1] + shown[3] <= card[1] + card[3],
                    "{shown:?} in {card:?}"
                );
                continue;
            }
            let (top, end) = (shown[1].max(card[1]), (shown[1] + shown[3]).min(card[1] + card[3]));
            if end - top > 1.0 {
                under += 1;
                let mid = f32::midpoint(top, end);
                assert!(
                    d.occluders.iter().any(|o| o.rect[1] <= mid && mid <= o.rect[1] + o.rect[3] && o.rect[2] >= card[2] - 4.0),
                    "{size:?}: {:?}",
                    d.occluders
                );
            }
        }
        assert!(under > 0, "{size:?}: a section lies under the card");
    }
}
