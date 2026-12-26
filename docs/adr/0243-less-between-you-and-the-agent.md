# ADR-0243: less between you and the agent

- Status: point 7 accepted (owner, 2026-12-25); the rest proposed, for the owner's goal of wisp ahead of every rival on new
  tasks and follow-ups
- Date: 2026-12-25
- Supersedes: the default in point 1 of [ADR-0183](0183-a-tasks-harness-keeps-running-between-follow-ups.md)

## Context

Measured beside T3 Code, Paseo and Orca, with the same Claude Code, model, effort, MCP servers and repo, wisp was the
slowest on a new task and behind Paseo on a follow-up. The model's own time on a follow-up was the same as Paseo's; the
rest was ours:

- Claude planned the closing answer's blocks before it worked, and ran `git status` or `git diff` only to fill them.
- It called `wisp_tag` in a request of its own, for words the answer could carry.
- How to keep the task's Notes went in front of the user's first words, and the agent took it as part of the ask: a
  one-word edit took 4.5 s on average (32 runs), 3.5 s with the same text in the system prompt (16 runs).
- "Verify your work where it is cheap" had it run Node to check that one word.
- Each turn waited for nine git processes, one after the other, for its rollback checkpoint. In a new worktree one of them
  hashed every file again: the index is as old as the files, so git can't trust its stat cache (the racy-clean rule).
- `wisp "…" --agent claude` waited about 0.5 s for the checks of every CLI on the computer before it made the task.
- Claude Code's own question tool, `AskUserQuestion`, was missing from wisp's runs: without a permission prompt tool it
  isn't offered. Sessions without it wrote each shell command about 0.4 s later, all through the session (65 of 72
  against 28 of 72 with it; 13 of 14 with only that tool taken out again): 1.2 s on a small function with its tests.
  The wait is on the model's side and the requests are otherwise the same; why the tool list decides it isn't known.

## Decision

1. **The chat instructions open the answer's part with when to write it**: once the work is done, without planning it
   while working, and running nothing only to fill it (wisp has the edits).
2. **A first answer's block carries the task's `tags`.** With blocks on, chat mode no longer asks for a `wisp_tag` call. The
   tool stays, and report and plain mode still ask for it.
3. **What holds for the whole task goes in the system prompt**, not in front of the first message: `PromptPart::part_with`
   hears how the harness names wisp's tools, and `wisp.threads` says there how to keep the Notes. The Notes themselves still
   come with each follow-up.
4. **Checks are as big as the change can go wrong.** Tests, type-check, lint and build as before; a small edit that can be
   seen to be right needs no run of its own.
5. **A checkpoint asks git less.** A folder's first one is one `git status`: a new worktree is clean and HEAD is its
   checkpoint. Later ones read the git dir, HEAD and its tree in one call, beside the turn's own read of HEAD.
6. **A refreshed copy of the index** (`wisp-index` in the checkout's git dir) is made in the background 1.5 s after a
   snapshot, and is what the next ones start from while the user's index is unchanged. It holds what the user's index holds,
   never what a snapshot added.
7. **An agent stays up between your messages by default** (owner, 2026-12-25: "wisp should keep Claude running between
   follow-ups by default"): `runtime.keepRunning` is on unless switched off. A follow-up reached Claude in 0.10 s instead of
   0.33 s. It costs memory, 200 to 400 MB for each Claude Code kept, 8 at most; ADR-0183's rules for letting one go stay.
8. **Claude Code has its own question tool in Full auto too.** The run passes wisp's `approve` as its permission prompt tool,
   as Edits does, so `AskUserQuestion` is offered; its call arrives there and is shown as wisp's question card, one per
   question, and the answers go back to it. Full auto still shows no permission cards: what Claude Code refuses there stays
   refused. A /btw, a look at a run's context and a side discussion don't get it, and `EnterPlanMode` and `ExitPlanMode` are off.
9. **A launch from the command line waits for no CLI's own checks.** `wisp "…" --agent claude` asks `runtime.agents` with
   `known`, which answers from what was last seen and detects nothing. It had every CLI asked again (`codex login status`,
   `grok models`) before the task was made: about 0.5 s, only to check a name.
10. **A new worktree's files are written by four git workers** (`checkout.workers`): 0.20 s instead of 0.25 s for 2,003 files.
11. **The next turn's checkpoint is made as a turn ends**, while nobody waits. The snapshot keeps its own index
    (`wisp-last-…` in the checkout's git dir), and the next one first asks git, in one call beside the read of HEAD, whether
    anything differs from it. Nothing: the same commit is the checkpoint. And history finds a folder's repo by its `.git`
    instead of asking git. A follow-up to a running Claude Code reached it in 0.05 s instead of 0.09 s (Paseo: 0.07 s).
12. **A task with no Notes is reminded of them from its seventh message, not its third.** The system prompt asks for them
    already. In front of a short question the reminder had Claude Code write 74 more tokens (128 replies from the same
    sessions, half with it; 95 %: 57 to 91), about 0.3 s.

The turn still waits for its checkpoint: an agent that edits first would leave a rollback with its own edits in it.

## Edge cases

| Case | What happens |
|---|---|
| The user stages, commits or checks out | Their index changed: the next snapshot starts from it, and a new copy is made |
| A file in the last snapshot is ignored since | Not in the next one: the copy never had it |
| `status.showUntrackedFiles no` in the user's config | The status asks for untracked files itself |
| The copy can't be made (a read-only git dir) | Snapshots start from the user's index, as before |
| Anything edited, added or removed since, HEAD moved, or the user's index written | A new snapshot, as before |
| A file only `.git/info/exclude` or the global excludes ignore since | The checkpoint still has it until something else changes |
| The last snapshot is over a day old | A new one: `git gc` may drop a commit no branch has after two weeks |
| The server was restarted | A new one; the index the old server left is removed |
| The worktree is removed | The copy goes with its git dir |
| An `AskUserQuestion` question is left unanswered | The agent is told to use its best judgment, as with `ask_user` |
| Several of its options can apply | The card says so, and takes them typed |
| A subagent | Its lead's Notes as before; it isn't told to keep its own |
| A harness with no system prompt flag | It hears the system prompt ahead of its first message, as before |
| The answer has no tags, or a turn that isn't done has some | The task's tags stay as they are |
