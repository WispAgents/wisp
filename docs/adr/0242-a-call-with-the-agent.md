# ADR-0242: a call from the prompt box, with an agent that is always free to answer

- Status: proposed
- Date: 2026-12-25
- Source: owner, 2026-12-25: "the agent should decide what to read back to the user so it does not read a very long
  answer, and the agent needs to be aware he is in a call"; "add call mode to prompt input with end etc."; "it needs to
  feel like a call between the user and the agent". On the looks: "B and C, with a button to expand or go back to
  task. C by default then user can collapse". On who answers: "make sure we have separate agent for the call that work
  with subagents to do the work, the idea the call agent should be always available to respond to user".
- Mocks: `design/mockups/call.html` (looks A, B, C; every state; *Play the call*), shots `design/mockups/call-*.png`.
- Builds on ADR-0220 (the voice engine), ADR-0221 (streamed prose), ADR-0183 (a harness that stays up), ADR-0217 (a
  follow-up joins the turn).

## What makes a call feel like one

| Finding | What we do |
| --- | --- |
| People leave about 200 ms between turns (Stivers 2009). A fixed silence timer either cuts people off or adds dead air to every turn. | Silence starts a check, it doesn't end the turn. Smart Turn v3 (BSD-2, 8 MB, on the CPU) judges from the sound whether you had finished. |
| Stages run one after another add up. | They overlap: words are transcribed as you speak, and speech starts at the agent's first sentence. |
| Filler on every turn soon sounds false (Jacoby 2024). OpenAI's guide: one short sentence naming the action, only before slow work. | No canned "let me think". The agent says what it's about to do, once, if it takes time. |
| A plain voice detector takes "uh-huh", a cough or its own echo for an interruption. | A sound pauses the voice; only words stop it. No words: it goes on from where it paused. |
| After an interruption the model believes you heard all of it. | It is told where you cut it off. |
| Antigravity (Gemini Live) and Cursor (Grok Voice) put a separate voice model in front of the agent. | Ours has its own agent too, but it's a wisp task on your own harness and subscription, knows the task, and gives work to real agents. Audio stays on your computer. |

## Decision

0. **The call has its own agent, and it is always free.** It is a side discussion of the task (ADR-0239), marked as a
   call: it sees the task's latest state before each message. It has no tools that edit or run things, so it can't get
   stuck in work; it has `hand_off`, which returns at once.
   - Work that carries on the task goes to the task's own agent, as a follow-up. Anything apart from it goes to a new
     subagent, several at once. A change of mind goes to the helper that has the job.
   - A helper's result, question or failure wakes the call agent as a message that isn't the user's. It says aloud
     what matters and stays silent on the rest. If you're talking, it waits for you to finish.
   - From New task, the first job starts the task.
   - Model: the harness's fast one by default (Sonnet for Claude Code), its own choice in Settings; helpers keep the
     task's model.
   - End closes the call agent. Its helpers go on, and their results land in the task.
1. **The agent chooses what is said.** On a call it writes the words to speak in `<say>…</say>`, inside its normal
   answer; everything else is on screen only. It's in the text and not an MCP tool because the text streams: speech
   starts at the first full sentence, where a tool call is only known whole. The tags never show; the words do.
   No `<say>` in an answer to you: wisp speaks its first sentence, so you're never met with silence. No `<say>` in an
   answer to a helper's message: nothing is said, on purpose.
2. **The agent knows it's on a call.** Its first message on the call carries the rules, each later one is marked as
   spoken (so it allows for misheard names), and the first one after End says the call is over. The rules: speak
   first; one or two sentences; one question at a time; never read out code, paths, lists or links, say "it's on your
   screen"; never do work, hand it off and say so; speak up only for news (a result, a surprise, a decision);
   when it's unclear what was said, ask; say names and numbers as a person would.
3. **Talking over it stops the voice, not the work.** The call agent's own answer is cut short and your words are its
   next message; helpers never notice. "Stop" stops the voice; "stop the work" is a job like any other, and it asks
   which when there are several.
4. **A yes that matters is pressed.** Speech never answers a permission or a helper's question: words can be misheard and
   anyone in the room can say them. No job goes to a helper that waits for one, and none is ever read as its answer. The agent says it needs you, and Allow is on the call.
5. **The call:** Call beside Dictate opens it full page (look C): the words being said, large, and under them each helper
   with what it's doing. *Back to the task* collapses it to one line over the prompt box (look B); *Expand* brings it
   back. Every call opens full page. Both have the state in words, one line that moves with whoever speaks, the time,
   Mute and End. You can type during a call. Opening another task keeps it going: its row shows the time and End. One
   call at a time per device. End stops the sound at once; the work goes on; the thread keeps "Call with Claude, 2 min".
   States: calling, listening, thinking, speaking, working, needs you, muted, reconnecting, ended.
6. **The call agent's harness stays up for the length of the call** (ADR-0183), whatever `runtime.keepRunning` says.
7. **Voice:** Pocket TTS by Kyutai's own Rust code (MIT; weights CC-BY-4.0), in the engine, with a voice from their CC0
   donations and its opening silence trimmed. sherpa-onnx's port isn't used: it makes no sound until the whole
   sentence is generated. The 100M model unless listening says the 18M (180 MB of memory) is as good. English first.
8. **Echo:** the system's own canceller where there is one (macOS and iOS voice processing, Android
   `VOICE_COMMUNICATION`, the browser's `echoCancellation`), else WebRTC's AEC3 in Rust. Without a working one, wisp
   mutes the microphone while it speaks and says so.
9. **Only the one who called is on the line.** `call.start` answers with a secret of its own, and the call's stream, sound,
   Mute and End are asked with that, never with the task's id: on a team's hub everyone sees the task, and all of its
   members speak to the wisp as one.
10. **Off Claude** the call's agent runs in Plan with its harness's own reading tools, and starts a new process for each
   answer where the harness can't stay up: it answers slower. Only Claude's is held to `hand_off` alone.
11. Off by default: Settings, General, Voice, *Calls*. Reaches the desktop app, web, Android and iPhone. TUI: later.

## Targets, measured in the PR

| | Target |
| --- | --- |
| You stop talking → its voice starts, p50 / p95 | 1.5 s / 2.5 s |
| You start talking → its voice pauses | 200 ms |
| Turns that cut you off | under 3% of a recorded set |
| Its own voice taken for yours, on laptop speakers | 0 in 10 minutes |

Measured on an M2 on 2026-12-25 (`spikes/call-bench`):

- **An answer: 1.55 to 1.93 s, median 1.64 s** (6 turns, a real server and Claude Sonnet, recorded clips in place of the
  microphone, nothing else compiling). Inside the p95 target, 0.14 s over the p50 one. About 0.5 s goes to being sure you
  had finished and 1.1 s to the agent's first sentence. With a build running on the same computer it was 2.3 to 4 s.
- **Cutting in** paused the voice 0.2 s after your first sound.
- **Turns cut off:** 1 of 87 unfinished clips.
- **Echo: 0 of its own words taken for yours in 10 minutes**, laptop speakers at 59% volume, macOS voice processing. The
  microphone picked up 12 or so sounds; none matches what was playing (`leak.py`), and without the canceller the same
  speech is transcribed almost word for word. Not measured: you and it talking at once on speakers, Windows and Linux
  (AEC3 passes on a made signal only), a real phone.

## Order of work

1. Echo on laptop speakers, with the voice and the microphone on. Misses its target: back to the owner before any UI.
2. The engine and the wisp: speak, turn ends, interruptions, the `<say>` splitter, the call agent, `hand_off` and its
   wake-ups.
3. Both sizes in the native app (desktop, Android, iPhone, web), then real calls with real helpers.

## Not chosen

- **A speech-to-speech model in front** (Gemini Live, GPT Realtime): first sound sooner, but it's a second mind that
  doesn't know the task, needs a key and sends the audio out.
- **Reading the answer aloud, or a second model summarising it:** long, or late and wrong about what matters.
- **The task's own agent on the phone** (this ADR's first draft): busy for minutes in a tool call, just when you ask
  how it's going.
- **An MCP tool that speaks:** heard only once the whole call is written.
