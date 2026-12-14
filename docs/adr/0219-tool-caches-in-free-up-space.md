# ADR-0219: Tool caches in Free up space

- Status: accepted, option B (owner, 2026-12-13: "Build option B for the Caches group")
- Date: 2026-12-13
- Source: owner, 2026-12-13: "in disk space do we look at the cache folders for clean ups?" then "propose a Caches
  group". Follows ADR-0144 (build output in wisp's worktrees) and the harness disk port (`machine.harnessDisk@1`).

## Context

Free up space (This computer → Space) takes three things today: whole worktree folders (merged, done, crew, leftover),
build output inside wisp's worktrees (`target`, `node_modules`, `.next`, `.turbo`, ADR-0144), and the harnesses' crash
dumps and stale cwd files. It never looks at the caches the user's tools keep outside those folders, and on an agent
machine those are the biggest thing that can go without losing work. Measured on the owner's computer the same day:

| Cache | Where | Size |
| --- | --- | --- |
| Cargo build output (one shared `CARGO_TARGET_DIR` for every checkout, as AGENTS.md asks) | `~/.cargo-target-wisp` | 59 GB |
| pnpm content store | `~/Library/pnpm` | 21 GB |
| Gradle | `~/.gradle/caches` | 5.3 GB |
| Cargo registry and git | `~/.cargo/registry`, `~/.cargo/git` | 1.9 GB |
| Playwright and Puppeteer browsers | `~/Library/Caches/ms-playwright`, `~/.cache/puppeteer` | 1.9 GB |
| Go modules and build cache | `~/go/pkg/mod`, `~/Library/Caches/go-build` | 1.0 GB |
| Xcode DerivedData | `~/Library/Developer/Xcode/DerivedData` | 647 MB |
| pip, npm | `~/Library/Caches/pip`, `~/.npm/_cacache` | 610 MB |

About 92 GB, against 100 GB free on a 926 GB disk. ADR-0144's walk never reaches any of it: the shared target dir sits
outside every worktree, and package stores are per user, not per folder. `~/Library/Caches` as a whole (16 GB here)
belongs to every app on the computer. Only the known tool caches above are in scope, not that folder.

## What all three options share

- **A new plugin, `wisp.caches`**, contributing a reclaim group of kind `cache` the same way wisp.accounts contributes
  `harness` (an extension point next to `machine.harnessDisk@1`, `machine.reclaim@1`, so the Space tab shows any
  plugin's group and a user's plugin can add a cache of its own). Each cache is a declared entry: id, label, the folders
  per OS (env overrides: `CARGO_TARGET_DIR`, `PNPM_HOME`, `GRADLE_USER_HOME`, `GOCACHE`, `npm_config_cache`, XDG), and
  how it goes: the tool's own command when it has a safe one (`pnpm store prune`, `go clean -cache`,
  `npm cache clean --force`), else the folder's contents.
- **Off by default** (D-0023): Settings → This computer → *Show tool caches in Free up space*. When it's off, nothing
  is measured.
- **Measured like the harness disk:** one `nice -n 19 du -sk` over the folders that are there, at most every 6 h, a
  walk on Windows. Contents are never read.
- **Never under a running build:** a cache whose tool is running (one process listing per measure and per Free:
  `cargo`, `rustc`, `pnpm`, `gradle`, `go`, or a mark in a command line such as a Gradle daemon or a Playwright
  browser) can't be ticked and is skipped, and the row says why. Locks aren't read: a lock file is there whether or not
  it's held, and finding out means opening it. A target dir must carry `CACHEDIR.TAG`, as in ADR-0144.
- **Reaches the user's harness** (ADR-0040): `wisp caches clean --ids …` from the CLI, and `caches.clean` as an MCP
  tool for the user's own tokens. An agent's token gets no `caches:clean` (default deny), like
  `machine.harness.clean`: freeing caches slows every build on the computer, so the user decides.

## The options

**A. A Caches section with a Remove per row** (`design/mockups/caches-a-remove-rows.png`). The same shape as Harness
data: one row per cache with its path, why it's safe and its size, Remove on each, and Remove all. The quickest to
understand and the closest to v1's Space tab. Removing the 59 GB target dir costs the next build a full rebuild,
and one click is all it takes.

**B. Pick, then free** (`design/mockups/caches-b-pick-and-free.png`). The same rows with a checkbox each and one *Free
82 GB* button, with the cost written beside it ("next build after this is slower: cargo rebuilds ~3 min"). Slower for
a single item, but nobody wipes a big cache with a stray click, and the total updates as boxes are ticked.

**C. Automatic on low disk** (`design/mockups/caches-c-auto-on-low-disk.png`). One switch: *Clear tool caches when the
disk is low* (under 10% free). Oldest and idlest first, using the same order and guards as ADR-0144's trim, with a log
of what went and why. Nothing to click on a normal day. It acts without asking, so the log, and a line in the task
of the run that was short on space, are what keep it honest.

## Decision

**B** (the owner's pick, as recommended), **with C's switch added later.** A big cache's cost is a slow next build, so a deliberate pick with that cost shown
beside it fits better than a one-click Remove per row. The trim in C is the same engine with no UI, so it can come in
a second PR on B's code once the guards have run on real machines.

## Consequences

- One new plugin (`plugins/caches/{api,core,host}`, no UI of its own), one extension point (`machine.reclaim@1`, its
  pick group `PickGroup`/`PickItem` and the `Freed` answer in `wisp-machine-api`), drawn by machine's `Pick.tsx` for
  any plugin. No new dependency.
- The new types' ts-rs bindings and the docs' settings schema (`caches.enabled`) are regenerated. No capability set
  changes: `caches:clean` is the user's (`user:full`) only.
- Tests: each cache's folders per OS and env, the shared target dir from the env or cargo's config, a cache whose tool
  runs is busy, the home folder and anything near the root never go, emptying keeps the folder, its tag and whatever a
  link points at, and the group's shape off and on (`plugins/caches/{core,host}`).
