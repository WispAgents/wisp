# ADR-0290: A hub's git signs in to GitLab with the team's token

- Status: accepted
- Date: 2026-12-27
- Source: owner, 2026-12-27: "Make GitLab work on a team hub: git clone and push with GITLAB_TOKEN (self-hosted too), a clone
  error that names GitLab, and webhooks that accept X-Gitlab-Token."
- Touches: [ADR-0148](0148-team-hubs-on-the-grid.md) (hubs, their secrets), [ADR-0265](0265-pull-requests-on-any-host.md)
  (GitLab's merge requests and how a server's token is named)

## Context

ADR-0265 lets ship open and merge a merge request with `GITLAB_TOKEN`. On a hub that wasn't enough: nobody signs in to git
there, git was given no token, and the image has no `glab`. A private repo on GitLab couldn't be cloned (the error said to
connect GitHub), nothing could be pushed, and a GitLab webhook was refused, as it sends its secret instead of signing with it.

## Decision

1. **On a hub's box and in a sandbox** (`WISP_HUB=1`, `WISP_SANDBOX=1`) with a `GITLAB_TOKEN…` in its environment, `wisp.gitlab`
   adds a credential helper to git's global config as it starts, before anything clones. Nowhere else: a person's computer
   keeps its own git sign-in.
2. **The helper reads the token from the environment when git asks.** It is in no file and on no command line, and a new token
   needs only the restart a team secret needs already.
3. **A host gets the token named for it, or none**, as ADR-0265 has it, and over https only. The helper covers every server
   without `gitlab.hosts`, as the secret's name already says which. It doesn't wait for `gitlab.enabled` either: that
   switch is for merge requests, and a team that saved the token has said git may use it.
4. **A `-` in a host's name is `__` in its secret's** (`GITLAB_TOKEN_MY__GIT_ACME_COM`). It was kept as `-`, which can't be in an
   environment variable's name, so a hub couldn't have it. Two hosts still never share a name. The old name is still read.
5. **A webhook trigger with `header: X-Gitlab-Token`** compares that header with the secret, in constant time. Any other header
   is a signature, as before.
6. **A hub's failed clone names the secret** the repo's host takes. For a host not named `gitlab.…` it says "if it's a GitLab
   server": nothing is probed (ADR-0265).

## Consequences

- Whatever runs on the hub or in its sandboxes can push with the token, as it can with `GH_TOKEN`: the token's own role and
  scopes are the limit. The guide asks for a project's or group's token, not a person's.
- Repos are named by their https address: a hub has no SSH key.
- Triggers for GitLab's issues, pipelines and merge requests are webhooks; `issue.opened` and its like still ask GitHub only.

## Edge cases and their tests

| Case | Test |
| --- | --- |
| each host's own token; none over http, for another host, or for a lookalike name; run twice; beside another helper | `git_gets_each_hosts_own_token_over_https_and_no_other_host_gets_one` (the real git) |
| a person's computer; a hub with no token | `only_a_hub_or_a_sandbox_with_a_gitlab_token_signs_git_in` |
| a clone that fails: gitlab.com, a server of one's own, an ssh address, GitHub as before | `a_hub_that_cant_clone_from_gitlab_names_the_token_that_server_takes` |
| a GitLab webhook: a wrong, empty or misplaced secret, another event | `a_gitlab_webhook_starts_its_task_with_its_token_as_it_is` |

## Alternatives

- **`glab` in the image**, as `gh` for GitHub: one more program to keep new, for its credential helper alone.
- **The token in the clone's URL**: it would stay in `.git/config`, and in every error that prints the remote.
- **`GIT_CONFIG_COUNT` in the box's environment**, set by the grid: other sandboxes than the grid's would go without.
