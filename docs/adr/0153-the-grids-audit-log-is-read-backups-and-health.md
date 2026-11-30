# ADR-0153: The grid's audit log is read and followed, the grid backs itself up, and it says it's healthy

- Status: accepted
- Date: 2026-11-30
- Source: the owner: "do whatever you want to make sure wisp is enterprise ready". After ADR-0152 (SSO, SCIM,
  offboarding), the review an enterprise runs asks next: who did what (an audit log), can we restore (backups), can we
  monitor it (health), and a security overview to read.

## Context

- The grid wrote ~30 kinds of `audit` rows (sign-ins, keys, devices, invites, a team's SSO and SCIM, offboarding) and
  nothing read them: no API, no CLI, no export. Making a team and changing or removing a member weren't recorded.
- `wisp grid backup` was a listed verb, but v2's `wisp-grid` had no backup; `Db::backup` (`VACUUM INTO`) existed
  unused.
- No unauthenticated health route for an uptime monitor or a load balancer.

## Decision

1. **The audit log is read** (`audit_log.rs`): `GET /api/admin/audit` for the grid's admins (`auth.admins`), `GET
   /api/teams/<t>/audit` for a team's owners and admins (lines whose `meta.team` is the team's slug or id). A person's
   credential only (`trust` `GridTeams`). Filters `since`/`until` (ms or `7d`), `action` (exact, or a prefix ending in
   `.`), `user`; pages `before=<id>` newest first. Each line: `id`, `at` (RFC 3339), `action`, `actor` (a handle, or
   null for the grid or an identity provider), `meta` (ids and names, never a value or a token).
2. **Followed, not streamed**: `after=<id>` returns the lines after a cursor, oldest first, and `format=jsonl` as JSON
   Lines: a SIEM polls it as it polls Okta's System Log. Not a journald or webhook stream: a row is read only once its
   transaction committed, so a change that rolled back is never reported, and no outbound connection to configure or
   secure.
3. **Kept `audit.keepDays` days** (grid.json `audit`, 365 by default), pruned hourly with the offboarding sweep.
4. **More is recorded**: `team.create`, `team.member.set` (with the role), `team.member.remove`.
5. **From where people are** (ADR-0040): `wisp-grid audit` on the server, `wisp cloud audit` (admins) and `wisp team
   audit <team>` from wisp, `grid-client.gridAudit` (read-only, so an agent can answer "who changed acme's SSO").
6. **`wisp-grid backup [--out FILE]`**: `VACUUM INTO` a file in `<data>/backups`, mode 0600, while the grid runs; it
   says to keep `secrets/master.json` and `grid.json` apart from it.
7. **`GET /_grid/health`** on the grid's own address: `{ok, version, db}`, 200 while grid.db answers a `SELECT 1`, 503
   when it doesn't. No sign-in, nothing about anyone.
8. **A security overview** (`docs/site/concepts/security.md`), linked from `SECURITY.md`: what's there, with where in
   the code, and what isn't (no SOC 2 report, no SAML, one server for wisp Cloud).

## Consequences

- The audit API reads by `json_extract(meta, '$.team')`; lines written before this ADR named a team by slug, except
  `github.connect`/`disconnect` (by id), which is why a team matches either.
- API keys (`wgk_`) don't reach the grid's own address (they open a person's box), so a SIEM poller signs in as a
  device (`wisp cloud signin`) of an admin.

## Edge cases, each with a test

- filters by action prefix, user, team (another team's lines never), time; both paging directions with nothing missed
  or repeated; JSON Lines; pruning (`audit_log_tests.rs`);
- an admin reads all, anyone else 403, nobody 401; a team's owner its lines, a member 403; health has three fields
  (`edge_team_sso_tests.rs`);
- the CLI's backup is 0600 and a grid.db that opens; `wisp-grid audit` text and JSON Lines (`cli_admin.rs`);
- the client's audit path encodes its query and refuses a path in the team's name (`grid-client` `hubs.rs`).
