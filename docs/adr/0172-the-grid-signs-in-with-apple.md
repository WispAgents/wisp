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

- **A new provider id, `apple`**, in grid.json's `auth.providers` like `github` and `google`:
  `{ "clientId": "<Services ID>", "teamId": "<team>", "keyId": "<key id>", "clientSecretEnv": "APPLE_SIGNIN_KEY" }`.
  The key (the `.p8` text) comes through the usual `clientSecretEnv` / `clientSecretFile`, never written into
  grid.json or the database. A missing `teamId`, `keyId` or `clientId`, or a key that isn't a P-256 PKCS#8 PEM, fails
  the config load with the reason. It's off until a grid lists it: the config is the switch.
- **The client secret is signed per exchange** (ES256 with `p256`, already a dependency for APNs; five-minute
  expiry), so there is nothing to rotate.
- **The callback takes a POST** on `/auth/apple/callback`, and only for a provider that answers that way (anything
  else gets 405). Like SAML's ACS (ADR-0154), the POST is turned into a redirect to the GET callback with `code`,
  `state` and `error`: that top-level GET carries the `SameSite=Lax` flow cookie, so the cookie is never loosened and
  the state check holds (a callback from another browser still finds nothing). Apple's `user` field (the name) is kept
  on the flow under its state, never put in the URL. `user_cancelled_authorize` reads "You cancelled signing in with
  Apple." The rest is the OIDC path: discovery, JWKS (fetched for every sign-in), issuer, audience, nonce and expiry.
- **No PKCE for Apple**: Apple doesn't document it, so the grid sends none; the nonce in the ID token ties the code to
  the flow, and the client secret is the grid's own.
- **The identity is the `sub`**, never the email (as GitHub's numeric id). The first `user` field fills the display
  name when the account is made; without it, the account has no name, as with any provider that sends none.
- **Relay emails are real emails**: the grid mails them (Apple forwards once the grid's sending domain is registered
  in the developer account). An Apple sign-in never links to another account by a matching email; linking is the
  account page's explicit Link (as for every provider).
- **Where it shows:** the grid's sign-in page, the account page's linked ways, and through them the phone apps' wisp
  Cloud sign-in (the device flow opens the same page). The owner picked mock B (`docs/ux/2026-12-05-apple-signin/`):
  the same button as the others, first on an iPhone, iPad or Mac (by User-Agent; an iPad's Safari says Macintosh),
  GitHub first elsewhere, and the way this browser used last still first of all. Two or three ways share one row.
- **Reaches (ADR-0040):** the grid's pages, the phone apps, the desktop's grid sign-in (`grid-client`), and the
  CLI's `wisp grid signin`, all of which open the same grid page. No MCP tool: signing in is a person's act.

## Edge cases (each a test)

- A POST callback with no flow cookie, a reused state, or a state from another provider is refused.
- An ID token with a wrong `aud`, `iss` or nonce is refused (the shared OIDC checks cover expiry and signature).
- The `user` field arriving again (it doesn't, but a replayed form could carry it) never renames an existing account.
- A user who hides their email, then later shares it, keeps the same account (keyed by `sub`).
- Apple's "revoke" (the user stops using Apple ID with wisp): the next sign-in makes a new consent; the account
  stays. Server-to-server notifications are out of scope for now.
- A missing or malformed key, team or key id at load fails the config load with the reason, like `push.apns`.
- A POST to another provider's callback (GitHub's) is refused with 405.

Tests: `apps/grid/src/edge_apple_signin_tests.rs` (the flow end to end with a fake Apple that signs real ES256 ID
tokens, the client secret checked against the team's key, the refusals, the config errors, the page's order).

## Consequences

- The iPhone app can offer GitHub, Google and Apple and pass guideline 4.8.
- One more secret to hold on the grid host (the `.p8`); one App ID with Sign in with Apple, one Services ID (domain
  and return URL `https://<grid>/auth/apple/callback`) and one key in the developer account.
- Account deletion (App Review 5.1.1(v)) should also revoke the Apple token (`/auth/revoke`); that's a follow-up with
  the iOS store work.
