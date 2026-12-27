# ADR-0267: A call that is over is a task like any other

- Status: accepted
- Date: 2026-12-27
- Source: owner, 2026-12-27, on a call's own task after the call: "the task created does not look like a task, where the follow
  up etc".
- Changes ADR-0251: "You can't type in a call that was a task of its own once it's over: its agent only talks."

## Context

A call from New task or to a crew member is a task of its own. Its agent only talks (`StartArgs::talk`): Plan mode, the harness's
fast model at low effort, none of the harness's tools. That is right while somebody waits on the line. After it, the page had no
prompt box, so what was said could only be read.

## Decision

1. **Hanging up puts the task to work.** wisp.call runs `runtime.putToWork`, which takes `talk` away and gives the task what New
   task would: its harness's picked model and level, and Auto, within its cap. A call to a crew member gets the member's model,
   level and mode. No agent may run it (`capabilities.json`).
2. **Its next turn is a new conversation, told what was said**, by the note a hand-off writes. The old conversation is the
   fast model's and holds a call's rules, and a harness without a system prompt flag hears wisp's own rules only as a
   conversation starts.
3. **The row says the call is over (`call.seconds`) once the task can be written to**, and the app shows the box from then on. A
   message sent in between would be stopped with the call.
4. **Calls left over are put to work as wisp starts**: those from before this, and one wisp stopped in the middle of.
5. **A call about a task stays as it is** (ADR-0251 §2): it's in that task's conversation, whose box is there already.

## Consequences

- The first message after a call costs a new conversation: the note is at most 24,000 characters.
- The task works in the folder the call was made in, not in a worktree of its own.
- A call may be made from the task again. It's then a call about that task, and the row still says it was one itself.

## Not chosen

- **Resuming the call's conversation:** cheaper, but Codex and others would go on by a call's rules.
- **Switching on the first message instead of on End:** the box would show the call's model and Plan until then.
