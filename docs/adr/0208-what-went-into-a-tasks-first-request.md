# ADR-0208: What went into a task's first request: a chip under the first message, its context kept on the turn

- Status: proposed
- Date: 2026-12-11
- Source: owner, 2026-12-11: "make after the first prompt to an agent show a small button to open a modal where it
  shows before the agents respond how much input token, what skills, agents.md, mcp are included so user can debug
  his requests easily, make it small under the first message"; then picked option A of
  `design/mockups/context-debug.html` (a chip in the foot + a dialog with sections that fold).

## Context

When an agent does something odd on its first turn, the question is often what it was given: which AGENTS.md or
CLAUDE.md it read, how big the request was, which skills and MCP servers it had, whether a server failed to connect.
wisp starts the run and reads its output, but showed none of that. Claude Code says most of it on its first line
(`system/init`: tools, each MCP server with its status, skills, agents, the model and mode) and gives the rest through
its own `/context` command (tokens by category, the memory files, skills, MCP tools and agents with theirs), which it
answers itself: no model call, nothing spent. The first answer's `usage` is the request's exact size. Other harnesses
say less, but wisp knows what it passed them and where they read instructions from.

## Decision

1. **`runtime.contextPeek` (bool, off by default, D-0023).** When on, a task's first turn (not a side discussion's,
   not a lean run's) gathers its context while it runs; a turn without one shows nothing new.
2. **Kept on the turn**, `ext["wisp.runtime"].context`, merged as pieces arrive by
   `wisp_runtime_core::context::merge`. No new table, command or wire message: the turn row syncs to every client,
   and an agent reads it with the turns it already reads. The shape (every field optional): `total` (the first
   request's input tokens; the first value stays), `estimate`, `window`, `model`, `version`, `mode`,
   `categories [{id, label, tokens}]`, `deferred` (tool schemas kept out until the agent searches them),
   `files [{path, kind, tokens, approx}]`, `mcp [{name, status, tools}]`, `skills`/`agents [{name, source, tokens}]`,
   `tools [name]`. Lists merge by path or name (an MCP server's `claude.ai Claude Docs` is `claude_ai_Claude_Docs`);
   an exact count replaces an estimate. A list keeps 400 items at most.
3. **Three writers**:
   - **wisp, for every harness**, at the start: the instruction files the harness reads
     (`Harness::instruction_files`, default `AGENTS.md`; Claude `CLAUDE.md`, `CLAUDE.local.md`; Copilot
     `.github/copilot-instructions.md`, `AGENTS.md`; Antigravity `GEMINI.md`, `AGENTS.md`) from the run's folder up to
     the repo's root, sized at 4 bytes a token (`approx`); the skills in its `skill_dirs`; the MCP servers wisp passed
     it (`configured`); the model; the task's mode (`plan`, `edits`, `auto`: Claude's own permission mode isn't kept,
     as wisp runs Plan that runs commands as `bypassPermissions` in a sandbox). Its folder is canonical (`/tmp` is
     `/private/tmp` on macOS), as the CLI names files.
   - **The harness's own events**: a new `HarnessEvent::Context { context }` (additive, both the kit's and the
     runtime's enum; v1's goldens ignore it). Claude sends one at init and one with the first main-thread message's
     usage (`input + cache writes + cache reads`). The runtime merges them only for a turn it gathers for.
   - **A context probe**: `Harness::context_probe(run) -> Option<Launch>` and `Harness::context_of(stdout)`, default
     none. Claude's is the run's own launch (its MCP config, settings, mode, model, folders) with `/context` for a
     prompt, nothing resumed and nothing kept (`--no-session-persistence`); none with skills off or a lean run (the CLI
     has no `/context` behind `--disable-slash-commands`). It runs beside the turn, in its own private launch folder,
     60 s at most, on the plugin's scope.
4. **Where it shows** (reaches, ADR-0040): the GUI (browser, desktop, the phone apps: one shell) as a chip after the
   checkpoint in the first message's foot (`37.1k in`, `~25.9k in` while only the probe's estimate is known, `Context`
   with no figure), opening a dialog (`shell.context`, lazy, its CSS with it): the total of the window, one bar by
   category, then Instructions, MCP servers (the ones that didn't connect flagged and opened), Skills, Agents, Built-in
   tools, what stays out of the request, the CLI's version, model and mode, and Copy as text. The TUI draws one dim
   line under the first prompt and, on `c`, the dialog's text in a box (it reads the turn live, so the probe's numbers
   fill it in while it's open). The CLI says the line under `wisp show <id>`'s head and the dialog's text with
   `wisp show <id> --context` (`--json`: the context as stored), in the dialog's words (`crates/wisp/src/context_text.rs`).
   Agents and scripts read the turn's `ext` through the turns they already read.

## Consequences

- A first turn with the switch on writes its turn row a few more times while it starts (each a small merge under the
  task's lock, off the event loop), and Claude Code starts a second short process that loads the same MCP servers.
  Off by default for that.
- Nothing on the first screen grows but the chip (`context-chip.ts`, a few lines); the panel, its CSS and its words
  load with the dialog.
- Harnesses that say more later add a probe or `Context` events; the dialog shows whatever the context has.

## Edge cases (tested)

- Lists merge by name across the CLI's two spellings; an estimate's `approx` goes when an exact count comes; the first
  total stays (`plugins/runtime/core/src/context.rs`).
- `/context`'s answer: free space, the autocompact buffer and deferred rows are no part of the request; an error or
  another answer is no context (`plugins/claude/core/src/context.rs`).
- Instruction files are looked for up to the repo's root and not above it; a skill folder without `SKILL.md` isn't
  one (`plugins/runtime/host/src/context.rs`).
- The probe resumes nothing, keeps nothing, and isn't made with skills off or lean (`plugins/claude/host/src/lib.rs`).
- The chip's three wordings, the panel with full Claude data and with only wisp's view, Copy as text
  (`packages/shell/test/context-view.test.ts`); the TUI line and the CLI's text in the dialog's words, Claude's and
  another harness's, and empty (`crates/wisp/src/context_text.rs`); `c` opens it and any key but j k closes it
  (`crates/wisp/src/tui/tests.rs`); `wisp show --context` parses and isn't refused (`crates/wisp/src/args_tests.rs`).
