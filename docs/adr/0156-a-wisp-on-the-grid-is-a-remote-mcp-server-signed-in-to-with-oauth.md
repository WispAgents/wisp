# ADR-0156: A wisp on the grid is a remote MCP server, signed in to with OAuth 2.1 by the grid

- Status: accepted
- Date: 2026-12-02
- Source: the owner, after #1206 put the grid and team hubs in `wisp mcp`: "You did mcp to the hub?" (it went through
  a local wisp), then "Do the most standard way for this and the cleanest solution". Builds on ADR-0014 (the grid's
  trust table), ADR-0040 (meet users where they work), ADR-0058 (API keys) and ADR-0148 (team hubs).

## Context

- A harness reached a team's hub only through `wisp mcp` on the person's own computer: wisp installed there, signed in
  to the grid, and the hub named as a machine (`machine: acme`). Nothing connected to a hub, or to a person's cloud
  wisp, directly.
- Every way into a box was wrong for an MCP client: an API key (`wgk_`) opens its user's own wisp and isn't allowed
  `mcp:call`; a team's deploy key (`wgt_`) is CI's, for plan and apply; a device token (`wgd_`) reaches all of the
  person's machines and the grid's own API, too much to leave in a harness's config. And every one is pasted by hand.
- MCP has a standard for this (the authorization part of the 2025-06-18 spec): a remote server answers `401` with
  where to sign in (RFC 9728), the client discovers the authorization server (RFC 8414), registers itself (RFC 7591)
  and runs OAuth 2.1's authorization code flow with PKCE, naming the server it wants the token for (RFC 8707). Claude
  Code, Codex, Cursor, opencode and claude.ai all do it: the person adds a URL and signs in once in their browser.

## Decision

1. **Every wisp on the grid is an MCP server at `https://<label>.<domain>/api/mcp`**, the wisp's own MCP (wisp.mcp,
   the person's tools as `wisp mcp` offers them). `claude mcp add --transport http acme https://acme.<domain>/api/mcp`,
   `codex mcp add acme --url …`, or any client's remote-server setting.
2. **The grid is its authorization server.** At the grid's own address: `/.well-known/oauth-authorization-server`,
   `POST /oauth/register` (public clients only: `token_endpoint_auth_method: none`, PKCE), `/oauth/authorize` (the
   consent page) and `POST /oauth/token` (`authorization_code` and `refresh_token`). At each wisp's address, before any
   sign-in: `/.well-known/oauth-protected-resource[/api/mcp]`, and `/api/mcp` without a token answers `401` with
   `WWW-Authenticate: Bearer resource_metadata="…"` (never a sign-in page).
3. **A token is for one address** (RFC 8707): `resource` must be one of this grid's wisp addresses, the code is bound
   to it, and the grant keeps it. The consent page lets a person allow their own cloud wisp or the hub of a team they're
   in; it names the client in its own words (quoted), the address, their role there, and where the answer goes back.
4. **A new credential, `Credential::Mcp`** (trust table): it reaches `Box` only, and the edge narrows it to `/api/mcp`
   at the address it was given for. At a hub the person's role is asked on every request (`x-wisp-proxy-via`: owner,
   member or viewer, as for their browser), so leaving the team ends it at once; at their own address it's the person.
   The token never reaches the box (the edge drops `authorization`, as for every bearer).
5. **Tokens** are kept as hashes only: an access token `wgm_` lasts an hour; a refresh token `wgr_` lasts 90 days and
   rotates on each use, and the previous one presented again revokes the whole grant (RFC 9700: only a copy would). A
   code is one-time, ten minutes, bound to its client, redirect URI, person, address and S256 challenge, and kept in
   memory (a grid restart costs a pending sign-in). One grant per person, client and address: signing in again
   replaces it.
6. **A grant is a separate table (`mcp_grants`), never a device row**, so an MCP token can't be read as a device token.
   It goes with "sign out everywhere", a disabled account (`offboard.rs`), a deleted account (cascade) and a deleted
   team (its slug's grants). Account lists each under Signed-in devices ("Claude Code" · MCP for acme…) with Remove.
7. **Redirect URIs** (RFC 8252): https, http to localhost/127.0.0.1/[::1], or an app's own scheme (`cursor://…`); never
   http elsewhere, `javascript:`, `data:`, `file:` and the like; an unknown client or unregistered redirect URI is said
   on the page, never redirected to.
8. **Reaches** (ADR-0040): the team page's "Use it from your harness" (the address and the line for Claude Code and
   Codex), `grid-client_hub show` and `wisp team open` (`mcp`), docs/integrations.md.

## Edge cases

| Edge case | Answer | Test |
|---|---|---|
| `/api/mcp` with no token | 401 + `resource_metadata`, never the sign-in page | `apps/grid/tests/mcp_oauth.rs` |
| Signed out at `/oauth/authorize` | sent to sign in, back to the same request | the same |
| A hub you're not in | 403 on the consent page | the same |
| Don't allow | the client hears `access_denied`, with its `state` | the same |
| A token at another address, or on any other path | 401 `invalid_token`; 403 for another path at its own address | the same |
| A token on the grid's own API | refused (it's no device token) | the same |
| Removed from the team | the next request is 401 | the same |
| Refresh token reused | the grant is revoked | the same, and `mcp_oauth_tests.rs` |
| A stolen code without its verifier | `invalid_grant` | the same |
| Sign out everywhere | every grant goes | the same |
| Wrong client, redirect URI, verifier or resource at the token endpoint; expired code or access token | refused | `apps/grid/src/mcp_oauth_tests.rs` |
| Redirect URIs (https, loopback, app schemes; not http elsewhere, javascript:, data:, file:, fragments) | as listed | the same |
| An MCP token reaches nothing but a box's address | trust table | `trust.rs` `an_mcp_token_reaches_one_address_and_nothing_else` |
| The client's name is someone else's words | quoted and escaped on the consent page and Account | `pages/oauth.rs`, `pages/account.rs` tests |
| A team made later under a deleted team's slug | starts with no grants | `hubs.rs` delete |

## Consequences

- No key to paste and no local wisp needed: a teammate adds the hub's URL to their harness and signs in once.
- One credential kind, two tables and five routes join the grid; the trust table's pin changes (deliberately).
- Clients that can't do OAuth (a plain script) keep API keys (ADR-0058) or `wisp mcp`.
- Not done: token revocation endpoint (RFC 7009; Account's Remove does it), scopes narrower than "MCP at this
  address" (the role already narrows it), and client registrations aren't cleaned up (they hold no access; rate
  limited per address).
