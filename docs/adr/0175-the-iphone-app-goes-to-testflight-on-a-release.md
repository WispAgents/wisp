# ADR-0175: The iPhone app goes to TestFlight on a release

- Status: proposed
- Date: 2026-12-06
- Source: owner, 2026-12-06 ("it should not be every change, it should be when we release a new version"). Supersedes
  ADR-0173's "on main, every push that touches the app uploads it"; the rest of ADR-0173 stands.

## Context

ADR-0173 uploaded a TestFlight build on every main push that touched the app or what it is built from (most UI PRs).
Testers got a new build several times a day, each a macOS runner's time, while the app's version only changes with a
release (mobile/package.json follows the release version).

## Decision

- **`release.yml` sends it:** a new `ios` job, after `publish` (the GitHub release is out), calls `ios.yml` with
  `upload: true` at the release's commit. Stable and alpha only: nightlies and dry runs don't upload.
- **`ios.yml` no longer runs on a push to main.** It still builds on this repo's PRs (signed, never uploaded) and on a
  fork's (simulator), and by hand: `gh workflow run ios -f upload=true` from main uploads one.
- **Build numbers:** `CFBundleVersion` is the UTC time as `yymmdd.HHMM` (each part a number, as Apple compares them),
  so a release's build, a hand run's and the run-numbered builds already uploaded (≤ 9) stay in order whichever
  workflow ran them. The run number would restart per workflow.
- **Reaches (ADR-0040):** CI only; testers see one TestFlight build per release.

## Edge cases

- A release whose iPhone build fails still ships everywhere else: `ios` runs after `publish` and nothing depends on it;
  rerun it with `gh run rerun <id> --failed`.
- Without the signing secrets the called build skips the archive with a notice, as before; nothing fails.
- A hand run without `upload` (or off main) builds and keeps the ipa as an artifact, uploading nothing.

## Consequences

- The public TestFlight group still gets a build only when it is added there (and passes beta review); internal testers
  get each release's build automatically.
