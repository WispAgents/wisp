# ADR-0197: A sandbox seeds from its origin and carries only what it lacks

- Status: proposed
- Date: 2026-12-09
- Source: owner, 2026-12-09: "opening a task in a sandbox, how can we make it faster, especially the moving your
  code/file part". Supersedes ADR-0047 §3's `--all` bundle and ADR-0060's whole-project carry as the first try.

## Context

A sandbox started by packing the whole project: `git bundle create --all` plus a patch of uncommitted work, sent as
raw bytes (`machines.send`, ADR-0060) and unpacked by `sandbox.seed`. Measured on this repository (5,721 refs):

| step | before | this ADR |
|---|---|---|
| bundle built | 51.5 s, 258 MB (`--all`), over the 256 MB carry limit, so refused | 0.03 s, 4.8 KB (commits origin lacks) |
| HEAD-only bundle (the fallback) | 37 s, 205 MB | same, only when the thin seed fails |
| clone in the sandbox | unbundle 205+ MB | GitHub `--filter=blob:none` 1.35 s, checkout 7.6 s |
| packing | after the sandbox is up | while the sandbox boots |

This repository could not reach a sandbox at all; every project paid for history the agent never reads.

## Decision

1. **Thin first.** When the project has an `origin` the sandbox can reach over https (`sandbox-core::clone_url`:
   https/http/file as given, `git@host:o/r` and `ssh://` turned into https, anything else: none), the pack is a bundle
   of `HEAD` and the branch `--not --remotes=origin` (`machines-core::thin_pack_commands`), usually a few KB; nothing
   local means an empty file. `SendArgs.thin` asks for it, `Sent.thin` says it was made.
2. **Seed from the origin.** `sandbox.seed` with `thin` and the local `head` runs `git clone --filter=blob:none
   --no-checkout <origin>`, fetches the bundle's `HEAD` when there is one, `checkout -B <branch> <head>` (or detached),
   applies the patch as before, and puts `origin` back to the project's own URL when it was rewritten.
3. **Fall back whole.** A thin seed that fails (private repo, no network, an unknown head) removes its folder, and the
   sandbox is sent the whole `HEAD` and branch (never `--all` again) under a new key and seeded the old way. The
   project is remembered as going whole for this server's life, so the next sandbox doesn't try thin first.
4. **Pack while it boots.** `place` and `launch_with` run `prepare` (`machines.send {prepare: true}`: pack and keep
   it, 10 min, keyed by project and key) beside `grid_new`/`wait_up`; the send after it takes the kept pack.

## Consequences

- A private origin the sandbox can't read costs one failed clone (seconds) before the whole send; a later ADR can
  give the sandbox a read token.
- Mixed versions: an older server never sets `thin`/`prepare` (both `serde(default)`), and an older sandbox ignores
  `thin` and seeds the old way from a bundle that then may lack history; the thin seed checks out `head`, so a missing
  object fails and the fallback runs.
- Reaches: the GUI's sandbox start, `/sandbox`, delegates, crew jobs and judges (all go through `sandbox.make`), and
  the `machines_send` MCP tool (new optional fields).
- Tests: `machines-core`/`sandbox-core` unit tests; `serve_sandbox`
  `a_project_with_an_origin_goes_thin_and_lands_whole`, `a_project_whose_origin_the_sandbox_cant_reach_goes_whole`.
