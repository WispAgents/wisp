# wisp v2 architecture

This page is the map. The reasons are in `docs/adr/` (one decision per file). The plan they came from is
the *wisp v2 rewrite plan* (draft 9); `docs/v2-plan-coverage.md` maps every section of it to code. When code
and this page disagree, fix whichever one is wrong in the same PR.

## The direction (ADR-0028)

**Code first.** Anything a user can do or set up in wisp is a resource or a task operation, available as code:
a formula (`wisp.yml`), the SDK (TypeScript, Python) or the CLI. The GUI, the TUI and the CLI are frontend
plugins over that (ADR-0024). Users orchestrate with workflows (DAGs of task specs) in their own code, and run one task
through a factory (stations spec → build → checks → review → ship, looped back to build with a limit; ADR-0114).

## One sentence

**Rust for everything but the UI** (ADR-0013). One Rust binary, `wisp`, holds a small **kernel** that
hosts **plugins**: every feature's backend is a plugin crate. A **store** (SQLite) records every write in a
**change feed**. The **sync** layer turns that feed into topics, which every client and every peer
subscribes to by cursor. The app is one Rust program drawn on the graphics card (`apps/native`, on Rune): the same on
the desktop (ADR-0226), on both phones and in a browser that has WebGPU (ADR-0229). A browser without it gets a
short page that says what it needs (`apps/native/web/index.html`, ADR-0259). There is no other UI.

```
 apps/native (Rune)      ── the desktop app, the iPhone and Android apps, and the browser's page (WebAssembly)
 mobile/{ios,android}    ── the phone's own side of it: SSH, keys, notes, camera; one JSON line each way (ADR-0229)
 wisp tui, wisp <verb>   ── the terminal's
        │
        ▼  SSE /api/events?topics&cursor  +  POST /api/cmd (Idempotency-Key)
 ┌──────────────────────────── wisp (Rust, one binary) ───────────────────────────────┐
 │ wisp-api (axum edge: auth → capability set, routes, SSE, static, previews)        │
 │ wisp-kernel: manifests · scopes · commands · events · interceptors · points ·     │
 │              services · capability sets · plugin groups · exec tier (JSON-RPC)    │
 │ wisp-store (rusqlite: WAL, STRICT, change feed, blobs, FTS5, v1 import)           │
 │ wisp-sync (sans-IO outbox, cursors, coalescing)   wisp-proc (PTY, process trees)   │
 │ plugins/*/host: runtime · harnesses (claude, codex, …) · git · worktrees · ship ·  │
 │   terminal · machines · grid-client · crew · goal · later · budget · router ·      │
 │   automations · channels (+telegram, slack, …) · mcp · connectors · stuff · …      │
 └───────────────────────────────────────────────────────────────────────────────────┘
 apps/grid (Rust): the hub (ADR-0041): shared things (pages, gallery, teams, grid:// modules) and remote machines
 (cloud boxes, tunnels to your computers, sandboxes), all peers; edge, hostd, boxd; one wisp per box (BoxPlugins).
 Sign-in: GitHub, Google, OIDC, and teams' own OIDC or SAML (saml/) with SCIM; offboarding, the audit log (ADR-0152–0154).
```

## Frontends are plugins (ADR-0024)

The GUI (`wisp.web`), the TUI (`wisp.tui`, `wisp tui`) and the CLI (`wisp.cli`)
are three plugins over the same command catalogue, topics and sync protocol. Each feature plugin contributes
to each through points (`web.extension`, `tui.view`, `tui.input`, `term.block`, `cli.verb`). None of them
reads the store; all of them can attach to any peer.

## Layout

```
Cargo.toml              the Rust workspace (flat: crates/* and plugins/*/{api,core,host})
crates/
  wisp-kernel/          plugin host: manifests, resolution, groups, scopes, commands, events,
                        interceptors, points, services, capability sets, exec tier
  wisp-store/           rusqlite: migrations per owner, entities → change feed, mutations, blobs (BLAKE3,
                        zstd), FTS5, retention, the v1 importer framework
  wisp-view/            what a Rust client reads: the task list, its sections, a transcript (wisp tui and apps/native)
  wisp-sync/            sans-IO sync server: hello/welcome, subs, outbox, coalescing, backpressure, window
  wisp-api/             axum edge: auth, Host/Origin rules, routes from the kernel.http point, SSE, /api/cmd,
                        static bundle, /_pack, previews, OpenAPI
  wisp-proc/            spawning, PTYs, process groups and Job Objects (the one reviewed unsafe module)
  wisp-testkit/         fake clock, fake harness, fake gh, plugin harness, goldens, simulation
  wisp/                 the binary: serve, mcp, plugin, import, grid …; plugin groups (the only place
                        features are named)
plugins/<name>/
  api/                  crate wisp-<name>-api: commands, events, hooks, points, services, row types
                        (other plugins depend on this only)
  core/                 crate wisp-<name>-core: pure logic, sans-IO parsers, deciders (no tokio, no fs)
  host/                 crate wisp-<name>: adapters and wiring; wisp-plugin.json lives here
  tui/                  crate wisp-<name>-tui: views, inputs and block renderers for the TUI and the CLI
                        (optional; the generated verbs and generic renderers cover a plugin without one)
packages/protocol/      the wire types in TypeScript (generated from Rust by ts-rs, diffed in CI)
apps/
  grid/                 wisp Grid in Rust
  native/               the native app for the desktop, iPhone, Android and the browser (Rune, ADR-0226, ADR-0229): its own
                        cargo workspace, a sync client of any wisp; phone/ is its door for the two phone shells, web/ the browser's page
  chrome/               wisp for Chrome, the extension (ADR-0191)
  docs/                 the docs site
mobile/                 the phones' shells around it (ADR-0229): android/ (Java, sshj), ios/ (Swift, swift-nio-ssh)
desktop/                how the desktop app is packed and signed
npm/                    the wisp-agents launcher and its binaries (versions of wisp-agents, ADR-0094)
tools/                  check (structure rules), test runner, budgets, codegen, setup-monoflow
docs/  design/  qa/  spikes/
```

## The rules that keep it this shape

Checked by `npm run check` (`tools/check`: the TypeScript rules and the Rust ones, `rust-*`, read from each
`Cargo.toml` and the `.rs` sources), clippy, and `cargo deny check` (`deny.toml`, ADR-0015):

1. **Layers.** Rust: `wisp-kernel` ← `wisp-store`, `wisp-sync`, `wisp-proc` ← `plugins/*/api` ←
   `plugins/*/core` ← `plugins/*/host` ← `wisp-api`, `wisp`. A plugin's host depends on other plugins'
   `api` crates only. `core` crates use no tokio, no `std::fs`, no `std::net`, no clock.
2. **No cycles** between crates, packages or files.
3. **One write path** on the server (ADR-0004).
4. **Default deny:** every command, route and MCP tool is named by a capability set (ADR-0008).
5. **Contracts are versioned:** protocol shapes diffed against released snapshots; points and services carry
   majors; manifests validate.
6. **Performance budgets fail CI** (ADR-0011).
7. Files over 400 lines and functions over 60 lines warn.
8. **Documented commands work** (`commands`): every package.json script and every command in AGENTS.md,
   README.md, this file, docs/dev.md and the skills names a file, script, workspace, crate or `wisp` word that
   exists; a line opts out with `<!-- cmd-check: skip <why> -->`.
9. **Paths work on Windows** (`file-urls`): a path comes from `fileURLToPath(new URL(…, import.meta.url))`
    and a file: URL from `pathToFileURL(p).href`, never a URL's `.pathname` or a glued `"file://"` (also in `qa/`).
10. **One ADR per number** (`adr-numbers`): two files in `docs/adr/` never share a number, a file's heading names
    its filename's number, and an index row links the file of its own number. A branch that took a number main
    took since renumbers its ADR and every `ADR-00NN` it cites.

## How a feature is built

1. Pick its owner plugin, or make one (the `add-plugin` skill).
2. Write the contract in `api/` first: commands, events, hooks, points, services, row types (`ts-rs`
   exports the ones the UI reads).
3. Pure logic in `core/` with property tests; wiring in `host/` against the kernel and other plugins' `api`.
4. What people see goes in `apps/native` (the `change-the-app` skill), and in the TUI and the CLI where it belongs there.
5. Tests next to the code; goldens for anything an agent, a peer or a released client reads.
6. `cargo check` and clippy on the touched crates before handing back; the outer loop (full suite, e2e, gates) is PR CI.
