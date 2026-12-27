#![allow(clippy::unwrap_used)]

use super::mix::{Mix, Said};
use super::wire::{Got, Reader, SERVICES, Service, Why};
use crate::engine::Ev;
use wisp_kernel::services::SocketMsg;

fn part(t: &str) -> Ev {
    Ev::Partial(t.into(), None)
}
fn seg(at: u64, t: &str, done: bool) -> Said {
    Said::Words { at, text: t.into(), done }
}
fn up() -> Mix {
    let mut m = Mix::default();
    m.dial();
    m.there_said(Said::Up);
    m
}

#[test]
fn a_dictation_ends_with_all_of_the_clouds_words() {
    let mut m = up();
    assert_eq!(m.here(part("fix the lock in")), [], "the cloud's words are on their way");
    assert_eq!(m.there_said(seg(0, "Fix the login.", true)), [Ev::Partial("Fix the login.".into(), Some(3))]);
    assert_eq!(m.there_said(seg(1, "Then", false)), [Ev::Partial("Fix the login. Then".into(), Some(3))]);
    m.asked(true);
    assert_eq!(m.here(Ev::Final("fix the lock in then dip loy".into(), 40)), []);
    assert!(m.holding());
    // a segment that ends isn't the end of what it has to say
    assert_eq!(m.there_said(seg(1, "Then deploy.", true)), []);
    assert_eq!(m.there_said(Said::Done), [Ev::Final("Fix the login. Then deploy.".into(), 40)]);
}

#[test]
fn a_service_that_is_done_first_may_go() {
    let mut m = up();
    m.asked(true);
    m.there_said(seg(0, "Hello there.", true));
    m.there_said(Said::Done);
    assert!(m.over());
    assert_eq!(m.there_said(Said::Gone), []);
    assert_eq!(m.here(Ev::Final("hallo dare".into(), 9)), [Ev::Final("Hello there.".into(), 9)]);
}

#[test]
fn lost_in_the_middle_this_computers_words_take_over() {
    let mut m = up();
    m.here(part("fix the lock in"));
    m.there_said(seg(0, "Fix the login", false));
    assert_eq!(m.there_said(Said::Gone), [part("fix the lock in")]);
    assert_eq!(m.here(part("fix the lock in page")), [part("fix the lock in page")]);
    // one that comes back in the middle didn't hear it all
    m.dial();
    m.there_said(Said::Up);
    assert_eq!(m.there_said(seg(0, "page", false)), []);
    assert_eq!(m.here(Ev::Final("fix the lock in page now".into(), 5)), [Ev::Final("fix the lock in page now".into(), 5)]);
}

#[test]
fn a_connection_that_never_came_hides_nothing() {
    let mut m = Mix::default();
    m.dial();
    assert_eq!(m.here(part("one two")), []);
    assert_eq!(m.there_said(Said::Gone), [part("one two")]);
}

#[test]
fn last_words_that_are_late_are_used_only_when_they_are_all_there() {
    let late = |cloud: &str| {
        let mut m = up();
        m.there_said(seg(0, cloud, false));
        m.asked(true);
        m.here(Ev::Final("a b c d e".into(), 1));
        m.late().0
    };
    assert_eq!(late("A B C D E"), [Ev::Final("A B C D E".into(), 1)]);
    assert_eq!(late("A B"), [Ev::Final("a b c d e".into(), 1)]);
    let mut m = up();
    m.asked(true);
    m.here(Ev::Final("a b c d e".into(), 1));
    assert!(!m.late().1, "it heard nothing of a sentence: it isn't there");
    let mut m = up();
    m.asked(true);
    m.here(Ev::Final("you".into(), 1));
    assert!(m.late().1, "a cough only this computer took for a word");
}

#[test]
fn a_call_is_judged_on_the_clouds_words() {
    let mut m = up();
    m.here(part("why does it fell"));
    m.there_said(seg(0, "Why does it", false));
    m.asked(false);
    assert_eq!(m.here(Ev::Judged(0.9)), []);
    assert_eq!(m.there_said(seg(0, "Why does it fail?", true)), [part("Why does it fail?"), Ev::Judged(0.9)]);
    assert_eq!(m.here(Ev::Voice(true)), [Ev::Voice(true)], "never waits");
    // not over: they go on, in a segment of its own, and it's one turn
    assert_eq!(m.there_said(seg(1, "On main", false)), [Ev::Partial("Why does it fail? On main".into(), Some(4))]);
    m.asked(false);
    m.there_said(seg(1, "On main.", true));
    assert_eq!(m.here(Ev::Judged(1.0)), [part("Why does it fail? On main."), Ev::Judged(1.0)], "answered already");
    assert_eq!(m.here(Ev::Next), [Ev::Next]);
    assert_eq!(m.there_said(seg(2, "Thanks", false)), [Ev::Partial("Thanks".into(), Some(0))]);
}

#[test]
fn words_owed_from_the_last_turn_are_never_said_twice() {
    let mut m = up();
    m.here(part("stop the build now please"));
    m.asked(false);
    m.here(Ev::Judged(0.9));
    assert_eq!(m.late().0, [part("stop the build now please"), Ev::Judged(0.9)]);
    m.here(Ev::Next);
    assert_eq!(m.there_said(seg(0, "Stop the build now, please.", true)), [], "the last turn's");
    assert_eq!(m.here(part("and then")), [part("and then")], "this computer's, for one turn");
    m.asked(false);
    assert_eq!(m.there_said(seg(1, "And then?", true)), []);
    assert_eq!(m.here(Ev::Judged(0.9)), [part("and then"), Ev::Judged(0.9)]);
    m.here(Ev::Next);
    assert_eq!(m.there_said(seg(2, "Go", false)), [Ev::Partial("Go".into(), Some(0))], "the cloud's again");
}

/// Whatever comes in whatever order, a final and a judge's word always get out, once.
#[test]
fn nothing_that_waits_is_lost() {
    let mut x = 7u64;
    let mut roll = |n: u64| {
        x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        (x >> 33) % n
    };
    for _ in 0..20_000 {
        let (mut m, mut asked, mut got) = (Mix::default(), 0, 0);
        let count = |v: Vec<Ev>| v.iter().filter(|e| matches!(e, Ev::Judged(_) | Ev::Final(..))).count();
        for _ in 0..roll(25) {
            let v = match roll(9) {
                0 => {
                    m.dial();
                    Vec::new()
                }
                1 => m.there_said(Said::Up),
                2 | 3 => m.there_said(seg(roll(4), "a b", roll(2) == 0)),
                4 => m.there_said(if roll(2) == 0 { Said::Done } else { Said::Gone }),
                5 => m.here(part("a b c")),
                6 if !m.holding() => m.here(Ev::Next),
                7 => {
                    m.asked(false);
                    Vec::new()
                }
                8 if !m.holding() => {
                    asked += 1;
                    m.here(Ev::Judged(0.5))
                }
                _ => Vec::new(),
            };
            got += count(v);
        }
        got += count(m.late().0);
        assert_eq!(got, asked);
        m.asked(roll(2) == 0);
        got = count(m.here(Ev::Final("x".into(), 1)));
        got += count(m.late().0);
        assert_eq!(got, 1);
    }
}

fn text(m: &SocketMsg) -> serde_json::Value {
    match m {
        SocketMsg::Text(t) => serde_json::from_str(t).unwrap(),
        m => panic!("{m:?}"),
    }
}

#[test]
fn assemblyai_is_spoken_to_as_its_docs_say() {
    let s = &SERVICES[0];
    assert!(s.url(true, None).starts_with("wss://streaming.assemblyai.com/v3/ws?sample_rate=16000&encoding=pcm_s16le&"));
    assert!(s.url(true, None).ends_with("mode=manual") && !s.url(false, None).contains("manual"));
    assert_eq!(s.header("k"), ("authorization".into(), "k".into()));
    assert_eq!(s.audio(&[1; 3200]), SocketMsg::Binary(vec![1; 3200]));
    let end = s.finish(&[1; 10], true);
    assert!(matches!(&end[0], SocketMsg::Binary(b) if b.len() == 640), "20 ms at least");
    assert_eq!(text(&end[1])["type"], "Terminate");
    assert_eq!(text(&s.finish(&[], false)[0])["type"], "ForceEndpoint");
    let read = |t: &str| s.read(&mut Reader::default(), t);
    assert_eq!(read(r#"{"type":"Begin","id":"x"}"#), Some(Got::Said(Said::Up)));
    let turn = r#"{"type":"Turn","turn_order":2,"end_of_turn":false,"transcript":"Fix the","words":[{"text":"Fix","word_is_final":true},{"text":"the","word_is_final":true},{"text":"log","word_is_final":false}]}"#;
    assert_eq!(read(turn), Some(Got::Said(seg(2, "Fix the log", false))));
    let turn = r#"{"type":"Turn","turn_order":2,"end_of_turn":true,"transcript":"Fix the login.","words":[{"text":"fix"}]}"#;
    assert_eq!(read(turn), Some(Got::Said(seg(2, "Fix the login.", true))));
    assert_eq!(read(r#"{"type":"Termination"}"#), Some(Got::Said(Said::Done)));
    let bad = |e: &str| read(&serde_json::json!({ "error": e }).to_string());
    assert_eq!(bad("Unauthorized Connection: Invalid API key"), Some(Got::Stopped(Why::Key)));
    assert_eq!(bad("Unauthorized Connection: Insufficient funds"), Some(Got::Stopped(Why::Money)));
    assert_eq!(bad("Unauthorized Connection: Too many concurrent sessions"), Some(Got::Stopped(Why::Often)));
    assert_eq!(Service::closed(1008, "Unauthorized Connection: Invalid API key"), Why::Key);
    assert_eq!(Service::closed(1006, ""), Why::Lost);
}

#[test]
fn elevenlabs_is_spoken_to_as_its_docs_say() {
    let s = Service::pick(Some(&"elevenlabs".into()));
    assert!(s.url(true, None).ends_with("commit_strategy=manual"));
    assert_eq!(s.header("k").0, "xi-api-key");
    let m = text(&s.audio(&[0; 3]));
    assert_eq!(
        m,
        serde_json::json!({ "message_type": "input_audio_chunk", "audio_base_64": "AAAA", "commit": false, "sample_rate": 16000 })
    );
    assert_eq!(text(&s.finish(&[], false)[0])["commit"], true);
    let mut r = Reader::default();
    let mut read = |t: &str| s.read(&mut r, t);
    assert_eq!(read(r#"{"message_type":"session_started"}"#), Some(Got::Said(Said::Up)));
    assert_eq!(read(r#"{"message_type":"committed_transcript","text":"One."}"#), Some(Got::Said(seg(0, "One.", true))));
    assert_eq!(read(r#"{"message_type":"partial_transcript","text":"two"}"#), Some(Got::Said(seg(1, "two", false))));
    assert_eq!(read(r#"{"message_type":"auth_error","error":"x"}"#), Some(Got::Stopped(Why::Key)));
    assert_eq!(read(r#"{"message_type":"quota_exceeded","error":"x"}"#), Some(Got::Stopped(Why::Money)));
}

#[test]
fn the_setting_offers_the_services() {
    let m: serde_json::Value = serde_json::from_str(include_str!("../../wisp-plugin.json")).unwrap();
    let set = &m["contributes"]["settings"][1];
    assert_eq!(set["key"], super::SETTING);
    assert_eq!(set["values"], serde_json::json!(SERVICES.map(|s| s.id)));
    for s in &SERVICES {
        assert!(set["title"].as_str().unwrap().contains(s.secret));
        let host = s.url(false, None);
        let host = host.trim_start_matches("wss://").split('/').next().unwrap();
        assert!(m["permissions"].to_string().contains(&format!("host:{host}")), "{host}");
    }
}
