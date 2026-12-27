# ADR-0295: Calls in the sidebar

- Status: accepted
- Date: 2026-12-27
- Source: owner, 2026-12-27: "add also an item instead of Search called Calls, find a new place for search, as it's not really an
  item, maybe next to the collapse button in sidebar"; "the tabs in call should have a + button"; "when no calls we should provide
  the options to call a crew member or call an agent in a project". Of three mocks (`design/mockups/calls-page/`: + as a tab, a page
  of calls, faces) they picked the first.
- Changes ADR-0276 §3: a call's page has its tabs with one call too, as + is there.

## Decision

1. **Calls has Search's place in the sidebar**, once calls are on. It goes to the call you're on. With none, or all on hold, it's a
   page that says whom you can call: nothing opens the microphone by itself. It says *1 needs you* when a call waits for an answer.
2. **Whom to call**: your crew, and your projects, the one worked in last first. A press calls. An agent in a project is the one
   picked at the head of the list: at first New task's, else the first you're signed in to. Picking there doesn't change New task's.
   With no crew or no projects, the line there adds one.
3. **+ after the call tabs opens the same page as a tab, *New call*.** The call you're on goes on until you call: then it's on hold
   (ADR-0276). ✕ goes back to it. On a phone your calls are one number beside it. With large text
   on a phone there's no room for +, and Calls has it.
4. **A member you have a call with is that call**, not a second one. An agent in a project is a new one each time.
5. **There's no small window over this page**: your call is a tab on it. In another app it still is.
6. **Search is an icon beside what puts the sidebar away**, and stays there once it is. A phone has no bar over its list, so there
   it's beside New task. ⌘K is as it was.
7. **While a call has the page, Calls is marked in the sidebar and not its task.** A press on the task's row shows its conversation.

`/calls` is its address. The TUI and the CLI have no calls.
