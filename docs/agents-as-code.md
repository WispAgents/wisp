# Agents as code

**Agents as code** means defining AI agents in files that live in version control: which model they use, what they're told, what they may touch and what wakes them. You change an agent the way you change software: edit the file, review the diff, merge it.

It's the idea behind infrastructure as code, applied to agents. Before, a server's setup lived in a console and in someone's memory. Then it moved into files a team could read, review and roll back. Agents are at the same point now.

## A small example

This file declares an agent that reviews every new pull request. It's written for [Wisp Agents](/), the open source tool we make.

```yaml
# .wisp/review.wisp.yml
wisp: 1
agents:
  reviewer:
    harness: codex
    effort: high
    mode: plan            # reads the code, changes nothing
    instructions: "Correctness first, then tests, then style."
crew:
  ada:
    role: reviewer
    agent: reviewer
    brief: "Review every pull request. Request changes, never merge."
triggers:
  review-prs:
    on: pr.opened
    crew: ada
    budget: { perDay: 10 }
```

It answers the questions you'd otherwise have to ask a colleague: which agent, how it behaves, when it runs, and how much it may spend.

Before anything changes, you ask what would:

```text
$ wisp plan
  + agent/reviewer  (new)
  + crew/ada  (new)
  + trigger/review-prs  (new)

  3 to add, 0 to change, 0 to remove, 0 unchanged
  ! wakes ada by itself on pr.opened (review-prs)
```

`wisp apply` makes it so. Later, someone lowers the reviewer's effort, and the plan shows just that:

```text
$ wisp plan
  ~ agent/reviewer
      effort: "high" → "medium"

  0 to add, 1 to change, 0 to remove, 2 unchanged
```

## Why do it

- **Changes get reviewed.** A new instruction or a wider permission shows up as a diff in a pull request, not as a quiet edit in a settings page.
- **You can go back.** When an agent starts behaving badly, the history shows what changed and when. Revert it.
- **Everyone has the same agents.** A teammate clones the repo and gets the same reviewer, with the same rules.
- **Drift shows.** If someone changes an agent by hand, comparing it with the file reveals it.
- **Agents can help.** An agent can propose a change to its own setup, and a person decides whether to merge it.

## What goes in the files

| Part | What it says |
|---|---|
| Model and tool | Which agent runs, on which model, with how much effort |
| Instructions | Its role, its rules and what good work looks like |
| Permissions | Whether it may edit files or only read them |
| Tools | The skills and MCP servers it can use |
| Triggers | What starts it: a schedule, a new issue, a failing check, a message |
| Limits | Budgets, how often it runs, and when it needs your approval |
| Workflows | How several agents hand work to each other |

Keep secrets out. A file should name a secret, never contain one.

## Is AGENTS.md agents as code?

Partly. [AGENTS.md](https://agents.md) tells any coding agent how to work in your repo: how to build, how to test, which style to follow. It's in version control, so you get review and history.

It doesn't say which agents exist, what wakes them or what they may spend. The two work well together: AGENTS.md describes the project, and your agent files describe the agents.

## Ways to do it

| Approach | Good for | Examples |
|---|---|---|
| Instruction files | Giving any agent the same project rules | [AGENTS.md](https://agents.md) |
| Agent files for one tool | Specialised helpers inside that tool | [Claude Code subagents](https://code.claude.com/docs/en/sub-agents) |
| Declared setup for coding agents | Agents, triggers and limits that work on your repos | Wisp Agents, [Ellipsis](https://www.ellipsis.dev/docs/agents-as-code), [Warp Factories](https://www.warp.dev/blog/software-factory-as-code) |
| An SDK or a program | Agents that are part of your product or platform | [ElevenLabs](https://elevenlabs.io/docs/eleven-agents/customization/agents-as-code/agents), [Pulumi](https://www.pulumi.com/docs/ai/agents/as-code/) |

A declared file is easy to read and to compare. A program can branch, loop and compute. If you find yourself building an `if` statement in YAML, you probably want the program.

## When it isn't worth it

If you're the only one using an agent, and you start it by hand, a good AGENTS.md is probably enough. Files start to pay off when agents run without you, when a team shares them, or when a mistake would cost something.

## How to start

1. **Write down one agent you already use.** A reviewer is a good first one, because it only reads.
2. **Put the file in the repo** and open a pull request for it.
3. **Run it by hand** for a few days before you give it a trigger.
4. **Set a budget** before it runs on its own.
5. **Change it only through the file**, so the history stays true.

With Wisp Agents, the first two steps are:

```sh
npm install -g wisp-agents
cd your-repo
wisp init        # makes the .wisp/ folder
wisp plan        # shows what your files would change
wisp apply       # makes it so
```

It runs the coding agents you already have, such as Claude Code, Codex, Cursor and opencode, on your own plans. It's MIT-licensed and in alpha. It also keeps each task next to the code it wrote, so `wisp blame file:line` tells you which task wrote a line and what it was asked.

Next: [how the files work](/docs/concepts/formulas/), or [build a whole software factory this way](/docs/guides/declare/software-factory-as-code/).

## Common questions

### What is the difference between agents as code and infrastructure as code?

What the files describe. Infrastructure as code declares servers and networks. Agents as code declares agents. The habits are the same: files, review, a plan, then apply. One thing differs: the same agent file can still give different answers from run to run, so you also need tests, reviews and limits.

### Does the agent have to write code?

No. The phrase is about how you define the agent, not what it does. A support agent can be defined as code too.

### YAML, Markdown or a programming language?

Markdown suits instructions. YAML suits settings you want to compare and validate. A programming language suits logic. Many setups mix the first two.

### Is there a standard format?

Not for whole agent setups. AGENTS.md is a widely used convention for project instructions. Beyond that, each tool has its own files.
