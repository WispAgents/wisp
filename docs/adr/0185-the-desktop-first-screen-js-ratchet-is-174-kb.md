# ADR-0185: the desktop first screen's JS ratchet is 174 KB br

- Status: accepted
- Date: 2026-12-06
- Source: PR #1388 (live guest links, ADR-0181) red on `quick / node (ubuntu-latest, node 22)`:
  `first screen JS (desktop) 173.1 KB br > 173.0 KB (+116 B)`; the same build passed on Node 24.
- Changes: ADR-0105 §4's desktop JS ratchet (`tools/budgets.ts` FIRST_SCREEN_BUDGETS), 173 → 174 KB br. Every other
  number stays.

## Context

Measured on one machine (Node 25), main alone is 173.0 KB br, 38 B under its ratchet. With every guest-link
addition moved off the first screen (its head button, Requests dock and Settings switch load from the stuff plugin's
`later`), what is left is the `stuff.guest` view's entry, its dialog title in `en.json`, and one row each in
`task-menu.ts` PLACE, the phone menu's KEEP and the kit's `TopAppBar` (`data-pins`): about 400 B raw. On that
budget the first screen's brotli size moves by up to ~180 B from build to build with no change in raw bytes (chunk
names carry content hashes, and zlib differs between Node versions), so a 38 B margin fails some runners and passes
others. Moving more of the guest code doesn't help: a view's entry can't load from `later`, and folding the guest
dialog into Share…'s view saves fewer bytes than that noise.

The real cut is the row menu: `task-menu.ts` and shell-list's `model/menu.ts` (about 1.4 KB br) sit on the first
screen only to lay out a right-click menu. Loading them on the list's first hover or idle, so the menu still opens
within one frame (ADR-0017), needs its own round with the press feedback checked.

## Decision

1. The desktop first-screen JS ratchet is 174 KB br. Desktop CSS stays 30 KB, phone stays 167 KB JS / 41 KB CSS,
   and BUDGETS stays the target.
2. The row-menu cut above is the next one. When it lands, the ratchet goes back down to its number plus 2 KB, as
   ADR-0105 §4 says.

## Consequences

CI is green again on every Node version, with about 1 KB of slack on desktop JS. The next 1 KB of first-screen JS
fails the build again.
