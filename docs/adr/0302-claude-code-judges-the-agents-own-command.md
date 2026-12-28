# ADR-0302: Claude Code judges the agent's own command, and wisp wraps it after

- Status: accepted
- Date: 2026-12-28
- Source: owner, 2026-12-28: "wisp's Bash wrapper must not hide a command from Claude Code's own safety checks, such as `rm -rf ./*`"
- Supersedes: how [ADR-0079](0079-long-threads.md) puts a Claude Code command's long output in a file (its `PreToolUse`
  rewrite); point 4 of [ADR-0301](0301-full-auto-shows-what-claude-code-still-asks.md)

## Context

wisp's `PreToolUse` hook rewrote each Bash command into a script that sends its output to a file. Claude Code checks the
rewritten command, not the agent's. With Claude Code 2.1.358 in Full auto, `cd sub && rm -rf ./*` asks for a yes on its own and
ran without one inside the script. The rewrite also stood between a command and the user's own allow and deny rules, and
the approval card needed code to find the agent's command again.

Leaving out commands that look risky would mean guessing Claude Code's checks, which change with its versions. Replacing the
output afterwards (`updatedToolOutput`) doesn't work for a command that failed, whose output matters most.

## Decision

1. **wisp never rewrites a Claude Code command.** Its hook answers nothing.
2. **The wrapping is Claude Code's shell prefix** (`CLAUDE_CODE_SHELL_PREFIX`, documented), which it applies once a command may run. It
   is a script in wisp's home (`claude/shell`), written when wisp starts, that runs `wisp hook shell <line>`.
3. **Only what's known to be a foreground Bash command is wrapped.** The prefix also gets MCP servers, hooks, background commands and
   Monitor's, and can't tell the last two from a foreground one. So the hook notes each foreground Bash command (matcher
   `Bash|Monitor`: on `Bash` alone a Monitor's looks the same). What has no note runs exactly as Claude Code wrote it.
4. **The card's step lookup of ADR-0301 is gone**: Claude Code asks about the agent's command itself.
5. **Codex keeps its hook's rewrite**: only Full auto has it, where Codex asks nothing (ADR-0097).

## Consequences

- Claude Code asks more often than under the script: each time it would have without wisp.
- On Windows a long output is Claude Code's own to cut: the prefix isn't tried there with MCP servers.
- If Claude Code changes the shape of its line, commands still run and only the output file is lost.

## Edge cases

| Case | What happens |
|---|---|
| The user has a `CLAUDE_CODE_SHELL_PREFIX` of their own | Theirs stays; no output file |
| wisp's home has ` -` in its path (Claude Code would read arguments) | No prefix |
| wisp was moved or removed while Claude Code runs | The script runs the line in the user's shell |
| Plan's read-only sandbox | It holds the prefix too; output goes to the temp folder, as before |
| The command starts a Claude Code of its own | It doesn't inherit the prefix |
| The same command twice at once | One may run unwrapped: its output is Claude Code's to cut |
