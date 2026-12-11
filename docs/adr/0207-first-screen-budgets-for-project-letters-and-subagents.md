# ADR-0207: the first-screen budgets make room for project letters and the subagent list

- Status: accepted
- Date: 2026-12-11
- Source: PR #1488 (project letters instead of dots, subagents under their lead, a colour per project) red on
  `quick / node (ubuntu-latest, node 22)`'s `npm run budgets`; owner, 2026-12-11: "Write ADR-0207 raising the
  first-screen JS (desktop 175, phone 165) and CSS budgets, including the 30 KB initial CSS, naming the next cut".
- Changes: ADR-0194's desktop JS ratchet 174 → 175.5 KB br, ADR-0105 §4's phone JS ratchet 164 → 165.5 KB br, the
  desktop first-screen CSS 30 → 30.5 KB br, ADR-0138's phone CSS 41 → 41.5 KB br, and ADR-0011's initial CSS budget
  (`BUDGETS.initialCssBr`, AGENTS.md's "initial CSS ≤ 30 KB br") 30 → 30.5 KB br. Initial JS stays 120 KB br.

## Context

Main (e23fe03e, CI 2026-12-11) measured desktop JS 173.7, phone JS 164.0, desktop CSS 30.0 and phone CSS 41.0 KB br:
every first-screen number but desktop JS was at its limit to the byte, so any first-screen change went over.

PR #1488 puts on the first screen what the task list shows on every row:

- a project's two letters in place of its dot (`ProjectBadge`, `badgeLetters`), in the list, Home, the task head,
  the project picker and chips;
- the project's colour for a project without one, from its name (`projectColor`), and every project a task works in
  (`taskProjects`: `body.dirs` and ship's `summary.also`), which the list's project filter needs to find a task under
  a second project;
- a lead's subagents folded under it (`sections.ts`, `flat.ts`, the list model's `expanded`).

Already cut in the same PR: the subagent toggle, its pill and their CSS load in their own chunk, only for a lead that
delegated subagents (−300 B JS, −90 B CSS br); the project-dot rules nothing draws any more (`p-dot`, `pj-pdot`) are
gone. Moving `app-watch.css` off the first screen with `AppFrame` was tried and undone: Vite's preload map for the new
CSS chunk cost ~190 B of first-screen JS to save ~150 B of CSS.

That leaves the branch (after merging main d019e5ec) at desktop JS 175.0, phone JS 165.1, desktop CSS 30.2 and phone CSS
41.2 KB br. The owner's 175 / 165 would leave desktop JS at its limit to the byte and phone JS 131 B over; brotli moves
these by up to ~180 B from build to build (ADR-0185), so the JS ratchets are 175.5 / 165.5 and the CSS 30.5 / 41.5.

## Decision

1. The first-screen ratchets are desktop 175.5 KB JS / 30.5 KB CSS and phone 165.5 KB JS / 41.5 KB CSS, br, and the
   initial CSS budget is 30.5 KB br. Initial JS stays 120 KB br.
2. **The next cut**, its own PR, brings them back to 174 / 164 KB JS and 30 / 41 KB CSS:
   - ADR-0194's cut, still to land: `grip-drag.ts` (3.7 KB raw) and the prompt box's `@` / `/` menus
     (`prompt-menu.ts`, 4.5 KB raw) load after the first screen;
   - first-screen CSS no first screen draws: the Watch pane's (`app-watch.css`, ~400 B br) and the fallback list's
     TaskCard rules in `app-feed.css` move into chunks that already load CSS lazily, so no new preload entry costs JS.

## Consequences

PR #1488 is green with about 0.3–0.5 KB of slack per number. As ADR-0194 said, that slack belongs to the cut, not to
the next feature: a feature that needs first-screen bytes first moves its own code off the first screen.
