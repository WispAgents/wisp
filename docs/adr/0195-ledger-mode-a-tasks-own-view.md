# ADR-0195: Ledger mode, and a task's own view kept on the task

- Status: proposed
- Date: 2026-12-09
- Source: owner, 2026-12-09: "change “Chat mode” to “Ledger mode” which is the inverse so it will be off by default
  (which mean chat mode is on by default); ledger mode is the card mode; also change “Zen mode” in the task action to
  switch from chat to ledger and it’s shortcut for that task".

## Context

Settings → Chat had a **Chat mode** switch (`settings.transcript`, on unless `off`, on by default since alpha.6); off
showed tasks as the ledger's cards, each turn ending with a report. A task's **⋯ → Zen mode** (⌃.) showed that one task
as a chat with messages and answers only, kept per browser (`shell.zen` store). The owner wants the switch named for the
mode it turns on, and the per-task action to move one task between the two modes.

The runtime decides from the same setting whether a turn ends with a report (`run.rs` `answer_style`, `finish.rs`), so a
per-task view kept only in a browser would show a ledger with no reports in it.

## Decision

1. **Settings → Chat → Ledger mode** is the switch, off by default. It is `settings.transcript` read inverted: Ledger
   on writes `off`. The key and its values stay, so everyone's current choice carries over and no migration runs.
2. **A task's own view is `ext["wisp.view"]`**: `ledger` or `chat`; unset follows Settings. The shell writes it with
   `runtime.setExt` (a `user:full` caller may write any slot), optimistically patching the row's `body.ext`. Switching
   to what Settings already says clears it, so the task follows later Settings changes.
3. **The runtime reads it** (`Runtime::chat_mode`): the task's view first, then Settings; never chat for a crew job or a
   subagent. So the agent ends a Ledger task's turns with a report and a Chat task's without, on every device.
4. **⋯ → Ledger mode** (checked when the task shows the ledger) and **⌃.** (`shell.task.view`) replace Zen mode. The
   browser-only `shell.zen` store is dropped; Settings → Chat → Tool calls in chat → Zen (messages and answers only)
   stays for anyone who wants that look everywhere.

## Places it reaches (ADR-0040)

The desktop and web app, the phone apps (the shared shell: ⋯/⋮ menu), and agents through `runtime.setExt` /
`wisp_session` (the task's ext). The TUI has no chat view.

## Consequences

- A task switched before this change in Zen mode loses it (the store was per browser); it shows as Settings says.
- Someone who rebound ⌃. for Zen mode gets the default key back (the shortcut's id changed).
