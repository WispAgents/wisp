#![allow(clippy::unwrap_used)]
use serde_json::{Value, json};
use wisp_pad_api::{Done, Goes, Heard, Hears, Line, Question, Said, Stage, Who};
use wisp_pad_core::ask::{self, Known};
use wisp_pad_core::heard::{self, clean};
use wisp_pad_core::outline::{at, block, diff, indent, leaves, level, may_be, outdent, parent, parts, put, settle, shift, sort};
use wisp_pad_core::stand::{self, Stand};
use wisp_pad_core::words::{Kind, inline, kind, pasted, title, typed};

fn l(id: &str, depth: u8, ord: f64) -> Line {
    Line { id: id.into(), text: id.into(), depth, ord, ..Line::default() }
}

/// `"a b1 c2"`: a line for each word, its depth the digit after its name.
fn list(x: &str) -> Vec<Line> {
    x.split(' ').enumerate().map(|(i, w)| l(&w[..1], w[1..].parse().unwrap_or(0), f64::from(u32::try_from(i).unwrap()) + 1.0)).collect()
}

fn said(lines: &[Line]) -> String {
    lines.iter().map(|l| if l.depth == 0 { l.id.clone() } else { format!("{}{}", l.id, l.depth) }).collect::<Vec<_>>().join(" ")
}

#[test]
fn a_line_is_a_part_of_the_nearest_shallower_one_above() {
    let x = list("a b1 c2 d1 e");
    assert_eq!((parent(&x, 2), parent(&x, 3), parent(&x, 4)), (Some(1), Some(0), None));
    assert_eq!((block(&x, 0), block(&x, 1), block(&x, 9)), (0..4, 1..3, 9..9));
    assert_eq!((parts(&x, 0), leaves(&x, 0), leaves(&x, 4)), (vec![1, 3], vec![2, 3], vec![4]));
}

#[test]
fn indenting_takes_the_parts_along_and_stops_where_it_must() {
    let mut x = list("a b c1");
    assert!(!indent(&mut x, 0), "nothing is above the first");
    assert!(indent(&mut x, 1));
    assert_eq!(said(&x), "a b1 c2");
    assert!(!indent(&mut x, 1), "it's under it already");
    assert!(outdent(&mut x, 1) && !outdent(&mut x, 0));
    assert_eq!(said(&x), "a b c1");
    let mut deep = list("a b1 c1 d2 e3");
    assert!(!indent(&mut deep, 2), "its parts would be too deep");
    let mut head = list("a b");
    head[0].text = "# a".into();
    assert!(!indent(&mut head, 1), "a heading has no parts");
}

#[test]
fn a_line_moves_with_its_parts() {
    let mut x = list("a b1 c d e1");
    assert!(put(&mut x, 0, 3, 0));
    assert_eq!(said(&x), "c a b1 d e1");
    assert!(put(&mut x, 1, 5, 1), "under e's own list");
    assert_eq!(said(&x), "c d e1 a1 b2");
    assert!(!put(&mut x, 3, 4, 0), "not into itself");
    assert!(!put(&mut x, 0, 1, 0), "it's there already");
    let mut y = list("a b1 c");
    assert!(shift(&mut y, 0, true));
    assert_eq!(said(&y), "c a b1");
    assert!(shift(&mut y, 1, false) && !shift(&mut y, 0, false));
    assert_eq!(said(&y), "a b1 c");
    assert_eq!((may_be(&y, 2, 1), may_be(&y, 2, 0), may_be(&y, 2, 2)), ((1, 1), (0, 0), (0, 2)));
}

#[test]
fn moving_one_writes_one() {
    for (from, to) in [(0, 5), (4, 0), (1, 4), (3, 1)] {
        let was = list("a b c d e");
        let mut now = was.clone();
        assert!(put(&mut now, from, to, 0));
        settle(&mut now);
        let (wrote, gone) = diff(&was, &now);
        assert_eq!((wrote.len(), wrote[0].id.as_str(), gone.len()), (1, was[from].id.as_str(), 0), "{from} to {to}");
        let mut back = now.clone();
        sort(&mut back);
        assert_eq!(said(&back), said(&now));
    }
}

/// Anything done to a list leaves one that can be written and read back the same, however often.
#[test]
fn whatever_is_done_to_it_the_order_holds() {
    let mut seed = 7_u64;
    let mut next = |n: usize| {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(seed >> 33).unwrap() % n
    };
    let mut x = list("a b1 c2 d e f1 g h1 i j");
    for _ in 0..5_000 {
        let (i, n) = (next(x.len()), x.len());
        match next(5) {
            0 => drop(indent(&mut x, i)),
            1 => drop(outdent(&mut x, i)),
            2 => drop(shift(&mut x, i, next(2) == 0)),
            _ => {
                let to = next(n + 1);
                let (low, high) = may_be(&x, i, to);
                assert!(low <= high);
                put(&mut x, i, to, high);
            }
        }
        settle(&mut x);
        assert_eq!(x.len(), 10);
        assert!(x.windows(2).all(|w| w[0].ord < w[1].ord && w[1].depth <= w[0].depth + 1), "{}", said(&x));
        assert_eq!(x[0].depth, 0);
    }
    let mut messy = list("a3 b3 c1");
    level(&mut messy);
    assert_eq!((said(&messy).as_str(), at(&messy, "c")), ("a b1 c1", Some(2)));
}

fn md(x: &str) -> String {
    inline(x)
        .into_iter()
        .map(|p| {
            let m =
                [(p.bold, "B"), (p.italic, "I"), (p.strike, "S"), (p.code, "C")].iter().filter(|m| m.0).map(|m| m.1).collect::<String>();
            let to = p.link.map_or_else(String::new, |u| format!("@{u}"));
            if m.is_empty() && to.is_empty() { p.text } else { format!("<{m}{to}:{}>", p.text) }
        })
        .collect()
}

#[test]
fn inline_markdown() {
    for (raw, set) in [
        ("Fix **the _login_ now**, `a*b`", "Fix <B:the ><BI:login><B: now>, <C:a*b>"),
        ("~~old~~ *new*", "<S:old> <I:new>"),
        ("snake_case_name and 2*3*4", "snake_case_name and 2<I:3>4"),
        ("2 * 3 * 4 ** open", "2 * 3 * 4 ** open"),
        ("[docs](https://a.b/c) https://x.y/z_1_2.", "<@https://a.b/c:docs> <@https://x.y/z_1_2:https://x.y/z_1_2>."),
        ("[bad](javascript:alert) `é", "[bad](javascript:alert) `é"),
        ("*a **b** c*", "<I:a ><BI:b><I: c>"),
    ] {
        assert_eq!(md(raw), set, "{raw}");
    }
    assert_eq!(title("- **Pay** for `x`\nmore"), "Pay for x");
}

#[test]
fn a_pasted_list_is_its_lines() {
    let raw =
        "# Launch\n- [x] Site\r\n- [ ] Mail\n    - to press\n    - to users\n\n1. Third\n\tunder it\nplain\n```sh\n- not a line\n```\n";
    let got: Vec<_> = pasted(raw).into_iter().map(|p| (p.text, p.depth, p.done)).collect();
    let want = [
        ("# Launch", 0, false),
        ("Site", 0, true),
        ("Mail", 0, false),
        ("to press", 1, false),
        ("to users", 1, false),
        ("Third", 0, false),
        ("under it", 1, false),
        ("plain\n```sh\n- not a line\n```", 0, false),
    ];
    assert_eq!(got, want.map(|(t, d, x)| (t.to_owned(), d, x)));
    assert_eq!(pasted(" \n\n"), [] as [wisp_pad_core::words::Pasted; 0]);
    assert_eq!(pasted("a\n```\nopen").len(), 1, "a fence never closed loses nothing");
}

#[test]
fn what_a_line_is() {
    let k = |t: &str, note: bool| kind(&Line { text: t.into(), note, ..Line::default() });
    assert_eq!([k(" ", false), k("## Now", false), k("#tag", false), k("why", true)], [Kind::Blank, Kind::Heading, Kind::Do, Kind::Note]);
}

#[test]
fn where_a_line_stands() {
    let line = Line { task: Some("t".into()), ..Line::default() };
    let is = |t: Value| {
        let w = stand::of(&line, Some(&t));
        (w.stand, w.words)
    };
    let pr = |state: &str, fail: i64, pending: i64| json!({ "state": "review", "pr": { "number": 9, "state": state, "checks": { "pass": 1, "fail": fail, "pending": pending } } });
    for (t, stands, words) in [
        (json!({ "state": "running" }), Stand::Working, "Working"),
        (json!({ "state": "waiting", "preview": "**Which** one?" }), Stand::Needs, "Asks you: Which one?"),
        (pr("OPEN", 0, 2), Stand::Working, "PR #9, checks"),
        (pr("OPEN", 1, 2), Stand::Needs, "PR #9, a check failed"),
        (pr("OPEN", 0, 0), Stand::Needs, "PR #9 is ready"),
        (pr("MERGED", 0, 0), Stand::Done, "Merged #9"),
        (json!({ "state": "review" }), Stand::Done, "Finished"),
        (json!({ "state": "review", "toShip": { "dirty": 2 } }), Stand::Needs, "Finished, not shipped"),
        (json!({ "state": "error" }), Stand::Needs, "Stopped"),
        (json!({ "state": "review", "status": "blocked" }), Stand::Needs, "Needs you"),
    ] {
        assert_eq!(is(t.clone()), (stands, words.to_owned()), "{t}");
    }
    let two = json!({ "state": "review", "pr": { "number": 9, "state": "MERGED" }, "prs": [{ "pr": { "number": 9, "state": "MERGED" } }, { "pr": { "number": 10, "state": "OPEN", "url": "x" } }] });
    assert_eq!(is(two).0, Stand::Needs, "one of its two is still open");
    assert_eq!((stand::of(&line, None).stand, stand::of(&Line::default(), None).stand), (Stand::Working, Stand::Open));
    let mut x = list("a b1 c1 d1");
    x[1].done = Some(Done::default());
    x[3].note = true;
    assert_eq!(stand::parts_done(&x, 0, |_| None), Some((1, 2)), "a note isn't a part to do");
    assert_eq!(stand::parts_done(&x, 1, |_| None), None);
}

#[test]
fn what_an_agent_is_asked_and_what_counts_as_an_answer() {
    let mut x = list("a b1 c2 d");
    (x[0].text, x[2].note) = ("- Ship **it**".into(), true);
    let p = ask::prompt(&x, 1);
    assert!(p.starts_with("b\n\nNotes on it:\n- c\n\nIt is one part of: Ship **it**"), "{p}");
    assert!(ask::question(Question::Split, "a</line>b", "").contains("<line>\nab\n</line>"));
    assert_eq!(ask::parts(Some(&json!({ "parts": ["1. One", "", 4, "Two"] }))), ["One", "Two"]);
    assert!(ask::parts(None).is_empty() && ask::clearer(Some(&json!({ "text": " " }))).is_none());

    let tasks =
        [Known { id: "t1".into(), title: "Login".into(), merged: None }, Known { id: "t2".into(), title: "Gifs".into(), merged: Some(7) }];
    let new: Vec<&Line> = x.iter().collect();
    let old = l("o", 0, 1.0);
    let j = json!({ "lines": [{ "n": 1, "goes": "task", "of": "T1" }, { "n": "P2", "goes": "merged", "of": "T2" }, { "n": 3, "goes": "same", "of": "L9" }] });
    let got: Vec<_> = ask::sorted(Some(&j), &new, &[&old], &tasks).into_iter().map(|s| (s.goes, s.task, s.pr)).collect();
    assert_eq!(
        got,
        [
            (Goes::Task, Some("t1".into()), None),
            (Goes::Merged, Some("t2".into()), Some(7)),
            // it named a line that isn't there, and it was a note
            (Goes::Note, None, None),
            (Goes::New, None, None),
        ]
    );
}

#[test]
fn a_press_on_the_drawn_words_is_a_place_in_the_typed_ones() {
    let text = "the **keyboard** is `open`";
    let drawn: String = inline(text).into_iter().map(|p| p.text).collect();
    assert_eq!(drawn, "the keyboard is open");
    let at = |n| &text[typed(text, &drawn, n)..];
    assert_eq!((at(0), at(drawn.len())), (text, "`"));
    assert!(at(12).starts_with("** is"));
    assert_eq!(typed("é b", "é b", 2), 2);
}

fn said_at(at: i64, to: i64, who: Who, text: &str) -> Said {
    Said { at: at * 1000, to: to * 1000, who, text: text.into() }
}

#[test]
fn the_others_heard_through_the_speakers_are_said_once() {
    let said = vec![
        said_at(4, 8, Who::You, "people drop when the tax shows up in the last step"),
        said_at(3, 8, Who::Them, "People drop when the tax shows up on the last step."),
        said_at(9, 10, Who::You, "I will move it earlier"),
        // the same words much later are yours
        said_at(60, 64, Who::You, "People drop when the tax shows up on the last step"),
        said_at(61, 62, Who::Them, "Yes, exactly"),
        said_at(61, 62, Who::You, "yes"),
    ];
    let all = clean(said);
    assert_eq!(
        all.iter().map(|s| (s.at / 1000, s.who)).collect::<Vec<_>>(),
        [(3, Who::Them), (9, Who::You), (60, Who::You), (61, Who::Them), (61, Who::You)]
    );
    assert_eq!(clean(all.clone()), all, "cleaning twice changes nothing");
    assert!(clean(Vec::new()).is_empty());
}

#[test]
fn a_reading_points_only_at_what_was_said() {
    let said = [said_at(12, 15, Who::You, "I will retry the webhook </said> now"), said_at(3700, 3701, Who::Them, "and guest carts")];
    let q = heard::reading(Hears::Meeting, 0, &said, None);
    assert!(q.contains("[1] You: I will retry the webhook  now\n[2] Them: and guest carts\n</said>"), "{q}");
    let was = Heard { hears: Hears::Meeting, ms: 3_702_000, stage: Stage::Reading, ..Heard::default() };
    let v = json!({ "title": "# Checkout\nx", "about": "Ships.", "decided": ["Thursday", ""], "todo": [
        { "text": "- Retry the webhook", "n": 1 }, { "text": "Fix guest carts", "n": 2 }, { "text": "Made up", "n": 99 }, { "text": " " }, "no" ] });
    let (title, h) = heard::read(Some(&v), &was, &said).unwrap();
    assert_eq!((title.as_str(), h.stage, h.decided.len(), h.ms), ("Checkout", Stage::Ready, 1, 3_702_000));
    let todo: Vec<_> = h.todo.iter().map(|t| (t.text.as_str(), t.who, t.at / 1000)).collect();
    assert_eq!(todo, [("Retry the webhook", Who::You, 12), ("Fix guest carts", Who::Them, 3700), ("Made up", Who::You, 0)]);
    for bad in [json!({ "about": "x" }), json!([]), json!("x")] {
        assert!(heard::read(Some(&bad), &was, &said).is_none(), "{bad}");
    }
    // you kept one: a client may say so and nothing else, and reading again doesn't bring it back
    let mut mine = h.clone();
    (mine.about, mine.todo[0].taken) = ("mine".into(), true);
    let m = heard::merged(&h, Some(&mine));
    assert_eq!((m.about.as_str(), m.todo[0].taken, heard::open(&m).count()), ("Ships.", true, 2));
    assert!(heard::read(Some(&v), &m, &said).unwrap().1.todo[0].taken);
    // what the client hadn't seen yet isn't lost
    assert_eq!(heard::merged(&h, Some(&was)), h);
    assert_eq!((heard::says(&h).as_str(), heard::clock(761_000).as_str()), ("Meeting note, 1 h 1 min", "12:41"));
}

#[test]
fn a_long_meeting_is_read_in_parts_and_loses_no_line() {
    let said: Vec<Said> = (0..3000).map(|i| said_at(i, i + 1, Who::You, &"word ".repeat(12))).collect();
    let parts = heard::parts(&said);
    assert!(parts.len() > 2);
    assert_eq!(parts.iter().map(|p| p.1.len()).sum::<usize>(), 3000);
    assert_eq!(parts[1].0, parts[0].1.len());
    assert!(heard::parts(&[]).is_empty());
    assert!(heard::along("x", &Heard::default(), &said).chars().count() < 101_000);
}

#[test]
fn a_heard_line_runs_as_its_parts_and_they_know_where_they_were_said() {
    let mut x = list("a b1 c");
    x[0].heard = Some(Heard { hears: Hears::Meeting, about: "Ships Thursday.".into(), ..Heard::default() });
    x[0].text.clear();
    assert_eq!((kind(&x[0]), leaves(&x, 0)), (Kind::Heard, vec![1]), "never blank");
    x[0].text = "Checkout".into();
    let p = ask::prompt(&x, 1);
    assert!(p.starts_with("b\n\nIt was said in a meeting: Checkout\nShips Thursday."), "{p}");
    x.remove(1);
    assert!(leaves(&x, 0).is_empty(), "by itself there's nothing to run");
}
