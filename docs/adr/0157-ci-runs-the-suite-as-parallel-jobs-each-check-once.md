# ADR-0157: CI runs the suite as parallel jobs, each check once, the Rust tests through cargo-nextest

- Status: accepted
- Date: 2026-12-02
- Source: the owner: "Work on this repo ci and cd, make it perfect with no anti patterns, fastest possible and less
  flaky". Amends ADR-0069 (decision 1: how the workspace's tests run) and ADR-0072 (where each part of
  `tools/ci-verify.ts` runs). ADR-0001, ADR-0011 and gate G14 are unchanged.

## Context

Measured on the last 100 runs (2026-12-02):

- **Slow.** A PR waited 42–54 min for the `quick` suite. Each leg ran one job, one step after another:
  clippy 3–4 min, `cargo test` 15–19 (a 7.3 min build, then 682 test binaries run **one at a time**: 466 s of tests,
  182 of the binaries empty), the other packages 9–12, the server budgets 10–14.
- **Twice the work.** The Node matrix (22, 24) is there for the npm packages, but each leg built and tested the
  whole Cargo workspace again. main ran it six times (3 OS × 2 Node): Windows 65–70 min per leg.
- **Red for reasons outside the PR.** `cargo deny`'s advisories (a crate yanked upstream, pin-project-lite 0.2.17)
  failed every open PR at once, whatever they changed.
- **Queues.** main's runs piled up (8 queued at once) and ledger checks waited up to 54 min for a runner.
- **Drift and supply chain.** `dtolnay/rust-toolchain@master` (a moving branch), the toolchain version written in
  five workflows besides `rust-toolchain.toml`, checkout v4 and v5 side by side, actions on movable tags, no
  workflow-level `permissions`, and a cache written by every PR (a PR's cache serves only that PR, and evicted
  main's from the 10 GB quota).
- **No single verdict.** main's ruleset requires a review but no check (none had a stable name), so a red PR merged.

## Decision

1. **`suite.yml` is five jobs, side by side, each check run once:**
   - `lint` (Linux): `npm run check`, `cargo fmt`, the spike locks, `cargo deny`, the tools' tests, `actionlint`.
   - `clippy` (Linux): `cargo clippy --workspace --all-targets -D warnings`. On macOS and Windows it is a step of
     `rust` instead (their runners are scarce).
   - `rust` (each OS, **not** each Node): the workspace's tests through **cargo-nextest**, the doctests through
     `cargo test --doc`, then `ci-verify --part=rust` (sdk/python and the spikes, on the same target dir).
   - `node` (each OS × Node): `npm run typecheck`, then `ci-verify --part=node` (one vitest run, monoflow for the
     rest), the web build and bundle budgets on Linux's first Node.
   - `budgets` (Linux): the server budgets on the `budgets` profile, alone on their runner.
2. **cargo-nextest runs the Rust tests** (`.config/nextest.toml`, profile `ci`): every test in its own process, the
   binaries side by side. `retries = 0`: a flaky test is fixed at its cause (D-0053), never retried. A test stuck for
   5 minutes is killed and fails as itself, not as the job's timeout. nextest is a CI tool installed as a pinned
   prebuilt binary (taiki-e/install-action), not a crate dependency; `cargo test -p <crate>` still works locally.
3. **`ci-verify --part=node|rust`** splits the non-workspace packages between those jobs; with no `--part` it does
   everything, as before. `tools/ci-logs.ts` reads nextest's failures as well as cargo's, so each job's
   `verify-all*.json` names the failing crates and G14 still unions every artifact.
4. **Advisories gate what can change them:** on a PR, `cargo deny check advisories` runs only when it touches a
   `Cargo.lock` or `deny.toml`; on every push to main and every nightly it always runs. Bans, licences and sources
   always run.
5. **One verdict:** pr.yml's `ci` job passes only when every suite job passed. Its name doesn't move with the
   matrix, so it is the check a ruleset can require. The run that adds a label reports `ci (label)`, so it can't turn
   a push's red `ci` green.
6. **Hygiene, everywhere in `.github/workflows`:** every action pinned to a commit SHA (version in a comment, kept
   current by Dependabot's monthly grouped PR); the Rust version comes from `rust-toolchain.toml` alone
   (`rustup toolchain install`); `permissions: contents: read` unless a job needs more; `Swatinem/rust-cache` saves
   on main only; debuginfo is `line-tables-only` in CI (backtraces keep file:line); `actionlint` checks every workflow.

## Consequences

- A PR's verdict is the longest job (`rust`, ~15 min cold on Linux), not the sum of the steps (42–54 min). Total
  runner time per PR falls too (the Rust build once instead of once per Node leg), though a PR uses more runners at
  once (lint, clippy, rust, node ×2, budgets).
- Tests run in parallel across binaries for the first time: a test that shares a fixed port, file or global with a
  test in another binary will fail. That is a real bug (it would fail on a busy machine too), fixed at its cause.
- A new advisory turns main and the nightly red, not every PR: fixing it is one PR that bumps the lock.
- Bumping the Rust toolchain is a one-line PR (`rust-toolchain.toml`).
- Rules out: a retry setting in nextest's config (D-0053), unpinned actions, and a workflow that writes the toolchain
  version again.
