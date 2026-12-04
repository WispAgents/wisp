# ADR-0165: an ACP agent's key that goes in `authenticate`, sent before every session

- Status: proposed
- Date: 2026-12-04
- Source: the owner asked to try ADR-0164's sign-in with a real agent from ACP's registry (2026-12-04). Gemini CLI
  0.72.0 offers "Gemini API key" as a method with `_meta: {"api-key": {"provider": "google"}}`, not ACP's
  `type: "env_var"`. ADR-0164 read it as a plain `agent` method, so *Sign in* called `authenticate` with no key and
  failed with "It still asks for a sign-in." Extends ADR-0164; still behind `acp.enabled`.

## Context

Gemini CLI's `authenticate` reads the key from `params._meta["api-key"]`. It keeps that key only while its process
runs, and writes just the chosen method to `~/.gemini/settings.json`. wisp starts a new process for every Test and
every run, so a key given once is gone by the next run. Gemini also takes any key at `authenticate`: a bad one only
fails at the first prompt.

Codex ACP 2.13.0 (zed-industries/codex-acp) offers the same `_meta["api-key"]` marker on its *Use OpenAI API key*
method but reads the key from `_meta["api-key"].apiKey`, an object. It refuses a plain string with "CODEX_API_KEY or
OPENAI_API_KEY is not set", and Gemini refuses the object form. ACP's schema doesn't fix the shape of `_meta`.

Gemini also offers *AI API Gateway*, a method with `_meta.gateway` that needs a base URL and headers wisp doesn't ask
for.

## Decision

1. **The method is a key method** (`wisp-acp-core::auth::methods`). A method with `_meta["api-key"]` and no `type` is
   `AuthKind::Key` with one secret box (*API key*) and `AuthMethod.inAuthenticate: true` (additive).
2. **Kept as code and as a secret.** *Save and sign in* writes the key to secrets.json as `acp:<id>:api-key`. It then
   sets the agent's spec to `auth: {method, key: "${secret:acp:<id>:api-key}"}` (a new optional field of `acp:` in
   wisp.yml, exported like the env's secret refs) and runs a Test.
3. **Sent before every session.** The Test (`Probe::with_auth`) and every run (`Plan.auth`, the harness reads it
   through `ops::reveal_auth`) send `authenticate {methodId, _meta: {"api-key": key}}` after `initialize`, then
   `session/new`. When the agent refuses the string form, wisp sends it again once as `_meta: {"api-key": {"apiKey":
   key}}` (Codex ACP's shape) before calling it refused. The Test reports a refused key as signed out, with "It didn't take the saved key: …". A run reports
   it as a signed-out turn (the halt card), and the detail shows that reason under the Test.
4. **Gateway methods are left out.** A method with `_meta.gateway` isn't offered: wisp can't fill it in, and a
   *Sign in* on it would only fail.
5. **Signing in another way drops it.** An `agent` or `terminal` sign-in that ends well, or an env-key sign-in, clears
   `auth` from the spec, so runs stop sending the old key. The secret stays, for the same method later.

## Consequences

- Reaches the same places as ADR-0164 (Settings → Agents, the picker and Home, MCP and the CLI through
  `acp.signIn`), plus `wisp.yml` (`auth:`).
- A bad Gemini key passes the Test (Gemini accepts any key at `authenticate`). The first run fails with Gemini's
  error, the turn's re-test (ADR-0164 §5) runs again, and the reason shows when the agent refuses it.
- Not done: a row that shows or removes the saved key while signed in (remove it through `wisp.yml` or by removing
  the agent); Gemini's *Vertex AI* (its Google Cloud env) still shows as a one-click *Sign in* that fails with
  Gemini's own error. A key an agent turns down costs one more `authenticate` (the object form).
- Edge cases, each with a test: Gemini 0.72.0's real method read as a key method; a gateway method left out; Codex
  ACP's object shape tried after the string is refused, at sign-in, in the Test and in a run, and a key refused in
  both shapes signed out; the key in `authenticate`'s
  `_meta` at sign-in, in the Test and in a run, each before `session/new`; a refused key signed out with its reason,
  in the Test and in a run.
