//! Picking the voice of an agent on a call: a list, and a button that says how the one picked sounds.

use rune::{El, row};

use super::{Look, icon_button};
use crate::icons;
use crate::state::App;

/// `now` is '' for the usual one, where `list` has it. Picking one plays it.
pub fn choose(
    app: &App,
    key: &str,
    list: Vec<(String, String)>,
    now: &str,
    l: &Look,
    pick: impl Fn(&mut App, &str) + Clone + 'static,
) -> El {
    let id = if now.is_empty() { app.usual_voice().id } else { now };
    let on = app.sampling.as_ref().filter(|t| t.voice == id);
    let (icon, says) = match on {
        Some(t) if t.plays => (&icons::STOP, "Stop"),
        Some(_) => (&icons::STOP, "Getting the voice. Press to stop"),
        None => (&icons::VOICE, "Hear this voice"),
    };
    let (stops, of) = (on.is_some(), now.to_owned());
    let hear = icon_button(&format!("hear-{key}"), icon, says, l)
        .on_press(move |s: &mut App| if stops { s.hush_voice() } else { s.try_voice(&of) });
    row().gap(4.0).center_y().child(hear).child(super::settings::chooses(key, list, now, l, pick))
}
