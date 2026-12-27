# ADR-0292: Pick the speech model that hears you

- Status: accepted
- Date: 2026-12-27
- Source: owner, 2026-12-27: "make it in settings so users can use whatever model they want", for people whose English has an
  accent. Extends ADR-0220, which had one model.

## Context

Moonshine v2 base was picked on four clips and tuned on synthesized voices. On 168 clips (16 min) of EdAcc, conversations
between people whose first language is Hindi, Indonesian, Romanian, Spanish or Vietnamese (ten speakers), it gets one word in four wrong:

| Model | Word errors | Download |
| --- | --- | --- |
| **Parakeet TDT 0.6B v3** int8 | **12.5%** | 488 MB |
| Parakeet "ultra" int8 | 14.1% | 487 MB |
| Parakeet "redux" int4 | 16.5% | 182 MB |
| Parakeet unified English int8 | 16.7% | 501 MB |
| Moonshine v2 base (the one we had) | 25.1% | 111 MB |
| Moonshine v2 tiny | 32.7% | 29 MB |
| moonshine-tiny-accent (`lucascho/moonshine-tiny-accent-ONNX`) | 48.2% | 109 MB |

Clips transcribed whole; case, punctuation and ums left out of the count. Parakeet v3 against Moonshine base: 10 to 15 points
fewer (95%, by clip).

## Decision

1. **`voice.model` is a setting**: `moonshine-base` ("Fast"), still the usual one, or `parakeet-v3` ("Accurate"). Dictation and
   calls share it. Parakeet is by NVIDIA, CC BY 4.0.
2. **The model is an argument of `wisp-voice`** (`serve|fetch|fetch-call|ready <models> [model]`). It's downloaded on first use,
   checked by sha256 as before, and one that was downloaded stays.
3. **Another pick counts from the next dictation or call.** The engine with the old one stops once nobody is talking to it.
4. **Only models we measured are in the list.** Each needs its own files, checksum and loading code in the engine.
5. An engine an older wisp downloaded is replaced before a model is fetched: it wouldn't know the name.

## Options not taken

- **moonshine-tiny-accent**, the owner's first idea: the worst of all here. In its own runtime, without our engine, it did better
  (39.4% on a third of the clips) and still worse than Moonshine base on the same ones (25.1%). Its licence, CC BY-NC, also
  forbids commercial use.
- **Whisper** small and turbo: too slow for words as you speak; stopped before they finished the clips.
- **Parakeet for everyone**: four times the download and more memory, for people the small model already hears well.

## Consequences

- Parakeet takes about 870 MB of memory while it runs (Moonshine about 300) and more CPU; words come in fewer, larger steps.
- `decode` gives the model its sound in one piece: Parakeet's stream takes no second one and ended the program.
- It reaches the app on every platform, `wisp.yml` and the settings tools. The terminal has no dictation.
