# ADR-0210: A factory's Checks fall back to package.json's `test` script

- Status: proposed
- Date: 2026-12-11
- Source: owner, 2026-12-11, from a real factory run: "The Checks station said 'no commands' even though
  package.json has a test script. The default factory doesn't fall back to it unless the project's test command is
  set." Supersedes the one sentence of ADR-0114 §1 on `checks` with no `run`.

## Context

ADR-0114 §1 says a `checks` station with no `run` uses the project's own `test` command, "with neither, the station
says it has nothing to run". Most projects never set a test command in wisp: a JavaScript project keeps it in
package.json's `scripts.test`. So the built-in `default` factory, which promises to work with no setup, skipped its
checks on exactly the projects it most often meets, and went to review with nothing tested. The terminal plugin
already reads package.json the same way for Preview's start command (`dev`, else `start`).

## Decision

1. A `checks` station with no `run` runs, in order of preference: the project's own `test` command (as before), else
   the `test` script of the package.json in the run's folder, else nothing (the station says so, now naming the
   script too).
2. The script runs through the package manager its lock file names: `pnpm test`, `yarn test`, `bun run test` (not
   `bun test`, which is bun's own runner, not the script), else `npm test`.
3. npm init's placeholder (`echo "Error: no test specified" && exit 1`) and an empty script count as none: they only
   fail, and a run sent back to build for a test that can't pass would loop to its limit.
4. The command is read from the project's checkout when the run starts (`wisp_factory_core::package_test`, pure; the
   host reads the files), never from the build's worktree: what a build writes can't choose what checks it.

## Consequences

- The default factory checks a JavaScript project with no setup. Nothing changes for a project with a test command or
  a factory with `checks.run`.
- Checks already ran the code a build wrote (its tests), asking first unless the build ran in Full auto or a sandbox
  (ADR-0114 review r194); this adds no new way for an agent to run code (ADR-0115): the script is the project's own,
  read before the build.
- Other ecosystems (`cargo test`, `go test ./...`, `pytest`) are not guessed: their commands can be heavy or need
  setup, and a wrong guess sends good work back to build. Setting the project's test command covers them.
