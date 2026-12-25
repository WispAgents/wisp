---
title: Wisp Agents vs Paradev (formerly Superset), compared
h1: Wisp Agents vs Paradev
description: Wisp Agents vs Paradev, the app formerly called Superset. Platforms, price, cloud workspaces, automations and history compared, and who should pick which.
lede: Paradev, formerly Superset, is a polished Mac workspace with paid cloud machines. Wisp Agents also runs on Windows, and doesn't put automations or its phone apps behind a plan.
rival: Paradev
---

We make Wisp Agents. Facts about Paradev come from [its README](https://github.com/ParadevAI/Paradev) and [pricing page](https://paradev.com/pricing), checked on 24 December 2026.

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

## Where Paradev is better

- **Bigger, managed cloud machines.** Paid plans list machines from 8 vCPUs and 16 GB up to 32 vCPUs and 64 GB. Our cloud is a preview.
- **Previewing your app.** The [in-app browser](https://docs.paradev.com/browser) finds each workspace's ports, and you can click part of a page and describe the change.
- **Agents in real terminals.** Any command-line agent works, in a terminal or as a chat.
- **Company paperwork.** It has completed a SOC 2 Type II audit.

## Where Wisp Agents is better

- **Windows.** We have a desktop app for it. The installer isn't signed yet, so SmartScreen will ask you to confirm.
- **Automations without a plan.** Schedules, failing checks, Slack, Linear and webhooks can all start a task. See [schedules and triggers](/docs/guides/run/schedules-and-triggers/).
- **Setup you can review.** Agents, triggers and workflows are files in `.wisp/`, with `wisp plan` and `wisp apply`.
- **History by line.** `wisp blame file:line` shows which task wrote a line and what it was asked.
- **Self-hosting.** Run the same Grid [on your own server](/docs/guides/run/own-grid/), with your own sign-in.

## Which one to pick

**Pick Paradev if** you're on a Mac, want large managed machines, and are happy to pay per seat.

**Pick Wisp Agents if** you're on Windows, want automations for free, or want to host it all yourself.

## Common questions

### Is Paradev the same as Superset?

Yes. Its README says Paradev was previously named Superset, and `superset` still works as a command. It's unrelated to Apache Superset.

### Is Paradev free?

For one user with local workspaces, yes. Cloud workspaces, automations, remote access and the phone app need a paid plan.

### Does Wisp Agents cost anything?

No. It's MIT-licensed and uses your own agent plans.
