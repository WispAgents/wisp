# ADR-0266: The older web UI is gone

- Status: accepted (owner, 2026-12-26)
- Supersedes: the older page as the fallback in ADR-0229; ADR-0006, 0007, 0012, 0016, 0065, 0067, 0104, 0105 and 0207 where they
  rule code that no longer exists

## Context

`apps/native` is the app on the desktop (ADR-0226, ADR-0227), the phones and in the browser (ADR-0229), and nothing the
older one did is missing from it (`docs/native-parity.md`). The Solid app stayed for one case: a browser without WebGPU. It was
2,700 files beside the real app, and coding agents kept finding it first and changing it instead.

## Decision

1. The Solid app goes: `apps/web`, `packages/{ui,shell,client,sync,tokens}`, every `plugins/*/ui`, `mobile/web`, with the
   structure rules, budgets, QA gates and scaffolder that only served it. `apps/native` is the one UI.
2. A browser that can't run the app gets `apps/native/web/index.html`: what it needs, the desktop app and `wisp tui`, and a button
   that tries again. `wisp serve` picks between the two as before (ADR-0229).
3. `tools/native-web.ts` makes all a browser gets, in `apps/native/web/dist`: the app, that page, the service worker (offline,
   sharing into wisp, a tapped notification), the icons and the manifest.
4. What Rust read from those folders sits beside the code that reads it: `kit.json` in `plugins/plugins/core/data`,
   `part-styles.json` in `crates/wisp-kernel/src`, `tokens.css` in `plugins/stuff/host/assets`, `color.json` in
   `plugins/tui/api/tokens`.
5. The Tauri window (`package.mjs --shell tauri`, the way back in ADR-0227) goes with the page it showed. `desktop/src-tauri` stays
   as the packaging the native app is bundled with.
6. The checks that every command the UI sends exists read `apps/native` and `crates/wisp-view` now.

## Consequences

- wisp can't be used in a browser without WebGPU, or on a computer without a graphics card it can reach (some virtual machines
  and remote desktops). `wisp tui` and the desktop app are the way there.
- An old phone app that still opens the web page gets the short page: it has to be updated.
- ADRs, plans and QA notes from before still name the old paths. They're history.
