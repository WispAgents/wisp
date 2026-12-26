use wisp_call_core::say::{Splitter, spoken};

/// Fed `n` characters at a time: what is said, and what the end adds.
fn read(text: &str, n: usize, user: bool) -> (Vec<String>, Vec<String>) {
    let mut s = Splitter::default();
    let c: Vec<char> = text.chars().collect();
    let live = c.chunks(n).flat_map(|p| s.push(&p.iter().collect::<String>())).collect();
    (live, s.end(user))
}

#[test]
fn the_words_are_the_same_however_the_answer_is_cut_up() {
    let a = "<say>On it. I've got a helper on `limit.ts`, version 3.5 too.</say>\nDetails: **src/auth**.\n<say>Anything else?</say>";
    let want = ["On it.", "I've got a helper on limit.ts, version 3.5 too.", "Anything else?"];
    for n in 1..=a.len() {
        let (live, end) = read(a, n, true);
        assert_eq!(live, want, "{n} at a time");
        assert!(end.is_empty(), "{n} at a time: {end:?}");
    }
}

#[test]
fn a_sentence_is_said_before_the_next_is_written() {
    let mut s = Splitter::default();
    assert!(s.push("<say>Sure.").is_empty(), "it may still be \"Sure.ly\"");
    assert_eq!(s.push(" I'll"), ["Sure."]);
    assert_eq!(s.push(" look.</say>"), ["I'll look."]);
}

#[test]
fn an_answer_to_the_user_is_never_silent_and_one_to_a_helper_may_be() {
    let a = "## Result\n\nThe **limit** works, e.g. per account. Two files changed.";
    assert_eq!(read(a, 7, true), (vec![], vec!["Result".to_owned()]));
    let a = "The **limit** works, e.g. per account. Two files changed.";
    assert_eq!(read(a, 7, true), (vec![], vec!["The limit works, e.g. per account.".to_owned()]));
    assert_eq!(read(a, 7, false), (vec![], vec![]));
    assert_eq!(read("", 1, true), (vec![], vec![]));
}

#[test]
fn a_tag_left_open_is_still_said_and_a_stray_bracket_is_not_a_tag() {
    assert_eq!(read("<say>Is a < b", 1, true).1, ["Is a < b"]);
    assert_eq!(read("a <sa b", 1, true).1, ["a <sa b"]);
}

#[test]
fn a_sentence_that_goes_on_and_on_is_said_from_its_commas() {
    let long = format!("<say>{}and then the rest", "one two three four five six, ".repeat(8));
    let (live, _) = read(&long, 5, true);
    assert!(!live.is_empty() && live[0].ends_with(','), "{live:?}");
}

#[test]
fn what_is_read_is_what_was_said() {
    assert_eq!(spoken("<say>Both are on your screen.</say>\nDone."), "Both are on your screen.");
    assert_eq!(spoken("<say>One.</say> x <say> </say><say>Two"), "One.\n\nTwo");
    assert_eq!(spoken("Done."), "");
}
