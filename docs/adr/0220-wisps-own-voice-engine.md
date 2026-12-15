# ADR-0220: wisp's own voice engine, words typed as you speak

- Status: accepted (owner, 2026-12-14: "do our own engine and iterate to make it as fast as possible, and user should
  see text being typed in real time")
- Date: 2026-12-14
- Source: owner, 2026-12-14, after `docs/research/voice-speed.md` ("can we create our own solution that work for all?").
  Builds on the Voice switch (`shell.voice`, off by default) and its cleaner (`shell.voice.cleanBy`).

## Context

Voice in the prompt box used the platform's recognizer: the desktop app's native one, else the browser's Web Speech
API. The words showed up only after you stopped, the result differed on every platform, Firefox had nothing, and
Chrome's recognizer sends the audio to Google. None of the harnesses we run (Claude Code, Codex, Cursor, OpenCode, …)
takes audio as input, so a harness can't hear for us. `docs/research/voice-speed.md` compares the open-source engines.

## Decision

1. **wisp's own engine, on the computer wisp runs on.** A plugin, `wisp.voice` (`plugins/voice/{api,host}`), plus
   an engine program, `wisp-voice` (`plugins/voice/engine`, its own Cargo workspace). The engine is sherpa-onnx
   2.0.4 (Apache-2.0) running **Moonshine v2 base, English, int8** (MIT; 144 MB on disk, 111 MB to download) behind
   **Silero VAD**. Benchmarked on four clips on an M-series Mac (`spikes/voice-bench`, 4 threads):

   | Model | Final after stop | Partial | WER | Size |
   | --- | --- | --- | --- | --- |
   | **Moonshine v2 base** | **105–110 ms** | 74 ms | **1.7%** | 144 MB |
   | Moonshine v2 tiny | 63 ms | 40 ms | 10.3% | 44 MB |
   | Parakeet TDT v3 | 462 ms | 249 ms | — | 670 MB |
   | Nemotron streaming | 269 ms (first words 0.8–1.1 s) | — | — | 667 MB |
   | Kroko streaming | first words 1.5 s, no punctuation | — | — | — |

   Threads: 1/2/4/6/8 → final 241/140/105/153/217 ms, so the engine uses ceil(cores/2), clamped to 1..4.
2. **Pseudo-streaming.** The VAD closes a segment at a 0.45 s pause, and that segment's text is final. The open
   segment is decoded again as soon as speech starts and then as often as the machine can (1.2× the last decode
   time, 80–200 ms of new audio), so words appear while you speak and later guesses correct earlier ones. Three
   things keep those guesses steady and cheap:
   - Each decode gets 300 ms of silence appended. Audio cut mid-word is where Moonshine loops and invents words
     ("Fix the login page so the login page so…", "5. Fix the…"); when it hears an ending, it stops.
   - A loop that gets through anyway is cut at its first repetition (`unloop`), with a cap of 5 words per second.
   - A swing between two readings of the last few words is held for one refresh (`steady`).
   - The silence once a voice is quiet is never decoded again, so a Stop never waits behind a decode of it.
   On Stop, if the last decode came after the voice went quiet (−45 dBFS), that text is the final at once (0 ms).
   Otherwise one last decode runs. Measured with `spikes/voice-bench/drive.py`, 3 runs × 5 clips, against the first
   version:

   | | first version | now |
   | --- | --- | --- |
   | each final word on screen for good (mean) | 3.50 s | 2.96 s |
   | words on screen later rewritten | 202 | 36 |
   | Stop → final | 98 ms | 31 ms |
   | first words | 287 ms | 300 ms |
3. **A separate process, not a library in `wisp`.** The ONNX runtime is linked statically, so the engine is 23 MB on
   its own, about 416 MB resident after decoding a 15 s clip (measured), and spawns a thread pool. Inside `wisp` that would
   break the binary's size and the idle-RSS budget (120 MB, ADR-0011) for everyone, including people who never use
   voice. The host starts the engine through `wisp-proc` in the plugin's scope when the first word is needed, talks a
   line protocol over stdio (`S`/`A <bytes>`/`E`/`X` in; JSON `ready`/`partial`/`final`/`progress`/`error` out), and
   stops it after 180 s without use.
4. **Transport.** The edge has no WebSockets, so it uses the routes it already has: `GET /api/voice/:id` is an SSE
   stream of `loading` (with download progress) / `ready` / `partial` / `final` / `error`, and the browser POSTs raw
   PCM16 at 16 kHz to `POST /api/voice/:id/audio` (an upload route, so `application/octet-stream`; ≤ 64 KB, one POST
   in flight, later pieces joined). `POST …/stop` and `DELETE …` take JSON. The mic is `getUserMedia` +
   `AudioContext({sampleRate: 16000})`, so it works in every browser, Firefox included, and in the desktop app.
   Through the dev server the measurements are: first words 230–340 ms after speech starts, updates every 140–190 ms,
   stop → final 21–159 ms, warm open → ready about 1 ms. A cold open → ready takes 1.2 s.
5. **Words typed live into the box** (`LiveWords`, `packages/shell/src/frame/dictate-run.ts`): each guess replaces
   the previous one in place at the caret. If you type or select while it listens, it keeps your text and stops
   replacing what it no longer owns. The cleaner only runs when you picked one explicitly. The default (`''`) types
   the words as heard, because the cleaner's round trip is the slow part.
6. **Install on first use, never with wisp.** The engine program comes from the release
   (`wisp-voice-<target>.tar.gz`, built by `release.yml`'s `voice` job for darwin-arm64/x64, linux-x64/arm64 and
   win32-x64/arm64, listed in `SHA256SUMS.txt`) through the kernel's Net service, and its SHA-256 is checked before
   it is unpacked into `~/.wisp/voice/bin`. Next to the `wisp` binary, `WISP_VOICE_BIN` or PATH take precedence.
   The engine then downloads the model itself (`wisp-voice fetch`, from the sherpa-onnx GitHub release, with each
   file's SHA-256 pinned in the engine) into `~/.wisp/voice/models`. The box shows *Getting voice N%* and then
   *Starting voice…*. This is the one download wisp doesn't make through its Net service: the engine is a separate
   program, and the hosts are the same GitHub release hosts the plugin's manifest lists.
7. **Settings.** Settings → General → Voice gets *Heard by*: *wisp, on this computer* (`''`, the default) or *This
   device* (`'device'`, the old platform recognizer), shown only where both exist. The setting is
   `shell.voice.engine` (device scope). Voice stays off by default.
8. **Fallback.** If the engine can't start (no build for the platform, such as musl or armv7, a grid box without the
   engine, or a failed download), the box falls back to the platform recognizer before the first word.

## Dependencies (D-0055)

- Engine workspace (`plugins/voice/engine/Cargo.toml`, outside the main workspace so nothing else links ONNX):
  `sherpa-onnx =2.0.4` (Apache-2.0; downloads its static ONNX runtime at build time), `ureq =3.6.0` (model download,
  rustls), `bzip2 =0.6.1` (pure Rust by default), `tar =0.4.46`, `sha2 =0.11.3`, `serde_json 1`.
- `plugins/voice/host` uses the workspace's `sha2` (already pinned) to check the engine archive.

## Consequences

- People who already had Voice on now use wisp's engine on their next press, with a one-time ~111 MB model download
  plus the ~9 MB engine. *Heard by → This device* brings back the old recognizer.
- English only for now. Moonshine has other single-language models, and a language setting can pick one later.
- `spikes/voice-bench` (engine bench and WER) and `spikes/voice-bench/drive_http.py` (real-time drive of the routes)
  are where a change to the engine's hot path is measured, before and after.
- Edge case, documented in `packages/shell/test/voice-live.test.ts`: if you type over the live words, the later
  words go on after the last word that was shown (`skipTo`), found within two words of where it was. A guess that
  rewrites more than that can repeat or drop a word.
- Places it reaches (ADR-0040): inside wisp (web and desktop prompt box). Harnesses have no audio input, so there's no
  MCP tool. `voice.status` and `voice.install` are commands that a CLI or a plugin can call.
