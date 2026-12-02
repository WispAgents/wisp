//! Background commands wisp stopped: a turn that ended with its agent's background commands still running
//! (`runtime.backgroundWait` ran out, Stop, a follow-up sent now) had its CLI ended with them. Its agent was waiting on
//! them, so its next turn hears first that they never finished.

use serde_json::Value;
use wisp_runtime_api::model::Session;

use super::with_slot;

const STOPPED: &str = "backgroundStopped";

/// Keeps what was still running when the turn ended (each command's description), for the next turn's prompt.
pub(crate) fn keep_stopped_background(s: &mut Session, tasks: &[String]) {
    if tasks.is_empty() {
        return;
    }
    with_slot(&mut s.ext, |m| {
        for t in tasks {
            super::push(m, STOPPED, Value::String(t.clone()));
        }
    });
}

/// What the agent hears first on its next turn about the background commands wisp stopped (taken off the task).
pub(crate) fn take_stopped_background(s: &mut Session) -> Option<String> {
    let list = with_slot(&mut s.ext, |m| m.remove(STOPPED))?;
    let lines: Vec<String> = list.as_array()?.iter().filter_map(Value::as_str).map(|t| format!("- {t}")).collect();
    (!lines.is_empty()).then(|| {
        format!(
            "(wisp: your last turn ended before these background commands finished, and wisp stopped them, so you never heard back from them. Run again what you still need, or wait with `resume_later`:\n{})\n\n",
            lines.join("\n")
        )
    })
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn stopped_background_commands_are_told_once_on_the_next_turn() {
        let mut s = Session::default();
        keep_stopped_background(&mut s, &[]);
        assert!(take_stopped_background(&mut s).is_none(), "nothing was running");
        keep_stopped_background(&mut s, &["Wait for CI on #1245".into()]);
        keep_stopped_background(&mut s, &["npm test".into()]);
        let note = take_stopped_background(&mut s).unwrap();
        assert!(note.contains("- Wait for CI on #1245\n- npm test") && note.contains("resume_later"), "{note}");
        assert!(take_stopped_background(&mut s).is_none(), "told once");
    }
}
