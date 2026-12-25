---
title: Wisp Agents vs Orca: which one to pick (2026)
h1: Wisp Agents vs Orca
description: Wisp Agents and Orca both run Claude Code, Codex and other agents in parallel worktrees. How they differ on workspace, bots, cloud, phones and history, and who should pick which.
lede: Pick Orca if you want one window with terminals, a browser and an editor around your agents. Pick Wisp Agents if you want your agents declared in your repo and every line they write traceable to its task.
rival: Orca
---

We make Wisp Agents. Facts about Orca come from [its README](https://github.com/stablyai/orca) and docs, checked on 24 December 2026.

## Side by side

| | Wisp Agents | Orca |
|---|---|---|
| Main idea | Declare, run and track agents as code | A workspace for coding with a fleet of agents |
| Agents | Claude Code, Codex, Cursor, opencode, Copilot, Grok, Antigravity, and any ACP agent | Over 30 listed, and any agent that runs in a terminal |
| Isolation | A git worktree per task | A git worktree per workspace |
| Where agents run | Your computers, SSH, a hosted cloud, or your own Grid | Your computer, [SSH, a remote Orca server or a cloud VM per worktree](https://orca.dev/docs/ways-to-run) |
| Long-lived agents | Crew: a role, a brief, a notebook, check-ins and triggers | [Bots](https://orca.dev/docs/bots), with memory in Markdown files, schedules and triggers |
| Setup as files | The whole setup in `.wisp/`, with plan and apply | `orca.yaml` for the project |
| Phone | iPhone on TestFlight, Android through Play testing | App Store and Google Play |
| Licence | MIT | MIT |

## Where Orca is better

- **Working by hand next to agents.** Terminals, an editor, diffs and a browser sit in split panes.
- **UI work.** [Design Mode](https://orca.dev/docs/browser/design-mode) copies a clicked element's HTML, styles and selector for your agent. It can also run an iOS Simulator or Android emulator beside the agent. Wisp Agents has a Chrome extension for picking an element, but no emulator.
- **Phone apps you can just install.** Ours still go through TestFlight and Play testing.
- **Reach.** Orca supports more agents by name and has a far larger community.

## Where Wisp Agents is better

- **Your setup goes through review.** Agents, crew, rules, triggers and workflows live in `.wisp/`. `wisp plan` shows what would change, so a teammate can review it in a pull request.
- **You can ask why a line exists.** `wisp blame file:line` names the task that wrote it and what it was asked. `wisp resume` picks that task up on today's code.
- **Goals with judges.** Set a goal and other agents check whether it's met. See [goals and judges](/docs/guides/run/goals/).
- **A hosted option.** [Wisp Agents Cloud](/cloud.html) runs your agents on a server with nothing to install. It's free during the preview.

## Which one to pick

**Pick Orca if** you like being in the room while agents work, do a lot of UI work, or use an agent we don't support.

**Pick Wisp Agents if** you hand work off and review it later, share an agent setup with a team, or need to know where code came from.

## Common questions

### Are both free?

Both are open source under MIT and run on your own agent plans.

### Can I use both on one repo?

Yes. Both use git worktrees, so they stay out of each other's way unless two agents edit the same folder.

### Which is more mature?

Orca, by adoption. Wisp Agents is in alpha.
