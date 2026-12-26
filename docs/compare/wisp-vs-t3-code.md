---
title: Wisp Agents vs T3 Code: which one to pick (2026)
h1: Wisp Agents vs T3 Code
description: Wisp Agents vs T3 Code for running Claude Code, Codex and other coding agents. Phones, remote access, automations and history compared, and who should pick which.
lede: T3 Code is a fast, focused interface over the agents on your machine. Wisp Agents does more around them: crew, goals, setup as files and a history of every line. Pick T3 Code if you want less.
rival: T3 Code
---

We make Wisp Agents. Facts about T3 Code come from [its README](https://github.com/pingdotgg/t3code) and docs, checked on 26 December 2026.

## Side by side

| | Wisp Agents | T3 Code |
|---|---|---|
| Main idea | Declare, run and track agents as code | One fast interface for the agents on your machine |
| Agents | Seven built in, and any ACP agent | Claude Code, Codex, OpenCode, Copilot and more, and [any ACP agent](https://github.com/pingdotgg/t3code/blob/main/docs/user/providers-acp.md) |
| Switching agents | Follow up in the same task with another agent | Change models mid-thread, or let Claude hand a task to Codex |
| Worktrees | One per task | Each thread can have one |
| Work that starts itself | [Schedules and triggers](/docs/guides/run/schedules-and-triggers/) | [Scheduled tasks and webhooks](https://github.com/pingdotgg/t3code/blob/main/docs/user/project-settings.md), and [workflows](https://github.com/pingdotgg/t3code/blob/main/docs/user/workflows.md) in Labs |
| Remote | Grid, SSH, or a hosted cloud | [Local network, SSH, Tailscale or T3 Connect](https://github.com/pingdotgg/t3code/blob/main/docs/user/remote-access.md) |
| Phone | iPhone on TestFlight, Android through Play testing | App Store and Google Play |
| Licence | MIT | MIT |

## Where T3 Code is better

- **Focus.** Threads, diffs and a button that commits, pushes and opens a pull request. There's less to learn.
- **Speed as a goal.** Its README says a dropped frame is treated as a bug.
- **More git hosts.** It works with [GitLab, Bitbucket, Azure DevOps and Forgejo](https://github.com/pingdotgg/t3code/blob/main/docs/user/source-control.md) as well as GitHub. We only open pull requests on GitHub.
- **Phone apps in both stores.** Ours still go through TestFlight and Play testing.
- **Easy installs.** It's in Homebrew, winget, Scoop, the AUR and Nixpkgs.
- **Community.** Far larger than ours.

## Where Wisp Agents is better

- **Your setup is reviewed like code.** Agents, crew, triggers and workflows are files in `.wisp/`, with `wisp plan` and `wisp apply`.
- **Work from chat.** You can start, follow up and answer tasks [from Slack, Discord or Telegram](/docs/guides/run/from-slack-and-linear/).
- **Agents that stay.** A [crew member](/docs/concepts/crew/) keeps a role, a brief and a notebook between jobs.
- **Checked results.** [Goals](/docs/guides/run/goals/) have judges, and [another agent can review the work](/docs/guides/run/review-by-another-agent/).
- **History by line.** `wisp blame file:line` shows which task wrote a line and why.
- **A hosted option.** [Wisp Agents Cloud](/cloud.html) keeps agents working with your computer off.

## Which one to pick

**Pick T3 Code if** you want a quick, clean way to drive agents yourself from a computer or phone.

**Pick Wisp Agents if** you want agents that keep a role, check each other's work and leave a history in your repo.

## Common questions

### Is T3 Code free?

Yes. Its source is MIT-licensed, and it uses the agents you're already signed in to. So does Wisp Agents.

### Can I try both?

Yes, without installing either: `npx t3@latest` and `npx wisp-agents`.

### Do they support the same agents?

Mostly. Both run Claude Code, Codex, opencode, Grok, Antigravity, Copilot and ACP agents. Wisp Agents also runs Cursor's own agent; T3 Code's Cursor integration [is now Grok Build](https://github.com/pingdotgg/t3code/blob/main/docs/user/cursor.md).
