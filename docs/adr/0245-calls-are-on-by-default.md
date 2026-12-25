# ADR-0245: Calls are on by default

- Status: accepted
- Date: 2026-12-25
- Source: owner, 2026-12-25: "Make call by default please". Changes point 11 of ADR-0242 ("Off by default"), and is an
  exception to D-0023 (new integrations ship off).

## Decision

1. **`call.on` is on unless turned off.** *Call* stands beside Dictate on every wisp that has the plugin. Someone who
   turned calls off keeps them off: only the default changed.
2. **Nothing runs until Call is pressed.** The voice engine starts, and its models download (about 350 MB), at the first
   call and never before, so an idle wisp costs what it did. The microphone is asked for then too.
3. The rest of ADR-0242 stands: the secret line, permissions pressed and never spoken, voice worked out on wisp's computer.

## Consequences

- A wisp on a server (a grid box) shows Call too, and a call there uses that server's processor and disk.
- Measured on macOS only: no call yet on a real phone, nor on Windows or Linux audio. What fails there says so on the call;
  Settings, *Calls* turns the button off.
