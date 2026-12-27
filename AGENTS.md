# AGENTS.md

How to work on wisp v2. `README.md` says what wisp does, `ARCHITECTURE.md` maps the code, and
`docs/adr/` records why each decision was made. This file holds the rules a change has to follow. The
step-by-step how-tos are in `.claude/skills/` (any agent can read them, not only Claude). **`docs/v2-plan.md` is the
plan and where everything stands** (every item and v1 feature marked done or to do): read it first, **its §3 (the
owner's decisions) before any change**, and update it in the same commit when you finish an item.

## Before you change anything

- **Read `ARCHITECTURE.md`**, and the ADR for the area you are touching.
- **Ask the graph:** run `.agents/bin/monoflow graph impact <file>` before you change a contract (an `api/`
  package, `@wisp/protocol`, `@wisp/kernel`). It lists every package your change reaches.
- **A decision that changes the architecture** (a new package kind, a new dependency, a new kind of
  state, a new wire message, a rule in `tools/check` turned off) gets a new ADR in `docs/adr/`, in the
  same PR. Use the `record-decision` skill. An ADR is never edited after it merges; a later ADR supersedes it.

## Commands

From clone to a running, debuggable wisp (logs, debugger, one test per area, troubleshooting): `docs/dev.md`.

```sh
npm install                      # once: links the TypeScript workspaces (the Chrome extension, the docs site, tools)
npm run doctor                   # is this checkout ready? toolchain, deps, monoflow, builds, ports: one ok/warn/FAIL line each with its fix; exit 1 on FAIL; --json for agents
cargo build                      # the Rust workspace (target dir: see Git and CI)
npm run check                    # structure rules for both sides (layers, cycles, CSS, state, manifests, OpenAPI, sizes; rust-layers, -sans-io, -unsafe, -sizes, -manifests)
npm run typecheck                # tsc strict for every TS package, tests, dev and gallery included (tools/typecheck.ts: 4 programs in parallel)
cargo fmt --all                  # format the Rust workspace (rustfmt.toml); CI runs `cargo fmt --all --check`
cargo clippy --workspace --all-targets -- -D warnings
cargo deny check                 # licences, advisories, bans, sources (deny.toml)
cargo test -p <crate> --test <file> <name>  # the test you're writing: that's all a coder runs
.agents/bin/monoflow graph impact <file>   # before changing a contract
# full suites, e2e, monoflow verify and qa/*.mjs are the outer loop: PR CI and one batched pass (WISP_OUTER_LOOP=1)
npm run dev                      # dev mode: `wisp serve` from this checkout on :4800 (next free if busy) with home ~/.wisp-dev; prints the URL. Rust edits under crates/ or plugins/*/host rebuild + restart it (r+Enter by hand, --no-watch to skip); Ctrl-C stops all it started
npm run dev:desktop              # the same + the app (apps/native) on it (never 4477, never ~/.wisp); options: npm run dev -- --help
```

## Language and runtime (ADR-0013)

- **Rust for everything, the UI included.** The kernel, store, sync, HTTP edge, process supervision, the MCP
  server, the CLI, the grid, every plugin's backend (harness runners included) and **the app** (`apps/native`) are Rust.
  TypeScript is only for wisp for Chrome (`apps/chrome`), the docs site (`apps/docs`) and `tools/`.
- **One Rust toolchain:** `rust-toolchain.toml` pins the version (rustup installs it on the first cargo call) and
  every CI workflow installs it from that file (`rustup toolchain install`, ADR-0157), so rustfmt and clippy agree
  everywhere. Bump it on purpose, in its own PR: the file is the only place the version is written.
- Rust (plan §9.2): edition 2024; `unsafe` forbidden except `wisp-proc`'s reviewed sys module; clippy
  pedantic with the workspace's short allow list; no `unwrap`/`expect`/`panic` outside tests; one
  `thiserror` enum per crate, mapped to `WireError {code, message, retry}` at the edge; a `tracing` span per
  command; `core` crates are sans-IO (no tokio, fs, net or clock: inject them).
- TypeScript: `strict`, `exactOptionalPropertyTypes`, `noUncheckedIndexedAccess`, no `any`,
  erasable syntax only. Wire types come from Rust (`ts-rs`); never hand-edit a generated file.
- Distribution: `wisp-agents` on npm is a dependency-free launcher plus per-platform binary packages
  (`npm/`). A new Rust dependency is pinned in the root `Cargo.toml` and justified in an ADR.

## Plugins (ADR-0003)

- **Everything is a plugin.** The kernel knows no feature: there is no `if (harness === 'claude')`
  outside `plugins/claude`.
- **A plugin talks to others only through their `api` package**: commands (do something), events
  (something happened), interceptors (refuse or change something), extension points (provide an
  implementation), topics (watch data), services (a long-lived handle). It never imports another
  plugin's `host` or `ui`.
- **Built-ins get no private API.** Whatever a built-in plugin can do, a user's plugin can do through
  the same manifest and API. If a built-in needs more, add an extension point, and then everyone has it.
- **Every registration belongs to a scope.** Timers, subscriptions, child processes and watchers go
  through `ctx.scope`, so switching a plugin off frees everything it made.
- **Default deny.** A new command, route or MCP tool is unreachable until a capability set names it
  (`plugins/*/host/wisp-plugin.json` permissions, `packages/kernel/src/capabilities.ts`).
- **Interceptors read and decide; they never write.** Follow-up work goes in the verdict's `then`.

## Data (ADR-0004, ADR-0005)

- **One write path:** a command runs in one store transaction and every row it writes is recorded in
  `change`. Nothing writes files or rows behind the store's back.
- **Plugins own their tables**, under their own prefix, with their own forward-only migrations.
- Secrets stay in `~/.wisp/secrets.json` (0600), never in the database.
- Clients never poll. They subscribe to topics and resume from their cursor.

## UI

- **There is one UI: `apps/native`** (Rust on Rune, ADR-0226, ADR-0229, ADR-0266). The same code is the Mac, Windows and Linux
  app, the iPhone and Android apps and the browser's page. Screens are in `apps/native/src/ui/`, colours in
  `crates/wisp-view/src/themes.rs`, shared pieces (rows, menus, buttons) in `apps/native/src/ui/parts.rs`. The Solid
  web app (`apps/web`, `packages/ui`, `plugins/*/ui`) is gone: don't bring it back, and don't follow an older doc or ADR to it.
- **It's a client like the TUI** (`wisp tui`) and the CLI: rows come from the sync stream, writes are commands. A feature people see
  goes in each of the three where it belongs.
- **Every action answers at once** (`design/feedback.md`, ADR-0017): the result, the next page, or the pressed control
  waiting. A refusal puts it back and says why.
- **Nothing jumps, nothing wraps that shouldn't** (`design/layout.md`): control text and row titles stay on one line.
- **Look at it** before handing back: at desktop and phone widths, light and dark (the `change-the-app` skill).

## Performance is a feature (ADR-0011)

wisp aims to be the fastest dev tool there is. Speed is checked like correctness:

- **Budgets fail CI** (`tools/budgets.ts`, plan §8): the app's download (`apps/native/budgets.json`), server
  cold start → first response ≤ 150 ms, idle RSS ≤ 120 MB with 5k sessions, list query ≤ 5 ms on 5k
  sessions, append ≥ 20k events/s, write amplification ≤ 15× payload, p99 patch latency ≤ 150 ms (one
  heavy user: 5k sessions, 10 running, 4 clients), tap → frame ≤ 50 ms p95 and 0 long tasks while
  streaming on a 4×-throttled CPU. A miss blocks the merge, or needs a new ADR that changes the budget.
- **Measure, don't guess:** a change to a hot path (store writes, the sync outbox, harness parsing, the
  list, the transcript) comes with its bench run (`spikes/*/`) before and after, in the PR.
- **Nothing on the hot path blocks:** no sync I/O in request handlers or the runner (`*Sync` calls are
  refused by `tools/check` outside startup and tests), no full-list work per event, no JSON
  re-serialisation of whole sessions.
- **Lazy by default:** plugins activate on their first event, UI extensions load with `import()`, and only
  open or running sessions stay in memory.
- **The UI does the least work:** a frame is drawn only when something changed; `cargo run --release --example speed` in
  `apps/native` holds its budgets.

## Meet users where they work (ADR-0040)

- **Every feature works inside wisp and from where the user already is:** their harness (Claude Code, Codex, …)
  through wisp's MCP tools and skill, git (trailers, hooks), CI (the GitHub Action), chat channels, editors
  later. Never require a user to change their flow or their harness. Tracking works passively (adopt, hooks).
  Each feature's ADR lists the places it reaches; a command without MCP exposure fails `tools/check` unless it's
  marked `ui-only` with a reason.

## Porting from v1

- **Port the intent, not the bugs** (`docs/v2-port-intent.md`): write the feature's intent first, look for
  v1's bugs in that area (issues, flaky tests, FIXMEs, the plan §4.6.1 bug classes) before porting, fix them in
  v2 with a test that would fail on v1, and list each in `docs/v1-bugs-fixed.md`. Unsure whether it's a bug?
  Keep v1's behaviour and ask under *Questions* there.

## Tests

- **Coders code** (owner, 2026-11-09): write the code and its named tests, run only the test you are writing, keep
  it compiling with `cargo check`/clippy. Full suites, e2e and UI gates are the outer loop (PR CI, the final batched
  pass); `.agents/bin/no-suites.sh` refuses them in agent sessions.

- Tests sit next to the code (`<package>/test/*.test.ts`). They need no network and no real harness.
- Pure code (deciders, reducers, machines, parsers, the sync merge) gets property or model-based tests.
- Anything an agent, a peer or a released client reads (wisp blocks, MCP tools, protocol shapes) has
  goldens under `test/goldens/`. Changing one is a deliberate act in the PR.
- A test that fails only some of the time is flaky: fix it, never retry it.

## Git and CI

- Rust builds: with [mbx](https://github.com/jdx/mr-boxington) set up (`command -v cargo` is in `mbx/bin`), never set
  `CARGO_TARGET_DIR` or `--target-dir`: mbx shares the cache and the CPU limit between worktrees and cleans up after
  them. Without it, share one target dir (`CARGO_TARGET_DIR`) per machine. Either way, never run two full
  `cargo build --workspace` at once on a shared machine.
- `main` is protected. Work on a branch, open a PR. Commit by file name, never `git add -A`.
- PR CI (`.github/workflows/suite.yml`) on Linux, Node 22 and 24, as parallel jobs that each run a check once
  (ADR-0157): `lint` (check, fmt, cargo deny, actionlint), `clippy`, `rust` (the Cargo workspace's tests through
  cargo-nextest, never retried, then sdk/python) and `node` per Node version (typecheck, then `node
  tools/ci-verify.ts --part=node`: one vitest run, monoflow for the rest; ADR-0072); `native` when the app changes. The
  `ci` check is the verdict. macOS, Windows, the server `budgets`, the spikes and the phone, web and installer builds
  run on a release, not on a merge (ADR-0291); label a PR `ci:full` for the systems and budgets before the merge. monoflow
  reports the affected set; it does not skip anything until gate G14 passes (ADR-0001).
- User-facing changes get a `CHANGELOG.md` entry under *Unreleased*.
- Releasing is merging the version bump (`Cargo.toml` workspace version and `npm/wisp-agents/package.json`; see the `release` skill).

## wisp: the tasks behind this code

Before changing a file, read the tasks that shaped it: `wisp tasks --touching <path>` (or `wisp blame <file>:<line>`), or the files in `.wisp/tasks/`. They hold what was asked, the agent's report and its transcript.

## Decision ledger and learned rules

Two tools keep agents in line with what was already decided:

- `decisions/` is the decision ledger ([decision-ledger](https://github.com/WispAgents/decision-ledger)).
  Each `D-NNNN.yml` is one accepted decision with its reason and scope. Agents get the repo-wide
  ones at session start and the ones scoped to a file right before editing it; an edit that breaks a
  decision's check is refused. Don't edit the records: propose with
  `decisions add --propose "..." --reason "..." --scope <glob>`, or `decisions supersede D-NNNN ...`
  to change one; a person accepts with `decisions review`. The v1 rules were imported as D-0001 to
  D-0046 (scoped to v1's files); v2's owner decisions are D-0047 onward (D-0055 supersedes D-0043), with the full dated list
  in `docs/v2-plan.md` §3.
- `.corrections/` holds lint rules learned from the corrections people make to agent code
  ([ingrain](https://github.com/WispAgents/ingrain)). It starts empty: `ingrain mine` and
  `ingrain propose` add rules once corrections repeat, and they start in shadow mode.

Setup on your machine: `brew install wispagents/tap/decision-ledger wispagents/tap/ingrain`, then
`decisions init` and `ingrain init` (installs the git pre-commit hooks; the Claude Code hooks are
already in `.claude/settings.json` and do nothing if the tools aren't installed). CI runs both
checks on every PR (`.github/workflows/ledger.yml`).
