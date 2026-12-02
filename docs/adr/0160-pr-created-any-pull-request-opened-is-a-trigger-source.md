# ADR-0160: `pr.created`: any pull request opened in a project's repo is a trigger source

- Status: accepted
- Date: 2026-12-03
- Source: writing the "your own PR reviewer on a hub" guide showed that `wisp create pr-review --hub` never reviewed a
  pull request a person opened. The owner said "do the fix first". Extends ADR-0043 (triggers and their sources) and
  ADR-0148 §8e (a hub's GitHub App webhooks).

## Context

`pr.opened` is ship's durable event (ADR-0044): a pull request **a wisp task** opened, sent when the task ships. No
source watched GitHub for pull requests that someone else opened. ADR-0043's table planned `pr.opened` as a GitHub
source too, but only ship ever sent it.

So the `pr-review` preset's "Every pull request opened" choice (`on: pr.opened`, `match: {}`) reviewed only wisp's own
PRs, on a laptop and on a hub. On a hub, where `for_hub` drops the "only mine" choice, that was the only choice left,
and a person's PR was never reviewed. `software-factory`'s "Everyone's" had the same problem. Both prompts also read
`{event.payload.number}`, which ship's event doesn't carry (it is `pr.number`), so even wisp's own PRs got
"Review PR #: …".

## Decision

1. **wisp.github offers a polled source, `pr.created`:** a pull request opened in the trigger's project's repo, by
   anyone. It reads the same `gh pr list` as `pr.review_requested`, every 5 minutes. It has the same payload and
   filters (`number`, `title`, `url`, `author`, `bot`, `trusted`, `draft`, `fork`, `paths`, `size`, `base`,
   `branch`, `labels`, `milestone`, `me`), with no `reviewer`, plus `ready`.
2. **Its cursor keeps each open PR and whether it is a draft.** The first poll only fills the cursor, so a new trigger
   doesn't fire on the PRs already open. A PR the cursor hasn't seen is one event, keyed `pr:<n>:opened`, or
   `pr:<n>:draft` while it is a draft. A draft that stops being one is one more event, `pr:<n>:ready` with
   `ready: true`. So `match: { draft: false }` reviews a PR once, when it is ready. A PR that goes back to draft and
   then ready again has the same key, and the engine's dedupe holds it.
3. **A hub's App webhook sends the same events.** `pull_request` `opened` and `reopened` give `pr:<n>:opened` (or
   `:draft`), and `ready_for_review` gives `pr:<n>:ready`. The payload and key are the poll's, so a trigger fires
   once, on whichever comes first. The grid already passes every `pull_request` action to the hub; nothing changes
   there.
4. **`pr.opened` keeps its meaning** (a wisp task's PR, sent at once). A trigger declared on it fires exactly as before,
   so "review the PRs the crew opens" doesn't widen to the whole team's PRs. We don't widen `pr.opened` to cover
   GitHub because existing triggers would then start firing on teammates' PRs, and a wisp PR would fire twice: ship's
   key names the task's repo folder, which the poll can't know.
5. **The presets' "every PR" choices use `pr.created`:** `pr-review`'s "Every pull request opened" and
   `software-factory`'s "Everyone's". Their `{event.payload.number}` is then filled in.

## Consequences

- On a hub, `wisp create pr-review --hub` reviews every PR, a person's included. On a laptop, "Every pull request
  opened" now means that.
- No new dependency, no new kind of state: the cursor is the source's own, kept by the engine like every polled
  source. The source is a plugin's `triggerSources` entry, so the triggers reference lists it.
- One `gh pr list` per poll per trigger, the same call `pr.review_requested` makes. A PR older than the newest 50
  open ones isn't seen (`pr::LIMIT`), as for review requests.
- A PR opened and closed between two polls, with no webhook, isn't seen. Nobody needs a review of it.

## Edge cases (tested in `plugins/github/core/src/created.rs`)

1. The first poll fires nothing; a PR opened after it fires once; the next poll fires nothing more.
2. A draft fires as a draft, then once more when it is ready (`ready: true`); back to draft and ready again: the same
   key.
3. gh answering something that isn't JSON is an error; an empty answer is no PRs.
4. The App's `opened`, `reopened` and `ready_for_review` webhooks are the poll's events with the poll's keys; a fork's
   PR says `fork: true`; `synchronize` and `closed` are nothing.
5. Both presets render `on: pr.created` (and no `pr.opened`) on a hub (`crates/wisp/src/presets_tests.rs`).
