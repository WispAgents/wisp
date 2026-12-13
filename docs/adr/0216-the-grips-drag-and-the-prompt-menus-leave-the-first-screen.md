# ADR-0216: The grips' drag and the prompt box's @ / menus leave the first screen

- Status: accepted
- Date: 2026-12-13
- Source: owner, 2026-12-13, after PR #1522 failed the desktop first-screen JS ratchet by 49 B with no first-screen
  change of its own: "Do ADR-0213's named cut (grip-drag.ts and prompt-menu.ts off the first screen) in its own PR".
  Lands the first half of ADR-0213 §2 (ADR-0207's cut, itself ADR-0194's).

## Context

The desktop first screen sat 157 B under its 176.5 KB br ratchet (ADR-0213). Vite names each chunk by a hash of its
content and its imports, so a change to any lazy file renames every chunk on its import path up to the entry, and
brotli compresses the new names differently: #1522 changed only the lazy Settings pane and measured +206 B, with every
first-screen file byte-identical to main's once hashes are blanked. With that little slack, unrelated PRs fail.

ADR-0194, ADR-0207 and ADR-0213 each named the same cut for that slack: the frame's resize grips (`grip-drag.ts`, Stage)
and the prompt box's `@` / `/` menus (`prompt-menu.ts`, HomeView and task-reply) are code nobody uses on the first
screen, and both were imported statically.

## Decision

1. **The grips' drag is a `lazyPart`** (`packages/ui/src/app/grip-drag-load.ts`): `preloadControls()` fetches it once
   the first screen is up. A press before it lands is kept (no text selection starts) and drags from where it was
   pressed when the chunk arrives, while the pointer is still down; one let go before that starts nothing, so the
   stage is never left `data-resizing`. `drag` takes the grip as an argument for that late start.
2. **The prompt menus load after the first screen** (`packages/shell/src/frame/prompt-menu-lazy.ts`): the box gets a
   stand-in at once and the real menu, made under the box's own owner, on `afterFirstScreen` (never in the budget
   gate's run) or on the box's first keystroke. Until then no menu opens and a paste is the browser's, but what is
   sent, reset and put back still carries the draft's mentions: the pure encode / decode moved to
   `packages/shell/src/frame/mentions.ts`, on the first screen, so a send in that moment loses none (doc25a).
3. **The ratchets stay at 176.5 / 166.5** until ADR-0213 §2's second half (the task window's frame as its own lazy
   entry) lands; then they go back to 175.5 / 165.5 as ADR-0213 says. Measured with this change: desktop 175.3 KB br
   (was 176.3), phone 166.2 (was 166.3: phone's first screen had neither module; only names moved).

## Consequences

- Desktop gets ~1.2 KB of slack again, more than the ~0.2 KB a chunk rename can move, so a PR that doesn't touch the
  first screen no longer fails it by chance.
- A first press on a grip or a first `@` within the first moments after load waits for a ~1 KB / ~4 KB chunk from the
  same server; tests cover a press before the drag lands (`stage-grips-early.test.tsx`) and a box used before its menus
  land (`prompt-menu-lazy.test.ts`).
