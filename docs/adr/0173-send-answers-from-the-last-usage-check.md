# ADR-0173: Send answers from the last usage check; the box asks ahead

- Status: accepted
- Date: 2026-12-05
- Source: phone release QA round 1 (docs/qa/mobile-release-r1.md): New task's Send spun 2–5.5 s on a cloud box before
  it closed, waiting on `budget.ask`. Supersedes ADR-0091 §4's "ask every check before they send (Send shows pending
  meanwhile)"; the rest of ADR-0091 stands.

## Context

ADR-0091 made the prompt boxes ask every send hold's check (`budget.ask`) at Send and wait for it, up to 3 s. On a
computer a round trip away that wait is most of the time between Send and New task closing, so Send didn't answer
within one frame (ADR-0017), and almost every answer is "no hold".

## Decision

1. **The shell keeps each check's last answer** by computer, harness, account and new task or follow-up
   (`ShellContext.sendHolds`).
2. **A known "no hold" answers at once**: Send goes in its first frame, and the checks are asked again behind it for the
   next send. The server's own guard (the `budget_hold` refusal of `runtime.create` / `runtime.followUp`) is the
   backstop: its refusal already puts the words back and shows the same row (ADR-0091 §4).
3. **A known hold, or nothing known, is asked now** (Send pending, at most 3 s as before): a hold isn't shown from
   memory, since Start anyway may have moved the line. A check that timed out isn't kept as "no hold".
4. **The boxes ask ahead** (`sendHolds.warm`, additive): New task as it opens and whenever its computer, harness or
   account changes; the reply box as you start typing. So the wait in 3 is rare.

## Places it reaches (ADR-0040)

The app's prompt boxes only. The CLI and MCP never asked first; the server's guard is unchanged.

## Edge cases and their tests

`packages/shell/test/send-hold-timeout.test.tsx`: a known no hold answers at once and is asked again
(`a_send_hold_check_answered_before_answers_the_next_send_at_once`); another harness with nothing known waits; a known
hold is asked again (`a_known_hold_is_asked_again_not_shown_from_memory`); a timed-out check isn't kept
(`a_check_that_timed_out_is_not_kept_as_no_hold`); a check that never answers still lets Send go after 3 s.
