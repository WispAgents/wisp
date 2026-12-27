# ADR-0270: A call's jobs are its task's helpers, and it waits for them after you hang up

- Status: accepted
- Date: 2026-12-27
- Source: owner, 2026-12-27: "The idea is when I hang up it becomes a normal task", and that the helpers of a call aren't
  shown in the call's task.
- Goes on from ADR-0267. Changes ADR-0242 §0 ("its helpers go on, and their results land in the task") and ADR-0251 §3 ("Its
  jobs are tasks, as before").

## Context

- **They weren't shown.** On a call from New task the first job was made a task apart, and every later one a helper of that
  first job. Nothing pointed at the call's own task until you hung up, and then as a side discussion of the first job. The app
  shows who helps a task by `parentId`, so the call's task had nobody.
- **Nobody heard how they ended.** The call's agent stops as you hang up. The runtime reports back only on jobs a lead handed
  out itself (`delegations`), so no agent was woken, and an app says nothing of a helper's end, since its lead is the task you
  follow.
- **The phone heard too much.** A `finished` notification went out for every turn that ended: each helper's, a lead's that
  still waited, each answer on a call.

## Decision

1. **Every job of a call is a helper of the task that has the call**: the one it's about, else the call's own, the first job
   too. That is `parentId`, so every place that shows subagents shows them, while the call goes on and after.
   - A project's worktree default still holds for the first job, as before.
   - A crew member's job stays the member's own task. It keeps the call it was given on (`ext["wisp.call"].from`, on the row
     `calledFrom`), and the app shows it among the call's helpers too.
   - Calls from before: the row says which task the first job began, and that one is shown as the helper.
2. **As you hang up, what isn't over is left to that task** (`runtime.waitFor`). It is owed as a subagent's report is: the task
   stays in Working, its agent gets each report as it comes and says how it went, and a restart picks it up. What the call's
   agent was already told isn't sent again. A job that never started is reported as failed, with why.
   - It goes through the queue the jobs go through, so one still being made has its task by then.
   - Unlike a subagent's, these are owed though the task's last turn was stopped: hanging up stops it. A Stop of yours after
     that drops them and stops the jobs, as for any lead.
   - A call about a subagent or a side discussion leaves them to the task on top, which can wait.
   - Only wisp.call asks for it; agents have `runtime.delegate`.
3. **You're told once, by the task you follow.** A job somebody waits for says so on its row (`reportsTo`) until its report is
   in, and `turn.ended` says `untold` for one that is no news by itself: a helper's, a lead's that waits, an answer on a call.
   A notification that names a trigger still hears of every end.
4. **A helper's question is told**, on the desktop and in the phone's app as the phone's push already did: nobody else can
   answer it. Not while you're on the call, which says it aloud and has it on its card.

## Consequences

- The first job of a call from New task has no line of its own in the list: it's in the call's task.
- A crew member's job that waits its turn, or runs on another computer, isn't waited for: it's told on its own, as before.
- If wisp stops in the middle of a call, the jobs still show under its task, but that task doesn't wait for them.
- Reaches the desktop, the web, iPhone and Android (one app), the TUI (helpers under their lead; it has no calls) and every
  channel and webhook a notification goes to.
