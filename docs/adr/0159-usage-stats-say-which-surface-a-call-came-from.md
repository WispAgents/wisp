# ADR-0159: Usage stats say which surface a call came from; every MCP tool call is one `mcp_tool` event

- Status: accepted
- Date: 2026-12-02
- Source: the owner asked whether there were PostHog events for the CLI and MCP (there weren't any for the CLI, and
  only five MCP tools had one), then: "Add a `surface` property and an `mcp_tool` event". Extends ADR-0021 (the
  catalogue) and ADR-0040 (meeting users where they work: we can now see where they work).

## Context

ADR-0040 has every feature reach the user from where they already are: the app, the terminal (CLI, TUI), their
harness over MCP, scripts with an API key. The usage stats couldn't tell those apart. The CLI and the app call the
same commands, so a task started with `wisp "…"` and one started from the composer sent the same `turn_started`.
On the MCP side, `plugins/mcp/core/src/telemetry.rs` turned five tools into named events (`agent_launch`, `agent_task`,
`ask_user`, `crew_tool`, `connector_tool`), and every other tool call (`wisp_list`, `wisp_wait`, the ship, later and
workflow tools, plugins' tools) sent nothing. There was no way to see which tools agents use, which fail, or how long
they take.

## Decision

1. **The kernel's `Caller` carries an optional `surface`** (additive), set at the edge (`wisp-api`'s
   `auth::surface`) with the token's set:
   - a request to `/api/mcp` is `mcp`, whoever sent it (a task's agent, or the user's editor through `wisp mcp`);
   - else the client's own `x-wisp-surface` header, when it is `ui`, `cli` or `tui` (any other value counts as none).
     `@wisp/client` sends `ui` (the web page, the desktop app, the phone apps' page). The `wisp` binary's HTTP client
     sends `cli` on every request, or `tui` once `wisp tui` starts;
   - else a call with an API key (`x-wisp-key`) is `api`;
   - else none (a script with the token, an older client).

   Nested calls keep their caller, so they keep its surface too. **It is for usage stats only.** A client can say
   anything in a header, so no capability, scope or rule may ever read it.
2. **A turn records where its prompt came from.** `runtime.create` and `runtime.followUp` copy the caller's surface
   into the queue item (`QueueItem.surface`), and the turn gets it from there (`Turn.surface`, additive, optional).
   `StartArgs.surface` and `FollowUpArgs.surface` are `#[serde(skip)]`: only the handler sets them, never the wire.
   A turn wisp starts itself (a report back, a goal check, a schedule) has none. `turn_started` and `turn_ended`
   carry `surface` (catalogue keys added on purpose, `V2_ADDED`).
3. **`telemetry.track` adds the caller's surface** to an event when the sender didn't set one. As with every key, it
   is kept only where the catalogue lists it for that event. Most plugins track from their own root call, which has
   no surface. So this applies when a plugin tracks with the user's call (as `wisp.automations` does), and lets a
   later event opt in by listing `surface`.
4. **A new catalogue event, `mcp_tool`** (owner `wisp.mcp`), for every tool call on wisp's MCP server, built in or
   contributed by a plugin:
   `{tool, by: agent|user, ok, ms, contributed, surface, agent}`. It is sent off the call's path (`ctx.spawn`), so a
   tool never waits on usage stats. A tool name the server doesn't know is a client's text, so it goes as `unknown`.
   The arguments and the answer are never sent. The five named events stay as they are: PostHog's dashboards use
   them.

## Where it reaches (ADR-0040)

The app, the CLI, the TUI, MCP (agents and editors) and the API. Channels and triggers run as their plugin, so they
have no surface. They already have `channel_event` and `trigger_fired`.

## Edge cases

- `wisp mcp` sends `x-wisp-surface: cli` because it is the `wisp` binary, but its requests go to `/api/mcp`, so they
  count as `mcp`. The path comes first. Tested in `auth::tests` and `serve_telemetry`.
- An unknown header value (`<script>`) is dropped, not stored.
- A tool refused before it runs (not in the agent's formula, a guard) sends no `mcp_tool`. Only calls that ran
  count, and `ok: false` marks the ones that failed.
- Queue items and turns written before this change have no `surface` and read as none.
- Opting out (`WISP_TELEMETRY=0`, `DO_NOT_TRACK`, Settings) applies to `mcp_tool` like every event: the pipeline is
  unchanged.

## Consequences

PostHog can break any turn down by surface and see MCP usage per tool. A new client sends its own `x-wisp-surface`,
and a new value is one entry in `auth::SURFACES` plus this ADR's list. An event that wants the surface lists
`surface` in the catalogue, and its sender tracks with the user's call or sets the key itself. `mcp_tool` adds one
event per tool call, batched like the rest (15 s or 50 events).
