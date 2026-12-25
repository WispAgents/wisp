# ADR-0240: what's at work turns over

- Status: accepted (owner, 2026-12-25: from three motions drawn at their real size, one task and six at work, "do half turn,
  make sure to be everywhere")
- Date: 2026-12-25
- Supersedes: points 2 and 5 of [ADR-0236](0236-nothing-turns-the-live-line-has-the-light.md) (the mark holds still), and its
  first where it says one thing moves in a view. The rest of it stands: the light on the live line, words instead of a
  mark where they say it, a pressed button's dimmed words.

## Context

ADR-0236 took the turning ring away because it was everywhere and never stopped. The still half-full circle that replaced it
doesn't say that anything goes on in a list. The owner picked a motion that mostly rests.

## Decision

1. **The half-full circle makes a half turn, 0.6 s, slow at both ends, every 2.4 s.** Three quarters of the time it rests.
   Shape, size, colour and places are the same as before.
2. **Every one in sight turns together.** Six rows at work are one movement, not six.
3. **Where:** the native app, so phones and the browser too (`turn.rs`, `ui::at_work`), the web kit (`AtWork`), the TUI
   (`G::half`: `◐ ◓ ◑ ◒`) and wisp for Chrome. What waits on you, stopped or finished holds still.
4. **It costs what it draws.** Native: one angle all marks read, moved by a timer that sleeps through the rest and stops with
   none in sight or the window behind another. Web: the browser turns the whole mark by itself. TUI: two frames every 2.4 s.
5. **Reduced motion:** it holds still.

## Edge cases

| Case | What happens |
|---|---|
| The last task ends, or the window goes behind, halfway through a turn | The turn finishes, then the timer stops |
| A task starts while others run | Its mark turns with theirs |
| The computer slept | One turn when it wakes, not one for each it missed |
| A dumb terminal | `~`, still, and no frames for it |
| `wisp` printing in a shell | `◐` as before: it's printed once |
