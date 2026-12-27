# ADR-0271: Pick the voice of a call, and hear it first

- Status: accepted
- Date: 2026-12-27
- Source: owner, 2026-12-27: "I don't have an option to change the voice talking to me in the call. I don't see it in
  settings anywhere." Extends ADR-0246 (a crew member's voice), which had no setting for every other call.

## Decision

1. **`call.voice` is a setting**: one of the twelve in `wisp_call_api::VOICES`, Marius by default. It is what every call
   speaks with, and a crew member with no voice of their own.
2. **A voice is heard as it's picked.** `call.sample {voice}` has the wisp say one sentence with it and gives its sound; the app
   plays it without the microphone. It takes only an id from the list: the voice's program would fetch any address it's given.
   Here no other voice stands in for one that can't be had.
3. **On a call the voice is in its top bar.** `call.voice {line, voice}` changes it from the next sentence. The app keeps it for
   the next call too: as the member's own when a member was called, else as the setting, on the wisp the call is on.
4. **On a call the sample plays through the call's own speaker**, so the microphone knows it for the app's own sound.
5. **The voice stays loaded for a minute after a sample**, since whoever tries one tries the next. It then goes, as after a call.
6. **Calls is a page of Settings**, not the last group of General, where it was below the fold.

## Where it reaches

The desktop app, the browser, iPhone and Android: Settings, Calls; a crew member's *Edit*; the call screen. `wisp.yml`
and the settings tools have `call.voice`. The terminal has no calls. The two new commands are `uiOnly`: both need the user's speaker.

## Consequences

- The first sample on a computer that never had a call downloads the voice. After 45 s it says so; the download goes on.
- The phones need a new build of the app: playing without the microphone is their own code.
