---
title: Wisp Agents vs Paseo: which one to pick (2026)
h1: Wisp Agents vs Paseo
description: Wisp Agents vs Paseo for running Claude Code, Codex and other agents from your desktop, phone and terminal. Phones, voice, privacy, automations and history compared.
lede: These two are close. Paseo is ahead on phones, voice and privacy defaults. Wisp Agents is ahead on keeping your setup and your agents' history in the repo.
rival: Paseo
---

We make Wisp Agents. Facts about Paseo come from [its README](https://github.com/getpaseo/paseo) and docs, checked on 24 December 2026.

## Side by side

| | Wisp Agents | Paseo |
|---|---|---|
| Works from | Desktop, phone, browser, terminal UI, command line | Desktop, phone, web, command line |
| Agents | Seven built in, and any ACP agent | Claude Code, Codex, Copilot, OpenCode, Pi and [many more](https://paseo.sh/docs/supported-providers) |
| Isolation | A git worktree per task | A git worktree per agent |
| Where agents run | Your computers, a hosted cloud, or your own Grid | Machines you run its daemon on |
| Phone | iPhone on TestFlight, Android through Play testing | Native iOS and Android apps |
| Voice | Dictation | Dictation and a voice mode |
| Telemetry | Anonymous usage counts, which you can turn off | None |
| Licence | MIT | Apache-2.0 |

## Where Paseo is better

- **The phone.** Paseo calls its mobile app the full app, native on iOS and Android.
- **Voice.** You can dictate tasks or talk a problem through hands-free.
- **Privacy by default.** No telemetry, and an optional end-to-end encrypted relay for remote access.
- **A workspace around the agent.** Editor, terminals, diffs and a browser in split panes. Each worktree also gets [its own dev server address](https://paseo.sh/alternatives/conductor).

## Where Wisp Agents is better

- **Your setup is reviewed like code.** Agents, crew, triggers and workflows are files in `.wisp/`, with `wisp plan` and `wisp apply`.
- **History by line.** `wisp blame file:line` shows the task behind a line. `wisp resume` picks it up again.
- **Long-lived crew.** A [crew member](/docs/concepts/crew/) keeps a role, a brief and a notebook between jobs, and wakes on a schedule or an event.
- **No server to run.** [Wisp Agents Cloud](/cloud.html) hosts your agents. It's free during the preview.
- **Team sign-in.** A [team hub](/docs/guides/declare/team-hubs/) supports SSO, SCIM and an audit log.

## Which one to pick

**Pick Paseo if** you mostly work from your phone, want voice, or want no telemetry at all.

**Pick Wisp Agents if** you want your agent setup in version control, a record of what wrote each line, or a hosted option.

## Common questions

### Is Paseo open source?

Yes, under Apache-2.0. Wisp Agents is MIT.

### Do both work on Windows and Linux?

Yes, both have desktop apps for macOS, Windows and Linux.

### How do I turn off telemetry in Wisp Agents?

Use Settings → **Anonymous usage stats**, or set `WISP_TELEMETRY=0` or `DO_NOT_TRACK=1`. It never includes prompts, code or file paths.
