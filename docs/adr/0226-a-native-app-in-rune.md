# ADR-0226: wisp's native app is written in Rune, one app for the desktop, iPhone and Android

- Status: accepted (owner, 2026-12-21: "ok build it, for desktop use Rune"; then "rune does mobile already so let's use
  that"; and "make sure performance is a high priority, I want this to be the fastest app for talking to agents")
- Date: 2026-12-22
- Source: the approved mock, `design/mockups/app-calm/` (its pages: Home, a task, the crew, For later, Settled, the side
  panel, design mode; desktop and phone)
- Supersedes, **for this app only**, ADR-0016 (v2 looks like v1) and ADR-0065 (the phone apps are Capacitor shells). The
  browser UI, the Tauri desktop app and today's phone apps stay as they are until this one covers what they do.

## Context

Today's apps are one web page in three webviews. A webview starts in hundreds of ms, holds a browser's memory, and puts a
layout engine between a token and the glass. [Rune](https://github.com/anomalyco/rune) is a Rust UI framework that draws
on the GPU itself (Metal, Vulkan, D3D12) on macOS, Windows, Linux, iOS and Android, with text, IME, accessibility,
scrolling and markdown of its own. It is MIT, and pre-release: it breaks its API and takes issues, not pull requests.

wisp's client side is already in Rust for the terminal UI: the sync machine (`wisp-sync`), the list's sections and
order, and a turn's feed (`plugins/runtime/api`).

## Decision

1. **One app, `apps/native`**, for the desktop, iPhone and Android. It's a sync client like any other: `/api/events` for
   topics, `/api/cmd` for commands. It has no private API.
2. **Its own cargo workspace and lockfile**, as `desktop/src-tauri` is. The server's build never compiles Rune.
3. **Rune is pinned to one commit** for every Rune crate, and bumped on purpose in its own PR.
4. **`crates/wisp-view`** holds what the terminal UI and this app both read: the tasks, their sections and order, and a
   task's transcript. It draws nothing. `wisp tui` re-exports it, so nothing there changed.
   Like the binary, it may read plugins, through their api crates only (`tools/check`, `rust-layers`).
5. **`ureq`** (rustls, json) is the app's HTTP: blocking calls on the app's own threads, so it carries no async runtime.
   What else it carries, each pinned in `apps/native/Cargo.toml`: `rune-kit` (markdown, syntax, the code editor) and
   `rune-notify` (notifications), from the same Rune commit; `wry` for the Preview's page and My Stuff's apps, which are
   web pages (not on Linux, where it needs GTK: they open in the browser there); `vt100` for the Shell tab's screen;
   `cpal` for the microphone (on Linux the system's own recorder); `getrandom` for a share's key. From wisp it reads the
   api crates of the plugins it shows, their pure cores (`wisp-git-core`, `wisp-devices-core`) and `wisp-envmask`.
6. **The words are the mock's**: Settle, For later, Bring back. A task you put away leaves Home and the sidebar at once,
   and comes back with a message if the wisp refuses.
7. **It ships beside today's apps**, built from source only, until it covers them. No release carries it yet.

8. **The app starts a wisp when none answers**: the one beside it, else the one you installed. It remembers that this
   wisp is its own (`serves` in `window.json`), brings it back when it stops (three times in ten minutes at most), and
   on quit ends it only when no task works, asks or is scheduled and no crew member has a schedule. A wisp it didn't
   start is never stopped.
9. **A task goes on, on another computer, as a new task there**: that computer's own checkout of the same repository,
   your message, and what was said so far. `machines.carry` isn't used, since a carried folder has no remote to open a
   pull request on. Only pushed work comes along, and the agent there is told so. Files you add are sent over first.
10. **The macOS bundle holds the wisp it runs** and its web pages (`Resources/app`), as today's desktop app does
    (`bundle.sh`), so nothing else has to be installed.

## What it asked of the server

Small and additive, so a released client is untouched: what a second run may change (`AgentStatus.variants`), why
`runtime.moveStuck` left a task and how to say yes to it (`MoveSkipped.held`, `MoveStuckArgs.confirm_limit`), the words
a search matched (`runtime.search`'s snippet), and a workflow's rerun titled by the step it starts from.

## Speed

Speed is the reason for the app, so it's checked. `cargo run --release --example speed` drives the real state and the
real screens with 5,000 tasks (12 working) and an open task of 200 turns and 4,000 steps, and exits 1 when a number's
p95 is over its budget. It measures everything up to the GPU: the news folded in, the view, layout and paint lists.

| What | p95 on 2026-12-22 (Apple silicon laptop, other work running) | Budget |
| --- | --- | --- |
| First frame, nothing loaded | 22 ms | 40 ms |
| The list arrives, 5,000 tasks, to a frame | 17 ms | 40 ms |
| A working task says something, on Home | 0.9 ms | 4 ms |
| Opening a task of 200 turns and 4,000 steps | 6.4 ms (46 before turns were read as they show) | 30 ms |
| A step arrives in the open task | 2.4 ms | 8 ms |
| A key typed, to its frame | 1.6 to 2.5 ms over five runs | 4 ms |
| Switching tasks, to its frame | 4.5 ms | 8 ms |

A 120 Hz screen gives a frame 8.3 ms, so nothing that happens again and again may take longer than that. The budgets
aren't in CI yet: Rune's optimised build takes minutes and shared runners have noisy clocks. That comes with the first
release that carries the app.

What keeps it there:

- **A change costs what changed.** A step reads its own turn again, not the transcript. The list is sorted again only
  when a task's section, order or project changed, not on every word a working task says.
- **Only what's on screen is built.** Task lists and turns are virtual rows; a turn's steps are read when it first shows.
- **Going back is instant.** The last 8 tasks you left stay in memory; one shows at once and its news follows.
- **A frame is laid out once.** Asking where something is on screen (the code editor's caret) costs a second pass, so it's
  asked only when something will be drawn there. Asked on every frame, it took a typed key from 1.5 ms to 2.6.
- **An idle app does nothing.** It draws when the wisp says something or you do. The working ring turns at 24 frames a
  second, not at the display's rate.

## Edge cases

- **A window's older turns** come without their answers and steps. The app reads `session:<id>/all` once, right after the
  first look, and lets go of it: the window's own news keeps them current, and a resync never empties them.
- **A refused command** puts the task back where it was and says why; a message that didn't send returns to the box.
- **No wisp, or it went away**: the app says so and keeps trying; what was on screen stays.

## Not decided here

- Whether the browser UI moves to Rune too. It stays on Solid.
- Plugins' own UI (`plugins/*/ui`, TypeScript) can't run in this app. How a plugin adds to it needs its own ADR.

## Reaches

The desktop, iPhone and Android. Everything it does is a command the CLI, the MCP tools and the browser already have.
