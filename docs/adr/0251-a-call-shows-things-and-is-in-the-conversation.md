# ADR-0251: A call shows things, and is in the conversation

- Status: accepted
- Date: 2026-12-26
- Source: owner, 2026-12-26: "make it possible for agents in the call screen to put blocks, like links, another task opened
  etc. make sure matching the vibe, name the tool put_in_screen"; "whenever i start a call a new task will be created for the
  call so i can see it directly"; "when i minimize the call it should go the call screen directly"; "call should not be a
  side conversation, it should be in the main as a continuation". Asked where a call from an existing task goes: "In that
  task's own conversation: what you both say appears there live, as the next messages, with no separate row".
- Also the owner, the same day, after a call from the homepage looked like one in the task they went to: "make sure we have
  an indication somewhere that a call is happening maybe a separate window like messenger where user can hang up and go back
  to that task"; "show the user that he has already a call going and choose to hang up on the first one to start the new
  call". Of four mocks for the first and two for the second they picked the small window and the question in the middle of
  the page: "do A with 1, make sure i can move it and resize it".
- Changes ADR-0242: point 1 ("everything else is on screen only"), "From New task, the first job starts the task" as the
  call's place, and point 5's *Back to the task*.

## Context

The agent on a call was told that what it writes outside `<say>` is on the user's screen. The call's page showed only the
words spoken, so an agent that wrote three map links said "I've put the links on your screen" to someone looking at nothing.

A call was also hard to find: a side discussion of its task, or, from New task, a task left out of the list, made only once
the voice had loaded.

## Decision

1. **`put_in_screen`** is the call's agent's second tool. It takes up to six blocks and they stand on the call under the
   line that moves. What one answer puts there stands together; the next answer's takes its place, and an empty list clears it.
   - The blocks are wisp's own, drawn as an answer has them, and `link` (`url`, `title`, `note`), which only a call has:
     https and http only, with the site named. Links and tasks are lines like the helpers', not cards.
   - The agent picks how it stands to the words (`layout`), by what it shows: `side`, the default, beside them (a sheet under
     them on a phone or in a narrow window); `full`, with the page to itself and the words as subtitles, for a picture or
     a large chart; `below`, under them, for a line or two. The owner, shown the three: "let the agent decide, by default side".
   - Nothing that answers for the user goes there (question, actions, next): the agent asks aloud, and a permission stays on
     its own card (ADR-0242 §4). Pages and small apps stay in answers.
   - Only what the tool put there is on the screen, and the agent is told so.
   - It gets `wisp_sessions` too, to find the task the user names. It only reads.
   - A task there is read live: its state, and what it does now, asks, or ended with. The agent adds only what's worth
     knowing beside that.
   - What was shown is kept in the call's messages, a link as markdown, so every place that reads an answer reads it.
   - An answer is kept as the words said aloud, then what was shown. What the agent wrote beside them wasn't heard by
     anyone, so it isn't read there either.
2. **A call from a task is in that task's conversation.** What you both say goes on there as it's said, in order with the
   task's own messages. It has no line in the list and isn't among the side discussions. The five latest calls are read
   there at once; an older one is a line that opens in place.
   The agent on the call is still its own (ADR-0242 §0), so it's always free to answer. The task's agent wasn't on the call,
   so it reads what was said ahead of the next message (the last 6,000 characters), once.
3. **Any other call is a task of its own**, from New task or to a crew member. Its task is made before the voice loads, so
   it's in the list as you press Call and you land on it. It's named after the first thing you say. After End it stays until
   you settle it, as a finished task does; one that never connected leaves the list. Its jobs are tasks, as before.
4. **Minimize goes to the call's conversation**, with the call on its line over the box. It never takes you elsewhere.
   While the call is on, its task counts as at work, though its agent is done after each answer: nothing offers to settle
   it or to bring it back.

5. **On any other page the call is a window of its own**, never a line over that page's box, which read as a call in it. It
   says what the call is about, how long it's been and where it stands, with Mute, End and the way back. It's dragged by any
   part of it and grows from its sides and lower corners; taller, it shows what's said and what's on the call. It stays where
   you left it for the next call, and always inside the app. On a phone it's a bar over the page, which covers nothing.
6. **One call at a time.** Call, while another goes on, asks first: back to that one, or end it and call here.
7. **The call reaches your other tasks.** Its agent reads them (`wisp_sessions`, `wisp_session`), and `hand_off` takes a
   task's id: what you say goes there as a follow-up, behind what the task is doing, and the task is on the call from then
   on, with its state and its answer. It goes as *Tell the task* always did, so it doesn't need the switch for agents'
   messages between tasks (ADR-0184): you asked for it, aloud. One that waits for your answer isn't answered for you.

## Consequences

- A stream event more (`screen`), which older apps ignore.
- The call's agent starts while the voice downloads the first time: its hello waits until the voice can say it.
- You can't type in a call that was a task of its own once it's over: its agent only talks.
- The TUI has no calls. It lists a call's own task with the others and shows what was put on the screen as an answer's blocks.
