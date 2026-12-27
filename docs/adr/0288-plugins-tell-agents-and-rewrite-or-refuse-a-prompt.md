# ADR-0288: a plugin tells every agent something, and rewrites, adds to or refuses a prompt of yours

- Status: accepted (owner, 2026-12-27: "all of it and more, i should be able to do whatever i want to wisp with plugins")
- Date: 2026-12-27
- Touches: [ADR-0046](0046-plugins-installed-at-runtime.md) (a plugin with a program of its own), [ADR-0230](0230-ask-wisp-to-change-itself.md) (its card),
  [ADR-0237](0237-the-prompt-box-is-yours-and-never-sends.md) (what you type)

## Context

A plugin could step in before a prompt only from inside wisp. A team's house rules, a short word for a long prompt, or "never
force push" are the usual reasons to want it, and none of them needs a program. Paseo runs a plugin's hook before a message.

## Decision

1. **`contributes.prompts` is declared, not run**: `{ tell, rules: [{ match, replace | add | refuse }] }`, 20 rules, 4000 characters each.
   So the card can show every word of it before you keep the plugin, and it works with no app open.
2. **`tell`** goes to every agent of every task through `runtime.prompt@1`, as wisp's own parts do.
3. **Rules are for what a person types**, on a new task and on a follow-up (`before:create`, `before:followUp`). A prompt with a
   parent or a `by` (a subagent's, a schedule's, a trigger's) stays as its author wrote it.
4. **You see what was sent**: the changed prompt is the one in the conversation. A refusal says which plugin and why.
5. `match` is a regular expression, upper and lower case alike, on the `regex` crate (linear time, 1 MB at most). Plugins go by
   id, rules in their order, each on what the last left. One that would leave nothing to send does nothing.
6. No permission: it reads nothing and calls nothing. The card's lines are the consent.

## Where it reaches

Every way in: the app on every system, Android included, the TUI, `wisp run`, the API.

## Not here

**Refusing an agent's step** as it's about to run. wisp sees a step before it runs only when the harness asks for a yes, and in Full
auto it doesn't ask. Doing it right means each harness's own hooks (Claude Code's `PreToolUse`, the others' equivalents), written
into the run's own settings. That is a decision of its own.

## Alternatives

- **A hook in the app's sandboxed code**: it wouldn't run for the CLI, for a phone, or with the app closed.
