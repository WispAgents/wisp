//! What a crew member picks up a call with.
#![allow(clippy::unwrap_used)]

use wisp_call_core::prompt::{Member, hello_member};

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
