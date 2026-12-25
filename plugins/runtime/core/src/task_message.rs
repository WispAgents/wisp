//! Task-to-task messages (ADR-0184, `wisp_message`): an agent in one task leaves a note for another task of the
//! same wisp. The note is a follow-up on the other task, sent `by: "task:<sender id>"`, queued behind its run unless
//! the sender asks to interrupt, and the other task's agent answers the same way. Pure: the host reads the tasks and
//! their recent turns, these decide whether the message may go and say what the agents read.

/// The `by` prefix of a message's follow-up, queue item and turn.
pub const BY_PREFIX: &str = "task:";

/// At most this many messages from one task to another within [`WINDOW_MS`] (sent or still queued).
pub const PER_PAIR: usize = 10;
/// The window [`PER_PAIR`] counts in.
pub const WINDOW_MS: i64 = 60 * 60 * 1000;
/// A task that ran this many turns in a row on other tasks' messages, with no word from the user, sends no more: two
/// agents answering each other stop there (a loop) until the user says something in either task.
pub const CHAIN: usize = 3;
/// The longest message, in characters.
pub const MAX_CHARS: usize = 20_000;

/// The `by` of a message from task `sender`.
pub fn by(sender: &str) -> String {
    format!("{BY_PREFIX}{sender}")
}

/// The sending task of a turn or queue item sent `by`, if it is a task's message.
pub fn sender_of(by: Option<&str>) -> Option<&str> {
    by?.strip_prefix(BY_PREFIX).filter(|s| !s.is_empty())
}

/// The task whose agent sends.
#[derive(Debug, Clone, Copy)]
pub struct Sender<'a> {
    pub id: &'a str,
    /// its lead, when it is a subagent (`Session::lead`: a side discussion has none)
    pub parent: Option<&'a str>,
    /// the `by` of its turns, newest first (the running one included)
    pub recent_by: &'a [Option<String>],
}

/// The task it writes to.
#[derive(Debug, Clone, Copy)]
pub struct Target<'a> {
    pub id: &'a str,
    pub parent: Option<&'a str>,
    pub archived: bool,
    /// when each of its turns and queued items sent by the sender was made (ms)
    pub from_sender_at: &'a [i64],
}

/// Whether the message may go: `None`, or the refusal the sending agent reads. `on`: the user's switch
/// (`runtime.taskMessages`); `now`: the clock (ms).
pub fn refusal(on: bool, me: &Sender<'_>, to: &Target<'_>, text: &str, name: &str, now: i64) -> Option<String> {
    if !on {
        return Some(OFF.into());
    }
    if me.parent.is_some() {
        return Some("A subagent can't message other tasks: say it in your report, and your lead can.".into());
    }
    if to.id == me.id {
        return Some("That is this task. wisp_message is for another task; wisp_sessions lists them.".into());
    }
    if text.trim().is_empty() {
        return Some("Say something: wisp_message needs `text`.".into());
    }
    if text.chars().count() > MAX_CHARS {
        return Some(format!(
            "That message is over {MAX_CHARS} characters: save the long part to a file in the other task's folder and point to it."
        ));
    }
    if to.archived {
        return Some(format!("{name} is archived. The user unarchives it to carry on there."));
    }
    if to.parent.is_some() {
        return Some(format!("{name} is a subagent of another task: message its lead instead."));
    }
    let lately = to.from_sender_at.iter().filter(|at| now - **at < WINDOW_MS).count();
    if lately >= PER_PAIR {
        return Some(format!(
            "Not sent: this task already sent {name} {PER_PAIR} messages in the last hour. Wait, or put the rest in one message later."
        ));
    }
    if chain(me.recent_by) >= CHAIN {
        return Some(format!(
            "Not sent: this task ran {CHAIN} turns in a row on other tasks' messages with no word from the user, so wisp stops the \
             exchange here (two agents can't keep answering each other). Say what's left in your report; the user carries on."
        ));
    }
    None
}

/// The refusal while the user's switch is off.
pub const OFF: &str = "Messages between tasks are off. The user turns them on in Settings (Messages between tasks); until then, say \
                       in your report what the other task should know.";

/// How many of the newest turns in a row (newest first) ran on another task's message.
pub fn chain(recent_by: &[Option<String>]) -> usize {
    recent_by.iter().take_while(|b| sender_of(b.as_deref()).is_some()).count()
}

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
        "A message from another wisp task, {who}, not from the user. To answer it, call wisp_message with task `{id}`; \
         the user sees both tasks.\n\n---\n\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn me(recent: &[Option<String>]) -> Sender<'_> {
        Sender { id: "A", parent: None, recent_by: recent }
    }

    fn to(at: &[i64]) -> Target<'_> {
        Target { id: "B", parent: None, archived: false, from_sender_at: at }
    }

    #[test]
    fn a_message_goes_when_on_and_within_the_limits() {
        assert_eq!(refusal(true, &me(&[None]), &to(&[]), "hi", "“B” (`B`)", 0), None);
    }

    #[test]
    fn the_switch_off_refuses_and_names_the_setting() {
        let r = refusal(false, &me(&[]), &to(&[]), "hi", "B", 0).unwrap_or_default();
        assert!(r.contains("Settings (Messages between tasks)"), "{r}");
    }

    #[test]
    fn a_subagent_itself_an_archived_or_subagent_target_and_an_empty_or_huge_text_are_refused() {
        let sub = Sender { parent: Some("L"), ..me(&[]) };
        assert!(refusal(true, &sub, &to(&[]), "hi", "B", 0).is_some_and(|r| r.contains("subagent")));
        let own = Target { id: "A", ..to(&[]) };
        assert!(refusal(true, &me(&[]), &own, "hi", "A", 0).is_some_and(|r| r.contains("That is this task")));
        assert!(refusal(true, &me(&[]), &to(&[]), "  \n", "B", 0).is_some_and(|r| r.contains("needs `text`")));
        let huge = "x".repeat(MAX_CHARS + 1);
        assert!(refusal(true, &me(&[]), &to(&[]), &huge, "B", 0).is_some_and(|r| r.contains("characters")));
        let archived = Target { archived: true, ..to(&[]) };
        assert!(
            refusal(true, &me(&[]), &archived, "hi", "“B”", 0)
                .is_some_and(|r| r == "“B” is archived. The user unarchives it to carry on there.")
        );
        let child = Target { parent: Some("L"), ..to(&[]) };
        assert!(refusal(true, &me(&[]), &child, "hi", "B", 0).is_some_and(|r| r.contains("message its lead")));
    }

    #[test]
    fn the_pair_cap_counts_only_the_last_hour() {
        let now = 10 * WINDOW_MS;
        let full: Vec<i64> = (0..i64::try_from(PER_PAIR).unwrap_or(0)).map(|i| now - i * 1000).collect();
        assert!(refusal(true, &me(&[]), &to(&full), "hi", "B", now).is_some_and(|r| r.contains("in the last hour")));
        let old: Vec<i64> = (0..i64::try_from(PER_PAIR).unwrap_or(0)).map(|i| now - WINDOW_MS - i).collect();
        assert_eq!(refusal(true, &me(&[]), &to(&old), "hi", "B", now), None);
        let one_short: Vec<i64> = full[1..].to_vec();
        assert_eq!(refusal(true, &me(&[]), &to(&one_short), "hi", "B", now), None);
    }

    #[test]
    fn a_loop_stops_after_the_chain_and_a_user_turn_resets_it() {
        let msg = |s: &str| Some(by(s));
        let looping = [msg("B"), msg("C"), msg("B"), None];
        assert!(refusal(true, &me(&looping), &to(&[]), "hi", "B", 0).is_some_and(|r| r.contains("in a row")));
        let reset = [msg("B"), msg("B"), None, msg("B")];
        assert_eq!(refusal(true, &me(&reset), &to(&[]), "hi", "B", 0), None);
        assert_eq!(chain(&[Some("lead".into()), msg("B")]), 0, "another sender breaks the chain");
    }

    /// Model check: two agents that always answer each other stop within a bounded number of messages.
    #[test]
    fn two_agents_answering_each_other_stop() {
        // turns, newest first, per task; A starts on the user's word
        let (mut a, mut b): (Vec<Option<String>>, Vec<Option<String>>) = (vec![None], vec![]);
        let mut sent = 0;
        let mut turn_a = true;
        loop {
            let (me_turns, other) = if turn_a { (&a, "B") } else { (&b, "A") };
            let sender = Sender { id: if turn_a { "A" } else { "B" }, parent: None, recent_by: me_turns };
            if refusal(true, &sender, &Target { id: other, ..to(&[]) }, "hi", other, 0).is_some() {
                break;
            }
            sent += 1;
            let from = by(sender.id);
            if turn_a {
                b.insert(0, Some(from));
            } else {
                a.insert(0, Some(from));
            }
            turn_a = !turn_a;
            assert!(sent < 20, "never stopped");
        }
        assert_eq!(sent, 2 * CHAIN - 1, "A's first, then each side until one has run CHAIN turns on messages");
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
