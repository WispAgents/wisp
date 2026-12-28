# ADR-0300: The app draws Mermaid fences and `flow` blocks itself, with Rune's own diagrams

- Status: accepted
- Date: 2026-12-28
- Source: owner, 2026-12-28: "flowchart and meridan blocks missing"
- Supersedes: ADR-0118 for the app (the docs site keeps its island)

## Context

ADR-0118 drew Mermaid fences with the `mermaid` npm package in the older web UI. When `apps/native` took its place (#1687), a
fence was shown as code again and a `flow` block as a list of "A › B" lines. The pinned Rune has the diagrams: `rune-mermaid`,
behind a feature of `rune-kit` wisp didn't turn on.

## Decision

1. **`rune-kit`'s `mermaid` feature is on**, from the same repository and rev as every Rune line. No new source, no web page and
   no script: 17 kinds of diagram are parsed and drawn in Rust, in the theme's colours.
2. **A `flow` block is written as a Mermaid flowchart** and drawn by the same code, so the two look alike. It goes left to right,
   or top to bottom where that doesn't fit.
3. **A press opens one** in the viewer pictures open in, drawn anew for the window, with its zoom.
4. **What can't be drawn stays readable**: a fence shows its source, a flow its list.
5. **In a browser the diagrams are a file of their own** (`mermaid.wasm`), which Rune's web build puts beside the app and the app
   asks for with the first diagram. It isn't part of the first download.

## Consequences

- The terminal app, the CLI and a shared task's page show a fence as its source and a flow as lines, as before.
