//! Task-to-task messages (ADR-0184, `wisp_message`): an agent in one task leaves a note for another task of the
//! same wisp. The note is a follow-up on the other task, sent `by: "task:<sender id>"`, queued behind its run unless
//! the sender asks to interrupt, and the other task's agent answers the same way. Any task may write to any other, as
//! often as it needs (ADR-0304). Pure: these say what can't be sent and what the agents read.

/// The `by` prefix of a message's follow-up, queue item and turn.
pub const BY_PREFIX: &str = "task:";

/// The `by` of a message from task `sender`.
pub fn by(sender: &str) -> String {
    format!("{BY_PREFIX}{sender}")
}

/// The sending task of a turn or queue item sent `by`, if it is a task's message.
pub fn sender_of(by: Option<&str>) -> Option<&str> {
    by?.strip_prefix(BY_PREFIX).filter(|s| !s.is_empty())
}

/// Whether the message may go from task `me` to task `to`: `None`, or the refusal the sending agent reads. `on`: the
/// user's switch (`runtime.taskMessages`).
pub fn refusal(on: bool, me: &str, to: &str, text: &str) -> Option<String> {
    if !on {
        return Some(OFF.into());
    }
    if to == me {
        return Some("That is this task. wisp_message is for another task; wisp_sessions lists them.".into());
    }
    if text.trim().is_empty() {
        return Some("Say something: wisp_message needs `text`.".into());
    }
    None
}

/// The refusal while the user's switch is off.
pub const OFF: &str = "Messages between tasks are off. The user turns them on in Settings (Tasks may message each other); until then, say \
                       in your report what the other task should know.";

/// How it went, for the sending agent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sent {
    /// the task was free: it runs now
    Running,
    /// it waits for the task's current run (or its queue)
    Queued,
    /// it interrupted the task's run (`now: true`)
    Interrupted,
}

/// What the sending agent reads back.
pub fn sent(how: Sent, name: &str, me: &str) -> String {
    let how = match how {
        Sent::Running => format!("Sent to {name}: it runs now."),
        Sent::Queued => format!("Sent to {name}: it is queued and runs when that task is free."),
        Sent::Interrupted => format!("Sent to {name}: it stopped its run and reads it now."),
    };
    format!("{how} Its agent answers with wisp_message to `{me}` if it needs to; the user sees the message on that task.")
}

/// What the receiving agent reads ahead of the message: who sent it and how to answer. The turn keeps the message's own
/// words; this goes only to the harness.
pub fn header(title: &str, id: &str) -> String {
    let who = if title.trim().is_empty() { format!("`{id}`") } else { format!("“{}” (`{id}`)", title.trim()) };
    format!(
        "A message from another wisp task, {who}, not from the user. If it needs an answer, call wisp_message with task \
         `{id}`; the user sees both tasks.\n\n---\n\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_switch_the_task_itself_and_no_words_are_refused() {
        assert_eq!(refusal(true, "A", "B", "hi"), None);
        assert!(refusal(false, "A", "B", "hi").is_some_and(|r| r.contains("Settings (Tasks may message each other)")));
        assert!(refusal(true, "A", "A", "hi").is_some_and(|r| r.contains("That is this task")));
        assert!(refusal(true, "A", "B", "  \n").is_some_and(|r| r.contains("needs `text`")));
    }

    #[test]
    fn by_and_sender_round_trip_and_the_words() {
        assert_eq!(sender_of(Some(&by("01ab"))), Some("01ab"));
        assert_eq!(sender_of(Some("task:")), None);
        assert_eq!(sender_of(Some("lead")), None);
        assert!(sent(Sent::Queued, "“B” (`b`)", "a").starts_with("Sent to “B” (`b`): it is queued"));
        assert!(header("Ship it", "a").starts_with("A message from another wisp task, “Ship it” (`a`), not from the user."));
        assert!(header(" ", "a").contains("task, `a`, not"));
    }
}
