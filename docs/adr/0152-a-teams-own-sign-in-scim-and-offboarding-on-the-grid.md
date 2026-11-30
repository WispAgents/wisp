# ADR-0152: A team signs in with its own identity provider, SCIM keeps its people, and access is taken away at once

- Status: accepted
- Date: 2026-11-30
- Source: the owner: "I want teams to be able to do standard stuff like SSO easily, using our grid or their own grid",
  then "implement all four": a team's own SSO, offboarding, the grid's sign-in as code, SCIM. Builds on ADR-0014 (the
  grid's trust table), 0041 (teams), 0098 (the grid's sign-in), 0148 (team hubs).

## Context

- A grid signs people in with GitHub, Google or any OIDC issuer, set in `grid.json` by its operator (`auth.rs`). That
  covers a company running **its own** grid. A team on **wisp Cloud** had only invite links: no SSO, no domain rule, no
  roles from its directory.
- Taking access away was slow: `auth.allow` and `users.disabled` were read only at sign-in, a session lived 30 days, a
  device token until revoked, and turning someone off meant an SQL `UPDATE`. `auth.admins` existed and did nothing.
- `auth` was read once at start: any change was a restart, which stops every box.
- A bug on the way: `/auth/oidc%3A<name>/callback` never matched its provider, because the route didn't decode the id.

## Decision

### 1. A team's own sign-in (`team_sso.rs`, `edge_team_sso.rs`)

- A team's owner sets an **OIDC** issuer for the team (`PUT /api/teams/<t>/sso`, `wisp team sso <t> set FILE`,
  `grid-client.hubSsoSet`). The row is `team_sso`; the client secret is sealed on the hub's account with the master key
  (`secrets.rs`, purpose `sso:client`), needed the first time, kept when left out, never shown back.
- It's the provider `sso:<t>`, made from its row per sign-in, at `/sso/<t>` (and a field on the sign-in page). The
  callback is the grid's own (`/auth/sso%3A<t>/callback`), with the same state, PKCE, nonce and ID-token checks as any
  OIDC provider.
- **OIDC only, no SAML.** Every directory teams use (Okta, Entra, Google Workspace, Keycloak, Auth0, OneLogin,
  JumpCloud) speaks OIDC; SAML would add an XML-signature dependency for no provider we lack. A later ADR adds it if a
  team needs it.
- **Who and as what** is decided before any account is made (`Grid::sso_admit`): the verified address's domain among
  `domains`; with SCIM on, an active SCIM user for them; a role from `groupRoles` (the highest any of their groups
  names, from the ID token's `groupsClaim` and their SCIM groups), else `defaultRole` (`none` refuses). An owner is
  never given nor changed by SSO or SCIM.
- **A team's issuer is trusted for that team only.** Its emails never pass the grid's `auth.allow` (only
  `allow.teams` naming the team does), and it never links to an existing account by address (that would let a team
  owner take anyone's account by asserting their email). A new person gets an account the team manages
  (`users.managed_by`); someone already here connects it once, signed in (`/sso/<t>?link=1`).
- **Required** (`required`, `sessionHours` 1–720, 168 by default): `Teams::role` counts a member, admin or viewer only
  while their `sso:<t>` identity signed in within `sessionHours` (`identities.last_auth_at`). One query, the same one
  that read the role. Owners always count, so a broken issuer can't lock a team out of fixing it. `Teams::held_role`
  is the role as held, for managing someone whose sign-in is stale.
- **SSRF.** The issuer is a URL a team typed, and the grid fetches its discovery, JWKS and token endpoints. They go
  through `PublicHttp`: `https` only, a resolver that keeps public addresses only (no loopback, private, link-local
  such as cloud metadata, CGNAT), no redirects, 10 s, 1 MB. `issuer` is refused at set time on the same rules. A
  development grid (`auth.dev`) reaches `http` and this machine, for tests.
- **Off by default** (D-0023): `auth.teamSso: true` turns it on for a grid. Off, nothing is offered, set, or enforced,
  so turning it off never locks anyone out. wisp Cloud turns it on.

### 2. SCIM 2.0 (`scim.rs`, `scim_ops.rs`, `edge_scim.rs`)

- At `/scim/v2/<t>`: `ServiceProviderConfig`, `ResourceTypes`, `Schemas`, `Users`, `Groups` (list with
  `filter=attr eq "v"`, `startIndex`, `count`; get; `POST`; `PUT`; `PATCH`; `DELETE`), `application/scim+json`, SCIM
  errors. Okta's and Entra's shapes both read (`"active": "False"`, path-less patches, `members[value eq "…"]`).
- A team's token (`wgs_…`, by an owner, said once, SHA-256 kept, at most five live) opens that team's endpoint only,
  and only while its sign-in has `scim` on.
- With SCIM on, only people the provider pushed, active, sign in through SSO; the first sign-in links the SCIM user to
  the account. Deactivated or deleted: out of the team at once; a managed account is turned off and signed out
  everywhere, its box stopped. Group changes recompute members' roles.

### 3. Offboarding (`offboard.rs`, `edge_admin.rs`, `cli_admin.rs`)

- `sign_out` (every session of every scope, every device and its computer, every API key), `disable` (the same, and
  `users.disabled`, which every lookup already refuses) and `enable`, each one transaction, audited.
- From the server: `wisp-grid user list|disable|enable|signout`. From an admin's wisp: `/api/admin/users`
  (`grid-client.gridUsers`, `gridUserSet`; `wisp cloud users`). `auth.admins` names admins by handle or way in
  (`github:ada`). Turning someone off is a person's (`uiOnly`), never an agent's (ADR-0115).
- **The allow-list sweep**, not a per-request check: re-checking `auth.allow` on every request would put identity reads
  on the hot path (ADR-0011) for a list that changes rarely. Instead each sign-in records what its identity said
  (`email_verified`, GitHub `orgs`), and at start, after each reload and every hour the grid signs out everyone with a
  live credential whom `allow` no longer lets in. A GitHub org removal therefore takes effect at the next sign-in;
  SCIM or `disable` is the immediate way.

### 4. The grid's sign-in as code (`edge_auth_reload.rs`, `cli_admin.rs`)

- `grid.json`'s `auth` is swapped whole on `SIGHUP` (`ExecReload` in the unit): providers (secrets read again),
  `signup`, `allow`, `admins`, `teamSso`. In-flight sign-ins finish with what they started. A file that doesn't load is
  refused and what's in force stays.
- `wisp-grid auth show|check|apply FILE`: show (inline secrets as `***`), check by loading it exactly as the grid
  would, apply by replacing `auth` in `grid.json` (the rest kept) and signalling the pid in `<data>/wisp-grid.pid`.
- JSON, not YAML: `grid.json` is JSON and the grid takes no YAML dependency for one section.

### Where it reaches (ADR-0040)

Inside wisp: the grid's sign-in page and team page (status, URLs to copy). The terminal: `wisp team sso|scim`,
`wisp cloud users`, `wisp-grid auth|user`. The harness: `grid-client.hub` (`sso`, `sso-off`, `scim-tokens`,
`scim-revoke`) and `gridUsers` through MCP; setting SSO, making a SCIM token and turning someone off are `uiOnly`
(secrets, or a person's decision). The team's identity provider itself, through SCIM.

## Consequences

- The 21st migration adds `team_sso`, `team_scim_*`, `users.managed_by`, `identities.{last_auth_at, email_verified, orgs}`.
  Identities from before it have `email_verified` NULL, which the sweep reads as it was at their sign-in (verified).
- `Teams::role` may now refuse (403 with the `/sso/<t>` link) where it said a role before; managing someone uses
  `held_role`.
- A team's SSO page settings are read-only on the grid's team page: setting them takes a client secret, so it's the
  CLI's (or the API's).

## Edge cases, each with a test

- an issuer on a private or metadata address, `http`, a typo'd setting (`team_sso_tests.rs`);
- an admin (not an owner) setting it; the secret sealed, kept when left out, never returned;
- domain mismatch, an unverified address, no group with `defaultRole: none`, a stale required sign-in, an owner with a
  stale one, the grid switch off (`team_sso_tests.rs`, `edge_team_sso_tests.rs`);
- a SCIM token of another team, revoked, with SCIM off, the sixth one (`scim_tests.rs`);
- a deactivated managed account (off, signed out, box stopped), a deactivated non-managed one (only leaves the team),
  a deactivated owner (untouched), group moves, members of another team ignored (`scim_tests.rs`);
- Entra's and Okta's request shapes (`scim_ops_tests.rs`);
- the sweep: an open grid, domain/org rules, a team's SSO address not counting, unverified addresses
  (`offboard_tests.rs`); a reload with a bad file, then a good one (`edge_team_sso_tests.rs`);
- `auth apply` refusing a missing secret file and keeping the rest of `grid.json` (`cli_admin.rs`);
- an OIDC provider's encoded id in its callback path (`edge_tests.rs`).
