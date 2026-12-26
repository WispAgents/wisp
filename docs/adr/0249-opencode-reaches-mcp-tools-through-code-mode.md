# ADR-0249: opencode reaches MCP tools through code mode, and a run that answered ends when it compacts

- Status: accepted
- Date: 2026-12-26

## Context

"say oupa" on opencode never ended: it answered, then asked itself "Continue if you have next steps, or stop and ask for
clarification…", answered that, and so on until Stop. Two things together:

- opencode 1 puts the whole schema of every MCP tool in each request. Recorded from a task of wisp's (opencode 1.19.6):
  432 tools, 758,000 characters. Linear is 467,000 of them (136 tools), wisp 162,000 (229), the computer 112,000 (44). The
  model counted about 245,000 tokens before the first word, in a window of 200,000.
- Its context full, opencode compacts, then sends itself that prompt, after a finished answer too. The tools don't get
  smaller, so the next answer finds the context full again.

ADR-0247 takes out most of wisp's share; Linear and the computer alone still fill the window. Claude Code and Codex search
their tools; opencode 2 has code mode: one `execute` tool whose script searches the MCP tools and calls them. opencode 1 has
the same behind `OPENCODE_EXPERIMENTAL_CODE_MODE`.

## Decision

1. **A run on opencode 1 gets `OPENCODE_EXPERIMENTAL_CODE_MODE=1`.** A value the user set stays. opencode 2 is left alone.
2. **A script's calls are shown one row each**, from the `toolCalls` opencode prints with it, labelled as if each tool had
   been called by itself.
3. **A run that had answered when opencode asks itself to go on is stopped there**, and is a turn that went well, with that
   answer. Told apart by the steps before that prompt: a compaction's summary ends with `stop`, as an answer does, so one
   `stop` is a compaction mid-work (the agent goes on) and two are an answer and its summary.
4. **The summary and opencode's own prompt are not shown** as the agent's words.

## Consequences

- wisp's 229 tools went from 162,000 characters in each request to one tool of 11,000.
- A tool outside the part of the catalogue `execute` shows costs the agent a search first.
- The flag is experimental in opencode 1: a version without it ignores it, and point 3 still ends the run.
- A window too small for the instructions alone still compacts at every step of a longer task; it goes on, slowly.
- Tests: `plugins/opencode/core/src/parser.rs`, `opencode_1_reaches_mcp_tools_through_code_mode`
  (`plugins/opencode/host/src/lib.rs`).
