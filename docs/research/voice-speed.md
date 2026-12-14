# Faster voice: from speech to a new task (research, 2026-12-14)

Today (ADR-0209): Web Speech API (Android `SpeechRecognizer`) → stop → `runtime.quick` cold-spawns a harness CLI to
clean the words (`dictate-run.ts`, measured ~4 s on Haiku, 25 s timeout) → text lands in the box → user presses Send.

Where the time goes, worst first:

1. **The clean** (~4 s): a fresh harness process + one model turn, on every dictation.
2. **Nothing shows while speaking**: interim results exist (`speech-run.ts` sets `interimResults`) but look A
   hides them, so the wait feels longer than it is.
3. **The recognizer**: Chrome's Web Speech goes to Google's servers, Firefox has none, and WKWebView (the desktop
   and iPhone apps) is unverified on real devices.

## 1. Do the harnesses have voice we can reuse?

| Harness | Voice | Can wisp use it? |
|---|---|---|
| Claude Code | `/voice` (hold or tap Space), since v2.1.69. Audio streams to Anthropic over a WebSocket, tuned for code words (adds project + branch as hints), **free** (no tokens, not counted in `/usage`), needs a claude.ai sign-in, 20 languages, live words while you speak. | **Only inside its TUI** (and the VS Code extension). No `-p` / stream-json / SDK surface. Calling its WebSocket ourselves with the user's OAuth token = a private, undocumented endpoint: breaks without notice and likely against the terms. Not recommended. It already works for free in wisp's terminal view on the user's own computer. |
| Codex | CLI push-to-talk landed in v0.105 (Feb 2026); sources disagree on whether it was pulled in v0.118 or lives on as `[realtime]` (v0.145). Officially supported in the Codex desktop app (Settings → Dictation). | No documented app-server or `exec` API for audio. No. |
| Gemini CLI | None found (only the Gemini Mac app's system dictation). | No. |

Verdict: no harness exposes speech-to-text as an API a third party can call. The useful lesson from Claude Code
is its design: **live words, hold-to-talk with no warmup on a modifier key, code-vocabulary hints, optional
auto-submit at ≥ 3 words**.

## 2. Open-source engines worth using

| Option | What | Fit for wisp |
|---|---|---|
| **Apple SpeechAnalyzer / SpeechTranscriber** (macOS 26, iOS 26) | OS built-in, on-device, streaming, no model to ship. Independent test: 1.98 % WER, ~125–130 ms after speech ends (whisper.cpp small.en: 4.28 %, ~122 ms). | Best for the **iPhone app** and the **Mac desktop app** (a small Swift/Tauri plugin). Not a web API. |
| **Android on-device `SpeechRecognizer`** (`createOnDeviceSpeechRecognizer`, API 31+) | Same API we use, but never leaves the phone and is quicker to start. | One-line switch in the Android bridge, with a fallback. |
| **NVIDIA Parakeet TDT 0.6B v3** (CC-BY-4.0) via **`transcribe-rs`** (MIT, Rust, ONNX Runtime; powers Handy) | Fastest self-hostable model for a whole utterance, 25 European languages, punctuation + caps included, CPU int8. | Desktop app / local server: final pass after you stop. ~600 MB int8 model download. |
| **Moonshine v2** (MIT, Useful Sensors) via **`sherpa-onnx`** (Apache-2.0, official Rust crate) or **MoonshineJS** in the browser | Built for live on-device streaming; tiny/base models (tens of MB); MoonshineJS also ships a Web Speech API polyfill. | Live words on desktop; **Firefox and private mode** in the browser (WebGPU, WASM fallback). |
| **Silero VAD** (MIT, in sherpa-onnx) | Detects end of speech in ~30 ms chunks. | Auto-stop ("tap, speak, it stops when you pause"), and skip silence before decoding. |
| **Nemotron Speech Streaming 0.6B** (sherpa-onnx ONNX export) | Reported 221 ms median end-of-speech → final transcript (Pipecat bench). | Strong streaming option; less proven in Rust today. |
| **Handy** (cjpais/Handy, MIT, Tauri + Rust) | A whole working dictation app on the same stack as wisp's desktop: mic capture, VAD, Whisper/Parakeet, model downloads. | Reference implementation to read before building, not a dependency. |

Rejected again: whisper on the grid (ADR-0209 E2) — CPU shared with agents. Local models belong on the user's
device (desktop app, phone), not on grid boxes.

## 3. Recommendation, ordered by gain per effort

1. **Skip the clean when the words become a task prompt** (0 deps, removes ~4 s). The task's harness is an LLM:
   it reads "um, the sink dot rs file, no wait, sync.rs" correctly. Send the words as heard with one line of
   context ("dictated; may contain speech-recognition errors"), and let the title/retitle step tidy what the list
   shows. Keep the clean only when the words land in the box for editing.
2. **Show live words while speaking** (look B from the ADR-0209 mocks): the recognizer already streams partials.
3. **Hold-to-talk + "send on release"** for the fastest path: hold ⌥Space (look C) anywhere in wisp → speak →
   release → a new task starts in the current project. Claude Code's rule: auto-send only at ≥ 3 words.
4. **When the clean does run, make it faster**: start the harness process the moment the mic opens (warm by the
   time you stop), strip fillers locally first (instant), and let the model pass replace the text when it lands.
5. **On-device engines per platform** (new deps → ADR): SpeechAnalyzer on iPhone + Mac, on-device
   `SpeechRecognizer` on Android, `transcribe-rs` (Parakeet v3) + Silero VAD in the desktop app on Windows/Linux,
   MoonshineJS where the browser has no recognizer. Off by default (D-0023), models downloaded on first use.

## 4. Our own engine, the same everywhere ("wisp voice")

Yes. Moonshine (MIT, streaming, works on audio while you are still talking) runs on JS/WASM, iOS, Android, macOS,
Linux and Windows, with STT in English, Spanish, German, Mandarin, Japanese, Korean, Vietnamese, Tagalog, Ukrainian
and Arabic. `sherpa-onnx` (Apache-2.0) gives it an official Rust crate, plus Silero VAD. So one model and one
pipeline can serve every place wisp runs.

**Where the engine runs: on the user's own wisp server** (the Rust process on their computer), as a plugin
(`plugins/voice`):

```
any client mic ──16 kHz PCM frames over the existing connection──► wisp serve (voice plugin)
  browser · desktop · iPhone · Android · `wisp voice` (CLI/TUI)        Silero VAD → Moonshine streaming
                                                                       → partial words (topic) → final words
                                                                       → code-name fixer (repo's file/symbol names)
                                                                       → box, or runtime.create on any harness
```

- **Same for every frontend**: clients only capture the mic and draw the wave. The browser no longer needs
  Web Speech (Firefox works), and audio never goes to Google or Apple.
- **Same for every harness**: the result is plain text: a new task on Claude, Codex, Gemini… or a follow-up.
  `wisp voice` in a terminal (hold a key, speak, release → new task) covers people who live in their harness;
  a desktop-app global hotkey can type into any focused window, Claude Code's terminal included.
- **Fast**: words show while you speak; when you stop, only the last chunk is left to decode (~100–250 ms); no
  harness spawn. The 4 s clean goes: Moonshine already punctuates, a local filler strip is instant, and code names
  are fixed against the project's own file and symbol names (instant fuzzy match: "sink dot rs" → `sync.rs`), the
  way Claude Code feeds project and branch as hints. The LLM clean stays as an optional extra.
- **Private and free**: local, no account, no tokens.

Costs and risks:

- New Rust dependency (sherpa-onnx + ONNX Runtime) → ADR, and the binary grows (size not measured yet; ship the
  runtime as a download on first use, as the model, if it is large).
- Model download on first use (tens to a few hundred MB depending on size), off by default (D-0023).
- **Grid boxes**: CPU is shared with agents. There, decode in the client instead (MoonshineJS, same model via
  WASM/WebGPU) or keep Web Speech as the fallback.
- A phone talking to a far-away computer adds network latency on top; on-device engines (Apple SpeechAnalyzer,
  Android on-device recognizer) can stay as optional fast paths behind the same protocol.
- To measure before the ADR: a spike in `spikes/voice/` timing end-of-speech → final text on Moonshine tiny/base
  and Parakeet v3, on this Mac and a small Linux box.

Extra sources: https://github.com/usefulsensors/moonshine , https://docs.rs/sherpa-onnx ,
https://k2-fsa.github.io/sherpa/onnx/rust-api/advanced-install.html

## Sources

- Claude Code voice dictation: https://code.claude.com/docs/en/voice-dictation
- Codex CLI voice history: https://codex.danielvaughan.com/2026/08/04/voice-driven-development-codex-cli-gpt-live-full-duplex-push-to-talk-realtime-v3/ ,
  https://smartscope.blog/en/blog/codex-cli-voice-input-wsl-removed-2026/
- Handy: https://github.com/cjpais/Handy
- transcribe-rs: https://docs.rs/crate/transcribe-rs ; parakeet-rs: https://docs.rs/parakeet-rs
- sherpa-onnx Rust: https://docs.rs/sherpa-onnx ; releases: https://github.com/k2-fsa/sherpa-onnx/releases
- Moonshine: https://github.com/usefulsensors/moonshine ; MoonshineJS: https://unpkg.com/@moonshine-ai/moonshine-js@0.1.29/README.md
- Apple SpeechAnalyzer vs whisper.cpp: https://dev.to/iravoice/apple-speechanalyzer-vs-whispercpp-a-40-speaker-mac-benchmark-40i4 ,
  https://www.macstories.net/stories/hands-on-how-apples-new-speech-apis-outpace-whisper-for-lightning-fast-transcription/
- Open-source STT roundups: https://www.assemblyai.com/blog/top-open-source-stt-options-for-voice-applications ,
  https://www.dograh.com/hub/blogs/open-source-stt-models
