# ADR-0190: Secrets from 1Password, and secret requests from agents

- Status: accepted
- Date: 2026-12-06
- Source: owner, 2026-12-06 ("Build secrets from 1Password, plus secret requests from agents"), after t3code's
  *Secrets* (its user docs `secrets.md`, `secrets-1password-service-account.md`, `secrets-1password-connect.md`).
  The idea is ported, not the code.

## Context

wisp keeps every secret in `~/.wisp/secrets.json` (0600, ADR-0004/0005), read through the kernel's `Secrets` service.
Formulas, connectors, ACP agents, channels and triggers name one as `${secret:NAME}`, and each plugin reads it when it
launches a process or calls out (`plugins/acp/host/src/ops.rs` `env_for`, `plugins/connectors/host/src/kinds.rs`
`expand`, `automations` `secret_of`, `events` sinks, `resources` capability). Two gaps:

1. **The value has to be pasted into wisp.** A team whose keys live in 1Password copies each one into secrets.json, by
   hand, on every computer and every cloud box, and the copy goes stale when the key rotates.
2. **An agent that needs a key mid-task has no private way to get it.** It asks in chat (`ask_user`), the user types the
   key as the answer, and the key is now in the task's transcript, its row, the change table, the sync stream, every
   client's cache, `.wisp-task` shares and `.wisp/tasks/` history. The only masking today is the terminal context's
   (`termctx_cli.rs`) and `.env` values a task *read* (ADR-0050, view-time only: the stored rows keep them).

## Decision

### 1. A plugin, `wisp.secrets`, off by default

`plugins/secrets/{api,core,host,ui}`. Everything below is behind the server setting **`secrets.enabled`** (default
**off**, D-0023). Off, nothing changes: no tool is offered, no `op` runs, `${secret:NAME}` reads secrets.json as before.

### 2. Providers are an extension point; 1Password is the first

- **`secrets.provider@1`** (owned by `wisp.secrets`): `id`, `label`, `scheme` (`op`), `status()` (installed, signed in,
  which account, how: desktop app or service account), `resolve(reference)`, and the picker's `vaults()`, `items(vault)`,
  `fields(vault, item)` (labels and references only). Another vault (Bitwarden, Vault, Doppler, …) is one more
  contribution; nothing else changes.
- **1Password through its own CLI**, `op`, on the machine running wisp. **No new Rust dependency**: wisp shells out
  through the kernel's `proc` service (`op --version`, `op whoami --format json`, `op read --no-newline <ref>`,
  `op vault list`, `op item list --vault`, `op item get --vault … --format json`), argv only, never a shell.
  - **Desktop app** (a person's computer): `op` asks the 1Password app, which may show its own approval (Touch ID). wisp
    waits for it (see §5) and says *Waiting for approval in 1Password* meanwhile.
  - **Service account** (a headless box, a grid box, CI): the user pastes a service-account token in Settings →
    Secrets (`secrets.token`, `uiOnly`). It is kept in secrets.json (`secrets/token:1password`) and
    reaches `op` only as `OP_SERVICE_ACCOUNT_TOKEN` in its environment (never argv, ADR-0116). A box's
    `OP_SERVICE_ACCOUNT_TOKEN` in wisp's own environment is used when none is saved.
  - **1Password Connect** (t3code's third mode) is not in this ADR: Connect needs a self-hosted server and an HTTP client
    of its own; it is a second provider later.
- **A reference** is `op://vault/item/field` (1Password's own syntax, `[section/]field` allowed). Where a value is
  written in wisp, a reference may be written instead:
  - **in secrets.json**: `wisp secret set LINEAR_API_KEY op://Work/Linear/credential` (a reference is not a secret, so it
    may be an argument), Settings → Secrets' *Add a 1Password reference*, or `secrets.setRef`: the stored value *is* the
    reference. Every `${secret:LINEAR_API_KEY}` then
    resolves through 1Password: connectors' env and headers, ACP agents' env, triggers' webhook secrets, events'
    sinks, resources' capabilities. **Channels are not switched**: their Settings pane shows the stored token (to edit
    it), so a channel token stays a value; a later change can split channels' read for sending from their read for
    showing.
  - That is the only place: a task's prompt, a connector spec or a formula never hold an `op://` value of their own (they
    hold `${secret:NAME}`, as today), so the one secret store stays the one place a reader looks.

### 3. Resolving happens at launch, once, in memory

- A kernel point **`kernel.secrets.resolve@1`** (`wisp_kernel::services::SECRET_RESOLVER`) with one function,
  `resolve(raw) -> Option<future>` (None: not a reference I know). `wisp.secrets` contributes one resolver, which picks
  the provider by scheme. **`services::reveal(ctx, key)`** is `Secrets::get` followed by that resolver: the readers that
  start a process or send a value (`acp` `env_for`, `connectors` `expand`/`expand_lookup`, `automations` `secret_of`,
  `events` sinks, `resources` capability) call `reveal`; screens that show what is stored keep
  `get`, so Settings shows `op://Work/Linear/credential`, never the value.
- A resolver also says which values it **claims** (`claims(raw)`, `services::is_reference`). With the switch off, or a
  read that fails, `reveal` of a claimed reference is **none**: the reader treats the name as unset (a connector whose
  key can't be read is left out of the run, an ACP variable stays unset, a sink or webhook has no secret, a capability
  set takes no key) and never sends `op://…` as if it were the value. With the plugin itself uninstalled nothing claims
  it, and `reveal` is `get`.
- **Read at launch, never at start**: connectors keep a name stored as a reference unexpanded in their cached list and
  read it in `runtime.run`'s `ready` before each run; a capability set's key is read in the background after start, so
  a locked 1Password never holds up `wisp serve`.
- **A resolved value is held in memory only**, in a per-reference cache for **5 minutes** (one approval in 1Password
  covers a burst of launches, as `op`'s own session does), cleared when the setting goes off, the provider is signed
  out, or wisp stops. It is never written to the store, secrets.json, a log or a launch file other than the one the
  process reads (ADR-0116's rules apply unchanged).

### 4. Secret requests from agents

- **The MCP tool `secret_request`** (contributed through `mcp.tool@1`, audience agent, hidden from a side
  discussion): `{ name, reason, as?: "env" | "file" }`. `name` is an environment-variable name (`^[A-Z_][A-Z0-9_]{0,63}$`),
  not one a process is shaped by (`PATH`, `HOME`, `SHELL`, `LD_*`, `DYLD_*`, `NODE_OPTIONS`, `WISP_*`, …): those are
  refused with the reason. Permission **`ask:secret`** (agent sets already allow `ask:*`; `secrets:*` stays denied, so an
  agent can never *read* the user's stored secrets, only ask).
- It writes one **request row** (`secrets_request`: id, task, name, reason, `as`, state `waiting | provided | declined |
  gone`, who answered, when) and **waits for the answer** like `ask_user` (up to 30 minutes; Claude Code's MCP timeout
  is already raised for that). The row never has a value field.
- **The band** (the owner's pick, mock B): one line per request. A **waiting** one sits in the task's reply box over
  its text (`shell.task:composer-top`, before the queued follow-ups), so it is in view however long the task is (QA:
  over the turns it scrolled away on a long task); answered ones stay over the turns (`shell.task:band`). The lock,
  *Asks for NAME* (the reason on hover), *Decline* and *Answer…*. *Answer…* opens a dialog (the kit's `PickPanel`), its head the
  secret's NAME and a switch between *Type it* (the reason, a masked field that takes focus, *Provide*) and *1Password*
  (vault → item → field in three columns edge to edge, `PickColumns`, the picked field's reference in the foot bar
  beside *Provide*; on a phone one list at a time with a way back and a close button). Answered, the line shows only **Provided** (with the picked item's
  title on hover), **Declined** or **Ended**. When the agent asks, wisp sends a notice (the toast and the phone's
  notification, ADR-0094), never a form: the value is typed only in wisp's UI or the CLI's hidden prompt.
- **`secrets.provide { id, value | reference }`** and **`secrets.decline { id }`** answer it. `provide` is `uiOnly`
  ("the value is typed in wisp's card or the CLI's hidden prompt; an MCP call would put it in that harness's
  transcript"); the CLI is `wisp secret provide <request>` reading the value hidden or piped, never as an argument.
  The client sends it with `optimistic: 'none'` and a new, additive `secret: true` on `defineCommand`: its args are
  never written to the outbox's storage (a reload drops it unsent rather than keep the value on disk) and never form
  a dedupe key.
- **Where the value goes**: secrets.json as `secrets/request:<task>:<NAME>` (so a restart doesn't lose it and redaction keeps
  working), a **0600 file** `<home>/secrets/requests/<task>/<NAME>` in a 0700 folder, and **the task's process
  environment as `NAME`** from its next turn on (`runtime.run@1`'s `env`). The tool answers the agent with the file's
  path and the variable's name, never the value: "Provided. It is in the file <path> and, from your next turn, in
  $NAME. Use it inside a command (`export NAME=$(cat <path>)`) and never print it." A picked 1Password item stores the
  reference instead, resolved when the file is written and at each launch (§3).
- **Lifetime**: until the task is deleted (its folder and its `secrets/request:<task>:*` keys go), or the user removes it
  from Settings → Secrets' list (*given to “task”*) or `wisp secret rm`. A task archived keeps it (a follow-up may need it).

### 5. Redaction: the value never reaches the store

- A runtime point **`runtime.redact@1`** (additive): `redact(session, line) -> Option<String>`. The runtime calls it on
  **every line a harness writes, stdout and stderr, before the parser sees it** (`drive.rs`, the one place a run's
  output enters wisp). `wisp.secrets` replaces each provided value of that task, and every resolved reference that task's
  launch used, with `[secret NAME]`: the raw value and its JSON-escaped form (the stream formats escape `"`, `\` and
  newlines). What the parser never sees is never in a step, an answer, a presentation, a row, the change table, the sync
  stream, a share or `.wisp/tasks/` history.
- Cost: one map read per line for a task with no secrets (none have them unless the plugin is on and the task asked or
  used a reference); a task with secrets does one substring search per value per line.
- A value under **8 characters** is refused at `provide` (too short to keep out of the transcript without hiding other
  text); the card says so.

### 6. Logs

- No `tracing` field ever holds a value or `op`'s stdout. `op`'s stderr (its error, never a value) is logged at debug
  through `wisp_envmask::mask_secrets`. A command's span carries only its id (the kernel's rule already).

### 7. Failure modes (what the user sees)

| Situation | What happens |
|---|---|
| `op` not installed | Settings → Secrets: *1Password CLI isn't installed* with the install link; `reveal` of an `op://` leaves that variable unset (the process sees it missing, never a reference sent as a key); the card has no *Pick from 1Password* |
| signed out / app locked | status *Locked*: the next `op` call opens 1Password's own unlock; wisp waits |
| desktop approval pending | `op` blocks; wisp waits up to **60 s** per call off the hot path (the run's start awaits its own references only, inside `runtime.run`'s existing wait; no other task, list or stream waits); the status line says *Waiting for approval in 1Password*; timed out, the variable is unset and the task's first line says which name wasn't resolved and why |
| service-account token wrong or revoked | status *Failing* with `op`'s message (masked); nothing resolves |
| a reference to a missing item/field | that one name unset, the reason in the task's notice and Settings |
| the setting turned off mid-task | the cache is dropped, waiting requests answer *declined* ("secrets are off"), provided values stay in secrets.json until removed |
| wisp restarts while a request waits | the request is `gone`; the agent's call ended with the server; the card says *Ask again* |
| the task is stopped while waiting | the request is `gone` (the turn's end settles its waiting requests, and the dropped call does too), the tool answers that it was taken back |
| the task's harness kept running between follow-ups (ADR-0183) | a value provided since its launch changes the run's env, which `same_process` compares, so the next turn starts a new process that has it; until then the parked one never sees it |
| two requests for one name | the newer replaces the older's value; each card shows its own state |
| a value printed transformed (base64, reversed, split across two output lines) | not caught: redaction is by exact value; the agent is told never to print it |

### Agent writes (ADR-0115's list, with `secrets.ask`)

An agent's capability set reaches one new write, `secrets.ask` (permission `ask:secret`, under the `ask:*` agents
already have): it files the request the user answers on the card, and gives the agent nothing by itself. The list as it
stands after this ADR (with ADR-0184's `runtime.agent.message`, which merged first):

```agent-writes
connectors.call
crew.agent.kit
crew.ask
crew.assign
crew.checkin
crew.export
crew.reply
crew.wake
crew.wakeMentions
devices.agent
git.checkout
git.clone
git.commit
git.restoreTurn
git.revert
git.stage
goal.check
goal.drop
goal.pause
goal.resume
goal.set
history.resumeRequest
later.add
later.agent.schedule
later.cancel
later.cancelPlan
later.done
later.edit
later.editPlan
later.park
later.plan
later.tick
machines.bring
machines.carry
machines.dropCopies
machines.route
machines.send
machines.uncarry
mcp.rpc
runtime.agent.message
runtime.agent.tag
runtime.agent.task
runtime.agent.watch
runtime.answer
runtime.appState
runtime.approval
runtime.archive
runtime.ask
runtime.btw
runtime.btw.drop
runtime.card
runtime.compact
runtime.create
runtime.delegate
runtime.followUp
runtime.forLater
runtime.fork
runtime.held
runtime.markRead
runtime.moveStuck
runtime.note
runtime.pin
runtime.probe
runtime.projectRun
runtime.queue.cancel
runtime.queue.edit
runtime.queue.merge
runtime.queue.order
runtime.queue.sendNow
runtime.queue.text
runtime.quick
runtime.quickCancel
runtime.release
runtime.rename
runtime.rerun
runtime.restoreSession
runtime.reveal
runtime.setAgent
runtime.setLean
runtime.setMode
runtime.setState
runtime.settle
runtime.setup.ask
runtime.stop
runtime.terminal
runtime.unask
sandbox.bring
sandbox.dismiss
sandbox.drop
sandbox.launch
sandbox.own
sandbox.place
sandbox.retry
sandbox.seed
sandbox.start
secrets.ask
ship.agent.pr
ship.agent.run
stuff.addStarter
stuff.agent.save
stuff.launch
stuff.receive
stuff.remove
stuff.removeUpload
stuff.resetData
stuff.restore
stuff.reveal
stuff.save
stuff.stop
stuff.update
terminal.agent.preview
threads.fresh
threads.notesUpdate
workflows.edit
workflows.run
workflows.stop
```

### 8. Where it reaches (ADR-0040)

- **UI**: Settings → Secrets (the switch, 1Password's status and how it is connected, references in secrets.json,
  values given to tasks), the in-task card, the 1Password item picker; desktop on v1's look (design/), phones native
  (ADR-0065).
- **CLI**: `wisp secret set NAME op://…`, `wisp secret provide <request> [op://…]` (the value typed hidden or piped,
  never an argument), `wisp secret decline <request>`, `wisp secret requests <task>`, `wisp secret ls` (names and
  references, never values), `wisp secret status` (provider status).
- **MCP**: `secret_request` for agents; `secrets.status`, `secrets.list`, `secrets.vaults`, `secrets.items`, `secrets.fields`
  (labels and references), `secrets.requests`, `secrets.setRef`, `secrets.remove` and `secrets.decline` are commands,
  so the user's harness sees them as tools too. `secrets.provide`, `secrets.token` and `secrets.ask` are `uiOnly` (the
  agent asks through `secret_request`, which waits for the answer).
- **wisp.yml**: unchanged: a formula names `${secret:NAME}`, and NAME's stored value may be a reference. No new
  resource kind: the plugin's one table is a task's requests (`//! resources: data-only`).
- **The phone and desktop apps** draw the same plugin UI (the band and the dialog, phone layout under 640 px).
  **Channels** (Telegram, Slack…) don't show requests yet: a later change can send the notice there, never a form.

## Consequences

- Teams keep keys in 1Password; wisp keeps references. A rotated key is used on the next launch with no edit in wisp.
- An agent can get a key without it entering wisp's records, and the user sees exactly which names a task was given.
- What wisp can't keep private, it says: the harness's *own* session files (`~/.claude/projects`, codex's) are the
  harness's, and hold whatever the agent printed there; the agent's commands may still leak a value it prints in a
  transformed form; and `op` itself is 1Password's code, trusted as the user's own CLI.
- Two additive contracts (`kernel.secrets.resolve@1`, `runtime.redact@1`) and one plugin point (`secrets.provider@1`).
  No new dependency.
