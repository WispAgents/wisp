<div align="center">

<img src="desktop/icon.png" alt="Wisp Agents" width="120" />

# Wisp Agents

**Your coding agents, as code.** ([What that means](https://trywisp.dev/agents-as-code.html))

Declare them. Run them anywhere, many at once. Track every line they write, right next to your code. From the desktop app, the terminal UI, the command line or your phone.

[![npm](https://img.shields.io/npm/v/wisp-agents?color=cb3837&logo=npm)](https://www.npmjs.com/package/wisp-agents)
[![License: MIT](https://img.shields.io/badge/license-MIT-6a5cff.svg)](#license)
[![Desktop](https://img.shields.io/badge/desktop-macOS%20·%20Windows%20·%20Linux-24c8db)](https://trywisp.dev/app.html)
[![Harnesses](https://img.shields.io/badge/agents-Claude%20Code%20·%20Codex%20·%20Cursor%20·%20opencode%20·%20Copilot%20·%20Grok%20·%20Antigravity%20·%20any%20ACP%20agent-d97757)](https://trywisp.dev/agents/)

[Website](https://trywisp.dev/) · [Docs](https://trywisp.dev/docs/) · [Guides](https://trywisp.dev/docs/guides/) · [Get the app](https://trywisp.dev/app.html) · [Wisp Agents Cloud](https://trywisp.dev/cloud.html) · [Changelog](https://trywisp.dev/changelog.html)

<img src="docs/assets/app/desktop-task-dark-1440.webp" alt="The Wisp Agents desktop app: the task list, and a finished task with what changed and its tests" width="880" />

</div>

---

## What it is

Wisp Agents ([trywisp.dev](https://trywisp.dev/)) runs the coding agents you already use, **Claude Code, Codex, Cursor CLI, opencode, GitHub Copilot CLI, Grok
Build and Antigravity**, plus any [ACP](https://agentclientprotocol.com) agent (Gemini CLI, goose, Kiro, Qwen Code…), signed in with your own plans and keys. It adds what you need once agents write much of the
code:

- **Declare.** Your agents, crew, machines, skills, MCP servers, rules and workflows as files in your repo's `.wisp/`
  folder. `wisp plan` shows what changes, `wisp apply` makes it so. Review your team in a pull request.
- **Run.** Any agent, many at once, each task in its own git worktree, on this computer, your other computers or in the
  cloud. Follow up, set a goal with judges, compare two agents, ship the pull request.
- **Track.** Every task is kept next to the code it wrote. `wisp blame` tells you which task wrote a line and what it
  was asked; `wisp resume` picks last month's task up on today's code.
- **Debug.** When a workflow, trigger, factory or crew member does the wrong thing, ask why: `wisp workflows why <run>`
  says what each step read and decided, `replay` tries a fix on the recorded run with no agent, `rerun --from <step>`
  starts again keeping what came before; `wisp trigger why`, `wisp factory why` and `wisp crew explain` do the same
  for the rest. In the app, **Debug** on a run's board shows the same (Why, Timeline, Step), and *Ask an agent* has one
  read the run and propose the fix.

Everything works four ways, the **desktop app**, the **phone app**, the **TUI** and the **CLI**, and from your own
agent through wisp's MCP tools.

## Quick start

You need at least one coding agent installed and signed in (`claude`, `codex`, `cursor-agent`, `opencode`, `copilot`,
`grok` or `agy`), or any ACP agent added from Settings → Agents. Then:

```sh
npx wisp-agents                            # try it: opens the desktop app (or the browser)
npm install -g wisp-agents                 # or install the wisp command (Node.js 18+)
wisp "fix the flaky auth test"             # a task in this folder, in its own worktree
wisp tui                                   # the terminal UI
wisp create                                # set up a workflow step by step: issues to PRs, PR review, red CI, Slack…
```

Other ways in:

```sh
curl -fsSL https://trywisp.dev/install.sh | bash   # macOS or Linux
brew install wispagents/tap/wisp-agents            # Homebrew: the command line
brew install --cask wispagents/tap/wisp            # Homebrew: the desktop app (macOS 13.3+)
```

wisp is in alpha: expect rough edges, and [tell us what breaks](https://github.com/WispAgents/wisp/issues).

Next: [your first task](https://trywisp.dev/docs/start/first-task/) · [give your repo a `.wisp/` folder](https://trywisp.dev/docs/start/your-repo/).

## Apps

**Desktop app** for macOS, Windows and Linux. No Node needed, and it updates itself.

| macOS | Windows | Linux |
|---|---|---|
| [Apple silicon](https://github.com/WispAgents/wisp/releases/latest/download/wisp-mac-arm64.dmg) · [Intel](https://github.com/WispAgents/wisp/releases/latest/download/wisp-mac-x64.dmg) | [x64](https://github.com/WispAgents/wisp/releases/latest/download/wisp-windows-x64-setup.exe) · [Arm](https://github.com/WispAgents/wisp/releases/latest/download/wisp-windows-arm64-setup.exe) | .deb: [x64](https://github.com/WispAgents/wisp/releases/latest/download/wisp-linux-x64.deb) · [Arm](https://github.com/WispAgents/wisp/releases/latest/download/wisp-linux-arm64.deb) — AppImage: [x64](https://github.com/WispAgents/wisp/releases/latest/download/wisp-linux-x64.AppImage) · [Arm](https://github.com/WispAgents/wisp/releases/latest/download/wisp-linux-arm64.AppImage) |

Every build is on the [latest release](https://github.com/WispAgents/wisp/releases/latest), with `SHA256SUMS.txt`. The Mac
app is signed with a Developer ID and notarized by Apple, so it opens without a warning (or install it from a terminal:
`curl -fsSL https://trywisp.dev/install.sh | bash -s -- --app`). The Windows installer isn't signed yet: SmartScreen →
*More info* → *Run anyway*.

**Phone apps** for iPhone and Android. [Get them](https://trywisp.dev/app.html#phone) (or Settings
→ General → Phone app) and we email you the link: TestFlight on the iPhone (at once), Google Play on Android (once
you're on the testers list, usually within the hour). The iPhone app reaches wisp Cloud; SSH to your own computers is
on Android for now. Or open your cloud
wisp, or a computer you put on the Grid, in your phone's browser and add it to your Home Screen.

**wisp for Chrome** starts a task from any web page: press its icon or <kbd>⌥⇧W</kbd>, point at a button, an area or
the whole page, and write what you want in wisp's own New task box beside it. The agent gets the element's HTML,
styles and a screenshot, and a card in the page's corner follows the task. Turn it on in Settings → Chrome and
[add it from the Chrome Web Store](https://chromewebstore.google.com/detail/wisp-for-chrome/pnminmohebafbidjhichmlomijbphckd). See [Start a task from any web
page](https://trywisp.dev/docs/guides/run/wisp-for-chrome/).

**Release channels:** stable (`wisp-agents`), beta (`wisp-agents@next`) and nightly (`wisp-agents@nightly`, a build of
`main` every night its full suite passes). Pick one in Settings → General → Updates.

## Four ways in

| | Desktop app | Phone app | TUI (`wisp tui`) | CLI |
|---|---|---|---|---|
| Start a task | **New task** (<kbd>N</kbd>) | **New task** | <kbd>n</kbd> | `wisp "…" --agent codex` |
| Follow up | the reply box (<kbd>/</kbd>) | the reply bar | <kbd>i</kbd> | `wisp reply <id> "…"` |
| Answer a question | its buttons | its buttons | <kbd>1</kbd>–<kbd>9</kbd>, <kbd>y</kbd> <kbd>a</kbd> <kbd>n</kbd> | `wisp reply <id> "…"` |
| Set a goal | `/goal …`, or ⋯ → Task options › Set goal… | `/goal …`, or the reply bar's options → Goal | `/goal set --text "…"` | `wisp goal set <id> "…"` |
| Ship the PR | **Ship** (<kbd>S</kbd>) | ⋯ → **Ship it…** | `/ship ship` | `wisp ship <id>` |
| The changes | side panel → **Changes** (<kbd>D</kbd>) | the **Changes** pill | <kbd>d</kbd> | `wisp show <id>` |
| What went into the first request | the chip under it (*37.1k in*) | the chip under it | <kbd>c</kbd> | `wisp show <id> --context` |
| Your crew | the rail, and **Org** | the **Crew** tab | <kbd>g</kbd> <kbd>c</kbd> | `wisp crew` |
| Why is this line here? | <kbd>⌘K</kbd> → **Repo history** | | <kbd>g</kbd> <kbd>h</kbd> | `wisp blame file:line` |
| Every command | <kbd>⌘K</kbd> | | <kbd>Ctrl-K</kbd> | `wisp help` |

The browser (`wisp --browser`, or your cloud wisp) is the desktop app's window, menus and keys.

Your own agent drives wisp too: `wisp skill install --agent claude` gives Claude Code wisp's MCP server and skill in
this repo (`--agent codex`, `--agent all`). See [MCP from your harness](https://trywisp.dev/docs/guides/run/mcp-from-your-harness/).

## Guides

- **Start with your agent:** [Claude Code](https://trywisp.dev/docs/guides/agents/claude-code/) · [Codex](https://trywisp.dev/docs/guides/agents/codex/) · [Cursor](https://trywisp.dev/docs/guides/agents/cursor/) · [opencode](https://trywisp.dev/docs/guides/agents/opencode/) · [Copilot](https://trywisp.dev/docs/guides/agents/copilot/) · [Grok](https://trywisp.dev/docs/guides/agents/grok/) · [Antigravity](https://trywisp.dev/docs/guides/agents/antigravity/) · [any ACP agent](https://trywisp.dev/docs/guides/agents/acp/)
- **Declare:** [set up a workflow in one command (`wisp create`)](https://trywisp.dev/docs/guides/declare/presets/) · [build a software factory as code](https://trywisp.dev/docs/guides/declare/software-factory-as-code/) · [a team hub on the Grid](https://trywisp.dev/docs/guides/declare/team-hubs/) · [your team's own sign-in (SSO, SAML, SCIM)](https://trywisp.dev/docs/guides/declare/team-sign-in/) · [share skills, AGENTS.md files and MCP servers with your team](https://trywisp.dev/docs/guides/declare/share-skills-and-mcps/)
- **Run your own Grid:** [on your server and domain](https://trywisp.dev/docs/guides/run/own-grid/) (sign-in as code, offboarding, audit log, backups) · [security overview](https://trywisp.dev/docs/concepts/security/)
- **Run:** [run and follow up](https://trywisp.dev/docs/guides/run/run-and-follow-up/) · [compare and try it two ways](https://trywisp.dev/docs/guides/run/compare-and-try/) · [worktrees and shipping](https://trywisp.dev/docs/guides/run/worktrees-and-shipping/) · [goals and judges](https://trywisp.dev/docs/guides/run/goals/) · [review by another agent](https://trywisp.dev/docs/guides/run/review-by-another-agent/) · [crew and check-ins](https://trywisp.dev/docs/guides/run/crew-and-check-ins/) · [automations and triggers](https://trywisp.dev/docs/guides/run/schedules-and-triggers/) · [Slack, Linear, Telegram and more](https://trywisp.dev/docs/guides/run/from-slack-and-linear/) · [long threads](https://trywisp.dev/docs/guides/run/long-threads/) · [machines, the Grid and wisp Cloud](https://trywisp.dev/docs/guides/run/machines/) · [budgets and usage](https://trywisp.dev/docs/guides/run/budgets-and-usage/)
- **Track:** [track your agents' work beside your code](https://trywisp.dev/docs/guides/track/track-agent-work/)
- **Make it yours:** [plugins](https://trywisp.dev/docs/plugins/make-wisp-your-own/) · [import a wisp home](https://trywisp.dev/docs/migrate/import/)
- **Reference:** [every CLI command](https://trywisp.dev/docs/reference/cli/), setting, MCP tool and resource kind, generated from the code.

## wisp Cloud

[grid.trywisp.dev](https://grid.trywisp.dev): sign in with GitHub or Google and get your own wisp on a server. Your
agents keep working when your laptop sleeps, and `wisp computer on` puts your own computers on it too, reachable from
any browser with no SSH or open ports. Run the same service for your team on your own server with `wisp grid serve`.
[More](https://trywisp.dev/cloud.html).

## Team hubs

A team gets its own wisp on the Grid: a **hub**, where its shared agents and triggers run while everyone's laptop is
closed. Its people open it by their role, from the browser, the desktop app, the TUI or the CLI. Its agents, projects
and triggers live in a folder in your repo, and deploy like infrastructure: plan each pull request, deploy each merge.

```sh
wisp team new acme                 # the team and its hub, at its own address
wisp team invite acme member 5     # an invite link for five people
wisp grid init acme ops/hub        # projects, agents, triggers, and a GitHub workflow
wisp grid plan ops/hub             # what deploying would change on the hub
wisp grid deploy ops/hub
wisp team key acme ci              # a deploy key for CI: WISP_HUB_KEY
```

The team signs in with **its own identity provider** (Okta, Microsoft Entra, Google Workspace, Keycloak, ADFS: OIDC or
SAML 2.0), with roles from its groups, and **SCIM** adds and removes its people at once. Owners and admins read who did
what in the team's **audit log**.

```sh
wisp team sso acme set sso.json    # its identity provider: domains, roles by group, required
wisp team scim acme token          # a SCIM token for the identity provider
wisp team audit acme --since 30d   # who did what
```

[Set up a team hub](https://trywisp.dev/docs/guides/declare/team-hubs/) · [your team's own sign-in, SAML and
SCIM](https://trywisp.dev/docs/guides/declare/team-sign-in/) · [security overview](https://trywisp.dev/docs/concepts/security/).

## Speed

One Rust binary runs the server, the CLI, the TUI and the built-in plugins; a small Solid app sits on top. Measured on
19 November 2026 on an Apple M2 with `spikes/server-budgets` (`wisp serve` in its release build, 5,000 seeded tasks,
fake agents; medians of 5 rounds):

| | measured | budget |
|---|---:|---:|
| cold start → first answer | 54.6 ms | 150 ms |
| first page of the task list | 0.95 ms | 5 ms |
| an agent's step reaching 4 clients, 10 tasks running (p99) | 103.3 ms | 150 ms |
| memory at rest | 101.7 MB | 120 MB |

The app's first screen loads 171.8 KB of JavaScript on desktop and 162.6 KB as the phone app (brotli with chunk hashes
blanked, `node tools/budgets.ts` on a fresh build). CI fails a pull request that goes over 172.7 KB and 163 KB; the
goal is 120 KB (ADR-0011, ADR-0105, ADR-0194, ADR-0207, ADR-0213, ADR-0222). The server budgets above are gated in CI too, on Linux.

## Privacy and telemetry

Your prompts, code, file paths and agents' output never leave your machines; they go only to the agents you run, under
your own accounts. wisp sends anonymous usage counts (versions, which agents, task durations and token counts) to
PostHog. Turn them off in Settings → *Anonymous usage stats*, or with `WISP_TELEMETRY=0` or `DO_NOT_TRACK=1`; they're
always off in CI. The full policy: [trywisp.dev/privacy.html](https://trywisp.dev/privacy.html).

## Develop

[docs/dev.md](docs/dev.md) takes you from clone to a running, debuggable wisp, with one test per area.

```sh
npm install            # the TypeScript (UI) workspaces
npm run doctor         # is this checkout ready?
npm run dev            # wisp serve from this checkout on :4800, with the web app hot-reloading
npm run dev:desktop    # the same in the desktop window
```

Read [AGENTS.md](AGENTS.md) for the rules every change follows, [ARCHITECTURE.md](ARCHITECTURE.md) for the map of
the code and [docs/adr/](docs/adr/) for why each decision was made. Rust for everything but the UI; TypeScript and
Solid for the UI; everything is a plugin. To add a coding agent, see [Build plugins](https://trywisp.dev/docs/plugins/first-plugin/).

The website (`trywisp.dev`) is generated by `scripts/site.mjs`; the docs (`trywisp.dev/docs`) are `apps/docs` over
`docs/site`.

## Contributing

Issues and pull requests are welcome. Work on a branch, keep to [AGENTS.md](AGENTS.md), and add a `CHANGELOG.md` entry
under *Unreleased* for anything users see.

## License

[MIT](LICENSE) © M0xoo
