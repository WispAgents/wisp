# ADR-0174: an agent attaches GitHub Actions runs to its task, and the task wakes when one ends

- Status: accepted (the owner picked B of `design/mockups/gh-runs.html`, 2026-12-05: a Runs card under the PR card)
- Date: 2026-12-05
- Source: the owner, 2026-12-05: "Like PRs, can we have agents attaching runs from GitHub so the user has more
  visibility?", scope picked the same day: the `wisp_run` tool, pasted run links, a run chip and card, and the task
  resumed when the run finishes. Extends ADR-0145 (a pasted PR link attaches the PR).

## Context

A task already follows its PRs: Ship it opens them, the agent attaches them with `wisp_pr`, a pasted PR link
attaches it (ADR-0145), and the row's pill, the PR card and the PR pane keep their checks current. A PR's checks
are GitHub Actions runs, so those are covered.

Many runs belong to no PR, and agents wait on them all the time: `release.yml` after a version bump merges, a
deploy, `workflow_dispatch` (`gh workflow run`), a nightly job, a re-run on `main`. Today:

1. **The user sees nothing.** The agent runs `gh run watch 4821` and the turn says "Watching a CI run". It doesn't
   say which run, whether it's green, or how long it has left. To find out, the user opens GitHub.
2. **The agent waits badly.** It either blocks its turn in `gh run watch` (holding a harness slot, sometimes for
   20 minutes), or it guesses a time for `resume_later` and checks back, maybe too early (another resume) or too
   late (time lost). wisp's own guidance tells agents to use `resume_later`, which refuses after 10 unanswered
   resumes, and a slow release can use them up.
3. **A pasted run link is plain text.** "why did https://github.com/o/r/actions/runs/4821 fail?" gives the agent
   the link but shows the user nothing.

## Decision

1. **wisp.ship follows runs the way it follows PRs.** `ShipTask` gains `runs: Vec<AttachedRun>` (additive,
   `#[serde(default)]`). An `AttachedRun` is `{ repo, id, number, attempt, workflow, title, event, branch, sha,
   url, status, conclusion, createdAt, startedAt, updatedAt, jobs: [RunJob], wake, woke, checkedAt, attachedAt }`. `status` is
   GitHub's (`queued | in_progress | waiting | requested | pending | completed`), and `conclusion` is set once it's
   `completed` (`success | failure | cancelled | skipped | timed_out | action_required | neutral | stale`). A
   `RunJob` is `{ id, name, status, conclusion, startedAt, completedAt, url, failedStep? }`; a run keeps its first 40. One
   `gh run view <id> -R <repo> --json databaseId,number,attempt,workflowName,displayTitle,event,headBranch,headSha,url,status,conclusion,createdAt,startedAt,updatedAt,jobs`
   reads the run and its jobs. It runs in the task's folder (`ShipTask.cwd`), so it uses the same `gh` and the same
   sign-in as the task's PRs. The pure part (parsing, the tone, "4m 12s", which job failed first) is
   `wisp_ship_core::runs`.
2. **The agent attaches a run with `wisp_run`** (MCP, in every harness, labelled "Attaching a GitHub run"):
   - `{ run: "<https://github.com/o/r/actions/runs/<id>[/job/<j>][/attempts/<n>]>" }`, or
   - `{ run: 4821, repo?: "o/r" }` (an id; `o/r#4821` too; the task's repo when `repo` is left out), or
   - `{ repo?, workflow: "release.yml", branch? }`: the newest run of that workflow (on that branch). This is for
     right after `gh workflow run`, which prints no id. If no run started in the last 2 minutes, it waits up to 10 s
     for one to show up.
   - `wake` (default `true`): resume the task when this run ends. `remove: true` detaches it.
   It answers with the run's one-line state ("Release #4821 on main: running, 3 of 5 jobs done") and, when
   `wake` is on, "End your turn: wisp resumes you when it finishes." A link that isn't an Actions run, a run gh
   can't read (no access, wrong repo) and an 11th run on the task are refused, with the reason.
3. **A pasted run link attaches the run.** `links::run_links` reads `github.com/<o>/<r>/actions/runs/<id>` with any
   tail (`/job/<j>`, `/attempts/<n>`, `?pr=`, `#step:4:12`), with or without a scheme or `www.`, each run once, at
   most 5 per message. It follows ADR-0145's rules and switch: on `turn.started`, wisp's own turns skipped, a run
   the task has asks gh nothing, a run gh can't read stays text. A pasted run does **not** wake the task (`wake:
   false`): the person who pasted it is already there. The agent can turn waking on with `wisp_run`.
4. **Kept current without polling the world.** One tick beside the PRs' (every 5 s) reads the runs that are due,
   at most 20 a tick, the longest unread first, one tick at a time. A run is due every 15 s while it's queued or
   running, every 60 s after it has run for 10 minutes, and never again once it's `completed`. Past 30 unfinished
   runs across all tasks the interval stretches to keep the total under 1,500 reads an hour. An archived task's runs
   aren't read. Runs live in the ship slot, so after a restart the tick picks up the unfinished ones where it left
   off (`checkedAt`). A read gh refuses keeps the run as it was and is tried at the next interval.
5. **The task wakes when a run ends.** When a run with `wake` turns `completed`, wisp.ship sends one follow-up
   through `runtime.followUp` (a permission it already has for the Steward), `by: wisp`, queued:

   > GitHub run finished: Release #4821 on main (a1b2c3d) failed after 6m 40s. <run link>
   > Failed: publish-npm (step npm publish). Passed: build, test (22), test (24).

   It's plain text with only the log tails fenced, like the Steward's follow-ups: the turn shows it as written.

   Then up to 60 lines of each failed job's log tail (the existing `gh.job_log`, two jobs at most). On success it
   says so in one line. `woke` is set so a run wakes the task once per attempt. A re-run (a new `attempt`, from
   wisp or anyone on GitHub) arms it again. While the task's turn is running, the follow-up queues the way any
   follow-up does. A task that's Done or archived is not woken: its row and card still show the result. Runs of
   one task that end in the same tick go into one follow-up.
6. **What the user can do** (commands with `{ session, run: "<link | o/r#id>" }`, each one a CLI verb and an MCP
   tool, ADR-0017 feedback): `ship.run_attach { wake? }`, `ship.run_detach` (optimistic), `ship.run_wake { wake }`
   (the card's "Wake the agent when it ends" switch, optimistic), `ship.run_rerun { failed? }` (`gh run rerun
   [--failed]`, pending) and `ship.run_cancel` (`gh run cancel`, pending). The event `ship.run_changed { session,
   run }` says a run's status or a job changed. The card opens the run and each job's log on GitHub.
7. **The UI is B** (the owner's pick): a **Runs card** under the PR card in the task's details column, one card per
   run in its tone, newest attached first: its row (`Release #4821`, `main · a1b2c3d · running 4m 12s`, Open on
   GitHub), its jobs (failed and running first, each with its time or "waiting"; the step that failed beside the
   job's name; passed jobs folded into "3 jobs passed"), the Wake switch while it runs, and Re-run failed / Re-run /
   Cancel and stop following. A run that passed folds to its row. On a phone the run that needs eyes (failed, else
   running, else the newest, "+2" for the rest) is one line on the reply box (`shell.task:foot`), and a tap opens
   the cards in a sheet. Everywhere: a chip in the run's tone on the list row while a run runs or has failed, and a
   run link in the turns drawn through `shell.task:link` (ADR-0145) as a live chip with a hover card (title, state,
   jobs) that opens the run on GitHub. The wake follow-up is a wisp turn, not the user's message.
8. **Off by default** (D-0023): `ship.runs`, *Follow GitHub Actions runs* in Settings → General → tasks. While it's
   off, `wisp_run` answers "Following runs is off (Settings → General → Follow GitHub Actions runs)", pasted run
   links stay links, and no run loop starts.
9. **The agent is told**, only while `ship.runs` is on, through wisp.ship's own `runtime.prompt@1` part
   (`wisp.ship.runs`; runtime's protocol text doesn't change): "Waiting on a GitHub Actions run (a release, a deploy,
   `gh workflow run`)? Attach it to this task with `wisp_run` … and end your turn: wisp resumes you when it ends,
   with the failed jobs' logs. Don't sleep, poll or `gh run watch` it, and don't spend resume_later on it."
   `ship.agent.run` joins the agent's capability set beside `ship.agent.pr` (ADR-0115). A capped task may name only
   runs and workflows of its own repo. The agent's writes, exactly (this block supersedes ADR-0168's; `serve_mcp_tools`
   reads the newest one):

```agent-writes
connectors.call
crew.agent.kit
crew.ask
crew.assign
crew.checkin
crew.export
crew.reply
crew.wake
crew.wakeMentions
git.checkout
git.clone
git.commit
git.restoreTurn
git.revert
git.stage
goal.check
goal.drop
goal.pause
goal.resume
goal.set
history.resumeRequest
later.add
later.agent.schedule
later.cancel
later.cancelPlan
later.done
later.edit
later.editPlan
later.park
later.plan
later.tick
machines.bring
machines.carry
machines.dropCopies
machines.route
machines.send
machines.uncarry
mcp.rpc
runtime.agent.tag
runtime.agent.task
runtime.agent.watch
runtime.answer
runtime.appState
runtime.approval
runtime.archive
runtime.ask
runtime.btw
runtime.btw.drop
runtime.card
runtime.compact
runtime.create
runtime.delegate
runtime.followUp
runtime.forLater
runtime.fork
runtime.held
runtime.markRead
runtime.moveStuck
runtime.note
runtime.pin
runtime.probe
runtime.projectRun
runtime.queue.cancel
runtime.queue.edit
runtime.queue.merge
runtime.queue.order
runtime.queue.sendNow
runtime.queue.text
runtime.quick
runtime.quickCancel
runtime.release
runtime.rename
runtime.rerun
runtime.restoreSession
runtime.reveal
runtime.setAgent
runtime.setLean
runtime.setMode
runtime.setState
runtime.settle
runtime.setup.ask
runtime.stop
runtime.terminal
runtime.unask
sandbox.bring
sandbox.dismiss
sandbox.drop
sandbox.launch
sandbox.own
sandbox.place
sandbox.retry
sandbox.seed
sandbox.start
ship.agent.pr
ship.agent.run
stuff.addStarter
stuff.agent.save
stuff.launch
stuff.receive
stuff.remove
stuff.removeUpload
stuff.resetData
stuff.restore
stuff.reveal
stuff.save
stuff.stop
stuff.update
threads.fresh
threads.notesUpdate
workflows.edit
workflows.run
workflows.stop
```


## Where it reaches (ADR-0040)

- Inside wisp: the list row, the task's rail card or turns (by the pick), the run pane, Settings, the phone apps.
- From the harness: `wisp_run` in every harness through wisp's MCP server. `wisp_task` / `wisp_launch` prompts
  with a run link attach the run, since they go through `turn.started`.
- From the CLI: the generated verbs `wisp ship run-attach <task> <link|o/r#id>` (and `run-detach`, `run-wake`,
  `run-rerun`, `run-cancel`), and `wisp task "why did <run link> fail"`.
- From channels (Telegram, Slack, Discord, email, a `/wisp` GitHub comment): a pasted run link attaches the run, and
  the wake follow-up's answer reaches the channel the way any turn's does.
- CI: nothing new. The run *is* CI.

## Consequences

- One `gh run view` per unfinished run every 15–60 s, spawned off the event's path. A 7-minute release costs about
  30 reads. A finished run costs nothing. `gh` already counts against the user's API limit (5,000 an hour), and 50
  runs at 15 s would be 12,000 an hour, so the loop is capped at 4 reads a second, and past 30 unfinished runs the
  interval stretches to keep the total under 1,500 an hour.
- `ShipTask` grows by `runs`, and the row's summary (`runtime.summary`) carries them whole (at most 10 runs of at
  most 40 jobs), so the card, the chip and the phone's dock read the row like the PR card does: no new read.
- Agents stop holding a harness slot in `gh run watch`, and spend no `resume_later` calls on CI.
- The wake follow-up is a plain wisp-written turn (`by: wisp`): no new turn kind.
- The wide details column scrolls on its own (kit: `it-col`, capped at the task body's height, which `TaskBody` measures
  into `--it-body-h`). It was v1's zero-height sticky bar, so a PR card and a few runs ran past the window's bottom
  out of reach. The narrow and phone layouts are unchanged.
- A pasted run link attaches only while both switches are on: ADR-0145's *Follow PRs I link* (`ship.attachPasted`,
  unchanged) and *Follow GitHub Actions runs*.
- Edge cases, each with a test: a run link with each tail is the same run; `/actions/runs/0`, `/actions/workflows/…`,
  look-alike hosts and issues are not runs; more than 5 links take the first 5; a run already on the task asks gh
  nothing; the 11th run is refused; gh can't read it: refused with gh's reason and nothing stored; `workflow` with
  no run yet: waits 10 s, then "no run of release.yml started yet"; a run that's already `completed` when attached
  wakes nobody and is read once; a re-run arms waking again and keeps the run's place; two runs ending together make
  one follow-up; the task running a turn: the follow-up queues; Done or archived: no wake; the setting off: the tool
  refuses, links stay links, the loop doesn't start, and turning it on starts the loop for runs already attached;
  `cancelled`, `skipped` and
  `timed_out` each get their tone and their words; a matrix job's name (`test (22)`) is kept whole.
