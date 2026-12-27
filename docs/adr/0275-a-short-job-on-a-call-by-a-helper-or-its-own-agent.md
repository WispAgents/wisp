# ADR-0275: A short job on a call is a helper's, or its own agent's

Status: accepted, 2026-12-27. Builds on ADR-0242 (calls), ADR-0267 (a call's task goes on after it) and ADR-0269 (files on a call).

## Context

Settings, Calls had a row named *Who talks* whose value read *A quick one*. It was `call.model`, a free string, so pressing it
opened a text field. The owner took it for a choice about quick jobs, and wanted that choice: subagents, or the same agent.

There was no such choice: the agent on a call only talks (`StartArgs::talk`), in Plan, with `Read` and wisp's tools.

## Decision

1. **`call.jobs`** (`helper`, the default; `itself`): who does a short job. The default keeps ADR-0242's rule that the agent on a
   call is always free to answer.
2. **`StartArgs::works`**, beside `talk`, is what makes `itself` real. The run keeps its process and its call rules, and has its
   task's mode, folder and account. Claude Code gets Read, Edit, Write, Bash, Glob and Grep, none of its own agents or skills; other
   harnesses run in the task's mode instead of Plan. The project's trust, permission rules and hooks hold as in any task. Only the
   argument sets it: the slot written by hand is dropped, and it's gone once the call's task is put to work.
3. **Long jobs still go to a helper**, and so does one that changes files while a helper is at work.
4. **It only talks all the same** where its task is in Plan, and on a call with a crew member who works on another computer.
5. **It asks as its task would.** A call about a task is a side discussion, which is allowed everything unasked (ADR-0239); a call
   is not, as what it heard may not be what was said. What it asks stands in the call's list as *The agent on the call*, answered there with a press.
6. **`call.model` is a list** of the signed-in harnesses' models, named *Model on a call*. Empty is *Picked for you*.

## Consequences

- While the agent works it can't answer, and speaking over it stops the job: it answers, then goes on unless told not to. The
  setting says so.
- The model that does the job is the one on the call, at low effort, not the task's.
- A call's turn has no snapshot to go back to (ADR-0242), so a change made on one is undone with git.
- A project whose hooks or servers aren't trusted yet holds the call until you say, where one that only talks starts at once.

## Where it reaches

Desktop, web, iPhone and Android, from the one native UI; `wisp settings` and MCP by the setting's key. The terminal has no calls.
