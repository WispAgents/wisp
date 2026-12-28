//! Call stands in every prompt box, a crew member's too, and never past its edge.

#![allow(clippy::unwrap_used, clippy::panic, reason = "a test")]

use rune::{Env, Runtime};
use serde_json::json;
use wisp_call_api::Down;
use wisp_native::call::Said;
use wisp_native::link::{Link, News};
use wisp_native::state::{Agent, App, Page};
use wisp_native::ui;
use wisp_protocol::Row;

fn open(size: (f32, f32), page: Page, on: bool) -> Runtime<App> {
    let mut rt = Runtime::new(App::with(Link::offline()), ui::view, size, Env::new(true, 2.0));
    let row = json!({ "id": "t", "agent": "claude", "state": "review", "title": "Fix the login", "created_at": 1, "updated_at": 2,
        "body": { "cwd": "/code/web" }, "summary": { "project": "web", "status": "review" } });
    rt.update(move |s, _| {
        s.hear(vec![News::Snapshot("list".to_owned(), vec![Row { e: "session".to_owned(), id: "t".to_owned(), v: row }])]);
        s.crew = vec![
            json!({ "id": "ada", "name": "Ada", "agent": "claude", "model": "claude-a-model-with-a-long-name-20270101", "mode": "auto" }),
        ];
        s.conf.insert("call.on".to_owned(), json!({ "value": on }));
        s.go(page);
    });
    for _ in 0..60 {
        rt.frame(1.0 / 60.0);
    }
    rt
}

/// `[x, y, w, h]` of what has this key.
fn find(rt: &Runtime<App>, key: &str) -> Option<[f32; 4]> {
    rt.elements().iter().find(|e| e.key.as_deref() == Some(key) && !e.exiting).map(|e| e.rect)
}

#[test]
fn every_box_has_call_beside_send_when_calls_are_on() {
    for size in [(1280.0, 800.0), (390.0, 844.0), (320.0, 640.0)] {
        for page in [Page::New, Page::Task("t".to_owned()), Page::Crew, Page::Member("ada".to_owned())] {
            let rt = open(size, page.clone(), true);
            let call = find(&rt, "call").unwrap_or_else(|| panic!("no Call on {page:?} at {size:?}"));
            let send = find(&rt, "send").unwrap_or_else(|| panic!("no Send on {page:?} at {size:?}"));
            assert!(call[2] >= 28.0 && call[0] >= 0.0, "{call:?} on {page:?} at {size:?}");
            // a finger's room around each may touch the other's; what's drawn may not
            assert!(send[0] - call[0] >= 32.0, "Call {call:?} is over Send {send:?} on {page:?} at {size:?}");
            assert!(send[0] + send[2] <= size.0, "Send {send:?} is past the edge on {page:?} at {size:?}");
            assert!(find(&open(size, page.clone(), false), "call").is_none(), "calls are off on {page:?}");
        }
    }
}

/// What you put on a call is on its page by name at every width, and Add files stands with Mute and End inside the edge.
#[test]
fn what_you_drop_on_a_call_is_on_its_page() {
    for size in [(1280.0, 800.0), (390.0, 844.0), (320.0, 640.0)] {
        let mut rt = open(size, Page::Task("t".to_owned()), true);
        rt.update(|s, _| {
            s.ring();
            let n = s.call.as_ref().unwrap().n;
            let file = |id: &str, name: &str, mime: &str| json!({ "id": id, "name": name, "mime": mime });
            let long = "a very long name for a spreadsheet of last quarter's numbers, final, really final.csv";
            let files = json!({ "type": "files", "files": [file("up", "shot.png", "image/png"), file("doc", long, "text/csv")] });
            for d in [json!({ "type": "ready", "rate": 24_000 }), files] {
                s.hear(vec![News::Call(n, Box::new(wisp_native::call::Said::Down(serde_json::from_value(d).unwrap())))]);
            }
        });
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
        for key in ["given-up", "given-doc", "call-add", "mute", "end-call"] {
            let [x, _, w, h] = find(&rt, key).unwrap_or_else(|| panic!("no {key} at {size:?}"));
            assert!(x >= 0.0 && x + w <= size.0 && w > 20.0 && h >= 32.0, "{key} at {x}, {w} by {h}, at {size:?}");
        }
        let (add, end) = (find(&rt, "call-add").unwrap(), find(&rt, "end-call").unwrap());
        assert!(add[0] + add[2] <= end[0], "at {size:?}");
        rt.update(|s, _| s.hang_up());
    }
}

/// A call that was a task of its own is written to like any once it's over; while it goes on, or as a part of another
/// task, it isn't.
#[test]
fn a_call_that_is_over_has_a_box() {
    for size in [(1280.0, 800.0), (390.0, 844.0), (320.0, 640.0)] {
        for (call, lead, has) in [(json!({ "seconds": 9 }), "", true), (json!({}), "", false), (json!({ "seconds": 9 }), "t", false)] {
            let mut rt = open(size, Page::New, true);
            let row = json!({ "id": "c", "agent": "claude", "state": "review", "title": "Call: how is it", "createdAt": 1, "updatedAt": 2,
                "call": call, "parentId": lead });
            rt.update(move |s, _| {
                s.hear(vec![News::Snapshot("list".to_owned(), vec![Row { e: "session".to_owned(), id: "c".to_owned(), v: row }])]);
                s.go(Page::Task("c".to_owned()));
            });
            for _ in 0..60 {
                rt.frame(1.0 / 60.0);
            }
            assert_eq!(find(&rt, "send").is_some(), has, "{call} under {lead:?} at {size:?}");
        }
    }
}

/// On a call, with these blocks on its screen.
fn on_call(size: (f32, f32), blocks: Vec<serde_json::Value>) -> Runtime<App> {
    let mut rt = open(size, Page::Task("t".to_owned()), true);
    rt.update(move |s, _| {
        s.pretend_call(1, "c");
        let down = |d: Down| News::Call(1, Box::new(Said::Down(d)));
        s.hear(vec![down(Down::Ready { rate: 24_000 }), down(Down::Screen { blocks })]);
    });
    for _ in 0..60 {
        rt.frame(1.0 / 60.0);
    }
    rt
}

/// With something to look at, the words and the line that moves are one low strip at the top and what's shown is under it with
/// the page's width, whatever it is and however wide the window: nothing is ever beside anything (ADR-0272).
#[test]
fn what_is_shown_on_a_call_is_under_the_words_and_has_the_room() {
    let code = "let spot = 1;\n".repeat(80);
    let walk = json!({ "type": "walk", "title": "Booking", "stops": [
        { "title": "Who", "say": "Who asks.", "code": code, "line": 1, "lines": [2, 3] },
        { "title": "Room", "say": "Is there room.", "code": code, "line": 1, "lines": [40, 42] }] });
    let pick = json!({ "type": "question", "question": "Which one?", "options": [{ "label": "One" }, { "label": "Two" }] });
    for size in [(1280.0, 800.0), (1920.0, 1080.0), (760.0, 520.0), (390.0, 844.0), (320.0, 568.0)] {
        let alone = on_call(size, Vec::new());
        let [_, _, _, before] = find(&alone, "wave").unwrap();
        assert!(find(&alone, "call-strip").is_none());
        for b in [&walk, &pick] {
            let rt = on_call(size, vec![b.clone()]);
            let strip = find(&rt, "call-strip").unwrap();
            let (wave, room, bar) = (find(&rt, "wave").unwrap(), find(&rt, "shown-1").unwrap(), find(&rt, "call-bar").unwrap());
            let what = &b["type"];
            assert!(strip[3] <= 48.0 && wave[3] < before && wave[1] >= strip[1], "{what} at {size:?}: {strip:?} {wave:?}");
            assert!(room[1] >= strip[1] + strip[3] - 0.5, "{what} at {size:?} is not under the words: {room:?} {strip:?}");
            assert!(room[1] + room[3] <= bar[1] + 0.5, "{what} at {size:?} runs into the foot: {room:?} {bar:?}");
            assert!(room[3] >= size.1 * 0.6, "{what} at {size:?} has {} of {} px", room[3], size.1);
            let shown = find(&rt, "screen").unwrap();
            assert!(shown[0] >= 0.0 && shown[0] + shown[2] <= size.0, "{what} at {size:?} is past the edge: {shown:?}");
        }
    }
}

/// The voice of a call is in Settings with the rest of Calls, with a way to hear it, and in the bar of a call.
#[test]
fn the_voice_of_a_call_is_in_settings_and_on_the_call() {
    for size in [(1280.0, 800.0), (390.0, 844.0), (320.0, 640.0)] {
        let mut rt = open(size, Page::Settings(wisp_native::settings::Part::Calls), true);
        rt.update(|s, _| {
            s.settings = vec![
                json!({ "key": "call.voice", "value": "eve", "decl": { "type": "enum", "values": ["marius", "eve"], "title": "Voice" } }),
            ];
            s.conf.insert("call.voice".to_owned(), json!({ "value": "eve" }));
        });
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
        for key in ["set-call.voice", "hear-call.voice"] {
            let r = find(&rt, key).unwrap_or_else(|| panic!("no {key} at {size:?}"));
            assert!(r[0] >= 0.0 && r[0] + r[2] <= size.0 + 0.5, "{key} {r:?} is past the edge at {size:?}");
        }
        rt.update(|s, _| {
            s.go(Page::New);
            s.pretend_call(1, "");
        });
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
        let (v, fold) = (find(&rt, "call-voice").unwrap(), find(&rt, "fold-call").unwrap());
        assert!(v[0] >= 0.0 && v[0] + v[2] <= fold[0] + 0.5, "Voice {v:?} is over Minimize {fold:?} at {size:?}");
        assert!(fold[0] + fold[2] <= size.0 + 0.5, "{fold:?} at {size:?}");
    }
}

/// Who does a quick job and which model talks are picked, never typed, on a desktop and a phone. The model was a field that
/// opened on a press, named as if it were about jobs.
#[test]
fn who_works_on_a_call_and_its_model_are_picked() {
    for size in [(1280.0, 800.0), (390.0, 844.0), (320.0, 640.0)] {
        let mut rt = open(size, Page::Settings(wisp_native::settings::Part::Calls), true);
        rt.update(|s, _| {
            s.agents = vec![Agent { id: "claude".into(), name: "Claude Code".into(), models: vec![("opus".into(), "Opus".into())], ..Agent::default() }];
            s.settings = vec![
                json!({ "key": "call.jobs", "value": "helper", "decl": { "type": "enum", "values": ["helper", "itself"], "title": "Jobs" } }),
                json!({ "key": "call.model", "value": "", "decl": { "type": "string", "title": "Model" } }),
            ];
            let list = s.list_for("call.model", &json!("")).unwrap().0;
            assert_eq!(list, [("", "Picked for you"), ("opus", "Claude Code, Opus")].map(|(a, b)| (a.to_owned(), b.to_owned())));
        });
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
        for key in ["set-call.jobs", "set-call.model"] {
            let r = find(&rt, key).unwrap_or_else(|| panic!("no {key} at {size:?}"));
            assert!(r[0] >= 0.0 && r[0] + r[2] <= size.0 + 0.5, "{key} {r:?} is past the edge at {size:?}");
        }
    }
}

/// The speech model is in Settings, by what each one is good at.
#[test]
fn what_hears_you_is_picked_in_settings() {
    for size in [(1280.0, 800.0), (390.0, 844.0), (320.0, 640.0)] {
        let mut rt = open(size, Page::Settings(wisp_native::settings::Part::Calls), true);
        rt.update(|s, _| {
            s.settings = vec![
                json!({ "key": "voice.model", "value": "moonshine-base", "decl": { "type": "enum", "values": ["moonshine-base", "parakeet-v3", "cloud"], "title": "Speech" } }),
                json!({ "key": "voice.cloud", "value": "assemblyai", "decl": { "type": "enum", "values": ["assemblyai", "elevenlabs"], "title": "Service" } }),
            ];
        });
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
        let r = find(&rt, "set-voice.model").unwrap_or_else(|| panic!("no picker at {size:?}"));
        assert!(r[0] >= 0.0 && r[0] + r[2] <= size.0 + 0.5, "{r:?} is past the edge at {size:?}");
        assert!(find(&rt, "set-voice.cloud").is_none() && find(&rt, "cloud-key").is_none(), "only with Cloud");
        rt.update(|s, _| {
            s.settings[0]["value"] = json!("cloud");
            s.conf.insert("voice.model".to_owned(), json!({ "value": "cloud" }));
            s.read("voice", "voice.status", json!({}));
            s.reads.get_mut("voice").unwrap().v =
                Some(json!({ "cloud": { "name": "AssemblyAI", "secret": "ASSEMBLYAI_API_KEY", "key": false } }));
        });
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
        for key in ["set-voice.cloud", "cloud-key"] {
            let r = find(&rt, key).unwrap_or_else(|| panic!("no {key} at {size:?}"));
            assert!(r[0] >= 0.0 && r[0] + r[2] <= size.0 + 0.5, "{key} {r:?} is past the edge at {size:?}");
        }
    }
}

/// Who works for a call is in its task, as a subagent is in its lead's: while it goes on and after, on a desktop and a phone.
/// A crew member's job is their own task, and one from before is the task the first job began.
#[test]
fn a_calls_helpers_are_in_its_task() {
    let row = |id: &str, more: serde_json::Value| {
        let mut v = json!({ "id": id, "agent": "claude", "state": "running", "title": id, "created_at": 1, "updated_at": 2,
            "body": { "cwd": "/code/web" }, "summary": { "project": "web" } });
        for (k, x) in more.as_object().unwrap() {
            if k == "parentId" { v[k] = x.clone() } else { v["summary"][k] = x.clone() }
        }
        Row { e: "session".to_owned(), id: id.to_owned(), v }
    };
    for size in [(1280.0, 800.0), (390.0, 844.0), (320.0, 640.0)] {
        for (call, helper) in [
            (json!({}), json!({ "parentId": "c" })),
            (json!({ "seconds": 9, "task": null }), json!({ "parentId": "c" })),
            (json!({}), json!({ "calledFrom": "c" })),
            (json!({ "seconds": 9, "task": "h" }), json!({})),
        ] {
            let mut rt = open(size, Page::New, true);
            let rows = vec![row("c", json!({ "call": call })), row("h", helper.clone())];
            rt.update(move |s, _| {
                s.hear(vec![News::Snapshot("list".to_owned(), rows)]);
                s.go(Page::Task("c".to_owned()));
            });
            for _ in 0..60 {
                rt.frame(1.0 / 60.0);
            }
            assert_eq!(rt.state.kids.get("c"), Some(&vec!["h".to_owned()]), "{call} {helper}");
            assert!(find(&rt, "helpers-all").is_some() || find(&rt, "act-Helpers").is_some(), "{call} {helper} at {size:?}");
        }
    }
}

/// Calls has your crew and your projects at every width, with the calls you have as tabs over them; nothing runs into another.
#[test]
fn whom_to_call_fits_beside_your_calls() {
    for size in [(1280.0, 800.0), (760.0, 600.0), (390.0, 844.0), (320.0, 640.0)] {
        for calls in 0..4 {
            let mut rt = open(size, Page::Calls, true);
            rt.update(|s, _| {
                let web = json!({ "body": { "path": "/code/web" } });
                s.hear(vec![News::Snapshot("config".to_owned(), vec![Row { e: "project".to_owned(), id: "web".to_owned(), v: web }])]);
                s.agents = ["Claude Code", "Codex"].map(|n| Agent { id: n.into(), name: n.into(), ..Agent::default() }).into();
                for n in 1..=calls {
                    s.pretend_call(n, "t");
                }
                s.new_call();
            });
            for _ in 0..60 {
                rt.frame(1.0 / 60.0);
            }
            let at = format!("{calls} at {size:?}");
            for key in ["call-ada", "call-in-web", "call-agent"] {
                let r = find(&rt, key).unwrap_or_else(|| panic!("no {key} with {at}"));
                assert!(r[0] >= 0.0 && r[0] + r[2] <= size.0 && r[3] >= 32.0, "{key} {r:?} with {at}");
            }
            assert_eq!(find(&rt, "call-new").is_some(), calls > 0, "{at}");
            let mut end = 0.0;
            for e in rt.elements().iter().filter(|e| !e.exiting) {
                if e.key.as_deref().is_some_and(|k| k.starts_with("tab-") || k == "held-calls" || k == "call-new") {
                    assert!(e.rect[0] >= end - 0.5 && e.rect[0] + e.rect[2] <= size.0 + 0.5, "{:?} {:?} after {end}, {at}", e.key, e.rect);
                    end = e.rect[0] + e.rect[2];
                }
            }
        }
    }
}

/// Search stands beside what puts the sidebar away, and still does once it's away; a phone has it beside New task.
#[test]
fn search_is_beside_the_sidebars_button() {
    for (size, hidden) in [((1280.0, 800.0), false), ((1280.0, 800.0), true), ((390.0, 844.0), false)] {
        let mut rt = open(size, Page::New, true);
        rt.update(|s, _| {
            s.drawer = size.0 < 400.0;
            if hidden {
                s.toggle_side();
            }
        });
        for _ in 0..60 {
            rt.frame(1.0 / 60.0);
        }
        let find = |k: &str| find(&rt, k).unwrap_or_else(|| panic!("no {k} at {size:?}, {hidden}"));
        let (search, other) = (find("go-find"), find(if size.0 < 400.0 { "go-new" } else { "fold" }));
        assert!((search[1] + search[3] / 2.0 - other[1] - other[3] / 2.0).abs() <= 1.0, "{search:?} {other:?}");
        assert!(search[0] + search[2] <= other[0] + 0.5 || other[0] + other[2] <= search[0] + 0.5, "{search:?} {other:?}");
    }
}

#[test]
fn the_sidebar_says_the_key_of_calls() {
    for on in [true, false] {
        let rt = open((1280.0, 800.0), Page::New, on);
        assert_eq!(rt.elements().iter().any(|e| e.text.as_deref() == Some(wisp_native::keys::CALLS)), on);
    }
}
