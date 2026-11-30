# ADR-0154: A team's sign-in may be SAML 2.0, verified in pure Rust by a strict profile

- Status: accepted
- Date: 2026-11-30
- Source: the owner: "add SAML for teams whose identity provider needs it". ADR-0152 made a team's own sign-in OIDC
  only and said SAML would come in a later ADR if a team needed it. Some do: ADFS, older Okta and Entra apps set up
  as SAML, PingFederate, Shibboleth.

## Decision

A team's sign-in (`team_sso`) gets `protocol: "saml"`. Everything after the identity is the same as OIDC's: domains,
roles from groups, `required`, SCIM, managed accounts, never linked by email, trusted for that team only (ADR-0152).

### 1. The SP side, in pure Rust

- **One new dependency, `quick-xml` (pinned `=0.42.0`, MIT)**, a pull tokenizer whose names, prefixes and attributes
  come as written. On it, `saml/xml.rs` builds a strict tree, `saml/c14n.rs` does exclusive canonicalization 1.0,
  `saml/dsig.rs` verifies XML-DSig, and `saml/sp.rs` reads metadata, writes the `AuthnRequest` and checks the `Response`.
- **Not `samael`/`libxmlsec1`**, the usual Rust route: it brings OpenSSL and C libraries into a rustls-only workspace
  that builds on macOS, Windows and Linux (ADR-0013, ADR-0015), for the one profile identity providers actually sign
  with. The profile is small enough to implement exactly and refuse everything else.

### 2. The profile (anything else is refused, with what failed)

- **XML**: no DOCTYPE (so no external entity, no entity expansion), no entity but XML's five and character references,
  no processing instruction, at most 64 levels and 20 000 nodes.
- **Signature**: enveloped, the `Signature` a child of the element it signs; one `Reference` whose URI is that
  element's `ID`, an `ID` that is unique in the document; transforms enveloped-signature and exclusive c14n (with
  `InclusiveNamespaces`); RSA-SHA256 or RSA-SHA512, digest SHA-256 or SHA-512. **No SHA-1.**
- **Keys**: the identity provider's signing certificates from its metadata. A certificate inside the message is
  ignored.
- **Against signature wrapping**: the caller names the element it will read (the assertion, or the response holding
  exactly one assertion), the signature verified is that element's own, and every value is read from that element.
- **Response**: answers our request (`InResponseTo`, the flow's nonce), so IdP-initiated sign-in isn't taken (it can't
  be bound to the browser that asked); status Success; one `Assertion`, no `EncryptedAssertion`; the issuer is the
  metadata's entity ID; the audience is ours; a bearer confirmation whose recipient is our ACS, whose signed
  `InResponseTo` is our request (so a captured assertion can't be wrapped into another sign-in), in time; conditions
  in time; 3 minutes of clock skew. Each assertion ID is taken once.

### 3. The flow

- `/sso/<t>` → `/auth/sso:<t>/start` (the flow's state in the browser's cookie, as for OIDC) → the IdP with the
  `AuthnRequest` (HTTP-Redirect, ID `_<nonce>`, `RelayState` the state).
- The IdP posts to **`/saml/<t>/acs`**. That POST is cross-site, so the browser's `SameSite=Lax` state cookie isn't
  sent: the ACS checks the answer against the flow its `RelayState` names, holds the identity under a one-use code for
  2 minutes and redirects to `/auth/sso:<t>/callback`. That top-level GET carries the cookie, so the usual flow check
  binds the sign-in to the browser that started it (no login CSRF), then takes the held identity.
- The ACS path has nothing to encode: mocksaml.com re-encoded `/auth/sso%3Aacme/acs` into `%253A` when it posted, and
  IdP consoles validate URLs differently.
- **Our metadata** at `/saml/<t>` (entity ID `…/saml/<t>`, ACS) for the team's IdP.
- Settings: `idpMetadataUrl` (fetched when set, through `PublicHttp`: public https only) or `idpMetadata`;
  `emailAttribute` (else `email`, `mail`, the claims URI, or a `NameID` that's an address); groups under `groupsClaim`
  and the usual names (Entra's claims URI, `memberOf`). A transient `NameID` changes at every sign-in, so the address is
  the subject then.

## Consequences

- Migration 22 adds `team_sso.protocol`, `saml_metadata` (public data), `saml_metadata_url`, `email_attribute`.
- Unsigned AuthnRequests, no SAML logout, no encrypted assertions (an IdP is told to turn encryption off for wisp).
- `x509-cert`'s `builder` feature for the tests only (a test IdP's self-signed certificate).

## Edge cases, each with a test

- canonicalization: unused namespaces dropped, redeclarations, `xmlns=""`, escaping, CDATA, comments, the skipped
  signature, inclusive prefixes, a subtree's inherited prefixes (`saml/c14n.rs`);
- hostile XML: DOCTYPE, unknown entities, PIs, two roots, mismatched tags, depth (`saml/c14n.rs`);
- a signed response taken; tampering, two kinds of signature wrapping, a reference elsewhere, SHA-1, wrong audience,
  recipient, request, issuer, expiry, a forged signature value, unsigned, encrypted, a failed status, a DOCTYPE
  (`saml/sp_tests.rs`);
- through the edge: set from metadata (kept when left out), our metadata, start, ACS, a replay, a callback from another
  browser, then in with the role from groups (`edge_team_saml_tests.rs`);
- interop: a real sign-in at mocksaml.com (another implementation's signer and canonicalizer) on a dev grid, in Chrome.
