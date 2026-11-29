# ADR-0149: Team hubs are counted: the grid's team events, and `trigger_fired`

- Status: accepted
- Date: 2026-11-29
- Source: the owner, after team hubs shipped (ADR-0148): "did you add telemetry so we can see how users use it?" Nothing
  said whether anyone made a team, deployed a hub or had a trigger fire.

## Decision

Team hubs send usage stats through the two pipelines that already exist, with their rules unchanged: fixed values only,
people and teams as hashes, nothing from a grid whose `grid.json` doesn't say `"telemetry": true` (a self-hosted grid
sends nothing by default), and nothing with `WISP_TELEMETRY=0` or `DO_NOT_TRACK=1`.

### The grid's events (`apps/grid/src/telemetry.rs`, ADR-0021's grid side)

| event | when | properties |
|---|---|---|
| `grid_team_created` | a team (and its hub) is made | `team` |
| `grid_team_invite_created` | an owner or admin makes an invite link | `team`, `role`, `uses` (1, 2-10, 11+) |
| `grid_team_joined` | someone joins with a link | `team`, `role` |
| `grid_team_key_created` | a deploy key is made | `team`, `rights` (plan, deploy) |
| `grid_team_secret_set` | a hub secret or sign-in is set | `team`, `kind` (env, login) |
| `grid_team_github_connected` / `_disconnected` | the GitHub App is tied or untied | `team`, `by` (person, github) |
| `grid_hub_deploy` | a deploy ends | `team`, `by` (person, key), `result` (ok, refused, failed, busy), `changes` (0, 1, 2-5, 6+) |
| `grid_hub_webhook` | a webhook reaches a hub | `team`, `source` (github, hook), `event` (GitHub's forwarded event names only) |
| `grid_box_started` / `_stopped` / `_failed` | as before | + `hub` |

`team` is the team's id hashed the way a person's is (`GridTelemetry::who`), so teams are counted, never named. A deploy's
`source` (a commit, a branch, free text) is never sent, nor a slug, a repo, a secret's name or a trigger's name.

### wisp's event (`plugins/automations/host/src/usage.rs`, ADR-0021's catalogue)

`trigger_fired`, owner `wisp.automations`, properties `on`, `target`, `result`, `hub`:

- `on`: the source's family (`issue`, `pr`, `ci`, `chat`, `webhook`, `schedule`…, the first word of `on:`), `other`
  for a source a user's own plugin adds;
- `target`: `task`, `crew`, `workflow` or `follow_up`;
- `result`: `started`, `queued`, `held`, `awaiting` or `failed`. `skipped`, `nothing` and `batched` come for every
  event a trigger sees and aren't sent;
- `hub`: whether this wisp is a team's hub box (`WISP_HUB=1`).

It's the catalogue's first event v1 didn't have. The catalogue test keeps v1's 52 as they were and lists v2's own events
apart (`V2_EVENTS`); the emitters golden names the file that sends it.

## Why

- **The questions are the funnel's:** do people make teams, invite others, connect GitHub, deploy (and from CI or a
  laptop), and does anything fire on a hub after? Each step is one event, so a PostHog funnel and a dashboard read it.
- **No new pipeline:** the grid already counts sign-ups and boxes (hashed, off by default); wisp already has its
  catalogue. A hub's own wisp is a wisp: its `trigger_fired` goes the same way, and `hub` tells it apart.
- **Buckets, not counts:** an exact number of uses or changes can single a team out; a bucket answers the question.

## Consequences

- The PostHog project has a *Team hubs* dashboard built on these events.
- A new hub feature that matters gets its event here, in the same PR, with its properties fixed values.
- `trigger_fired` reaches hubs and computers with the next wisp release; the grid's events with the next grid deploy.
