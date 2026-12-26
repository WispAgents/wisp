# ADR-0252: A sandbox does the task first, everything else after

- Status: accepted
- Date: 2026-12-26
- Source: owner, 2026-12-26: "work on sandboxes, find improvements and fix them, make measurements that you can keep
  checking vs". Extends ADR-0047 (sandboxes), ADR-0127 (computer use), ADR-0128 (the browser server) and ADR-0202 (warm
  sandboxes).

## Context

`spikes/sandbox-bench` drives a real wisp against the real grid, three runs, 2026-12-26 (alpha.49 here, a box of 1.5
CPUs and 1.5 GB under gVisor), a repository of 200 small files, "Reply with the word ok." to haiku:

| make | wake | copy | start | task exists | first answer |
|---|---|---|---|---|---|
| 0.2 s | 25.4 s | 5.5 s | 2.5 s | 33.7 s | 69.4 s |

The model took 2.2 s of it. Where the rest went, each measured on the grid's host in the same image:

- **The box's wisp looked for its eight harnesses at start**, all at once: container start → `/api/health` took 7.5 to
  8.6 s, and 1.3 s with no agent CLI on its PATH. gVisor itself is not the cost: an empty container is ~0.5 s.
- **This wisp waited for that answer** (`runtime.agents`, up to 30 s) before it called the machine online.
- **The launch looked every 1.5 s** whether the machine was online.
- **Claude waited ~30 s for its `browser` MCP server.** `wisp-browser-mcp` started a whole screen (Xvfb, a window
  manager, Chromium, VNC) before it answered the handshake: 6.5 s alone, past the CLI's 30 s limit when it competes with
  the harness checks and `wisp-computer`, which started the same screen at the same time. Playwright's server alone
  answers in 0.8 s.

## Decision

1. **`Ctx::up()`** (wisp-kernel): what a plugin does at start that nobody waits for comes after every plugin started.
   The look for harnesses waits for it everywhere, and 20 s more in a sandbox (`WISP_SANDBOX=1`), whose first task needs
   the CPU. `runtime.agents` waits with it, as all who ask share one look; a Re-check doesn't wait.
2. **A machine is online when its wisp answers.** Its agents are asked after, over the same link, and land on the card
   when they come (60 s at most). Until then they are unknown (`None`), which every reader took already.
3. **The launch looks every 100 ms** at a machine that is connecting, and every 1.5 s at one that isn't getting anywhere.
4. **The screen starts at the first tool call that needs it.** `on-desktop.mjs` stands between the agent and an MCP
   server that needs the screen: the server answers the handshake and its tools with no screen, and at the first
   `tools/call` the relay runs `wisp-desktop`, starts the server again on that screen with the same handshake, and sends
   the call on. A screen that fails to start is that call's error, and the next call tries again. A task that never opens
   a browser never starts one, which also leaves it the memory.
5. **`wisp-desktop` takes a lock**, so two servers asking at once start one screen.

`spikes/sandbox-bench` keeps its runs in `results/` and compares with `--against`.

## Measured

`spikes/sandbox-bench`, medians, the same project and prompt. The second row has decisions 2 and 3 only: the grid's boxes
still ran the release before this one.

| | make | wake | copy | start | task exists | first answer |
|---|---|---|---|---|---|---|
| grid, before (3 runs) | 0.2 s | 25.4 s | 5.5 s | 2.5 s | 33.7 s | 69.4 s |
| grid, 2 and 3 (3 runs) | 0.1 s | 13.3 s | 5.2 s | 2.2 s | 21.7 s | 59.7 s |
| AWS Fargate (1 run, `opencode`) | 90.6 s | 0.2 s | 0.6 s | 0.5 s | 91.9 s | 108.3 s |

On the grid's host, in a new container of the same image: both screen servers side by side, through the relay, answer
their tools after 0.4 s and 1.7 s, and the first call to one is answered 6 to 8 s after that.

## Consequences

- The first browser or computer call of a task waits for the screen (4 to 7 s on the grid) where the first turn did.
- A sandbox's agents show on its card ~20 s after it is online.
- 1 and 4 run in the box, so they show once the grid runs a release with them; 2 and 3 show at once.

## Considered

- **Docker Sandboxes on the grid** instead of gVisor: a microVM per sandbox, but it needs KVM and the grid's host has no
  `/dev/kvm`, and here it took 8.5 to 9.5 s to a first command. It stays a local destination (`wisp.sandbox-sbx`).
- **A longer handshake limit, or no browser server in a sandbox:** the first hides the wait, the second takes a feature.
- **gVisor checkpoint and restore:** a booted wisp came back in 0.8 to 1.1 s on the grid's host, against 7.6 s for a fresh
  start. Worth it once the box's own start is what's left; each restored box needs its own identity, claim and home.
