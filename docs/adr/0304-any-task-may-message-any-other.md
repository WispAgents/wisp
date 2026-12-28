# ADR-0304: Any task may message any other, as often as it needs

- Status: accepted
- Date: 2026-12-28
- Source: owner, 2026-12-28: "tasks should not have any restriction sending messages for each other, right now sometimes i need to
  send a message or something"
- Changes: ADR-0184 §4 (its guards) and §5 (off by default)

## Context

ADR-0184 stopped a task that ran 3 turns in a row on other tasks' messages until the user wrote to it, and refused more than 10
messages an hour between two tasks, a subagent on either side, an archived task and a text over 20,000 characters. In three weeks
of the owner's own tasks each of these but the length was hit, the loop stop the most. Every time the user had to
write to the task, or carry the message.

## Decision

1. **No limit on how many, how often or how long.** The loop stop, the hourly limit and the length limit are gone.
2. **Subagents send and receive.** A message to one goes into its own conversation, as a follow-up of the user's does.
3. **An archived task comes back** with the message, as it does with a follow-up.
4. **On by default.** `runtime.taskMessages` stays as the user's switch to turn it off.
5. **What's still refused:** a message to itself, one with no words, a task that isn't on this wisp, and a channel's capped task or a
   read-only one sending. A capped task works on words from people who aren't the user, so it isn't let into the user's other tasks.

## Consequences

- Two agents can keep answering each other. The receiving agent is now told to answer only if an answer is needed, the user sees
  every message in both tasks and can stop either, and a budget or a usage limit holds a message's turn as it does any other.
