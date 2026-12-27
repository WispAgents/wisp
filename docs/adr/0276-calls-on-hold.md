# ADR-0276: A call goes on hold while you're on another

- Status: accepted
- Date: 2026-12-27
- Source: owner, 2026-12-27: "i want to be able to jump between calls without losing the other calls". Of two mocks
  (`design/mockups/call-hold/`: tabs at the top, rows over Hang up) they picked the first: "Build A, the tabs at the top, with
  the hold behaviour you described, on every frontend".
- Changes ADR-0251 §6 ("One call at a time"): Call elsewhere no longer asks you to end the first.

## Context

The app had one call. Call on another page asked: back to that one, or hang it up. So a question to a second agent cost you the
first, with what its agent knew of the talk so far.

## Decision

1. **One call is live, any others are on hold.** Call on another page, or a press on a held call, holds the one you're on, with
   no question. There's one microphone: a call lets go of it and of the speaker before the next has them.
2. **On hold a call hears nothing and says nothing** (`call.hold {line, on}`). What you were half saying isn't sent. The voice
   stops where it was and goes on from there; an answer that comes meanwhile, helpers' news and files wait, and are told as
   you come back. Its helpers go on, and its line stays open.
3. **They are tabs at the top of the call's page**, in the order they began, so none moves as you switch: the live one with its
   time, the others with *On hold*, or *Needs you* in the asking colour. What doesn't fit is behind *N held* (a phone's line has room for the mark and the number): with one there a
   press goes to it, with more it opens a menu. A phone has the live one and that number. With one call there are no tabs.
4. **In a small window** (the desktop's, the app's own, a phone's bar) a number says how many are on hold, and a press goes to
   the next: one that needs you first. You stay on the page you're on.
5. **A held call's own page is its conversation**, with a line over the box: *On hold*, Resume, Hang up. Call there takes it up
   rather than starting a second. In the list its row says the same.
6. **Hang up ends the call you're on and no other.** The small window then shows one that's on hold, with Resume in place of
   Mute. Nothing opens the microphone but a press of yours.
7. **Nothing new ends a call.** A closed app still ends all of its calls after 20 s (ADR-0242).

## Where it reaches

One app draws desktop, web, iPhone and Android. A browser is asked for the microphone again as you switch, in the press itself;
refused, that call stays on hold. The TUI and the CLI have no calls. `call.hold` is `uiOnly`: only the person on the calls goes
from one to another.

## Edge cases

| Case | What happens |
|---|---|
| Held before its wisp answered | held as it answers; its hello waits for you |
| Hold and back again at once | the two commands may land in either order: the last thing you did is said again |
| Sound still on its way as a call goes on hold | the wisp drops it: it was said to another call |
| The line of a held call breaks | it's asked for again as ever, and the call is still on hold |
| A held call ends by itself | it says so with its name, and the one you're on goes on |
| Two calls have the same helper | each says what it asks; the answer is one |
| The app is newer than the wisp | the wisp doesn't know `call.hold`: the call is muted there, and what it says waits in the app |

## Consequences

- Each call keeps its agent's process and its ear in the voice engine for as long as it's on hold.
- No setting: nothing changes until you call a second time.
