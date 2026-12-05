# ADR-0172: The grid signs in with Apple

- Status: proposed
- Date: 2026-12-05
- Source: owner, 2026-12-05 ("we should add sign in with Apple"), answering ADR-0065 open question 1. The paid Apple
  Developer account (enrolled the same day, for Mac notarization and TestFlight) makes it possible. Extends the
  grid's sign-in providers (`apps/grid/src/auth.rs`).

## Context

The iOS app signs in to wisp Cloud with GitHub or Google (ADR-0065 §3). App Review guideline 4.8 asks an app that
offers a third-party sign-in to also offer a privacy-focused one, and Sign in with Apple is the usual answer, so the
iPhone app can't ship without it. Mac and iPhone users also expect it on the web.

The grid already speaks OpenID Connect (`oidc`, with `google` as a preset): redirect with `state`, PKCE and a
`nonce`, then a code exchanged for an ID token checked against the issuer's JWKS. Apple is OIDC with four
differences:

1. **The client secret is a JWT** (ES256) the grid signs with a Sign in with Apple key (`.p8`): `iss` the team ID,
   `sub` the Services ID, `aud` `https://appleid.apple.com`, at most six months long. There is no fixed secret.
2. **The callback is a POST.** Asking for `name email` requires `response_mode=form_post`: Apple's page POSTs
   `code`, `state` and (the first time only) `user` to the redirect URI. The grid's flow cookie is `SameSite=Lax`, and
   a cross-site POST doesn't carry it.
3. **The name comes once**, in that first `user` field, never in the ID token, and never again.
4. **The email may be a relay** (`…@privaterelay.appleid.com`, `is_private_email`), and it can change if the user
   turns relaying off.

## Decision

- **A new provider id, `apple`**, in grid.json's `auth.providers` like `github` and `google`, with `client_id` (the
  Services ID), `team_id`, `key_id` and the key from the environment (`APPLE_SIGNIN_KEY`, the `.p8` text; never in
  grid.json or the database, like the APNs key). It's off until a grid lists it: the config is the switch.
- **The client secret is signed per exchange** (ES256 with `p256`, already a dependency for APNs; five-minute
  expiry), so there is nothing to rotate.
- **The callback takes a POST** on `/auth/apple/callback`. Only for this provider, the flow cookie is set
  `SameSite=None; Secure` (still `HttpOnly`, still scoped to `/auth/apple/` and to the 10-minute flow), so the
  state check holds: a callback from another browser still finds nothing. The rest of the callback is the OIDC
  path: JWKS from `https://appleid.apple.com/auth/keys`, issuer, audience, nonce and expiry checked.
- **The identity is the `sub`**, never the email (as GitHub's numeric id). The first `user` field fills the display
  name when the account is made; without it, the name is the email's local part, editable as today.
- **Relay emails are real emails**: the grid mails them (Apple forwards once the grid's sending domain is registered
  in the developer account). An Apple sign-in never links to another account by a matching email; linking is the
  account page's explicit Link (as for every provider).
- **Where it shows:** the grid's sign-in and join pages, the account page's linked ways, and the phone apps' wisp
  Cloud card (Continue with Apple, iOS first; Android too, since the device flow is the same web page). The button
  follows the owner's pick of the mocks in `docs/ux/2026-12-05-apple-signin/`.
- **Reaches (ADR-0040):** the grid's pages, the phone apps, the desktop's grid sign-in (`grid-client`), and the
  CLI's `wisp grid signin`, all of which open the same grid page. No MCP tool: signing in is a person's act.

## Edge cases (each a test)

- A POST callback with no flow cookie, a reused state, or a state from another provider is refused.
- An ID token with a wrong `aud`, `iss`, nonce, or an expired one is refused; a key id missing from Apple's JWKS
  refetches the JWKS once.
- The `user` field arriving again (it doesn't, but a replayed form could carry it) never renames an existing account.
- A user who hides their email, then later shares it, keeps the same account (keyed by `sub`).
- Apple's "revoke" (the user stops using Apple ID with wisp): the next sign-in makes a new consent; the account
  stays. Server-to-server notifications are out of scope for now.
- A missing or malformed key at load fails the config reload with the reason, like `push.apns`.

## Consequences

- The iPhone app can offer GitHub, Google and Apple and pass guideline 4.8.
- One more secret to hold (`APPLE_SIGNIN_KEY`) on the grid host; one Services ID and one key in the developer account.
- Account deletion (App Review 5.1.1(v)) should also revoke the Apple token (`/auth/revoke`); that's a follow-up with
  the iOS store work.
