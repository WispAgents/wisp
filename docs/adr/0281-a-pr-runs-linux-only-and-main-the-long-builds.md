# ADR-0281: a PR runs Linux only, and main the long builds

- Status: accepted
- Date: 2026-12-27
- Source: owner, 2026-12-27: "review the CI for prs and make them much faster, i dont think we need to do the long Os
  builds and tests". Amends ADR-0080 (where the server budgets are gated), ADR-0157 (what `rust` holds and what a PR
  runs) and ADR-0227 (where the native app's three systems are checked).

## Context

Measured on the PR runs of 2026-12-27:

- A PR that touched `apps/native` started six workflows: `pr` 35 min, `ios` 43 min (macOS), `android` 31 min, `native`
  10 min on three systems, `web-app` 9 min. When several PRs were open, jobs waited 2 to 3 hours for a runner.
- `rust` set the verdict's time, 19 to 28 min. In an 18.8 min run (#1722): 7 min compiling, 4 min for the 6,264 tests,
  and 7 min 20 s in `ci-verify --part=rust`, mostly building and testing `apps/native` a second time (`wisp-native`
  370 s, `wisp-phone` 159 s, `wisp-mac` 84 s).
- Those 7 min of compiling were from an empty cache. GitHub keeps 10 GB per repository; each PR's Android, iOS and
  Gradle caches took up to 2 GB that only that PR could read, and main's Rust cache was evicted (11.5 GB held).
- The server budgets took 11 to 16 min, 9 to 13 of them a release build.
- The report-only `affected` job ran `monoflow verify --affected` for up to 6 min. The pinned monoflow ignores its
  `--base`, and `tools/g14.ts` never reads its result, only `affected.json`.
- PRs are merged without waiting (`--admin`), so a merged PR's jobs went on holding runners that main's run needed.

## Decision

1. **A PR runs on Linux:** `lint`, `clippy`, `rust`, `node` (22 and 24) and `affected`. `native.yml` joins when the app
   or what it's built from changes, on Linux, and tests its whole workspace.
2. **After the merge, on main:** macOS and Windows, the server budgets, the spikes and the voice engine, the native
   app's budgets (`speed`), the Android bundle, the iPhone archive, the web app and the Windows installer. A miss turns
   main red. `main.yml` still holds a release until it passes, and that now includes `native.yml`, which it calls.
3. **`ci:full`** brings the suite's three systems, the server budgets and the spikes to a PR, and the native app's and
   the desktop shell's three systems from its next push. The phone, web and installer builds run on a branch by hand:
   `gh workflow run <file> --ref <branch>`.
4. **`apps/native` has one tester,** `native.yml`. `ci-verify --part=rust` leaves it out. A PR that touches `spikes/`
   or `plugins/voice/engine/` still runs those crates in `rust`.
5. **A closed PR's run is cancelled** (`pr.yml` and `native.yml`); main tests the merge.
6. **A PR writes no Rust cache** (`Swatinem/rust-cache`, `save-if` main), so main's stay within the 10 GB.
7. **`affected` computes `affected.json` only.**

## Consequences

- A break only macOS, Windows, a phone or the browser shows, or a missed server budget, is found on main minutes after
  the merge, not before it. That is where merges were already watched.
- The native app's speed budget can now hold a release. It has three times its room for a shared runner's noise.
- A PR merged before its run ends has no full result for gate G14 to replay: the gate counts the PRs that finished.
- On macOS and Windows the native app runs its library tests, `aloud` and the Mac's crate, as `native.yml` did; its other
  tests run on Linux.
