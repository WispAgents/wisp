# ADR-0292: All your calls can be on hold

- Status: accepted
- Date: 2026-12-27
- Source: owner, 2026-12-27: "i should be able to put an active call on hold, so i have all of them on hold without hanging up".
- Changes ADR-0276 §1: a call went on hold only as you took up another.

## Decision

1. **Hold is beside Mute** on the call's page, on its line over the box, in its small window (the desktop's and the app's own) and
   on a phone's bar. It uses `call.hold` as it is: the wisp doesn't change.
2. **No other call takes its place.** The microphone and the speaker are free, and the small window stays with *On hold*, Resume and
   Hang up, as after hanging up with others on hold.
3. **Its page becomes its conversation**, as any held call's is (ADR-0276 §5).
4. **What the agent put on the screen isn't in a held call's small window**: a choice pressed there would reach nobody. What a helper
   asks still is, and can be answered.
5. **Where there's no room it isn't there**: the line over the box and the bar on the narrowest phones, and with large text. The
   call's page always has it, and on a phone where the call stands is a line of its own over the buttons.
6. The TUI and the CLI have no calls.
