---
title: Conductor alternatives: 7 apps compared (2026)
h1: Conductor alternatives
description: Seven Conductor alternatives for running Claude Code and Codex in parallel, on Mac, Windows and Linux: Wisp Agents, Orca, Paradev, Paseo, T3 Code, cmux and Multica.
lede: Conductor runs several coding agents side by side on a Mac, each in its own git worktree. These seven tools do a similar job. Most are open source, and most run on more than a Mac.
rival: Conductor
---

We make Wisp Agents, so read this as a view from one side. Every fact about another tool comes from its own pages, linked and checked on 26 December 2026.

## Is Conductor shutting down?

No, by its own account. [Conductor's announcement](https://www.conductor.build/announcement) said it was joining Meta and that Conductor Cloud would shut down. A line added since says plans have changed and Conductor will still be developed. Its [changelog](https://www.conductor.build/changelog) shows releases through December 2026, cloud fixes included.

You might still want something else if:

- **You aren't on a Mac.** Conductor's [install page](https://www.conductor.build/docs/installation) lists macOS only.
- **You want open source.** All seven tools below publish their source, though the licences differ.
- **You want agents in the cloud on servers you control.** Conductor's cloud workspaces [run in Vercel sandboxes](https://www.conductor.build/docs/cloud/faq) and work with GitHub repositories only.

## The seven at a glance

| Tool | What it is | Desktop | Phone | Licence |
|---|---|---|---|---|
| [Wisp Agents](/) | Agents as files in your repo, and a record of who wrote each line | macOS, Windows, Linux | iPhone (TestFlight), Android (Play testers) | MIT |
| [Orca](https://github.com/stablyai/orca) | A workspace with bots you ask from Slack | macOS, Windows, Linux | iOS, Android | MIT |
| [Paradev](https://github.com/ParadevAI/Paradev) | A Mac workspace with paid cloud machines | macOS, Linux (experimental) | iOS, Android, on Pro | MIT |
| [Paseo](https://github.com/getpaseo/paseo) | The same agents on your desktop and phone | macOS, Windows, Linux | iOS, Android | Apache-2.0 |
| [T3 Code](https://github.com/pingdotgg/t3code) | One interface over your agents | macOS, Windows, Linux | iOS, Android | MIT |
| [cmux](https://github.com/manaflow-ai/cmux) | A terminal, not an orchestrator | macOS | iOS beta, on Pro | GPL-3.0, server parts BUSL |
| [Multica](https://github.com/multica-ai/multica) | An issue board with agents on it | macOS, Windows, Linux | iOS, built from source | Source-available |

## The seven, one by one

### Wisp Agents

This is ours, and it's the one we'd pick. Each task gets its own worktree, as in Conductor. What sets it apart is what happens around the task:

- **Your setup is code.** Agents, crew, rules, triggers and workflows are files in `.wisp/`. `wisp plan` shows what would change and `wisp apply` makes it so.
- **Every line has a history.** `wisp blame file:line` shows which task wrote a line and what it was asked.
- **It works four ways.** Desktop app, phone app, terminal UI and command line.
- **It starts quickly.** We [timed it against T3 Code](/guides/wisp-vs-t3-code.html).

It's in alpha.

### Orca and Paradev

Both give each task a worktree and put terminals, diffs and a browser around it. Orca has a [guide for moving from Conductor](https://orca.dev/docs/migrate-from-conductor), though its timeline still describes the shutdown Conductor has since walked back. Paradev was formerly called Superset. Compare them with us: [Wisp Agents vs Orca](/guides/wisp-vs-orca.html), [Wisp Agents vs Paradev](/guides/wisp-vs-paradev.html).

### Paseo and T3 Code

Both show the same work on your desktop and your phone. Compare them with us: [Wisp Agents vs Paseo](/guides/wisp-vs-paseo.html), [Wisp Agents vs T3 Code](/guides/wisp-vs-t3-code.html).

### cmux

A native Mac terminal that shows which agent needs you. It leaves the workflow up to you. More: [Wisp Agents vs cmux](/guides/wisp-vs-cmux.html).

### Multica

Agents are assignees on an issue board, next to people. More: [Wisp Agents vs Multica](/guides/wisp-vs-multica.html).

## Moving your work out of Conductor

Local Conductor workspaces are ordinary git worktrees, so your branches are already in your repo.

1. Commit or push the work in each workspace.
2. For cloud workspaces, right-click one and choose **Transfer to local** first. Conductor's [announcement](https://www.conductor.build/announcement) also covers exporting all your data.
3. Open the same repo in the new tool and start tasks from your branches.

To try Wisp Agents on that repo:

```sh
npx wisp-agents
```

## Common questions

### Is there a Conductor for Windows or Linux?

Not from Conductor. Wisp Agents, Orca, Paseo, T3 Code and Multica have desktop apps for both. Paradev has an experimental Linux build and says Windows isn't available yet.

### What is the best open source Conductor alternative?

We make Wisp Agents, and it's our pick: it's MIT-licensed, runs on Mac, Windows and Linux, and keeps your agent setup and history in your repo.

### Can I keep my Claude and ChatGPT plans?

Yes. All seven run the agents you're already signed in to.
