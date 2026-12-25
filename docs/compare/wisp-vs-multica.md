---
title: Wisp Agents vs Multica: which one to pick (2026)
h1: Wisp Agents vs Multica
description: Wisp Agents vs Multica for teams using Claude Code, Codex and other agents. Issue board or repo, hosting, price and licence compared, and who should pick which.
lede: Multica puts agents on a shared issue board next to your team. Wisp Agents puts them in your repo. Pick by where your team already plans its work.
rival: Multica
---

We make Wisp Agents. Facts about Multica come from [its README](https://github.com/multica-ai/multica), docs and [pricing page](https://multica.ai/pricing), checked on 24 December 2026.

## Side by side

| | Wisp Agents | Multica |
|---|---|---|
| Work starts from | A prompt, an issue, a schedule or an event | An issue you assign to an agent, a chat or an autopilot |
| Shared agents | Crew, declared in the repo or on a team hub | [Agents and squads](https://multica.ai/docs/squads) on the board |
| Repeating work | [Schedules and triggers](/docs/guides/run/schedules-and-triggers/) | [Autopilots](https://multica.ai/docs/autopilots), with monthly run limits on its cloud |
| Agents run on | Your computers, a hosted cloud, or your own Grid | Computers you connect |
| Git hosts | Ships GitHub pull requests | [GitHub, GitLab, Gitea and Forgejo](https://multica.ai/docs/vcs-integration) |
| Phone | iPhone on TestFlight, Android through Play testing | [An iOS app you build from source](https://multica.ai/docs/mobile-app) |
| Price | Free | Free for up to 2 members, then paid plans. Self-hosting inside your organisation is free |
| Licence | MIT | Multica License: Apache 2.0 with extra conditions |

## Where Multica is better

- **A board everyone can use.** Issues, projects, comments and guests, with agents as assignees.
- **Squads.** A leader agent routes work to people and other agents.
- **More git hosts.** GitLab, Gitea and Forgejo work, self-hosted ones included.
- **Who can run what.** Roles and access scopes control each agent.

## Where Wisp Agents is better

- **Your setup is in the repo.** Agents, rules and workflows are files in `.wisp/`, reviewed in a pull request. There's no second place to keep in sync.
- **It suits one developer.** Multica's own README says a worktree manager fits better if you're one developer running a few agents.
- **History by line.** `wisp blame file:line` shows which task wrote a line and what it was asked.
- **A plain MIT licence.** Multica adds conditions to Apache 2.0, so read them before you build on it.
- **Hosted agents.** [Wisp Agents Cloud](/cloud.html) runs the agents too, not only the board.

## Which one to pick

**Pick Multica if** your team plans on a board and wants to assign issues to agents.

**Pick Wisp Agents if** you work from the repo, alone or as a team, and want agents set up and tracked there. Teams can share a [hub](/docs/guides/declare/team-hubs/).

## Common questions

### Is Multica open source?

It calls itself source-available. Its licence is Apache 2.0 plus extra conditions, and some server files are licensed separately.

### Can I self-host both?

Yes. Multica uses Docker Compose or Helm. Wisp Agents uses `wisp grid serve`; see [run your own Grid](/docs/guides/run/own-grid/).

### Does Wisp Agents work with Linear or Slack?

Yes. See [start tasks from Slack and Linear](/docs/guides/run/from-slack-and-linear/).
