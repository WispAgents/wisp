# ADR-0170: A reviewer signs in to the grid with a password

- Status: proposed
- Date: 2026-12-05
- Source: Google Play's *Sign in details* for the Android app's closed track (ADR-0169). Play's reviewers "can't
  create new accounts, use personal accounts" and need a login they're handed. The owner picked a grid password
  sign-in for them over a shared Google account or an SSH demo computer (2026-12-05).

## Context

The grid signs in only with providers (GitHub, Google, OIDC, a team's SSO). A new GitHub or Google account asks for
codes on a new device, which a reviewer can't receive, and an account of ours on Google would hold the owner's phone.

## Decision

1. **`auth.reviewer` in grid.json**: `{username, passwordHash, email, name}`. With none, nothing changes: `/signin`
   shows no link, `/signin/password` answers 404. `passwordHash` is scrypt (`wisp-grid hash-password`, reading the
   password on stdin, 12 characters or more), the format share passwords already use; the password is never in
   grid.json.
2. **`GET /signin/password`** is a username and password form; **`POST`** checks them and signs in like a provider
   would: the identity `password:<username>` (one account, made the first time, `signup` and `allow` still apply),
   a session cookie, back to `return` (a safe path). `/signin` shows a quiet *Sign in with a password (app
   reviewers)* link that keeps `return`.
3. **Guesses are dear:** 5 tries a minute per address and 20 in all, the username compared (constant time) before any
   hashing, scrypt off the async workers on the shares' pool (busy: 503 at once).
4. **In the phone apps nothing changes:** *Use your own wisp Grid* → `grid.trywisp.dev` opens the grid's `/activate`,
   which sends a signed-out browser to `/signin`, where the link is.

## Consequences

- One shared login exists on the hosted grid while `auth.reviewer` is set; it reaches one ordinary account and its
  box, nothing an admin has. Turning it off is deleting the key and `wisp-grid auth apply`.
- Reaches: the grid's sign-in page and the phone apps' grid sign-in; Play Console's *Sign in details* (and App Store
  review later) name the username and password.
- Edge cases, each with a test (`apps/grid/tests/reviewer_sign_in.rs`): off answers 404 and shows no link; a wrong
  password or username is refused with no cookie; the right one returns to `return` and is the same account each
  time; the sixth try in a minute from one address waits, another address doesn't.
