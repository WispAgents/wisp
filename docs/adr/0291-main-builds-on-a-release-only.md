# ADR-0291: main builds on a release only

- Status: accepted
- Date: 2026-12-27
- Source: owner, 2026-12-27: "we don't need to build every time we go to main, we only need to build when we release and not
  when just merging to main". Amends ADR-0281 (its points 2 and 5: what runs after a merge, and a merged PR's run).

## Context

A merge that touched the app started `main` (three systems, about an hour), `ios` (25 to 95 min on macOS), `android` (up to
26 min) and `web-app` (6 to 13 min). On 2026-12-27 merges landed minutes apart, so most of those runs were cancelled or
waited for runners, and a release's own run waited behind them. Only a release publishes any of these builds.

## Decision

1. **A merge to main builds and tests nothing.** `main.yml`, `tauri.yml` and `tauri-windows.yml` start on a push that changes
   `npm/wisp-agents/package.json`, `ios.yml` and `android.yml` on one that changes `mobile/package.json`: a release bumps both.
   All can still be run by hand. The site still deploys on a merge that changes it.
2. **`web-app.yml` has no push of its own:** `release.yml` calls it.
3. **`release.yml` still waits for `main.yml`** on the release's commit, so what ships passed on every system and budget.
4. **A merged PR's run goes on to its end.** PRs are merged without waiting, and nothing tests the merge now, so its Linux run
   is the one test of it. A PR closed unmerged is still cancelled.
5. **`nightly.yml` is unchanged:** main on every system once a day.

## Consequences

- A break only macOS, Windows, a phone or the browser shows, or a missed budget, is found by the night's run or at the release,
  among all the merges since. `ci:full` on a PR finds it before. The phone builds, the web app's size and the Windows installer
  are not in the nightly tests: they are first built at the release.
- Two PRs that pass apart and break together are found the same way, or by the next PR.
- Main's Rust cache, the one PRs read, is written by the nightly and release runs, not by each merge.
