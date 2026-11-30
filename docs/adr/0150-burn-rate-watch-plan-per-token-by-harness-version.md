# ADR-0150: Burn-rate watch: the plan each harness version takes per 1M tokens, and a warning when an update makes it jump

- Status: accepted (owner's delegate, 2026-11-30: TRY-37, "be the judge")
- Date: 2026-11-30
- Source: TRY-37. agy 1.5.17 charged 4x the quota per token that 1.5.16 did (antigravity-cli#1890, an HN thread with
  626 points), and users say the same of Codex (#64646) and Gemini CLI (#30531). The harnesses' own `/usage` and
  `/status` show only the percent of the plan left. None of them shows cost per token or compares two versions.

## Context

Drain watch (`budget-core::drain`) already counts, for each run that ends, what each window of the account moved
while the run worked (`Acc::run`). It compares that against the run's units of work and flags runs that cost much
more than usual. It doesn't know which harness version ran. Because it compares the last two hours against two
weeks, an update that makes every run cost more becomes the new "usual" within days. `TurnEnded` carries the agent,
model, account and tokens, but not the version. The version is known in two places: the Claude parser's `Cli` event
(kept as `cli.version` on the turn), and `runtime`'s detected version (`setup::latest_versions`, `harness:<id>`).

## Decision

1. **`TurnEnded.harness_version`** (additive, optional): the version the CLI reported for that turn, otherwise the
   version wisp detected for the harness in this process, otherwise none.
2. **Budget keeps a cell per (window, model, version)** on the account's row (`Acc::burn`, inside `budget_acc`'s
   body, so no migration). Each cell holds tokens, plan moved (0..1), runs, first and last use. A run adds to its
   cell before Drain watch's `spend` clears `Acc::run`. The data stays bounded: 48 cells per account, and a cell
   unused for 60 days is dropped. A run without a version, a model or tokens is not recorded.
3. **The rate** is the percent of the window per 1M tokens. **A jump** compares, on one window and one model, the
   newest version (by first use) with the version seen just before it. Both need 2M tokens or more, and the newer
   one must take at least the setting's multiple (≥ 1.5×). Comparing one model at a time means a model switch never
   reads as a jump. The biggest jump on the account is the one shown.
4. **`AccountView` gains `burn`** (every version's rate, newest first) **and `burnJump`**. The host hides the jump
   below the setting `budget.burnWatch` (`off`, `1.5`, `2`, `3`; default `1.5`). The rates always show. The setting
   is on by default because it only shows a warning and changes nothing (D-0023 is about integrations, not this).
5. **Dismiss reuses `budget.dismissDrain`**, with the jump's id (`burn:<window>|<model>|<from>|<to>`) as the window.
   No new command. A later pair of versions that jumps shows again.

## Not done (follow-up)

- **Pin the old version** (the ticket's *Pin 1.5.16* button). `accounts.upgrade` only goes to the latest version.
  Installing a given older version is a new accounts contract, and downgrading a harness is the owner's call. The
  card says what happened and has Copy report for the vendor's tracker.
- A phone note when a jump first appears. Drain watch's note path could carry it.

## Places it reaches (ADR-0040)

- Inside wisp: Settings → Usage shows each account's *plan per 1M tokens by version* (the kit's `PlanCompare`,
  with Copy report), the jump card with Copy report and Dismiss, and the Burn-rate watch setting.
- From the harness, the CLI and MCP: `budget.view` returns `burn` and `burnJump` for each account.
- As code: `budget.burnWatch` is exported with the settings (`kinds.schema.json`).

## Edge cases and tests

- `burn::tests`: a 4× update is a jump, with both rates and the card's words. Too few tokens, a model switch, a
  cheaper update or no version is not. Dismiss quiets that pair and a later jump shows. Cells stay bounded and age out.
- `drain::tests::the_burn_card_shows_at_the_settings_jump_and_not_when_off` (host).
- `finish::tests::a_turns_harness_version_is_what_its_cli_said_else_what_wisp_detected` (runtime).
- `plugins/budget/ui/test/burn.test.ts`: rows by window and model, newest first, "too few to compare", the card's words.
