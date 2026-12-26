//! The task panel's tint (v1 crewEditor `bg`): their glow, none, or a crew colour.
#![allow(clippy::unwrap_used)]

use wisp_crew_core::member::{bg_of, voice_of};

#[test]
fn a_members_tint_is_their_glow_none_or_a_crew_colour_and_anything_else_keeps_theirs() {
    assert_eq!(bg_of(Some(""), Some("teal")), ""); // back to their glow
    assert_eq!(bg_of(Some("none"), None), "none");
    assert_eq!(bg_of(Some("violet"), None), "violet");
    assert_eq!(bg_of(Some("#ff00ff"), Some("teal")), "teal"); // not a crew colour: what they had
    assert_eq!(bg_of(None, Some("amber")), "amber"); // an edit that leaves it out keeps it
    assert_eq!(bg_of(None, None), "");
}

#[test]
fn a_member_speaks_with_a_voice_wisp_has_and_another_is_refused_by_name() {
    assert_eq!(voice_of(Some("caro_davy"), None).unwrap(), "caro_davy");
    assert_eq!(voice_of(Some(""), Some("paul")).unwrap(), "", "back to the usual one");
    assert_eq!(voice_of(None, Some("paul")).unwrap(), "paul", "an edit that leaves it out keeps it");
    // free for non-commercial use only: never one of wisp's
    let no = voice_of(Some("cosette"), Some("paul")).unwrap_err().to_string();
    assert!(no.contains("cosette") && no.contains("marius"), "{no}");
}
