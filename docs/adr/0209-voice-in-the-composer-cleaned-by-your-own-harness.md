# ADR-0209: voice in the composer, cleaned by your own harness

- Status: accepted
- Date: 2026-12-11
- Source: owner, 2026-12-11, pointing at T3 Code's voice input (x.com/maria_rcks/status/2131361663840632992):
  "implement this. Use user subscription to clean the text spoke"; then, from the mocks: "Build look A with engine E1
  (each platform's own recognizer), cleaned by runtime.quick."
- Mocks: `design/mockups/voice.html` (A, B, C; `?theme=dark`, `?only=A`), shots `design/mockups/voice-*.png`.

## Context

Until now only the Android app had a mic (F-comp-14: `frame/dictate.ts`, `dictate-run.ts`, `platform.dictation`, kit
`ReplyMic`), and it typed the recognizer's raw words as they came. The browser, the desktop app and the iPhone app had
none. A speech engine's words are raw: fillers ("um", "like"), no punctuation, self-corrections left in, code names
misheard ("sink dot rs" for `sync.rs`). The clip shows the flow people now expect: a mic beside Send, a live wave
while you speak, a short wait, then clean text in the box, never sent on its own.

wisp already runs one-off answers on the user's own subscription: `runtime.quick` (one answer from a harness outside
any task, as retitle and goal judges use it). Cleaning the words is that: no API key, no new account; the user's
Claude Code / Codex / Gemini sign-in pays for it (a Haiku clean of one sentence measured $0.007 and ~4 s on
2026-12-11).

## Decision

1. **Look A** (mock A): one mic left of Send in New task and the reply box. A press listens: the text area turns into
   a wave (bars scrolling in from the right, older ones fading left; one canvas, `VoiceLive.tsx`), the mic into a red
   stop with a timer beside it. A press on the stop ends it; the mic turns into a spinner at once ("Cleaning…", then
   "Cleaning with Haiku" once the harness is known);
   then the cleaned words land at the caret and "Use what I said" beside the mic puts back the words as heard, while
   the box still holds what was typed for them. A press on the spinner keeps the words as heard at once.
2. **Engine E1: the platform's own recognizer.** `platform.dictation`: the Android app's `SpeechRecognizer` (exists;
   now also sends its loudness, `level`, from `onRmsChanged`); everywhere else the page's Web Speech API
   (`webkitSpeechRecognition` / `SpeechRecognition`: Chrome, Edge, Safari, and the desktop and iPhone apps' WebKit),
   continuous, its words as they come. The wave reads the mic's loudness from a Web Audio analyser on its own mic
   stream; where the page has no `mediaDevices` (macOS WKWebView, checked 2026-12-11) it follows the recognizer's pace
   instead (a burst as each word lands). Firefox has no recognizer: no mic, and Settings says so. Chrome's recognizer
   sends the audio to Google (the browser's own service, not wisp's).
3. **The words are cleaned by `runtime.quick`** before they land: punctuation, fillers and false starts out, meaning,
   order and language kept, code names put right using the words around the caret and the task's title as context
   (at most 1.5 KB), plain text (no Markdown). `cwd` is empty, so no project's instructions are read. Who cleans:
   Settings → General → Voice → Cleaned by: Automatic (the first available, signed-in harness on the model its plugin
   calls "Fastest", else its default), Off (the words as heard), or any harness · model here. Timeout 25 s. An error,
   an empty answer or one far longer than what was said (an answer, not a cleaning) lands the words as heard, with a
   quiet toast saying why.
4. **The text is never sent by voice.** It lands at the caret (moved to the end of a word the caret was inside, so
   nothing is split); Send stays the user's.
5. **Off by default** (D-0023): Settings → General → Voice (`shell.voice`, this device's). The Android app's own
   recognizer (`Dictation.native`) keeps its mic without the switch, as in v1; it now follows look A too.
6. **Budgets** (ADR-0011): the first screen gains the recognizer check, the Voice gate (`dictate.ts`) and the boxes'
   `voice` slot only. Merged with ADR-0208 on 2026-12-11 that first cost +500 B br on the phone (most of it the
   minifier renaming the entry's exports), so the recognizer check was cut to a bare lazy start, Android scales the
   loudness itself, and the mic's two labels left `en.ts` for `en.lazy.json`: 67 B (desktop) and 18 B (phone) under
   ADR-0207's ratchets. The next feature on the first screen needs its own cut. The mic's state (`dictate-voice.ts`), the listening and cleaning (`dictate-run.ts`), the Web Speech
   engine (`speech-run.ts`), the mic, note and wave (`VoiceLive.tsx`) and their CSS (`voice.css`) are lazy, fetched
   as the mic first shows (only where Voice is on).
7. **Reach** (ADR-0040): `runtime.quick` is already an MCP tool, so a harness or a channel bridge with its own
   transcript can clean it the same way; no new command.

## Options not taken

- **E2, Whisper on the wisp server** (record, post, `whisper-rs` with a ~150 MB model): private and the same
  everywhere, but a new dependency, a model download, no live words, and CPU on grid boxes shared with agents.
- **E3, both.** Looks **B** (words stream in as you speak) and **C** (hold ⌥ Space to talk): not picked.

## Consequences

- Kit: `ReplyBox.mic` and the launcher's `mic` tool became `voice: VoiceSlot` on `ReplyBox` and `Launcher` (whether
  it listens, and the mic and the wave to draw); the shell's lazy half fills it with the kit's `VoiceButton` and
  `VoiceWave` (`VoiceProps`; parts `composer.mic`, `composer.wave`, `composer.micNote`, and the `launcher.*` twins).
- `DictationEvent` gains `level`; `Dictation` gains `native`; `PlatformWindow` names the Web Speech and Web Audio
  globals. The desktop and iPhone apps' Info.plist carry `NSMicrophoneUsageDescription` and
  `NSSpeechRecognitionUsageDescription`.
- Behaviour change on Android (v1 F-comp-14): words no longer appear as you speak; they land cleaned when you stop,
  and typing in the box while it listens no longer stops it (the words go where the caret is then).
- Tests: `packages/shell/test/voice.test.ts` (the flow on a fake Android bridge with a fake `runtime.quick`; cleaning
  off, failed, skipped; the browser's gating; the cleaner pick and answer checks; the Web Speech engine on a fake
  recognizer, its paced wave).
- Not yet seen on a device: the desktop app and the iPhone app with a real recognizer (WKWebView has the API; its
  permission prompts and the macOS speech service weren't run), and the Android bridge's `level` (Java changed, not
  built here).
