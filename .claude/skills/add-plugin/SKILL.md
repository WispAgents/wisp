---
name: add-plugin
description: Use when adding a new feature area to wisp v2 or moving one into its own plugin: lays out plugins/<name>/{api,core,host}, writes the manifest, registers it in a plugin group, and verifies it with monoflow.
---

# Add a plugin

1. Is this a new **plugin** (owns a domain: tables, commands, topics) or a **module** (extends exactly one
   plugin through its extension point, e.g. a harness for `wisp.runtime`, a transport for `wisp.channels`)?
   Modules set `"kind": "module", "extends": "<plugin>"`.
2. Make `plugins/<name>/api`, `core` and `host` (with `wisp-plugin.json`), each a crate; copy the shape of a small one
   (`plugins/budget`). Only the crates it needs: a plugin without pure logic has no `core`.
3. **Write `api/` first.** Commands (id, args, result types), events, topics, row types, extension points
   (each with a version), and services (with a permission for every method). Other plugins
   may depend on this crate only. Before changing an existing `api`, run
   `.agents/bin/monoflow graph impact plugins/<name>/api/src/lib.rs`.
4. **Manifest** (`host/wisp-plugin.json`): permissions for every kernel service and other plugins' commands
   you call, `activation` events (avoid `onStartup`; justify it in review), settings with types, and
   contributions. `npm run check` validates it.
5. **Host:** register everything through `ctx`, so it belongs to the plugin's scope. Never depend on another plugin's `host`.
6. **What people see** goes in `apps/native` (the `change-the-app` skill), the TUI and the CLI.
7. Add it to the plugin groups in `crates/wisp` that should ship it.
8. Tests: `host/tests/` with `wisp-testkit`, plus the plugin's own behaviour.
9. Add a CHANGELOG entry if users see it, and an ADR if it adds a new kind of thing (`record-decision`).
