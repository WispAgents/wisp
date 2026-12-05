# ADR-0167: Gemini CLI's Vertex AI signs in with what it reads from its env

- Status: proposed
- Date: 2026-12-05
- Source: the owner asked to "handle gemini vertex ai sign in" (2026-12-05), the last method ADR-0166 left failing.
  Extends ADR-0164 and ADR-0166; still behind `acp.enabled`.

## Context

Gemini CLI 0.72.0 offers *Vertex AI* (`{"id": "vertex-ai", "description": "Use an API key with Vertex AI GenAI
API"}`) with no `type` and no `_meta`, so ADR-0164 reads it as an `agent` method. Tried against the real CLI (a
throwaway HOME): its `authenticate` answers `{}` with no env at all, `session/new` opens a session, and only the first
prompt fails, with "Could not load the default credentials". Its source (`createContentGeneratorConfig`) reads only the
env for Vertex AI. It ignores a key in `authenticate`'s `_meta` and needs either:

- an express-mode key in `GOOGLE_API_KEY`, or
- `GOOGLE_CLOUD_PROJECT` and `GOOGLE_CLOUD_LOCATION`, with Google Cloud's application default credentials on the
  computer (`gcloud auth application-default login`, or `GOOGLE_APPLICATION_CREDENTIALS` naming a key file).

Gemini also keeps one chosen method (`security.auth.selectedType` in `~/.gemini/settings.json`), so runs use whichever
method was chosen last, by wisp or by the user's own terminal.

## Decision

1. **Read as a key method** (`wisp-acp-core::auth`, by its id `vertex-ai` on a method with no type): three boxes, each
   optional on its own: *API key (express mode)* (secret), *Project*, *Location (like us-central1)*, with *Get a key*
   on Vertex AI's express-mode page. Two new additive fields on `AuthMethod`:
   - `oneOf`: groups of boxes, one of which must be filled (`[[GOOGLE_API_KEY], [GOOGLE_CLOUD_PROJECT,
     GOOGLE_CLOUD_LOCATION]]`). The UI and `acp.signIn` both refuse otherwise, naming the groups.
   - `select`: the values go in the agent's env like any env key, and the spec's `auth` names the method with no key
     (`auth: {method: vertex-ai}`; `SpecAuth.key` becomes optional). Every Test and run sends `authenticate
     {methodId: vertex-ai}` before `session/new`, so runs use Vertex AI whatever Gemini chose last. A refusal is
     signed out at once: with no key, there is no second shape to try (ADR-0166).
   Boxes of the method left empty are dropped from the env, so moving from a key to a project doesn't leave the key
   in force.
2. **Google Cloud's sign-in runs in wisp** (`AuthMethod.gcloud`): with a project and no key, and no credentials on
   the computer (`GOOGLE_APPLICATION_CREDENTIALS` naming a file in the agent's env or wisp's, or
   `application_default_credentials.json` under `$CLOUDSDK_CONFIG`, `~/.config/gcloud` or `%APPDATA%\gcloud`), saving
   runs `gcloud auth application-default login` as a terminal sign-in (ADR-0164): the steps box under the Vertex AI
   row shows its page, then a Test. When `gcloud` isn't on PATH, saving is refused with how to get it (the Google
   Cloud CLI's install page) or to use an express-mode key.
3. A sign-in with another method still drops `auth` (ADR-0166), except Google Cloud's own login, which is for Vertex
   AI and keeps it chosen.

## Consequences

- Reaches the same places as ADR-0164: Settings → Agents, the picker and Home, `acp.signIn` over MCP and the CLI, and
  `wisp.yml` (`auth: {method}`).
- A project without Vertex AI turned on, or a wrong location, still passes the Test (Gemini checks nothing before a
  prompt) and fails the first run with Gemini's own error, which then shows under the Test (ADR-0164 §5).
- wisp knows this one method by its id. Another agent's method with no type stays an `agent` method.
- Edge cases, each with a test: the real method read with its three boxes and groups; neither group filled refused,
  each group alone accepted; `authenticate {methodId}` with no `_meta` before every run's session and no second try;
  credentials found from a key file or gcloud's folder in the agent's env, and none found.
