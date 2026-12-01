# ADR-0155: A field deleted from a formula is deleted in wisp, and a team hub's deploys are one source

- Status: accepted
- Date: 2026-12-01
- Source: found while testing `wisp create sentry-alerts`. `debounce: 5m` was deleted from the trigger's file, and
  `wisp apply` said "nothing to change". Every alert still waited 5 minutes. The owner: "Fix the removed-field bug in its
  own PR", then "make sure this works with team hub". Amends ADR-0026's plan rule; builds on AAC-1 (each baseline's
  source) and ADR-0148 (a team hub as code).

## Context

- ADR-0026's plan treats a declared spec as a patch over wisp's copy: objects merge, and a field the formula leaves out
  keeps its value. That's what lets the app's changes live beside a formula: `wisp trigger off` applies `{enabled:
  false}` alone, and the next `wisp apply` leaves it off. It also lets an export applied back be a no-op.
- But a field *deleted* from the file looks the same as one the file never had, so it stayed in wisp forever. Only
  kinds marked `whole` (workflows, after workflows QA round 2) dropped it, and making every kind whole would make
  `wisp trigger off X` replace the trigger with `{enabled: false}`.
- Each resource's baseline (`resources_applied`) kept the spec the apply *made* (the merge), not what the formula
  *said*. So wisp couldn't tell "deleted from the file" from "set elsewhere".
- A team hub's deploys run `resources.apply` on the hub with the deployer's local folder as their source
  (`folder:/Users/ada/ops/hub#default` from a laptop, `folder:/home/runner/…` from CI). A laptop's deploy and CI's were
  two sources, so `--prune` from CI kept what a laptop had deployed, listed as another source's.

## Decision

1. **Last declared, kept.** The baseline row gets `declared`: what the formula said of the resource, normalized as the
   plan reads it (migration `resources.applied` 3). An apply that names a source (a formula: a folder, `-f` files, a
   hub deploy) records it for every resource it declares, changed or not. An apply naming none (the app, an API call,
   `wisp trigger on|off`) records nothing and keeps the last formula's.
2. **Three-way plan** (`plan::plan_since`, `plan::forget`): for a patching kind, a formula apply takes out of the merged
   spec every field the last `declared` had and this declaration doesn't, at every level of objects both declare.
   kubectl's last-applied rule:
   - a field set elsewhere (never declared) stays: the app's `enabled: false`;
   - a field the formula still declares is merged as before;
   - a row with no `declared` (before this, or only ever applied with no source) is patched as before until its next
     formula apply;
   - an apply with no source never takes anything out: it's a patch (`{enabled: false}`);
   - the previous declaration counts whoever applied it, so a hub deployed from a laptop and then CI drops what the
     laptop declared and CI doesn't.
   `whole` kinds and kinds with their own `plan` are unchanged.
3. **A cleared field goes back to its default** (`CrudKind::apply`): the spec type's default when it writes one; null
   only where the field's schema takes null; else the key is left out, so the owner's own default applies. It sent
   `effort: null`, refused with "expected a string", and the whole apply was undone.
4. **A team hub's deploys are one source:** `hub:<team>` (`code::apply_source`, from `wisp grid plan|deploy`'s team),
   whoever runs them. On a hub, a row stamped by a deploy before this (`folder:<a hub folder>#…`) counts as the hub's
   (`owner()`), is re-stamped `hub:<team>` at the next deploy, and is `--prune`d by it. A repo's own `.wisp/` applied
   there (`folder:…/.wisp#…`, either path separator) and `-f` files stay theirs.

## Edge cases (each with a test)

- A field deleted from the file, and an app-side field beside it: the first goes, the second stays
  (`a_field_deleted_from_the_file_goes_and_one_set_in_the_app_stays_adr_0155`, `plan::tests`).
- A nested field (`when.hours`) deleted while its object stays: only it goes (`forget`'s tests).
- Applied again: no change (the declaration is now the last one).
- A row from before: patched as before, then known after one apply.
- An API apply with no source after a formula's: nothing taken out (the bug this would otherwise bring:
  `wisp trigger off` wiping the trigger).
- A hub from a laptop then CI: CI's deploy drops the laptop's fields and prunes its resources
  (`a_hubs_deploys_are_one_source_whoever_deployed_adr_0155`, `owner_tests`).
- An agent field that isn't nullable cleared: left out, not null (`a_field_takes_null_only_where_its_schema_says`).

## Where it reaches (ADR-0040)

`wisp apply|plan|diff`, `wisp grid plan|deploy` (CLI and the GitHub Action), and `resources.plan|apply` from MCP and
the app: one rule in the resources plugin. A hub gets it when its box runs this wisp.

## Consequences

- Deleting a line from a formula now deletes it in wisp, as people expect from infrastructure as code. Fields set in
  the app outside the formula survive the next apply, as before.
- The first apply after upgrading can't see deletions made before it (there's no `declared` yet). Every apply after can.
- Two formulas declaring the same resource now fight over fields as well as values: the last one's declaration wins.
