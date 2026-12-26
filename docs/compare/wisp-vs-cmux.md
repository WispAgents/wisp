---
title: Wisp Agents vs cmux: orchestrator or terminal?
h1: Wisp Agents vs cmux
description: cmux is a native macOS terminal built for coding agents. Wisp Agents runs the agents for you. How they differ, what each costs, and why you might use both.
lede: cmux is a Mac terminal that shows you which agent needs attention. Wisp Agents runs the agents, gives each a worktree and tracks the result. They solve different problems, and they work together.
rival: cmux
---

We make Wisp Agents. Facts about cmux come from [its README](https://github.com/manaflow-ai/cmux) and [pricing page](https://cmux.com/pricing), checked on 26 December 2026.

## Side by side

| | Wisp Agents | cmux |
|---|---|---|
| What it is | An app that runs and tracks agents | A terminal with tabs, splits, a browser and notifications |
| Desktop | macOS, Windows, Linux | macOS |
| Agents | Seven built in, and any ACP agent | Anything that runs in a terminal |
| Worktrees and pull requests | Built in, for each task | Up to you, with its CLI and custom commands |
| When an agent needs you | A question card, a notification, or your phone | A blue ring on the pane and a lit tab |
| Cloud | [Wisp Agents Cloud](/cloud.html), free during the preview, or your own Grid | Cloud VMs on paid plans, from $15 a month |
| Phone | iPhone on TestFlight, Android through Play testing | iOS app in beta on TestFlight, from the Pro plan, $50 a month |
| Licence | MIT | GPL-3.0, with server parts under BUSL |

## Where cmux is better

- **It's a real terminal.** It's native Swift, drawn on the GPU by libghostty, and it reads your Ghostty settings.
- **Nothing between you and the agent.** You see each agent's own interface and can type into it.
- **A browser agents can script.** It sits in a pane beside the terminal, and can bring your logins over from other browsers.
- **Freedom.** cmux calls itself a primitive, not a solution. You build your own workflow.

## Where Wisp Agents is better

- **The routine is done for you.** Each task gets a worktree, a summary of what changed, and a pull request when you ship it.
- **Windows and Linux.** cmux's terminal is a macOS app.
- **Work without you.** [Schedules and triggers](/docs/guides/run/schedules-and-triggers/) start tasks when a check fails or a message arrives.
- **History by line.** `wisp blame file:line` shows which task wrote a line.

If you like the terminal but not managing panes, `wisp tui` is a full terminal UI for Wisp Agents.

## Which one to pick

**Pick cmux if** you live in a Mac terminal and want to watch and steer every session yourself.

**Pick Wisp Agents if** you'd rather hand over a task and review the result.

**Use both if** you like cmux as your terminal: run `wisp tui` in one of its panes.

## Common questions

### Is cmux free?

The Mac terminal is free and open source. Cloud VMs and the iOS app are on paid plans.

### Does cmux work on Windows or Linux?

Its README describes a native macOS app. On Windows or Linux, look at the [other Conductor alternatives](/guides/conductor-alternatives.html).
