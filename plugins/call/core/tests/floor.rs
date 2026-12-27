use rand::{Rng, SeedableRng, rngs::StdRng};
use wisp_call_core::floor::{Act, Event as E, Floor, GO_ON_MS, JUDGE_MS, LEANS_MS, LONGEST_MS, READ_MS, State};

fn words(w: &str) -> E {
    E::Words(w.to_owned())
}
fn say(turn: u64, text: &str) -> E {
    E::Say { turn, text: text.to_owned() }
}
fn send(turn: u64, words: &str, cut: Option<&str>) -> Act {
    Act::Send { turn, words: words.to_owned(), cut: cut.map(str::to_owned), pressed: false }
}
/// The user says it at 0 and is judged done.
fn asked(f: &mut Floor, w: &str) -> Vec<Act> {
    f.on(0, E::Voice(true));
    f.on(10, words(w));
    f.on(20, E::Voice(false));
    assert_eq!(f.tick(20 + JUDGE_MS), [Act::Judge]);
    f.on(30 + JUDGE_MS, E::Judged(0.9))
}

#[test]
fn a_turn_ends_when_the_judge_is_sure_and_a_pause_to_think_is_waited_on() {
    let mut f = Floor::default();
    f.on(0, E::Voice(true));
    f.on(10, words("Can you make the"));
    f.on(1000, E::Voice(false));
    assert_eq!(f.tick(1000 + JUDGE_MS - 1), []);
    assert_eq!(f.tick(1000 + JUDGE_MS), [Act::Judge]);
    assert_eq!(f.on(1300, E::Judged(0.2)), [], "not done");
    assert_eq!(f.tick(2000), [], "judged once per pause");
    f.on(2100, E::Voice(true));
    f.on(2500, words("Can you make the limit five"));
    f.on(2600, E::Voice(false));
    f.tick(2600 + JUDGE_MS);
    assert_eq!(f.on(2900, E::Judged(0.95)), [send(1, "Can you make the limit five", None)]);
    assert_eq!(f.state(), State::Thinking);
}

#[test]
fn a_judge_that_is_never_sure_doesnt_leave_them_waiting() {
    let mut f = Floor::default();
    f.on(0, E::Voice(true));
    f.on(10, words("So"));
    f.on(100, E::Voice(false));
    f.tick(100 + JUDGE_MS);
    f.on(400, E::Judged(0.1));
    assert_eq!(f.tick(100 + LONGEST_MS - 1), []);
    assert_eq!(f.tick(100 + LONGEST_MS), [send(1, "So", None)]);
}

#[test]
fn a_judge_that_only_leans_to_it_waits_a_little() {
    let mut f = Floor::default();
    f.on(0, E::Voice(true));
    f.on(10, words("Run the tests"));
    f.on(100, E::Voice(false));
    f.tick(100 + JUDGE_MS);
    assert_eq!(f.on(200, E::Judged(0.7)), []);
    assert_eq!(f.tick(99 + LEANS_MS), []);
    assert_eq!(f.tick(100 + LEANS_MS), [send(1, "Run the tests", None)]);
}

/// Found on a real call: a short sentence whose words came after its sound ended was taken for a cough and lost.
#[test]
fn a_sentence_whose_words_come_late_is_still_a_turn() {
    let mut f = Floor::default();
    f.on(0, E::Voice(true));
    f.on(900, E::Voice(false));
    assert_eq!(f.tick(900 + JUDGE_MS), [Act::Judge], "asked, though nothing was heard yet");
    f.on(1000, words("Can you hear me?"));
    assert_eq!(f.on(1010, E::Judged(0.95)), [send(1, "Can you hear me?", None)]);
    // even later than that: let go, then heard after all
    f.on(1100, E::Answered { turn: 1 });
    f.on(2000, E::Voice(true));
    f.on(2300, E::Voice(false));
    f.tick(2300 + JUDGE_MS);
    f.on(2500, E::Judged(0.1));
    assert_eq!(f.tick(2300 + GO_ON_MS), [Act::Forget]);
    f.on(3000, words("Stop"));
    assert_eq!(f.tick(3000 + JUDGE_MS), [Act::Judge]);
    assert_eq!(f.tick(3000 + LONGEST_MS), [send(2, "Stop", None)]);
}

/// Found on a real call: said while it rang, the words came all at once and took longer to read than a cough is waited for.
#[test]
fn words_still_being_read_arent_a_cough() {
    let mut f = Floor::default();
    f.ring();
    f.on(0, say(1, "Hi there."));
    f.on(10, E::Voice(true));
    f.on(20, E::Voice(false));
    assert_eq!(f.tick(20 + JUDGE_MS), [Act::Judge]);
    assert_eq!(f.tick(20 + GO_ON_MS), [], "nobody knows yet what it was");
    assert_eq!(f.on(1_500, words("Say the word banana.")), [Act::Hush, Act::Interrupt]);
    assert_eq!(f.on(1_510, E::Judged(0.95)), [send(3, "Say the word banana.", Some(""))]);
    // a judge that never answers doesn't hold the voice for good
    f.on(2_000, say(3, "Banana."));
    f.on(2_100, E::Voice(true));
    f.on(2_200, E::Voice(false));
    f.tick(2_200 + JUDGE_MS);
    assert_eq!(f.tick(2_199 + READ_MS), []);
    assert_eq!(f.tick(2_200 + READ_MS), [Act::Forget, Act::Resume]);
}

#[test]
fn a_cough_or_an_mm_hm_only_holds_the_voice() {
    for w in ["", "Mm-hm.", "Yeah, okay."] {
        let mut f = Floor::default();
        asked(&mut f, "Go");
        assert_eq!(f.on(500, say(1, "The tests pass.")), [Act::Speak("The tests pass.".into())]);
        assert_eq!(f.on(600, E::Voice(true)), [Act::Pause]);
        assert_eq!(f.on(650, words(w)), [], "{w}");
        assert_eq!(f.on(660, say(1, "All of them.")), [], "not over them");
        f.on(700, E::Voice(false));
        assert_eq!(f.tick(700 + JUDGE_MS), [Act::Judge], "the last words may still be on their way");
        f.on(900, E::Judged(0.95));
        assert_eq!(f.tick(700 + GO_ON_MS - 1), []);
        assert_eq!(f.tick(700 + GO_ON_MS), [Act::Forget, Act::Resume, Act::Speak("All of them.".into())], "{w}");
        assert_eq!(f.tick(10_000), [], "never sent");
    }
}

#[test]
fn words_over_the_voice_stop_it_and_the_agent_hears_where() {
    let mut f = Floor::default();
    asked(&mut f, "Go");
    f.on(500, say(1, "The tests pass."));
    f.on(510, say(1, "Now the pull request."));
    f.on(900, E::Played);
    f.on(1000, E::Voice(true));
    assert_eq!(f.on(1100, words("Wait, which tests")), [Act::Hush, Act::Interrupt]);
    assert_eq!(f.on(1150, say(1, "It is open.")), [], "of the answer they stopped");
    f.on(1500, E::Voice(false));
    f.tick(1500 + JUDGE_MS);
    let a = f.on(1800, E::Judged(1.0));
    assert_eq!(a, [send(3, "Wait, which tests", Some("The tests pass."))]);
}

#[test]
fn yeah_answers_a_question_even_over_its_last_words() {
    let mut f = Floor::default();
    asked(&mut f, "Go");
    f.on(500, say(1, "Should I merge it?"));
    f.on(510, E::Answered { turn: 1 });
    f.on(900, E::Voice(true));
    assert_eq!(f.on(950, words("Yeah")), [Act::Hush]);
    f.on(1000, E::Voice(false));
    f.tick(1000 + JUDGE_MS);
    assert_eq!(f.on(1300, E::Judged(0.9)), [send(2, "Yeah", Some(""))]);
}

#[test]
fn helpers_wait_until_nobody_speaks_and_come_together() {
    let mut f = Floor::default();
    asked(&mut f, "Go");
    f.on(500, say(1, "On it."));
    assert_eq!(f.on(510, E::News("a".into())), []);
    assert_eq!(f.on(520, E::Answered { turn: 1 }), [], "still speaking");
    f.on(530, E::Voice(true));
    f.on(540, E::News("b".into()));
    f.on(550, E::Voice(false));
    f.tick(550 + JUDGE_MS);
    f.on(900, E::Judged(0.1));
    f.tick(550 + GO_ON_MS);
    assert_eq!(f.on(2000, E::Played), [Act::Tell { turn: 2, news: "a\n\nb".into() }]);
}

#[test]
fn muting_drops_what_was_half_said_and_the_voice_goes_on() {
    let mut f = Floor::default();
    asked(&mut f, "Go");
    f.on(500, say(1, "On it."));
    f.on(600, E::Voice(true));
    assert_eq!(f.on(700, E::Mute(true)), [Act::Forget, Act::Resume]);
    f.on(800, E::Voice(true));
    f.on(810, words("not for you"));
    assert_eq!(f.tick(9000), []);
    f.on(9000, E::Played);
    f.on(9001, E::Answered { turn: 1 });
    assert_eq!(f.state(), State::Muted);
    f.on(9100, E::Mute(false));
    assert_eq!(f.state(), State::Listening);
}

#[test]
fn a_sentence_that_comes_after_their_last_word_doesnt_hold_up_the_call() {
    let mut f = Floor::default();
    asked(&mut f, "Go");
    f.on(500, E::Voice(true));
    f.on(510, words("Actually stop"));
    f.on(520, E::Voice(false));
    f.on(530, E::Voice(true));
    f.on(540, E::News("n".into()));
    f.on(550, E::Voice(false));
    f.tick(550 + JUDGE_MS);
    assert_eq!(f.on(900, E::Judged(0.9)), [send(3, "Actually stop", None)]);
    assert_eq!(f.on(950, E::Answered { turn: 3 }), [Act::Tell { turn: 4, news: "n".into() }]);
}

/// Its last sentence ends just as they begin: the hold is let go, and the next answer is heard.
#[test]
fn words_at_the_very_end_of_a_sentence_dont_leave_the_voice_held() {
    let mut f = Floor::default();
    asked(&mut f, "Go");
    f.on(500, say(f.turn(), "Done."));
    assert_eq!(f.on(600, E::Voice(true)), [Act::Pause]);
    f.on(620, E::Played);
    f.on(700, words("And the tests"));
    f.on(900, E::Voice(false));
    f.tick(900 + JUDGE_MS);
    f.on(960, E::Judged(0.95));
    assert_eq!(f.on(1_500, say(f.turn(), "They pass.")), [Act::Speak("They pass.".into())]);
}

/// Whatever happens in whatever order: it never speaks over the user, the voice is never left held, and once all is
/// quiet every word and every helper's message has gone.
#[test]
fn any_call_keeps_its_manners() {
    for seed in 0..2_000 {
        let mut r = StdRng::seed_from_u64(seed);
        let (mut f, mut now, mut turn, mut held, mut talking) = (Floor::default(), 0, 0, false, false);
        let (mut queued, mut news, mut told) = (0_i32, 0, 0);
        let mut away = false;
        let mut check = |acts: Vec<Act>, talking: bool, held: &mut bool, turn: &mut u64, queued: &mut i32| {
            for a in acts {
                match a {
                    Act::Speak(_) => {
                        assert!(!talking && !*held, "seed {seed}: spoke over them");
                        *queued += 1;
                    }
                    Act::Pause => *held = true,
                    Act::Resume => *held = false,
                    Act::Hush => (*held, *queued) = (false, 0),
                    Act::Send { turn: t, .. } => *turn = t,
                    Act::Tell { turn: t, news } => {
                        *turn = t;
                        told += news.split("\n\n").count();
                    }
                    Act::Judge | Act::Forget | Act::Interrupt => {}
                }
            }
        };
        for _ in 0..60 {
            now += r.random_range(1..400);
            let e = match r.random_range(0..10) {
                9 => {
                    // what they were saying as they left is let go of
                    (away, talking) = (!away, false);
                    let acts = f.on(now, E::Hold(away));
                    let quiet = acts.iter().all(|a| matches!(a, Act::Forget | Act::Pause));
                    assert!(!away || quiet, "seed {seed}: {acts:?} as they left");
                    check(acts, false, &mut held, &mut turn, &mut queued);
                    continue;
                }
                0 | 1 if !away => {
                    talking = !talking;
                    E::Voice(talking)
                }
                2 if talking => words(["mm-hm", "stop that", "", "yeah"][r.random_range(0..4)]),
                3 => E::Judged(r.random()),
                4 | 5 => say(turn, ["Done.", "Shall I?"][r.random_range(0..2)]),
                // held or not: word of a sentence's end may come after the hold
                6 if queued > 0 => {
                    queued -= 1;
                    E::Played
                }
                7 => E::Answered { turn },
                8 => {
                    news += 1;
                    E::News("n".into())
                }
                _ => {
                    check(f.tick(now), talking, &mut held, &mut turn, &mut queued);
                    continue;
                }
            };
            let acts = f.on(now, e);
            assert!(!away || acts.is_empty(), "seed {seed}: {acts:?} while they're on another call");
            check(acts, talking, &mut held, &mut turn, &mut queued);
        }
        check(f.on(now, E::Hold(false)), talking, &mut held, &mut turn, &mut queued);
        check(f.on(now, E::Voice(false)), false, &mut held, &mut turn, &mut queued);
        for _ in 0..40 {
            now += 500;
            check(f.tick(now), false, &mut held, &mut turn, &mut queued);
            if queued > 0 && !held {
                queued -= 1;
                check(f.on(now, E::Played), false, &mut held, &mut turn, &mut queued);
            }
            check(f.on(now, E::Answered { turn }), false, &mut held, &mut turn, &mut queued);
        }
        assert!(!held && queued == 0, "seed {seed}: the voice was left held");
        assert_eq!(f.state(), State::Listening, "seed {seed}");
        assert_eq!(told, news, "seed {seed}: a helper's message was lost");
    }
}

/// A helper's result that came while they had begun to speak is in nobody's ears: the agent hears so.
#[test]
fn an_answer_kept_back_for_their_words_is_known_to_be_unheard() {
    let mut f = Floor::default();
    f.on(0, E::News("It's done.".into()));
    let turn = f.turn();
    f.on(10, E::Voice(true));
    assert_eq!(f.on(20, say(turn, "The tests pass.")), [], "kept back");
    let acts = asked(&mut f, "What about the cart");
    assert!(acts.contains(&send(f.turn(), "What about the cart", Some(""))), "{acts:?}");
}

/// A choice pressed on the screen is an answer, whatever goes on: it hushes the agent, and it's heard when muted.
#[test]
fn a_press_takes_the_floor_muted_or_not() {
    let sent = |acts: &[Act]| matches!(acts.last(), Some(Act::Send { words, pressed: true, .. }) if words == "2. B");
    let mut f = Floor::default();
    asked(&mut f, "Which ways are there?");
    f.on(1_000, say(1, "There are two."));
    f.on(1_100, say(1, "Which one?"));
    let acts = f.on(1_200, E::Pressed("2. B".to_owned()));
    assert!(acts.contains(&Act::Hush) && sent(&acts), "{acts:?}");
    f.on(1_300, E::Mute(true));
    assert!(sent(&f.on(1_400, E::Pressed("2. B".to_owned()))));
    // words half said as it was pressed don't come after it as a turn of their own
    let mut f = Floor::default();
    f.on(0, E::Voice(true));
    f.on(10, words("I think the"));
    f.on(20, E::Pressed("2. B".to_owned()));
    assert_eq!(f.tick(20 + JUDGE_MS + LONGEST_MS), []);
}

/// Files put on the call with no word about them are told once nobody speaks or waits for an answer.
#[test]
fn it_is_free_only_between_answers() {
    let mut f = Floor::default();
    assert!(f.free());
    asked(&mut f, "Go");
    assert!(!f.free(), "it's answering");
    f.on(500, say(1, "Done."));
    f.on(600, E::Answered { turn: 1 });
    assert!(!f.free(), "it's speaking");
    f.on(900, E::Played);
    assert!(f.free());
    f.on(1000, E::Voice(true));
    assert!(!f.free(), "they are");
}

/// On hold the voice stays where it is, an answer on its way and a helper's news wait, and all of it is heard on coming back.
#[test]
fn a_call_on_hold_keeps_what_it_has_to_say() {
    let mut f = Floor::default();
    asked(&mut f, "Go");
    f.on(500, say(1, "The first half."));
    assert_eq!(f.on(600, E::Hold(true)), [Act::Forget, Act::Pause]);
    assert_eq!(f.on(610, E::Hold(true)), [], "told twice, done once");
    assert_eq!(f.on(700, E::Voice(true)), [], "nobody is there");
    assert_eq!(f.on(710, words("Hello")), []);
    assert_eq!(f.on(800, say(1, "The second half.")), []);
    f.on(900, E::Answered { turn: 1 });
    assert_eq!(f.on(1000, E::News("It's done.".into())), []);
    assert_eq!(f.tick(60_000), []);
    assert!(!f.free(), "files put on it wait too");
    assert_eq!(f.on(61_000, E::Hold(false)), [Act::Resume, Act::Speak("The second half.".into())]);
    f.on(62_000, E::Played);
    assert_eq!(f.on(63_000, E::Played), [Act::Tell { turn: 2, news: "It's done.".into() }]);
}

/// Muting is a thing of its own: undone or not while away, it doesn't start the voice.
#[test]
fn muted_on_hold_is_still_on_hold() {
    let mut f = Floor::default();
    asked(&mut f, "Go");
    f.on(500, say(1, "One."));
    f.on(600, E::Hold(true));
    assert_eq!(f.on(700, E::Mute(true)), [Act::Forget]);
    assert_eq!(f.on(800, E::Hold(false)), [Act::Resume]);
}
