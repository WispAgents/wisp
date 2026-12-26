# ADR-0256: Edit from here takes the same task back to before a message

- Status: accepted
- Date: 2026-12-26
- Source: owner, 2026-12-26 ("let a wisp user rewind a chat in place"). Studied: T3 Code's "Edit from here"
  (`docs/user/composer.md`) and Paseo's Rewind (its CHANGELOG's fixes). With ADR-0051 (a task's topic), ADR-0096 (Fresh
  thread), ADR-0125 (the hand-off note), D-0023 (off by default), D-0056 (mocks).

## Context

wisp can undo the files since a message (`git.restoreTurn`) and fork a new task from a turn (`runtime.fork`). Neither
fixes a message you got wrong in the task you are in: the first leaves the agent believing in work that is gone, the
second leaves you with two tasks.

## Decision

`runtime.rewind {id, turnId, files?, stop?}` takes the conversation back to just before one of **your** messages and
answers its text and attachments, which the client puts in the prompt box. Setting `runtime.rewind`, off by default; the
commands refuse while it's off.

### 1. The agent always knows

What each harness can do, checked on the installed CLIs on 2026-12-26:

| Harness | Can its session be cut at a turn from outside? | What wisp does |
|---|---|---|
| Claude Code 2.1.358 | yes: `--resume <id> --fork-session --resume-session-at <message>` | **native** |
| Codex 0.177.1 | yes: app-server `thread/fork` with `lastTurnId` | **native** |
| opencode 1.19.6 | not from `opencode run`: `--fork` copies the whole session | told |
| Cursor 2026.12.02 | no: `--resume` only | told |
| Grok 1.0.112 | only in its own screen (`/rewind`); `--fork-session` copies the whole session | told |
| Antigravity 1.6.4 | no: `--conversation` only | told |
| Copilot (not installed here) | not known to; its driver has no fork | told |
| Any ACP agent | the driver starts a new session for a fork | told |

- **Native**: the next run works on a copy of the conversation that ends where the last turn that stays did. The original
  is never written to, so an undo resumes it whole.
- **Told**: the next run starts a new conversation, and the hand-off note (ADR-0125) tells it every turn that stays. The
  same way serves a native harness when its point can't be trusted: the last turn that stays ran on another harness, left
  no point (it failed before answering), or a **compaction** happened in what leaves (it rewrote what the point is in).
- **Fresh**: nothing stays (the first message): a new conversation.

Until a run has a conversation of its own, the task's `resume_id` is empty and the cut waits in its slot (`resumeFrom`,
`tellAll`). So a /btw, a terminal or a run that dies at once can't resume the conversation with what left in it.

### 2. What leaves is kept, out of the thread

The turns move from `runtime_turn` to `runtime_removed_turn` (migration 7), whole. Every reader of a task's turns, and
every client on its topic, released ones too, sees them deleted, with no filter anyone can forget. A mark on the turn was
turned down for that: some thirty readers in fifteen plugins would each need it.

- **Usage and cost** still count them (`turns_since`, the row's tokens and plan). They say nothing of the context size.
- **Their steps** stay in `runtime_event`. `runtime.removedTurns {id}` reads the turns, `.env` values masked.
- **`wisp blame`** goes by a commit's `Wisp-Task` trailer, so it still names the task. The repo's `.wisp/` transcript is
  saved again as the conversation now reads; the earlier one is in git's history.
- **`runtime.rewindUndo {id}`** brings them back, conversation included, until the next message is sent. That message's
  turn then says how many left (`rewound: {messages, at}`).
- **A task that moves takes them along** (`runtime.pack`, ADR-0203, ADR-0257): kept here from its sandbox or reopened in a new
  one, it can still undo. Without its conversation there it's told what stays instead of cut.
- Not carried: a task moved to another computer (`runtime.pack`) goes without them.

### 3. Files only when you say so, and only when nothing else is hurt

`files: true` puts the worktree back to git's checkpoint before the message. Offered only when all hold, else the reason
is shown (`runtime.rewindPreview`): the task has a worktree of its own; no other task that isn't archived works in it;
git still has the checkpoint; the branch still holds the commit it was on; no commit made since is pushed. The preview
lists the files and the commits that would go. The folder as it was is kept first, so the undo puts it back; if anything
changed there since, the undo leaves the files alone and says so. Outside git (a database, a deploy, ignored files)
nothing is undone.

### 4. Whole or not at all

What it's about to do is written on the task first; then the files go back; then the turns move. Files that can't go back
leave everything as it was. A restart in between finishes it at the next start.

### 5. Around it

`session.rewound {sessionId, since, at, undone}` tells the plugins that keep something the agent no longer knows:

- **Goal**: one at work is paused.
- **Notes**: a section the agent rewrote since reads as it did before; one you changed after stays yours. Undo puts it back.
- **Scheduled follow-ups** the agent set since are dropped. Yours stay.
- **Subagents** at work for a message that leaves are stopped, and those first made by one are no longer the task's.
  Their own tasks stay. **Side discussions** are yours and stay.

## Edge cases (each with its test)

| Edge case | What happens | Test |
|---|---|---|
| A turn at work | refused unless `stop`; stopped and waited for first | `rewind.rs` `a_turn_at_work_is_stopped_only_when_asked_and_what_waits_is_held` |
| Queued messages | stay, held; they go after the edited one | same |
| Subagents and side discussions since | subagents stopped, forgotten; side discussions stay | `helpers_a_message_that_left_made_are_forgotten_and_others_stay` |
| Commits since | leave the branch with the files; pushed: files refused | `real_git.rs` `what_a_restore_loses_…`; `files_go_back_only_in_a_worktree_…` |
| A shared folder | files refused, naming the other task | `files_go_back_only_in_a_worktree_of_its_own_that_nothing_else_uses` |
| A compaction since | told, not cut | `a_compaction_since_makes_it_told_not_cut` |
| Attachments | come back with the text | `from_the_first_message_nothing_stays_and_its_attachments_come_back` |
| A goal at work | paused | `serve_rewind.rs` |
| Notes and check-ins since | go back; dropped | `threads` `notes_go_back_…`; `serve_rewind.rs` |
| Two devices | the second is told the message isn't there any more | `a_second_device_asking_for_a_message_that_left_is_refused_and_changes_nothing` |
| A restart midway | finished at the next start | `a_restart_midway_finishes_it` |
| Files that can't go back | nothing changes | `files_that_cant_go_back_leave_the_conversation_as_it_was` |
| Not your message, a subagent's task, a call | refused | `it_is_off_by_default_and_only_your_own_messages_offer_it` |

## Where it reaches (ADR-0040)

The owner picked mock B (`design/mockups/edit-from-here-B-*.jpg`): a dialog with the files kept unless the other row is
picked, which names what is lost. The message's menu in the app (desktop, phones, browser) and in the browser UI,
`/rewind` in `wisp tui`, `wisp runtime rewind`, and MCP for the user's own harness. A task's own agent can't call it: taking a conversation back is the user's to do.
