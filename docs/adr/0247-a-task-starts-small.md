# ADR-0247: A task starts small: short instructions, and one tool for the commands it seldom needs

- Status: accepted
- Date: 2026-12-25
- Changes ADR-0040 and ADR-0107 for a task's agent: a command is one it can call, no longer always a tool it is listed.
  The user's own harness (`wisp mcp`, `wisp skill install`) is listed every command, as before.

## Context

After ADR-0243 Claude Code still took about 0.5 s longer on a small edit in wisp than in Paseo, and 1 s on a small
function. The same `Edit` call, byte for byte but the folder, took 0.80 s to write in wisp and 0.57 s in Paseo.

Replaying wisp's launch with one part taken out at a time, then with its instructions swapped for other text:

- It is a step, not a slope: 0.51 to 0.66 s in a session that starts below about 23,000 tokens, 0.70 to 0.97 s above about
  24,000. Between the two both were seen. Neutral text of the same length slows it as much as wisp's own.
- It is the start that counts: Paseo's sessions start at 24,500, just below where it bit them, and stay fast as they grow.
- wisp started at 28,800: about 3,000 were the names of some 190 generated tools (one per command, ADR-0040), most of them
  the commands behind wisp's own tools; 18,900 characters were instructions, a third of them block types seldom used.

We measured Claude Code 2.1.358 with Haiku 5.5. We don't know why the step is there, and it may move.

## Decision

1. **A task's agent is listed wisp's own tools and `wisp_command`.** `find` searches the other commands and shows their
   arguments, `name` and `args` run one, nothing lists them. `workflows_run`, `workflows_status` and `workflows_stop` stay
   listed: instructions name them.
2. **A call that names a command becomes that command's own tool call first**, before any check: what refuses it in Plan or in
   a capped task, asks on a card (ADR-0113) or narrows it (`tools:` in a formula) is unchanged. Calling the tool by its own
   name still works.
3. **An agent whose formula has a `tools:` list is listed every tool**, for that list to pick from.
4. **Chat mode's instructions are their own short text** (`CHAT_TASK`) where the agent has wisp's tools: the same rules in
   under half the length, the common blocks with their fields, the others by name. `wisp_blocks` has the fields of them all.
   They also say how long an answer is: a sentence or two for a small edit.
5. **They say to do what was asked, like the code around it, and no more.** With "make sensible assumptions, note them" Claude
   Code put comments nobody asked for in 10 of 20 new files and wrote 3.9 tests where three were asked for; in Paseo 0 of 20,
   and 3.
6. Report mode, subagents and agents without wisp's tools keep the long text.

## Consequences

- The first request of the small edit is 22,000 tokens instead of 28,800.
- Replayed, medians: the function 9.97 s instead of 11.04 s (8 runs each; 10.27 s with Paseo's flags), the small edit 3.40 s
  instead of 3.57 s (12 runs each; 3.21 s).
- Point 5, replayed 20 times each, means: the function 11.5 s instead of 12.7 s (95 % of the difference: 0.3 to 2.1 s; 12.2 s
  with Paseo's flags), no comments, three tests.
- A project with a long CLAUDE.md, many skills or MCP servers starts above the step whatever wisp does: there the gain is the
  smaller request, not the step.
- A command outside wisp's own tools costs the agent a search first.
- Tests: `an_agent_reaches_the_commands_it_isnt_listed_through_wisp_command` (`crates/wisp/tests/serve_mcp_tools.rs`),
  `chat_mode_with_tools_is_short_and_wisp_blocks_has_what_it_leaves_out` (`plugins/runtime/core/tests/chat_mode.rs`),
  `plugins/mcp/core/src/folded.rs`.
