# ADR-0225: Changes and PR are one page in the side panel, Review

- Status: accepted (owner, 2026-12-21: "Build option B for the right panel: one Review page, merging the Changes and PR
  tabs"; on the budget: "ignore the budget, you can add it to an ADR")
- Date: 2026-12-21
- Source: owner, 2026-12-21: "redesign the right panel, I feel we can do much better UX wise". Mocks A, B and C:
  `docs/ux/2026-12-21-side-panel/`. Supersedes the owner's 2026-11-19 choice of a labelled tab each for Changes and PR,
  and moves ADR-0222's phone JS number.

## Context

Reviewing one piece of work took two tabs. Changes had the diff and PR had everything said about it: a finding named a
line you then went to look for in the other tab. PR was a stack of sections of the same weight (verdict, risk, review,
checks, reviews, conversation, files, a foot), so what mattered next was read, not seen. The next step moved about: Commit
over the files, Merge in the verdict's banner, Open pull request in the task's top bar only.

## Decision

1. **One tab, Review**, holds the work from its first change to its merge: a head (the PR's title and number, or how much
   changed), one line per thing that stands between it and the merge, the files, and a foot with the next step.
2. **The lines are a pure function** (`review-lines.ts`): conflicts, failing checks by name (3, then a count), changes
   asked for, another harness's findings, risk, checks running, the review's own standing, the conversation, and last
   what's fine, on one line. A line opens to its details. Nothing that's fine takes more than that one line.
3. **A reviewer's words sit under the line of code they're about**, findings and live GitHub threads both; one whose line
   isn't in the diff goes over its file's diff. A finding can be dismissed: kept on this device, by what it says, and
   brought back from the page.
4. **The foot offers one next step**: Commit, Open pull request, Push to #n, Fix all n, Merge. Merge isn't offered over a
   conflict, a failing check or changes asked for. Fix and Fix all fill the reply box and send nothing.
5. **Both names stay.** `?side=changes:` and `?side=pr:` open the same page, at its files or at its top, so links, the D
   and P keys, menus and plugins (`shell.side:pr`) keep working. `toggleSide` treats them as one: either key puts it away.
   A file open in the editor (`file`) is over the page, not the page.
6. **The task's row speaks first.** Until `ship.details` answers, or when GitHub can't be reached, the page shows the PR
   the row has, so it never waits on the network to say something.
7. **Staging a whole file moves to its ⋯**; a hunk's Stage and Revert stay on its head. The row keeps its name, its
   folder, a word when there is one, its counts and Viewed.
8. **Widen** in the head sets `shell.panel.width` to its most, and back.
9. **The phone's first-screen JS budget goes from 162.7 to 163.0 KB.** The page's own code is in the panel's lazy chunk.
   What grew is the entry: 43 B, the toggle rule in `nav.ts` and the order Vite numbers lazy files in, which follows the
   panel's imports. The slack was 53 B.

## Not built

The mock drew three things wisp has nothing behind: *Merge when green*, a review by another harness before there is a PR
(`review.maybe` reads a PR's head) and picking another base from the page. They aren't drawn; each needs its own command
first.

## Edge cases

- A folder that's gone, or a PR in another repo of the task: the PR's own file list stands in for the diff.
- Work in the project's own folder (no worktree): no Commit, no Open pull request; it may be the user's.
- The agent at work: nothing offers to ask it, open a PR or push.
- A merged PR worked on since: Open pull request again.
- Every finding dismissed: the line goes, what's fine says who found nothing, and opens to bring them back.

## Where it reaches

The browser, the desktop app and the phone apps draw this page. The commands under it are unchanged and stay on the CLI,
MCP and the TUI (`ship.*`, `git.*`, `review.maybe`).
