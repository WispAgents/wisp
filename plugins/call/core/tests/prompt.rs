//! What a crew member picks up a call with.
#![allow(clippy::unwrap_used)]

use wisp_call_core::prompt::{Member, held, hello_member, helper_held, rules, title};

#[test]
fn a_member_picks_up_as_themselves_knowing_what_they_are_at_work_on() {
    let jobs = ["Fix the login test".to_owned()];
    let p = hello_member(&Member { name: "Ada", role: "Reviewer", brief: "Be strict.", notebook: "Uses tabs.", at_work: &jobs });
    // the app shows a message that starts so as "You called"
    assert!(p.starts_with("[the call starts]"));
    for has in ["you are Ada, on their crew: Reviewer", "Be strict.", "Uses tabs.", "at work on: Fix the login test."] {
        assert!(p.contains(has), "{has} in {p}");
    }
    let bare = hello_member(&Member { name: "Ada", ..Member::default() });
    assert!(!bare.contains("brief") && !bare.contains("notebook") && !bare.contains("crew:") && !bare.contains("work on:"));
}

/// Whatever holds it, a call says so aloud and where the answer is: silence was all there was.
#[test]
fn a_call_that_waits_says_why_and_where() {
    for kind in ["trust", "ask", "plan", "a plugin's own"] {
        assert!(held(kind).contains("on your screen"), "{kind}: {}", held(kind));
        assert!(helper_held(kind).starts_with("It hasn't started") && helper_held(kind).contains("on their screen"), "{kind}");
    }
    assert!(held("ask").contains("usage limit") && held("trust").contains("project"));
}

/// The agent said "it's on your screen" when nothing was: it only is once the tool put it there.
#[test]
fn the_agent_knows_how_something_gets_on_the_screen() {
    let r = rules("hand_off", "put_in_screen", "wisp_sessions");
    assert!(r.contains("what you put there with `put_in_screen`") && r.contains("only when you put it there"));
    assert!(r.contains("look with `wisp_sessions`") && r.contains("with `hand_off`, by its id"));
}

#[test]
fn a_call_goes_by_the_first_thing_said() {
    assert_eq!(title("Fix the login.  "), "Call: Fix the login");
    let long = title("Give me a gorge near Neuchatel on the map, and the shortest way to get there by train");
    assert_eq!(long, "Call: Give me a gorge near Neuchatel on the map, and…");
}
