# ADR-0215: What went in is on by default

- Status: accepted
- Date: 2026-12-13
- Source: owner, 2026-12-13: "What went in should be on by default". Supersedes ADR-0208 §1's "off by default"
  (D-0023) for `runtime.contextPeek`; the rest of ADR-0208 stands.

## Context

ADR-0208 shipped *what went into a task's first request* behind `runtime.contextPeek`, off by default per D-0023,
because Claude Code starts a second short process (its free `/context`) beside a first turn and the turn row is
written a few more times while it starts. Off, nobody sees the chip unless they already know the switch exists, so
the feature that explains a task's context (instruction files, MCP servers that didn't connect, skills, tools) is
missing exactly when someone needs it.

## Decision

1. **`runtime.contextPeek` defaults to `true`** (`plugins/runtime/host/wisp-plugin.json`), and the host's fallback
   when the setting can't be read is on too (`plugins/runtime/host/src/context.rs`).
2. **The switch stays** in Settings → General (*Show what went into a task's first request*), in `wisp.yml` and
   `wisp settings`, to turn it off. A user who set it off keeps it off: only the default changes.
3. **A first turn's context opens no write of its own.** A whole task write (its rev, its list row, `session.changed`,
   the turn's search text) per context piece, ADR-0208's way, took the server budgets' write amplification from ~41×
   to 44.2× (over 44×) once on for everyone; even one such write per first turn costs ~2× there. Now:
   - the first pieces wait 500 ms (`CONTEXT_WINDOW_MS`, on the runtime's clock) for the ones after them and go in as
     one patch of the turn row (`/body/ext/wisp.runtime/context`) on the run's activity coalescer (ADR-0083), which
     commits with the run's steps: the chip still shows before the agent's first word;
   - pieces after that while the turn runs are held and folded into the turn's end write, which happens anyway
     (`ending_turn` in `context.rs`: the coalescer is flushed first, so the end reads the early patch);
   - a piece after the end (a slow probe) is a write of its own, and a run that ends without a turn end writes what it
     held (`peeked`); a merge that changes nothing writes nothing. `merge` keeps order, so the result is the same.
4. Everything else in ADR-0208 is unchanged: first turns only, never a side discussion or a lean run.
5. **Tests that count a fake harness's runs leave the probe out** (`crates/wisp/tests/common` `records`): it is a
   side process, recorded whenever it finishes.

## Consequences

- Every Claude Code task's first turn starts the `/context` probe (no tokens spent; it loads the run's MCP servers,
  up to 60 s, beside the turn). Other harnesses only get wisp's own view, which costs a few file reads.
- A first turn adds one patch to a commit the run makes anyway, and a little more to its end write; the chip shows up
  to half a second later than a write per piece would, and the first usage's total once the turn ends.
- `crates/wisp/tests/serve_context.rs` holds a first turn at a gate: its context is there while it runs, kept at its
  end, and a second turn has none.
- The chip appears under the first message in the browser, the desktop app and the phone apps, and the TUI's line
  under the first prompt, with no setup.
