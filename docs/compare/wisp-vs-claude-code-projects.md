---
title: Wisp Agents vs Claude Code Projects, compared
h1: Wisp Agents vs Claude Code Projects
description: Claude Code Projects lets Claude split work into parallel cloud threads. Wisp Agents runs Claude Code, Codex and others on your own machines. Which one fits your work.
lede: Projects lets Claude plan the work and run it in Anthropic's cloud. Wisp Agents lets you mix Claude with Codex and others, on your own machines, with your local setup.
rival: Claude Code Projects
---

We make Wisp Agents. Facts about Projects come from [Anthropic's docs](https://code.claude.com/docs/en/claude-projects), checked on 24 December 2026. Projects is in public beta and still rolling out, so details may change.

## Side by side

| | Wisp Agents | Claude Code Projects |
|---|---|---|
| Agents | Claude Code, Codex, Cursor, opencode, Copilot, Grok, Antigravity, and any ACP agent | Claude |
| Who splits the work | You, a crew lead or a workflow | Claude, in one ongoing conversation |
| Runs on | Your computers, a hosted cloud, or your own Grid | Anthropic's cloud, or your computer for a thread that needs it |
| Your local setup | Used as it is: skills, MCP servers, hooks | Cloud threads read the repo's `CLAUDE.md`, but not its `.mcp.json` or its hooks |
| Code hosts | Any git repo. Pull requests on GitHub | github.com only |
| Phone | iPhone on TestFlight, Android through Play testing | The Claude app on iOS and Android |
| Price | Free, on your own agent plans | Part of Pro, Max, Ultra, Team and Enterprise plans |

## Where Projects is better

- **Claude does the planning.** Paste in bugs and tasks, and it starts a thread for each one or passes it to a thread already on it.
- **Nothing to install or host.** Cloud threads keep going after you close your laptop.
- **Work that isn't code.** Threads can read uploaded files and Google Drive folders.
- **The Claude app.** You can check on threads and steer them from your phone.

## Where Wisp Agents is better

- **More than one vendor.** Have Codex [review what Claude wrote](/docs/guides/run/review-by-another-agent/), or [run the same task on both](/docs/guides/run/compare-and-try/).
- **Your machine, your tools.** Tasks can reach your local database, your VPN and your MCP servers.
- **Any git repo.** Your code doesn't have to be on github.com.
- **Setup and history in the repo.** `.wisp/` holds your agents and workflows, and `wisp blame` shows which task wrote a line.

## Which one to pick

**Pick Projects if** you only use Claude, your code is on github.com, and you want Claude to split the work.

**Pick Wisp Agents if** you use more than one agent, or your tasks need things only your machine has.

## Common questions

### Can I use both?

Yes. Both can use the same Claude plan, so they share its limits. Anthropic's docs note that a project uses your plan faster than a single session.

### Can Projects run Codex?

Its docs only describe Claude threads. Wisp Agents runs Codex and Claude Code side by side.

### Can a Projects thread run on my computer?

Yes. You can ask Claude to run a thread there. The docs suggest a local session instead when every task needs your machine.
