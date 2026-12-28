# ADR-0301: Full auto shows what Claude Code still asks about

- Status: accepted
- Date: 2026-12-28
- Source: owner, 2026-12-28: "Show the live Allow / Always allow / Deny card in Full auto when Claude Code still asks"
- Supersedes: the last part of point 8 of [ADR-0243](0243-less-between-you-and-the-agent.md) ("what Claude Code refuses there
  stays refused")

## Context

Full auto runs Claude Code with `bypassPermissions`. Its own safety checks still ask there for some calls. ADR-0243 passed
wisp's `approve` as the permission prompt tool in Full auto, for `AskUserQuestion`, and denied every other prompt that came to
it. The user saw no card. The agent then showed a `blocked` block and named an Allow & retry button, as its instructions said,
but a Full auto turn keeps no refusals to retry, so there was no button; a "yes" in the chat met the same refusal.

## Decision

1. **A prompt that reaches `approve` in Full auto is the live approval card**, as in Edits: Allow, Always allow in this task, Deny,
   or words that deny it and tell the agent what to do instead. Full auto itself asks nothing more than before.
2. **Unanswered for 30 minutes, it is denied** and the agent carries on without it and says what it skipped.
3. **The agent's instructions promise no button** for a `blocked` block: wisp adds one only where it can allow the action.
4. **The card shows the agent's own command.** wisp's Bash hook (ADR-0079) puts a command in a script that keeps its long
   output, and Claude Code asks about the script. The command comes from the turn's step with the same call id, and only when the
   script holds it word for word. It is never parsed out of the script: an agent could write one that shows a harmless line.
   What runs is still what Claude Code asked about.

## Consequences

- A task left alone in Full auto can wait up to 30 minutes on each such call. It reads as waiting on you, and notifies as
  any question does.
- A refusal in a Full auto turn still isn't offered for a retry after the turn: the card was the place to allow it, and asking
  the agent to try again shows it again.

## Edge cases

| Case | What happens |
|---|---|
| The same call again after Always allow | Runs, with no card |
| Several calls ask at once | One card at a time; each answer is its own call's |
| The task is stopped while the card is up | The call is denied and the card goes |
| A /btw, a look at a run's context, a side discussion | As before: they don't get the prompt tool in Full auto |
| The call's step isn't there, or doesn't match | The card shows the whole script |
| Plan | As before: no prompt tool |
