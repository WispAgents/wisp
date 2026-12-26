# ADR-0265: Pull requests on any host

- Status: accepted
- Date: 2026-12-26
- Source: owner, 2026-12-26: "a wisp user whose repo is on GitLab, Bitbucket, Azure DevOps or Gitea/Forgejo can ship from
  wisp the way a GitHub user can: open a pull/merge request, see its state and checks on the task, read review comments, send
  failing checks back to the agent, and merge"; "no `if host == gitlab` in the kernel or in plugins/ship; hosts plug in
  through an extension point a user's plugin could use too"; "GitHub behaviour must not change"; a token is "kept in wisp's
  secrets, never in the database or logs". GitLab first, then Gitea/Forgejo, Bitbucket and Azure DevOps, a PR each.
- Changes ADR-0132: the `ForgePort` it named was never built; this is it.

## Context

`wisp.ship` opened, read and merged pull requests only by running `gh`. On any other host, Ship it pushed the branch and then
failed with gh's error, and a merge request's link stayed plain text.

What ship knows of a pull request is small and already its own (`PrSummary`, `CheckItem`, `Thread`): the dialog, the card, the
panel, the Steward, `wisp_pr` and the CLI read that, not gh's JSON. Only where it is fetched had to become a choice.

## Decision

1. **`ship.forge@1`** (`wisp-ship-api`, `forge.rs`) is one host of pull requests: `claims(remote)`, `link(url)`, `view`,
   `detail`, `checks`, `log`, `fails_on_base`, `threads`, `is_mine`, `diff`, `create`, `merge`. It answers in ship's own model.
   `PrSummary.forge` (additive, absent for GitHub) says which host, for the words on screen and in prompts.
   - **A built-in host** contributes the trait from its own plugin (`plugins/gitlab`).
   - **A user's plugin** says the same in its manifest, `contributes["ship.forge"]`: `{ name, hosts, link: "/pulls/", command:
     "user.<slug>.forge" }`, and its one command answers `ForgeAsk` (`{ op: "view", at: … }`) with the method's result.
2. **GitHub is what nobody claims.** `gh` stays in ship as the default, asked exactly as before, GitHub Enterprise included.
   While no other host is on, nothing more is read to decide it.
3. **How a host is recognised.** A pull request ship knows: by its link. A new one, or a number: by the repo's git remote
   (https, `ssh://`, `git@host:path`; its user and password dropped as it is read). A host with no dot is an alias of
   `~/.ssh/config`, asked of `ssh -G`. An ssh port says nothing about the web's. GitLab claims gitlab.com, hosts named
   `gitlab.…`, and those of the setting `gitlab.hosts` (a host, an address with port or subpath, or `ssh.acme.com=https://git.acme.com`).
   Nothing is probed: an unknown server is never sent a request to find out what it runs.
4. **Signing in, per host.** A token saved in Secrets for that host, else the host's own CLI, whose sign-in the user may have
   already (`glab api --hostname …`). wisp has no sign-in page of its own for this.
   - The name says the host: `GITLAB_TOKEN` is gitlab.com's only, git.acme.com's is `GITLAB_TOKEN_GIT_ACME_COM`. A host can't
     be given another's token, whatever a link or a remote says.
   - It is read when a request is made (vault references too, ADR-0190), sent as `Authorization: Bearer`, which the HTTP client
     drops when a redirect leaves the host, and is in no error, log, row or command line. Plain http only where the setting says `http://`.
   - `GITLAB_TOKEN` in wisp's own environment is taken out for glab unless it is meant for that host: glab would send it to any.
5. **Off by default** (D-0023), a switch per host: `gitlab.enabled`. Off, it claims no remote and no link. When `gh` then can't
   open a pull request for a repo that isn't on github.com, its error is followed by which host the repo is on and that hosts
   are switched on in Settings: gh alone only says to sign in to GitHub.
6. **Merging keeps ship's promise**: squash, exactly the head that was reviewed, a draft readied first, the branch left for
   ship to tidy. `ForgeError::Blocked` is only for a host that lets an admin past its rules; the others say what's in the way.

### How each host's states map

GitLab's is built. The others are from their API docs, to be checked again in each one's own PR.

| ship's | GitLab (REST v4) | Gitea/Forgejo (v1) | Bitbucket Cloud (2.0) / Data Center (1.0) | Azure DevOps (7.1) |
| --- | --- | --- | --- | --- |
| state | `opened`, `locked` / `closed` / `merged` | `state` + `merged` | `OPEN` / `DECLINED`, `SUPERSEDED` / `MERGED` | `active` / `abandoned` / `completed` |
| draft | `draft`, title `Draft:` | title `WIP:` | `draft` | `isDraft` |
| checks | the head pipeline's jobs; `allow_failure`, `manual` and `scheduled` ones are skipped; *pipeline* when only it says so | commit statuses | commit / build statuses | policy evaluations and PR statuses |
| review | approvals; `requested_changes` | reviews | participants' `approved`, `changes_requested` / `NEEDS_WORK` | votes 10, 5 / -5, -10 |
| conflict | `detailed_merge_status`, `has_conflicts` | `mergeable: false` (also while it checks) | git, in Cloud / `merge` resource | `mergeStatus: conflicts` |
| exact head | `sha` | `head_commit_id` | none in Cloud: read again just before / `version` | `lastMergeSourceCommit` |
| admin bypass | none | `force_merge` | none | `bypassPolicy` |

### What a host can't do

- **GitLab**: nobody can bypass a project's rules. A project on a merge train, or one that forbids squashing, refuses the
  merge and wisp shows GitLab's words. A merge request goes to the repo that was pushed to, not from a fork to its parent.
  15.7 or newer, for the list of changed files and the diff.
- **Gitea/Forgejo**: logs of Actions jobs only on newer servers. **Bitbucket Data Center**: builds are links, with no log.
- **GitHub only, for now**: `wisp_run` and the Runs card (ADR-0176), triggers from CI, review requests and comments, issues,
  and wisp history's search by pull request.

### Which places it reaches

Everything that reads ship's model has it with no code of its own: the native app and phones, the browser, `wisp tui`, the
CLI (`wisp ship`), `wisp_pr`, links pasted in a message, the Steward, merge risk. The native app has the switch in
Settings → Pull requests, the browser in All settings, `wisp.yml` and the CLI as `gitlab.enabled`. The words *GitHub* beside
a pull request say its host. No screen changed.

## Consequences

- A host is a crate of its own and one line in the plugin group; ship, the kernel and the UI don't change for the next one.
- The Steward's failing checks, base check and threads work on every host, as they ask the forge.
- Each view of a GitLab merge request is three requests (it, its approvals, its jobs), at ship's existing pace.
- Reading `ssh -G` needs `proc:exec{bin:ssh}`; it runs only for a remote whose host has no dot, with another host on.

## Edge cases and their tests

| Case | Test |
| --- | --- |
| another host is on: GitHub's repos still go through `gh` alone | `github_keeps_its_path_while_another_host_is_on`, and ship's whole suite with none on |
| create, read, diff, log and merge reach the host; `gh` is never run | `a_repo_on_another_host_ships_and_merges_there_and_gh_is_never_asked` |
| an ssh alias; credentials in a remote; a path on disk | `an_ssh_alias_is_the_host_it_stands_for`, `a_remote_is_read_however_git_spells_it_and_never_keeps_its_credentials` |
| the host is off: gh's own error isn't left alone to mislead | `a_repo_on_a_host_that_is_off_says_where_to_switch_it_on` |
| a user's plugin as a host | `a_users_plugin_adds_a_host_with_its_manifest_and_one_command` |
| a red job goes to the agent, unless the base fails too | `a_red_job_goes_back_to_the_agent_with_its_log_unless_the_base_fails_too` |
| a link to a lookalike host, `user@host` in a link, `..` in a path | `a_link_is_read_whatever_its_tail_and_only_on_a_known_gitlab` |
| no token for this host: another's never leaves | `with_no_token_glab_signs_in_and_another_hosts_token_never_leaves` |
| an old push's pipeline; a child pipeline; a manual job | `an_older_pushs_pipeline_isnt_this_heads`, `the_pipeline_speaks_for_what_its_jobs_dont_show`, `jobs_are_checks_…` |
| GitLab still working out whether it can merge | `a_merge_gitlab_holds_says_why_and_waits_while_it_is_checking` |

## Alternatives

- **`glab` only**, as `gh` for GitHub: nothing to store, but its human output isn't an API, `glab api` is, and a wisp on the
  grid or a server may not have it. It stays as the sign-in for whoever has it.
- **A forge trait over raw JSON**, each host shaping gh's fields: every host would fake GitHub's quirks. ship's model is smaller.
- **Moving `gh` out into `wisp.github`**: the same point allows it later; now it would risk GitHub's behaviour for nothing new.
- **Finding out what a server runs by asking it**: a request to any host a link names.
