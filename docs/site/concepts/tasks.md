---
title: Tasks
description: What a task is, its turns, its modes, its worktree, its answer, and how it ends.
sidebar:
  order: 2
---

A **task** is one piece of work for one agent. It has a prompt, a project (the folder it works in), an agent and
a model, and a mode. It runs in **turns**: your first message is the first turn, each follow-up is another.

## Modes

| Mode | What the agent may do |
| --- | --- |
| Plan | Read and run commands to look around. No file edits. |
| Edits | Change files. Anything else asks you first. |
| Full auto | The whole job, without stopping to ask. |

Change the mode for the next turn from the reply box (Shift+Tab), or `wisp reply <id> --mode edits "…"`.

## The worktree

With **Worktree** on (the default, Settings → Worktrees → **A worktree for each new task**), a task gets its own git worktree and branch, made from
your project's base branch. Your checkout is never touched, and several tasks can change the same repo at once.
Wisp Agents cleans up idle worktrees after a while (7 days by default), but never one that holds changes or commits that
exist nowhere else.

## The answer

An agent Wisp Agents runs ends its turn with a short structured report: what it did, the diff, the tests it ran, a live
preview, questions for you, suggested next steps. Wisp Agents draws each part as a card
([answer blocks](../../reference/answer-blocks/)), so you read the result, not the whole conversation. The full
steps are one click away (*Worked for …*, above the answer).

## While it works

- **Follow up** at any time. While it works, **Steer** gives it to the agent now and **Queue** keeps it until the turn ends.
- **Ask on the side** (`wisp btw <id> "…"`) without interrupting.
- **Stop** ends the turn. Queued follow-ups stay.
- A task that needs you (a question, a permission, a usage limit) moves to **Needs you** and, if you set it up,
  tells your phone.

## Goals

Give a task a **goal** ("all tests pass") and Wisp Agents keeps sending it back after each turn until judges agree the
goal is met, or it runs out of rounds and asks you. Judges can be other agents and harnesses. See
[Keep going until it's done](../../guides/run/goals/).

## How it ends

**Open pull request** commits, pushes and opens one; **Merge** squash-merges it. **Settle** closes the task.
In a repo with a `.wisp/` folder, a finished task can be [saved to the repo](../wisp-folder/).
