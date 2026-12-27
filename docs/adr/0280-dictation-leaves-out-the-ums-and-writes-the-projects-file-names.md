# ADR-0280: dictation leaves out the ums and writes the project's file names

- Status: accepted
- Date: 2026-12-27
- Source: owner, 2026-12-27, from the ideas in T3 Code's PR 66767: "local fillers and project names". The name fixer was
  proposed in `docs/research/voice-speed.md`.

## Context

Dictation typed the words as heard (ADR-0220 §5). Only an agent picked under *Cleaned up by* took out the ums and fixed
names, after you stopped, and it takes seconds. The model knows no file names: of two synthesized voices saying them, "sync
dot rs" came out as `sync.rss`, "calls dot rs" as `calls.artus`, "prompt box dot tsx" as `promptbox.tsx`, "change log dot
md" as `change log.md`. Nearly right, so the project's own list of files settles most of them.

## Decision

1. **In `wisp.voice`, on every partial and the final** (`plugins/voice/host/src/tidy.rs`), so every client gets it and the
   words are tidy while you speak. It is pure text work, with no model and no agent. There is no switch.
2. **Ums:** "um", "uh", "erm" and their spellings go with the commas around them, and hand their capital to the next word.
   "ah" goes only between two commas; "uh oh" stays. "like" and "you know" stay: they are words too.
3. **Names:** `GET /api/voice/:id?cwd=<folder>` says which project the words are about. The plugin asks `git.service` for its
   files **as the user who dictates**, so nobody learns a name they couldn't read. Words become a file's name only when
   - they have an ending ("sync.rss") or a said one ("sync dot r s"), and
   - they are letter for letter a file's name, marks and spaces aside, alone or with up to four words before them, or after
     one short word the model ran into it ("Openfloor.rs"), and
   - the ending is the file's, or on a short list of what the model writes for it (`rss`, `artus` for `rs`).

   Two files that sound the same are left as heard. No folder, no git, or a list still on its way: the words stay too.
4. Not on calls: the agent there hears raw words and works out what was meant.

## Consequences

- *Cleaned up by: Nobody* no longer means word for word: the ums go. The agent stays for what you took back and for names
  without an ending.
- `wisp.voice` gains `git:repo` and `git:read`.
- What the model mangles beyond its letters ("cargo.com", "Fixync.art us") isn't fixed.
