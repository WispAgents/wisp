# ADR-0164: an ACP agent signs in, and is fixed when it won't start, inside wisp

- Status: proposed
- Date: 2026-12-04
- Source: the owner asked to make ACP easier to use: "I don't want users to go out of wisp and login", and "when an
  ACP agent errors to start, make it easier to fix; the process should be easy and smooth" (2026-12-04). Extends
  ADR-0158 (any ACP agent is a harness), still behind `acp.enabled` (off by default, D-0023). No new design: the rows
  sit in the agent detail ADR-0158's picked mock (B) laid out, and a sign-in under way uses the kit's `SettingsSignIn`,
  the steps box every built-in harness's sign-in already shows.

## Context

ADR-0158's Test found a signed-out agent and said "Sign in in a terminal, then Test again". A run that failed signed
out showed the turn's sign-in card, whose Sign in opens Settings → Agents on the harness; for an ACP agent there was
nothing to press there, and the harness picker and Home's sign-in slot (`shell.runner:signin`, wisp.accounts) offered
a Sign in that failed, since wisp.accounts signs in only through a CLI's own login (`Harness::login()`).

A failed Test said what went wrong in the agent's words ("npx isn't on this computer's PATH", a timeout, stderr) and
left the fix to the user.

ACP says how an agent signs in: `initialize` answers `authMethods`, each `{id, name, description}` and, since the
auth-methods RFD, a `type`: `agent` (the default: the client calls `authenticate {methodId}` and the agent does the
rest, usually opening its sign-in page in the browser), `env_var` (`vars: [{name, label, secret, optional}]` and a
`link`; the first draft had one `varName`), `terminal` (`args` and `env` to run the agent's own command with, on a
terminal). Zed's agents (Claude Code ACP) say the same with `_meta["terminal-auth"]: {command, args, env}`.

## Decision

1. **The methods are read** (`wisp-acp-core::auth::methods`): every shape above, kept on the Test's result
   (`TestResult.methods`, additive; `auth` stays as their names). wisp acts on three kinds (`AuthKind`): `agent`,
   `key`, `terminal`. An `env_var` method naming no variable is left out.
2. **`acp.signIn {id, method, values}`** (and `acp.signInInput {id, text}`, `acp.signInCancel {id}`; MCP tools and CLI
   like every command, ADR-0040):
   - `agent`: wisp starts the agent as a run would (its command, args, env, a temporary folder) and speaks
     `initialize`, `authenticate {methodId}`, then `session/new` to prove it took (no prompt, nothing spent). A link
     it prints (stderr or a non-ACP stdout line: `https://…`, or `http://localhost…`) is on the row for a browser it
     couldn't open. `session/new` answering "auth required" again is a failure; any other answer is a sign-in that took
     (the Test after it says the rest).
   - `key`: the values go to secrets.json as the agent's env (`env_plan`, the same path as the env rows), then a Test.
     A required variable left empty is refused, naming it.
   - `terminal`: its command (the method's own, else the agent's command with the method's args after the agent's) runs
     on a pty (wisp-proc's, no `script(1)`), with the method's env over the agent's. Its link and a one-time code
     (`ABCD-1234` after the word "code") are read from what it prints, and a code typed back goes to its stdin.
   - One sign-in per agent; it gives up after 10 minutes, and removing the agent stops it. It answers once started;
     the row (`AgentRow.signing: {method, at, link, code, input, error, live}`) follows it on the topic. A sign-in that
     ended is followed by a Test: good, the row's sign-in clears and **`runtime.signInDone(agent, '')`** runs again
     the turn the signed-out card was waiting on (the same rerun a built-in's login gives); not good, the row keeps
     why.
3. **Where it shows**, built from the kit only:
   - Settings → Agents, the agent's detail: under Test, one row per method (its name and description, *Sign in*, or
     *Add key*, which opens the key's boxes in place with *Get a key* when the method gives a link), then the
     `SettingsSignIn` steps while one runs (*Finish signing in on the page … opened in your browser…* until a link
     shows) with Cancel. Ways wisp does by itself come before keys.
   - The harness picker and Home (`shell.runner:signin`): wisp.acp adds the same, compact, for its own agents only;
     wisp.accounts' `SignInHere` now draws nothing for a harness it can't sign in (`signIn: 'none'`), so the two never
     both show and its failing Sign in is gone.
   - The turn's signed-out card is unchanged: it arms the rerun and opens the agent's detail, where Sign in is.
4. **A failed Test carries one fix** (`TestResult.fix`, `wisp-acp-core::fix::diagnose`, sans IO), shown as a *How to
   fix it* row with one button:
   - `install`: the program isn't here. npx → Node.js (nodejs.org, and `brew install node` to copy on macOS), uvx →
     uv (its install page and its install line), anything else → the agent's own website. *Get …* opens the page.
   - `args`: it didn't answer in ACP (an "unknown option" or usage line, stdout that isn't JSON-RPC, or the handshake
     timed out) and its command has no `acp` in it: *Try it* saves the command with `--acp` added, which tests again.
   - `key`: its output names a missing variable (an upper-case name with `KEY` or `TOKEN`, next to "not set",
     "missing", "required"…): *Add key* opens the env box on that name, secret on.
   - `retry`: the network (`ENOTFOUND`, `EAI_AGAIN`…), which a first npx/uvx start needs: *Test*.
   Nothing is guessed past these: an error wisp can't place shows as the agent said it.
5. **What wisp shows stays true**:
   - A turn on one of its agents that ends in error (not stopped, not a subagent's) starts a Test when none runs, so a
     key revoked or a login expired after the last Test shows as signed out, with its sign-in rows, where the turn's
     card sends the user.
   - A program that writes text that isn't JSON-RPC (a chat prompt, a usage line) and nothing in ACP fails its Test 8 s
     after that text instead of at the 2-minute npx allowance.
   - The agents list (wisp.accounts) says *Signed out* for a harness that is here but signed out and has no CLI login
     (an ACP agent), not *Ready*.
   - `acp_agent.signing` is a new column (migration 2); a row written without a sign-in writes it null, so an ended
     sign-in never lingers.

## Consequences

- Places it reaches (ADR-0040): Settings → Agents, the harness picker and Home, the turn's signed-out card (through
  the detail), `wisp acp signIn|signInInput|signInCancel` through the CLI's command mapping, and MCP tools
  (`acp_signIn`, …), so an agent can sign another in with a key.
- A sign-in's link and code are what the agent printed: wisp opens nothing by itself, and a link is opened through
  the platform's `openExternal` (the desktop app's browser).
- `runtime:signInDone` joins wisp.acp's permissions.
- Not done: a live terminal for logins that ask more than one code; a terminal method on a remote machine (the
  sign-in runs where wisp.acp runs, as Test does).
- Edge cases, each with a test: every method shape and a method with no id or no variable left out; `authenticate`
  refused, a method the agent no longer offers, still signed out after it; an agent's own request during a sign-in
  answered `-32601`; a link and a code read through ANSI and OSC 8 escapes, plain `http` only for this computer; a
  terminal method with its own command or the agent's plus its args; a long login keeps its last 64 KB; a key method's
  required value refused when empty; each fix kind, and none when the agent is already in an ACP mode or the error
  can't be placed.
