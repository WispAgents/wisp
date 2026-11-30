# ADR-0151: Burn-rate watch's Pin installs the version before a costly update, the way the harness was installed

- Status: accepted (owner, 2026-11-30: "you judge and merge"; TRY-38)
- Date: 2026-11-30
- Source: TRY-38, the part of TRY-37 that ADR-0150 left for later.

## Context

ADR-0150's card says "Antigravity 1.5.17 uses 4.0x the plan per token of 1.5.16". It didn't build the ticket's
**Pin 1.5.16** button, because `accounts.upgrade` could only install the latest version and a downgrade needed a
decision.

## Decision

1. **`accounts.upgrade` takes an optional `version`** (`UpgradeArgs { agent, version? }`, additive on the wire). This
   adds no new command, permission or MCP tool: a pin is an update to a version the user names. The version is cut
   to its number (`wisp-accounts-core::update::pin_version`: digits and dots, then letters, `-` and `+`). Anything
   else is refused, because the value goes on npm's command line.
2. **The pin uses the same install routes as an update**, with `<package>@<version>` in place of `@latest`: the
   tools folder or a global npm install. An install that updates itself (`claude update`) only reaches the latest,
   and Homebrew or an unknown copy isn't wisp's to replace. Both answer with the exact command to run
   (`npm install -g <package>@<version>`). After the run, the version detected says whether the pin took, the same
   check an update gets (`still_behind`).
3. **One click, then a confirm.** The card's **Pin 1.5.16** opens a dialog that names the cost ("1.5.17 takes 4.0x
   the plan per token of 1.5.16"), what wisp will do, and how to undo it (Update in Settings → Agents). This is the
   same pattern as Merge.
4. **`TurnEnded.harness_version` is the version's number** (`codex-cli 0.58.0` is `0.58.0`). One version then has
   one name in Burn-rate watch's cells, and the Pin installs exactly what the card names.

## Places it reaches (ADR-0040)

- Inside wisp: the burn card's Pin and its confirm (Settings → Usage).
- From the harness or MCP: `accounts.upgrade {agent, version}`, through the same permission as Update.

## Edge cases and tests

- `update::tests::a_pin_version_is_the_number_alone`: `v1.5.16`, `codex-cli 0.58.0` and prereleases are accepted;
  shell characters are cut off; `latest`, a bare number and empty are refused.
- `upgrade::tests::an_update_that_left_the_old_version_is_still_behind`: a pin that didn't take is still behind,
  in either direction.
- `finish::tests::a_turns_harness_version_is_what_its_cli_said_else_what_wisp_detected`: the version's number alone.
