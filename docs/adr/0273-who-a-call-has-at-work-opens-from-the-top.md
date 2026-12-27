# ADR-0273: Who a call has at work opens from the top of its page

- Status: accepted
- Date: 2026-12-27
- Source: owner, 2026-12-27, on a call: the call's screen should "show any helpers the agent talked to, or tasks created by the
  agent I'm talking to in the call, in a small UI that is expandable, so I can see it anytime without needing to ask the agent".
  Of two mocks (a line over Mute and End, a button at the top; `design/mockups/call-helpers/`) they picked the second: "I like B".
- Changes ADR-0251: who is at work is no longer listed under what the agent put on the screen.

## Context

The helpers of a call were rows after its blocks. With a page or a long diff on the screen they were below the fold, a helper
that was also put there as a `task` was left out of them, and nothing said which rows were tasks of yours that only got a
message. So people asked the agent.

## Decision

1. **A button in the call's header**, beside Minimize: how many tasks the call has, or in the asking colour how many need you.
   A phone has the number alone, and Minimize is its icon there. With nobody at work there's no button.
2. **It opens a list** of everyone the call gave work or a message to: those that need you, those at work, then what's over,
   each as it came. A row has the name, how long since it changed, and what it does now, asks, or came to. Pressing one goes to
   its task and the call goes on. The list has them all, also one the agent put on the screen itself.
3. **Where:** from 900 px of page, a column beside the rest, which gives up that width. Below that it opens over what's shown,
   never over what's said, the answers to a helper's question, or Mute and End. Escape shuts it before it minimizes the call. It's shut when a call begins, and
   stays as you left it while the call goes on.
4. **With nothing on the call's screen**, the rows stay under the words as before while the list is shut: there's room, and you
   see them without a press. They are never in both places.
5. **Answers stay under the words** (ADR-0251). The list says what's asked; it has no buttons of its own.
6. **`Helper.theirs`** on the call's stream (additive, left out when false): a task of the user's that was there before and got a
   message. Until it says what it does, its row says that it got one. An older app ignores it; an older wisp doesn't send it.

## Where it reaches

One app draws desktop, web, iPhone and Android. The call's small window and the phone's bar over other pages are as they were:
the window lists who is at work when it's pulled taller. The TUI and the CLI have no calls. The agent needs no new tool: it
hears the same in `[helpers]`.

## Edge cases

| Case | What happens |
|---|---|
| All are over | the button stays, with a quiet tick; the rows say how each ended |
| The task isn't in the app's list yet | the row says its state in a word, and has no time |
| More than fit | the list scrolls |
| The task the call is about is at work | it's in the list; pressing it minimizes the call, which is in that task |

## Consequences

- The rest of the call's page is laid out for the width it has left, and what the list may lie over goes through `under_list`:
  a new layout of the page has to keep both.
- No setting: it's a part of the call's page, which has its own switch (ADR-0245).
