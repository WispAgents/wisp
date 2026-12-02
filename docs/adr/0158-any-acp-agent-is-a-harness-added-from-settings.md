# ADR-0158: any ACP agent is a harness, added from Settings → Agents

- Status: proposed
- Date: 2026-12-02
- Source: the owner asked how a user can set up a harness wisp doesn't support, easily, from the Agents page, and
  picked "wisp.acp only first: ADR, mock, then build behind a Settings switch" (2026-12-02). Off by default (D-0023);
  the design was picked from a mock before it was built (D-0056): B, the registry inline in Settings → Agents'
  detail pane, not a dialog (owner, 2026-12-02).

## Context

Every harness is a Rust plugin contributing one `Arc<dyn Harness>` to `runtime.harness@1` at setup. That point is
fixed once plugins resolve, and only Rust code can implement it: a user can't add an agent wisp doesn't ship, and an
exec plugin (ADR-0046) can't either. So "built-ins get no private API" (ADR-0003) doesn't hold for harnesses.

Many coding agents now speak the **Agent Client Protocol** (ACP, agentclientprotocol.com): JSON-RPC 2.0 over the
agent's stdio, one JSON message per line. The client starts the agent, `initialize`s it, opens a session
(`session/new` with the cwd and MCP servers, or `session/load` to resume), sends `session/prompt`, and reads
`session/update` notifications (message and thought chunks, tool calls and their updates with diffs, plans) until the
prompt's response gives a `stopReason`. The agent asks the client before a tool runs (`session/request_permission`).
ACP keeps a public registry (`cdn.agentclientprotocol.com/registry/v1/latest/registry.json`, 46 agents on
2026-12-02: Gemini CLI, goose, Kiro, Qwen Code, Kimi, Mistral Vibe, Cline, Factory Droid, Augment, Junie, …), each
entry with an id, name, description, icon, and how to run it (`npx` package + args, `uvx` package + args, or a binary
archive per platform with its `cmd` + args and a sha256).

wisp's harness seam already fits ACP: a run is a `Launch` (argv, env, a stdin pipe) plus a sans-IO driver that
reads stdout lines and answers with stdin writes, `close_stdin` and `stop`.

## Decision

1. **A new extension point, `runtime.harnesses@1`** (`wisp_runtime_api::HARNESS_SOURCE`): a `HarnessSource` returns
   the harnesses it has *now* (`fn harnesses(&self) -> Vec<Arc<dyn Harness>>`). `wisp_runtime_api::harnesses(ctx)`
   is the one way to list harnesses: the static `runtime.harness@1` contributions first, then each source's, an id
   already taken dropped (a built-in wins). Every place that read `ctx.contributions(&HARNESS)` reads it instead
   (runtime, accounts, budget, crew, later, worktrees). A source whose list changed runs `runtime.agents` with
   `fresh` (that agent's id), so the runtime detects it again and the picker and Settings → Agents show it at once
   (ADR-0066). No new event: the existing re-check is the one way a harness list refreshes.
   Any plugin may contribute a source; wisp.acp is the first, a declarative recipe kind can be the next.
2. **A new plugin, `wisp.acp`** (`plugins/acp/{core,host,ui}`):
   - `wisp-acp-core` (sans-IO): the ACP client as a `HarnessParser` (below), the registry's JSON read into entries
     for this platform, and an agent's launch from its spec.
   - `wisp-acp-host`: one `AcpHarness` per declared agent, the `HarnessSource`, the resource kind, and the commands.
   - `@wisp-plugin/acp-ui`: *Add an agent* (an item of Settings → Agents' list) and the agent's own rows in its detail.
3. **An agent is a resource, kind `acp`** (wisp as code, ADR-0026), kept as declared like a connector
   (`StoredKind`), so `wisp.yml` export, import and diff carry it:
   ```yaml
   acp:
     gemini:
       name: Gemini CLI
       registry: gemini             # the registry id it came from (icon, description, updates); empty: custom
       command: npx
       args: ["-y", "@google/gemini-cli@0.72.0", "--acp"]
       env: { GEMINI_API_KEY: "${secret:acp:gemini:GEMINI_API_KEY}" }
       enabled: true
   ```
   The id is the harness id, `[a-z0-9-]{1,32}`, and may not be a built-in's (`claude`, `codex`, …). Secrets go in
   `secrets.json` under `acp:<id>:<NAME>` and are referenced as `${secret:…}` (the connectors rule: an agent reads only
   its own or a formula's), read when the kind is applied and at start into the source's memory, so a launch never
   waits and a secret is never on argv (ADR-0116).
4. **The switch.** Setting `acp.enabled`, off by default (D-0023). Off: the source returns no harness, and Settings →
   Agents shows only a row *Other agents (ACP)* with the switch. On: the list ends with **Add an agent**, and each
   added agent is a harness row with a detail like a built-in's.
5. **Adding one** (`acp.add`, `acp.remove`, `acp.registry`, `acp.test`; MCP tools like every command, ADR-0040):
   - `acp.registry` fetches the registry through the Net service (one HTTP client), keeps it in the plugin's folder
     for a day, and answers the cached copy offline. Entries this platform can't run (a binary with no archive for
     it) are left out.
   - `npx` and `uvx` entries run as `npx -y <package> <args>` / `uvx <package> <args>`: nothing to install, and the
     package is pinned to the registry's version. A `binary` entry runs the `cmd`'s file name from PATH (`goose acp`);
     not found, the row says how to install it (its website) and Re-check. Downloading the archive is a later change.
   - **Custom**: a name, a command line, env vars (secret or not). For any ACP agent not in the registry.
   - **Test** (`acp.test`) starts the agent, `initialize`s it and opens a session in a temp folder, then stops it: it
     answers the agent's name and version, whether it can resume (`loadSession`), take wisp's HTTP MCP server
     (`mcpCapabilities.http`) and images, its auth methods, and the error if any (not found, not ACP, signed out).
     No prompt is sent, so it spends nothing.
6. **A run** (`AcpHarness::launch` + the parser):
   - Launch: the agent's command, args, env, stdin piped, the turn's cwd. Writes, in order: `initialize`
     (protocolVersion 1, no client `fs` or `terminal` capabilities: the agent uses its own tools, so every change goes
     through the user's files as with every harness), then on its answer `session/load` (a resume, when it said
     `loadSession`) or `session/new`, each with the cwd, `additionalDirectories` (the task's dirs) and the run's MCP
     servers in ACP's shape (`env`/`headers` as `{name, value}` lists; HTTP ones only when it said `mcp.http`, else
     left out and the agent asks with a question block), then `session/prompt` with the prompt as a text block
     (attachments as `resource_link`s, images inline when it said `image`).
   - Updates to events: `agent_message_chunk` → `Text` (chunks joined per message, flushed when anything else comes),
     `agent_thought_chunk` → `Thinking`, `tool_call` → `Tool` (ACP's kind mapped: read, edit/delete/move → edit,
     execute → run, search, fetch → web, think → plan, other → tool; its first location is the file), and
     `tool_call_update` → `ToolOutput`/`ToolError` and, for each `diff`, a `Change` (`oldText` null: an add).
     `plan`, `available_commands_update`, `current_mode_update` and `usage_update` are read and dropped for now. The
     session id is a `Session` event. A `session/load`'s replayed history is dropped (it was shown when it ran).
   - The end: the prompt's answer → `Result` (its text the last message; `cancelled` → stopped; `refusal` and
     `max_tokens` → their stop reason), then `close_stdin` and `stop: Terminate` (an ACP agent doesn't exit by itself).
     An error answer `-32000` (auth required) → `auth_failed`, so the turn shows a sign-in card. The process exiting
     first → a `Result` from stderr, as for every harness.
   - **Stop** sends `session/cancel` and waits for the `cancelled` answer (the stop grace, then terminate).
   - **Permissions** (`session/request_permission`), by the task's mode, answered at once from the agent's own
     options: Full auto picks `allow_once` (or `allow_always`); Edits allows read, search, think, fetch and edit kinds
     and rejects the rest; Plan allows only read, search, think and fetch. A rejected one is a `Blocked` event, so the
     user can allow it and retry (the existing card). A live approval card over stdin is a later change.
     Found running opencode: an agent asks only for what its own config says to ask about, and opencode's default
     runs shell commands without a `request_permission`, so Edits and Plan bind only as far as the agent asks. The
     agent detail says so; mapping wisp's mode to the agent's own ACP session modes (`session/set_mode`) is the
     follow-up that closes it.
   - A request wisp doesn't serve (`fs/*`, `terminal/*`, anything else) is answered `-32601`, never left hanging.
7. **What a harness row says.** `detect`: the command found (`which`), its version from the last test or run's
   `agentInfo`, and the registry's or the test's model-free info: one model, *Default*, until ACP's model selection is
   stable. `info()`: `system_prompt_flag: false` (wisp's prompt goes ahead of the first prompt), no `ask_tool` yet,
   `session_ids` false, `fork` false. `resume_command` none (no terminal take-over).
   `program()` the command, so the harness watch pins it.

## Consequences

- `wisp-runtime-api` grows a point and a function; every harness reader moves to `harnesses(ctx)`. A built-in id
  always wins, so an ACP agent can't shadow Claude. A registry agent named like a built-in gets `-acp` on its id
  (`opencode-acp`, "OpenCode (ACP)"), so both can be used side by side.
- `@wisp/shell` gains an input, `shell.settings:agentsAdd` (additive): items a plugin adds at the end of Settings →
  Agents' list, each with its own detail, named by its extension's `bar.label`. wisp.acp's *Add an agent* is the
  first; an added agent's own rows go on the existing `shell.settings:harness`. The pane shows *Can't start* for a
  harness that's found but whose check failed, and drops a harness the runtime no longer lists.
- `runtime-api`'s `Stdin` gains `Stream(bytes)`: written first and kept open (`Bytes` is written then closed). An ACP
  run needs stdin open for the rest of the conversation; the parser's `writes` go on it.
- An npx agent's first run downloads its package (npm's cache after that); the first turn is slower and needs the
  network. The Test button does that download, so it happens before the first task.
- ACP agents get no usage windows, accounts, live limits, fork, take-over or model list. Their detail says what works
  ("Resume · MCP · Images") from the last test, so nothing is promised that doesn't.
- Places it reaches (ADR-0040): Settings → Agents, the task picker and launcher (it's a harness), `wisp acp
  list|registry|add|update|remove|test` through the CLI's command mapping, MCP tools (`acp_add`, …), and `wisp.yml` (`acp:`).
- Later: download binary archives (sha256-checked) into the plugin's folder; live approvals over stdin; ACP's mode
  and model selection; the declarative recipe kind for CLIs that don't speak ACP, on the same point.
- Edge cases, each with a test: an id taken by a built-in or another agent is refused; a removed agent's tasks keep
  their history and say the agent is gone; the switch off hides every ACP harness without deleting them; an agent that
  prints non-JSON lines (logs) on stdout has them skipped; a message split over chunks is one `Text`; an agent that
  never answers `initialize` fails the run at the start timeout; a permission request after Stop is answered
  `cancelled`; a secret missing from `secrets.json` leaves the env var unset and the test says which.
