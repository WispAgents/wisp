---
title: Wisp Agents vs Paradev (formerly Superset), compared
h1: Wisp Agents vs Paradev
description: Wisp Agents vs Paradev, the app formerly called Superset. Platforms, price, cloud workspaces, automations and history compared, and when to pick Wisp Agents.
lede: Wisp Agents also runs on Windows, and doesn't put automations or its phone apps behind a plan. Paradev, formerly Superset, is a Mac workspace with paid cloud machines.
rival: Paradev
---

We make Wisp Agents. Facts about Paradev come from [its README](https://github.com/ParadevAI/Paradev) and [pricing page](https://paradev.com/pricing), checked on 26 December 2026.

## Side by side

| | Wisp Agents | Paradev |
|---|---|---|
| Desktop | macOS, Windows, Linux | macOS, experimental Linux, no Windows yet |
| Agents | Seven built in, and any ACP agent | Any command-line agent |
| Isolation | A git worktree per task | A git worktree per workspace |
| Automations | Included | [On the Pro plan](https://docs.paradev.com/automations) |
| Cloud | [Wisp Agents Cloud](/cloud.html), free during the preview, or your own Grid | [Cloud workspaces](https://docs.paradev.com/cloud-workspaces) on paid plans, with monthly hours per seat |
| Phone | iPhone on TestFlight, Android through Play testing | iOS 26 or later and Android, on Pro |
| Price | Free | Free for one user. Pro is $20 per user a month, or $16 billed yearly |
| Licence | MIT | MIT |

## Where Wisp Agents is better

- **Windows.** We have a desktop app for it. The installer isn't signed yet, so SmartScreen will ask you to confirm.
- **Automations without a plan.** Schedules, failing checks, Slack, Linear and webhooks can all start a task. See [schedules and triggers](/docs/guides/run/schedules-and-triggers/).
- **Setup you can review.** Agents, triggers and workflows are files in `.wisp/`, with `wisp plan` and `wisp apply`.
- **History by line.** `wisp blame file:line` shows which task wrote a line and what it was asked.
- **Self-hosting.** Run the same Grid [on your own server](/docs/guides/run/own-grid/), with your own sign-in. Paradev can [run agents on your server](https://docs.paradev.com/bring-your-own-cloud) too, on a paid plan and through its relay.

## When to pick Wisp Agents

**Pick Wisp Agents if** you're on Windows, want automations for free, or want to host it all yourself.

## Common questions

### Is Paradev the same as Superset?

Yes. Its README says Paradev was previously named Superset, and `superset` still works as a command. It's unrelated to Apache Superset.

### Is Paradev free?

For one user with local workspaces, yes. Cloud workspaces, automations, remote access and the phone app need a paid plan.

### Does Wisp Agents cost anything?

No. It's MIT-licensed and uses your own agent plans.
