# ADR-0213: the first-screen JS budgets make room for Undock

- Status: accepted
- Date: 2026-12-12
- Source: PR #1500 (Undock, ADR-0211) red on `quick / node (ubuntu-latest, node 22)`'s `npm run budgets`; owner,
  2026-12-12: "Write ADR-0212 raising the first-screen JS budgets by 1 KB (desktop 176.5, phone 166.5) like ADR-0207,
  naming the next cut" (numbered 0213: #1503 merged its own ADR-0212 first).
- Changes: ADR-0207's first-screen JS ratchets, desktop 175.5 → 176.5 KB br and phone 165.5 → 166.5 KB br. The CSS
  ratchets (30.5 / 41.5), initial JS (120) and initial CSS (30.5) stay as they are.

## Context

Main (50d265c0) measures desktop JS 175.2 and phone JS 165.3 KB br: 265 B and 160 B under ADR-0207's ratchets, less
than the ~150–180 B brotli moves a number from one build to the next (ADR-0185, ADR-0207), since Vite's preload map
carries every lazy chunk's hashed name.

PR #1500 first measured desktop 176.0 and phone 166.1 KB br on CI (+552 B, +653 B). Already cut in the same PR:

- the *Open in › New window / Main window* entries, their strings and the main window's Dock listener load with the
  shell's later part (`frame/task-window.ts`, registered by `builtins-later.ts`), not with `row-menu.ts` and
  `shell.tsx`; the drag-out code is in shell-list's lazy `row-reorder` chunk;
- the window flag helpers (`solo.ts`) are shorter.

What stays on the first screen is what a task window needs to start as one: the `?window=task` flag kept on
navigation (`keepWindow`), `ClientOptions.savePlace`, and the frame's no-rail / no-list / ✕-closes branches (`App.tsx`,
`TaskTop.tsx`), plus the two new lazy chunks' entries in the preload map. That leaves the branch at desktop 175.4 and
phone 165.5 KB br locally: phone over by 21 B. Moving three `en.ts` strings to `en.lazy.json` cut raw bytes and still
measured ~120 B worse in brotli, so trimming bytes can't reliably clear a margin smaller than the build-to-build noise.

## Decision

1. The first-screen JS ratchets are desktop 176.5 and phone 166.5 KB br. The CSS ratchets, initial JS and initial CSS
   are unchanged.
2. **The next cut**, its own PR, brings them back to ADR-0207's 175.5 / 165.5 and then on to its 174 / 164:
   - ADR-0207's cut, still to land: ADR-0194's `grip-drag.ts` and the prompt box's `@` / `/` menus (`prompt-menu.ts`)
     after the first screen (HomeView, reply-send, task-reply and the kit's Stage import them statically today);
   - the task window's frame as its own lazy entry, as Design mode's `SoloApp` (ADR-0182): `App.tsx` returns
     `TaskWindowApp` for `?window=task` and loses its `alone` branches, so the main window's first screen carries none
     of it.

## Consequences

PR #1500 is green with about 1 KB of slack per JS number. As ADR-0194 and ADR-0207 said, that slack belongs to the cut,
not to the next feature: a feature that needs first-screen bytes first moves its own code off the first screen.
