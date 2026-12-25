# call-bench (ADR-0242)

What a call depends on, measured on an M2 (load 7 to 9) on 2026-12-25. Python 3.13 with `sherpa-onnx soundfile numpy onnxruntime transformers`;
run from a folder with `s/` (these scripts), `m/turn.onnx` (Smart Turn v3.2, CPU) and an empty `out/`.

| Script | Measures | Result |
| --- | --- | --- |
| `first.py` | request to first sound, from Kyutai's `pocket-tts serve` (3.3.0), 15 runs a model | 100M: 49 to 94 ms (medians), 18M: 14 ms, 7M: 7 ms; then 0 to 0.7 s of silence to trim. The 100M ran dry once, by 8 ms |
| `turn.py` (clips from `fetch.py`) | Smart Turn on 160 English clips of its public test set | at 0.7: 1 of 87 unfinished cut off, 4 of 73 finished waited on; 31 ms |
| `call.py` (tools from `mcp.py`) | a call agent that hands work to pretend helpers, 7 messages a model | every job handed off; "how's it going" answered in 0.8 to 1.1 s; silent on trivial progress |

sherpa-onnx's Pocket TTS took 0.93 s to its first sound: it decodes only once the whole sentence is generated.
`echo.swift` plays speech and records the microphone with (`vp`) and without (`raw`) macOS voice processing; `hear.py` lists what
is heard as a voice and `leak.py` says whether it's ours. Ten minutes on laptop speakers at 59%: none of it was.
