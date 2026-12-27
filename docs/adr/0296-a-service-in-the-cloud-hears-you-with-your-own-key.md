# ADR-0296: A service in the cloud hears you, with your own key

- Status: accepted
- Date: 2026-12-27
- Source: owner, 2026-12-27, on a mock of the setting: "let's implement this cloud with own key". Extends ADR-0292.

## Context

The best model that runs on a computer still gets one word in eight wrong on accented English (ADR-0292). Hosted ones do better:
AssemblyAI's own benchmark of accented English gives itself 7.1% word errors and ElevenLabs 9.2%. That's the vendor's number, on
other clips than ours: not to be compared with our 12.5%, and not measured by us.

Until now no sound left the computer.

## Decision

1. **`voice.model` has a third value, `cloud`**, never the default. `voice.cloud` says which service: `assemblyai` or `elevenlabs`.
2. **The user's own key**, a secret like any other (`ASSEMBLYAI_API_KEY`, `ELEVENLABS_API_KEY`; a 1Password reference works). wisp
   has no account with them and pays nothing. The key goes in a header: never in a URL, a log or an error.
3. **The engine on this computer keeps running beside it.** On a call it still says when the user speaks and when their turn is
   over. It hears the words too, with Accurate if that's downloaded, else Fast, and they're used when the service's aren't there.
4. **A turn has one source** (`cloud/mix.rs`, pure). The service's words count while it heard the turn from its start. When it's lost
   in the middle, this computer's words of the whole turn replace them, and the service is tried again 5 s later, for the next turn.
   The end of a dictation waits for its last words at most 1.5 s, a turn on a call 0.6 s.
5. **The user is told once** when it falls back and why (key refused, out of credit, no answer), and the setting keeps saying it.
6. **The connection is open only while there's sound.** These services bill the time it's open: it opens with the first sound and
   closes after 20 s without any (a muted call).
7. **`Net::socket` in the kernel**: wisp's one WebSocket client, which was private to wisp.channels, with headers and binary
   messages, for every plugin.

## Options not taken

- **Azure**, first in that benchmark: it needs a region beside the key and speaks a protocol of its own. It can be added.
- **A key of wisp's own** through the grid: we'd pay for it, and the sound would go through us.
- **The cloud alone**: nothing would hear the user when the network goes, and calls need the engine to know when a turn is over.
- **`tokio-tungstenite`**: we have a client that does what's needed.

## Consequences

- With Cloud, a computer does the same work as before, and sends the sound.
- Both services find the language by themselves.
- It reaches every wisp app, `wisp.yml` and the settings tools. The terminal has no dictation.
