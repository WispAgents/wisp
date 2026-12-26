---
title: Wisp Agents vs Paseo: which one to pick (2026)
h1: Wisp Agents vs Paseo
description: Wisp Agents vs Paseo for running Claude Code, Codex and other agents from your desktop, phone and terminal. Phones, voice, privacy, automations and history compared.
lede: These two are close. Paseo is ahead on phones and privacy defaults. Wisp Agents is ahead on keeping your setup and your agents' history in the repo.
rival: Paseo
---

We make Wisp Agents. Facts about Paseo come from [its README](https://github.com/getpaseo/paseo) and docs, checked on 26 December 2026.

## Side by side

| | Wisp Agents | Paseo |
|---|---|---|
| Works from | Desktop, phone, browser, terminal UI, command line | Desktop, phone, web, command line |
| Agents | Seven built in, and any ACP agent | Claude Code, Codex, Copilot, OpenCode, Pi and [many more](https://paseo.sh/docs/supported-providers) |
| Isolation | A git worktree per task | A git worktree per agent |
| Where agents run | Your computers, a hosted cloud, or your own Grid | Machines you run its daemon on |
| Work that starts itself | [Schedules and triggers](/docs/guides/run/schedules-and-triggers/) | Schedules, and events through [Paseo Hub](https://paseo.sh/docs/hub), hosted or your own |
| Phone | iPhone on TestFlight, Android through Play testing | Native iOS and Android apps |
| Voice | Dictation, and live calls with an agent or a crew member | Dictation and a voice mode |
| Telemetry | Anonymous usage counts, which you can turn off | None |
| Licence | MIT | Apache-2.0 |

## Where Paseo is better

- **The phone.** Its native apps are in the App Store and Google Play. Ours still go through TestFlight and Play testing.
- **Privacy by default.** No telemetry, and an optional end-to-end encrypted relay for remote access.
- **A workspace around the agent.** Editor, terminals, diffs and a browser in split panes. Each worktree can run [its own dev servers](https://paseo.sh/docs/worktrees), each on its own port.

## Where Wisp Agents is better

- **Your setup is reviewed like code.** Agents, crew, triggers and workflows are files in `.wisp/`, with `wisp plan` and `wisp apply`.
- **History by line.** `wisp blame file:line` shows the task behind a line. `wisp resume` picks it up again.
- **Long-lived crew.** A [crew member](/docs/concepts/crew/) keeps a role, a brief and a notebook between jobs. You can call them and talk.
- **No server to run.** [Wisp Agents Cloud](/cloud.html) hosts your agents. It's free during the preview.
- **Team sign-in.** A [team hub](/docs/guides/declare/team-hubs/) supports SSO, SCIM and an audit log.

## Which one to pick

**Pick Paseo if** you mostly work from your phone, want split panes, or want no telemetry at all.

**Pick Wisp Agents if** you want your agent setup in version control, a record of what wrote each line, or a hosted option.

## Common questions

### Is Paseo open source?

Yes, under Apache-2.0. Wisp Agents is MIT.

### Do both work on Windows and Linux?

Yes, both have desktop apps for macOS, Windows and Linux.

### How do I turn off telemetry in Wisp Agents?

Use Settings → **Anonymous usage stats**, or set `WISP_TELEMETRY=0` or `DO_NOT_TRACK=1`. It never includes prompts, code or file paths.
