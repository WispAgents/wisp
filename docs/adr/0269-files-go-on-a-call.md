# ADR-0269: what you drop on a call, its agent and its helpers have

- Status: accepted
- Date: 2026-12-27
- Source: owner, 2026-12-27: "I want the user to drop files, so when I'm talking to it I tell it I dropped this file for you,
  do something with it, or a screenshot or something like that."
- Mocks: `design/mockups/call-files.html`, shots `design/mockups/call-files-*.png`; as built `design/mockups/built-call-files-*.png`.
- Builds on ADR-0242 (the call), ADR-0251 (its screen).

## Decision

1. **A file goes up as a message's does** (`POST /api/uploads`), then `call.give {line, files}` puts it on the call by its
   upload's id. The call's secret line is asked for, and the upload is read with the rights of the one who gives it.
2. **The agent gets it with your next words**, as an attachment of that turn, with a `[files]` line under them: name, type,
   path. "Look at this" and the picture arrive together. Given with no word for 3 s while nobody speaks, it's told by itself,
   and the agent answers what you had asked, or asks what to do with it.
3. **It looks for itself, and only looks.** On Claude Code a call's agent had no tools of the harness's own; it now has `Read`,
   for what's on the call. It's told to open nothing else, and that work on a file goes to a helper. The other harnesses read
   attachments already. The uploads' folder is among the run's from the start, so a file never makes the call's process start
   again.
4. **`hand_off` has `files`**: the names of those that go with the job. They're attached to the helper's message, whether it's
   a new helper, the task, another of your tasks or a crew member's job. A name that isn't on the call is refused, with those
   that are, so nobody is told to read a file they don't have.
5. **Two of one name are told apart** (`Pasted picture 2.png`), on the screen as in what the agent hears.
6. **They stand on the call's screen** over what the agent put there: a picture by its small self, which opens whole, any other
   file by its name, one on its way with the mark of work. The stream says them (`files`) and says them again on a new line.
7. **How they get there is the device's own way.** The call's page takes a drop anywhere on it and a paste; *Add files* stands
   with Mute and End, and on a phone offers Photos, the camera and Files. With the call folded or on another page, a drop on
   its line or its window (the one over your other apps too, ADR-0268) goes to the call, and one anywhere else to the prompt box, as before.
8. **What was given is kept**: in the turn it came with, and by name and path in what the task's own agent reads of the call.

## Consequences

- In a browser a file dropped or pasted on any page now reaches the prompt box too: only pasted pictures did.
- An older app ignores the `files` event. An older wisp refuses `call.give`, and the app says so.
- Nothing takes a file back off a call: say to leave it.
- The TUI has no calls (ADR-0251).
