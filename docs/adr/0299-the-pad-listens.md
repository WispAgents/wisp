# ADR-0299: The Pad listens: a voice note, or a call you're on, becomes a note with things to do

- Status: accepted
- Date: 2026-12-27
- Source: owner, 2026-12-27: "have a way to listen to microphone or calls in Google Meet (or other call tools), then it will show
  up as a voice note or meeting note, then user can right click to do stuff from it". Shown the mocks in
  `design/mockups/pad-listen/`: "Both: the note opens in place with its things to do, and pressing it opens its page with what was
  said"
- Extends: ADR-0278 (the Pad), ADR-0292 (the speech model that hears you), ADR-0296 (a service in the cloud hears you with your own key)

## Context

What to do next is often said, not written: in a call, or on the way to the desk. It reached the Pad from memory, if at all.
Tools that take notes in a call join it as a guest or send it to a service, and none knows the project the call was about.

## Decision

1. **A note is a line of the Pad**, of a new kind: `heard` on the line says what it was (voice or meeting), how it stands
   (listening, being read, ready, unread), what it came to, what was decided and what's to do. Its place, undo, and tasks are a
   line's. What was said is in a table of its own, `pad_said`, read with `pad.said`, so the list stays light.
2. **The app listens, wisp hears.** The app takes the sound of this computer, cuts it where nobody speaks and sends the parts to
   the same speech recognition as dictation and calls. It goes nowhere else: with the engine on the computer nothing leaves it;
   with *What hears you* set to a service (ADR-0296), the sound goes to that service, as it does when you dictate.
3. **A meeting is two sounds**: the microphone is *You*, what the computer plays is *Them*. No bot joins, so any call tool works,
   and nobody's name is known. Without headphones the microphone hears them too: a line of yours that says what they said within
   3 seconds is dropped.
4. **Sound is never kept.** It's text, or it's gone.
5. **It listens only when you press.** While another app uses the microphone, wisp offers to listen (`pad.offer`), reminds you to
   tell the others, and does nothing until you press. A call you didn't answer the offer for isn't offered again. Listening to a call it
   noticed ends with that call; anything else ends when you stop it, or after 12 hours.
6. **An agent reads it once it's over**: one short read-only run, as *Ask* on the Pad (ADR-0278 §4), an hour of speech at a time.
   What was said is data in that question. Each thing to do points at the line it was said in, and one that points nowhere is
   dropped. Nothing runs until you press it.
7. **A thing to do is taken, not moved**: run as a task or kept as a line, it leaves the note's list; undo gives it back. Only the
   wisp writes what a note says; a client may only say which things were taken.
8. **Off until switched on** (`pad.listen`), as every new thing (D-0023).

## Where it reaches

| | Voice note | Meeting note | Offers when a call starts | Reads and uses notes |
|---|---|---|---|---|
| macOS 14.6 and later | yes | yes | yes | yes |
| Windows | yes | yes | yes | yes |
| Linux | yes | yes, with PulseAudio or PipeWire | yes, on X11 | yes |
| iPhone, Android, browser | yes | no: they don't give an app the sound of another | no | yes |
| `wisp pad`, TUI | no | no | no | yes: `wisp pad said 3` |
| Agents, by `wisp_pad` | no | no | no | yes, with `note` |

## Edge cases

| Case | What happens |
|---|---|
| The app is closed or crashes while it listens | what was heard is kept; after 2 minutes without it the note ends and is read |
| wisp restarts while a note is read | it's read again from the start |
| Nobody said anything | the note is taken away, and it's said |
| No agent could read it | the note stays with all that was said, says why, and *Read it again* asks once more |
| The system refuses the microphone or the call's sound | it says which, and where to allow it |
| You dictate, or call an agent, while it listens | both hear you: pause the note to leave that out |
| Other sound plays during a meeting note | it's heard as *Them*: a computer plays one mix |

## Consequences

- The Mac asks for a second permission, *System Audio Recording*, the first time a meeting is listened to.
- Reading a note costs one short run on the agent the Pad asks, and one more per hour of speech.
- Recording others without telling them is against the law in places. wisp says so where it starts, and can't check it.

