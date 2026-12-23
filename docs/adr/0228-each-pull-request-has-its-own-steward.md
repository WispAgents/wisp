# ADR-0228: each pull request has its own Steward, wherever its branch is

- Status: accepted (owner, 2026-12-23: "user should see 'fix' next to PR and keep fixing", after asking why nothing
  keeps fixing a red CI any more)
- Date: 2026-12-23
- Source: [ADR-0132](0132-the-steward-fixes-a-prs-failing-checks-and-review-threads-until-green-reviewed-by-another-vendor.md),
  [ADR-0214](0214-agents-wait-on-ci-when-they-ask-always-on.md)
- Extends: ADR-0132 (its causes, limits and "never merges" stay).

## Context

The Steward followed one PR: the one of the branch of the task's own worktree. Agents often open theirs from elsewhere (a
second worktree, another repo) and attach it with `wisp_pr`. For those PRs it did nothing, even switched on: its look
read `repos[0].pr`. And `ship.steward` in Settings only ticked a box in Ship it, so a PR an agent opened itself never had one.
The native app's *Fix it* sent one message and forgot.

## Decision

1. **`AttachedPr.steward`** (additive): each attached PR keeps its own mode, counts and reason. `ShipTask.steward` stays the
   one of the task's own branch's PR. A PR that turns out to be the task's own takes its Steward with it.
2. **`ship.steward` takes `pr`**, a URL or a number. Empty: the own PR while it's open, else the first open attached one.
3. **On an attached PR the agent pushes, not wisp**: its branch isn't the worktree's. The prompt names the branch, asks for a
   commit and a push without force, and says not to re-run a failed check. When the turn ends the Steward watches again. If
   the PR still has the head the pass was sent for a minute later, it stops: "The agent finished without pushing to it".
4. **A merge conflict is a cause** there (`StewardPasses.conflicts`): `conflictFix` merges in the task's own worktree only.
   Another vendor's review stays with the task's own PR.
5. **One pass at a time per task**, over all its PRs. While the agent waits on a PR's checks itself (`wisp_pr` with `wait`), the
   Steward leaves that PR alone: the agent hears of the failure, and two messages would ask for the same fix.
6. **`ship.steward` in Settings covers the PRs agents open.** Attaching one with `wisp_pr` starts its Steward when it's new to
   the task, open, no draft, and opened by the signed-in GitHub user (`viewerDidAuthor`). Somebody else's PR, or one from a
   pasted link, is never started by itself. Switched off by hand, it stays off. The setting's default stays `off` (D-0023).
7. **The app says it beside the PR**, in the line over the prompt box: *Fix it* when something fails, *Fix what fails* while checks
   run, *Stop fixing* while it's on, with "Fixing it, try 2"; *Try again* after it stopped, its reason on hover. Review has
   the same as a switch, with the reason in full. The browser's Steward row follows an attached PR when the own one isn't open.

## Consequences

- An older wisp ignores `pr` and acts on the own PR, as before.
- One more `gh api graphql` call when an agent attaches a PR, only with the setting on.
- The limits hold per PR: three passes per cause, six in all.

## Tests

`plugins/ship/host/src/tests/steward.rs`: a PR from another folder fixed twice until green with nothing pushed by wisp; an agent
that didn't push, or that waits itself; a conflict; the setting and whose PR it is. `apps/native`: the button per state.
