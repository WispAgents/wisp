# ADR-0194: the desktop first screen's JS ratchet is 174 KB br again

- Status: accepted
- Date: 2026-12-08
- Source: PR #1436 (BYOC sandboxes, ADR-0192) red on `quick / node (ubuntu-latest, node 22)`:
  `first screen JS (desktop) 173.0 KB br > 173.0 KB (+9 B)`, then 173.3 KB after merging main; owner, 2026-12-08:
  "Raise the desktop first-screen JS ratchet to 174 KB with a new ADR, like ADR-0185, and name the next cut that
  brings it back".
- Changes: ADR-0185 §2's desktop JS ratchet (`tools/budgets.ts` FIRST_SCREEN_BUDGETS), 173 → 174 KB br. Every other
  number stays.

## Context

Measured on one machine (Node 25, 2026-12-08), main alone (a880c7bb) is 172.9 KB br, 55 B under its ratchet. PR
#1436 adds about 1 KB raw to the desktop first screen, attributed by the build's source maps (raw bytes per source
file, main against the branch):

- New task's Run on listing a sandbox's destinations under "Run the sandbox on" (`HomeView.tsx`, `where.ts`): 790 B.
  Moved off the first screen in the same PR (`where-choices.ts`, loaded once the first screen is up, as the
  destinations themselves are), which leaves about 330 B of glue in `HomeView`.
- wisp.sandbox's launch-target handle (`pick.ts`, 440 B; its real half, `pick-load.ts`, already loads later), the
  launch row naming its destination (`launch-model.ts`, 98 B), the list's sandbox rows read by key with the computer
  that keeps them (`shell-list` `state.ts` and `sections.ts`, 154 B), the phone's sandboxes watched with its home
  (`watch.ts`, `shell.tsx`, 47 B).
- The names of the new lazy chunks in the entry's preload map.

That leaves the branch at 173.3 KB br. As ADR-0185 found, the brotli size on this budget moves by up to ~180 B from
build to build with no change in raw bytes (here: a `pick.ts` rewrite on `lazyPart` changed 0 raw bytes and moved it
from 173.2 to 173.3), so cutting the last few hundred bytes out of this feature is chasing noise.

## Decision

1. The desktop first-screen JS ratchet is 174 KB br. Desktop CSS stays 30 KB, phone stays 164 KB JS / 41 KB CSS,
   and BUDGETS stays the target.
2. **The next cut**, its own PR: the two first-screen pieces that do no work until the user acts, about 8 KB raw
   together (source maps, main a880c7bb):
   - `packages/ui/src/app/grip-drag.ts` (3.7 KB raw): a resize grip's drag, run only on a press of a grip. It loads
     on the first pointer-down on a grip (or once the first screen is up, so the first drag still answers within one
     frame, ADR-0017).
   - `packages/shell/src/frame/prompt-menu.ts` (4.5 KB raw): the prompt box's `@` and `/` menus. What a pick does and
     how `@Title`s are sent load once the first screen is up; the box only needs to know that a `@` or `/` was typed
     before then.

   When it lands, the ratchet goes back down to 173 KB br (or lower: its measured number plus ADR-0105 §4's margin).

## Consequences

CI is green again on every Node version with about 0.7 KB of slack on desktop JS. That slack belongs to the cut above,
not to the next feature: a feature that needs first-screen bytes before it lands moves its own code off the first
screen first.
