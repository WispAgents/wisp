# The owner's list

Every point the owner raised for wisp v2 since the desktop test on 2026-11-17, with where it stands. **Read this at the
start of every job and update it in the same commit as the work.** Nothing leaves this list until it's done and seen
in the real app (or the owner drops it). Statuses: `done` (committed and checked), `in progress (who)`, `todo`,
`not a bug` (with why).

## Desktop test, 2026-11-17

| # | Point | Status |
|---|---|---|
| 1 | Horizontal scrollbar under the task list | done (3c0007ee) |
| 2 | Themes don't switch | done (743fc711: theme is a device setting) |
| 3 | Theme setting shown twice | done (743fc711) |
| 4 | Icon touches text (file chip) | done (80fa6b0d) |
| 5 | Tool output runs past the block | done (80fa6b0d) |
| 6 | Working card: glow not aligned with "is working" | done (80fa6b0d) |
| 7 | Missing harness icons in the picker | done (80fa6b0d) |
| 8 | Held harness-changed card: raw label, Start now loops | done (45f288d7) |
| 9 | Worktree removal dialog looks bad | done (80fa6b0d) |
| 10 | Home Needs you opens a blank page | done (3c0007ee; root fix in navigation, #39) |
| 11 | A 👍 re-renders the report | done (3c0007ee) |
| 12 | Save for later: toast, nothing changes | done (743fc711) |
| 13 | Usage-limit card spacing | done (80fa6b0d) |
| 14 | This computer card shows its grid URL | done (45f288d7) |
| 15 | Asleep / Wake spacing | done (3c0007ee) |
| 16 | Menus start with a separator | done (3c0007ee) |
| 17 | Sidebar view button does nothing | done (743fc711) |
| 18 | Can't resize the list or the right panel | done (743fc711) |
| 19 | Issue picker loading: one skeleton row | done (80fa6b0d) |
| 20 | Delegate button does nothing | not reproduced in Chrome, WebKit or Safari 18.6 with native clicks; recheck in the desktop app after install; likely the same cause as #45 (the dev app died under the open window) |
| 21 | Full auto pill does nothing | not reproduced (as 20); recheck in the desktop app; likely the same cause as #45 (the dev app died under the open window) |
| 22 | Profile circle does nothing | not reproduced (as 20); recheck in the desktop app; likely the same cause as #45 (the dev app died under the open window) |
| 23 | Crew tint doesn't change | done (55dccadf) |
| 24 | Make a pane rerun forgets it's a pane | done (45f288d7) |
| 25 | Make a pane: agent never told how a wisp pane is made | done (4bef036f) |
| 26 | Opening a My Stuff item crashed the desktop app | done in code (45f288d7); check in a rebuilt desktop app |
| 27 | Delegate modal doesn't look like v1 | done (b044366e; presets 639f96a1) |
| 28 | Held task says Finished on Home / phone header | done (b044366e) |
| 29 | After a restart, Trust holds again | done (b044366e; Windows test fixed, uncommitted) |
| 30 | Pin reverts | done (b044366e) |

## Later the same evening

| # | Point | Status |
|---|---|---|
| 31 | QA round 1: 32 findings (/tmp/qa-keep/qa-round1.md) | fixed except #16 ResizeObserver (benign browser message) and #31 (v1 layout); committed 1ab36eb9 |
| 32 | QA rounds until a round finds nothing, for desktop, phone and web (Grid) | in progress: rounds 1-11 fixed (latest c0cd7cd9, f8a68826); round 11 found 0 on phone and Grid, 1 minor on desktop, 2 in the CLI (fixed); round 12 on all three running |
| 33 | Phone New task: composer uses the full width; no scrollbar in the prompt | done (1ab36eb9) (prompt grows to 340 px as v1; scrollbars hidden on phones) |
| 34 | My Stuff matches v1 (opening a saved item, every flow) | done (1ab36eb9, 77c0966e): v1 cards, viewer, doc reader, apps inside wisp, full menu, keys, Undo, anchored Allow/Edit cards |
| 35 | Apps made in wisp match v1; parity reviewed by other agents | done (0f43f949: the last difference, code-card colour, fixed); independent review by QA r2 |
| 36 | Composer forgets the picked harness (back to Auto) | done (1ab36eb9) (server setting runtime.launch, as v1 config.defaults; needs the dev server rebuilt) |
| 37 | Disable Auto everywhere (keep the code, one switch) | done (1ab36eb9) (setting runtime.auto, default off; picker, Settings, ⌘K, crew editor, server defaults) |
| 38 | **Last**, when UI reviewers find nothing more: UI consultants for desktop, phone and web; research similar tools; fewer options on screen (submenus); focus on composer, task list, task page, right panel; I pick what to build | done (b6bc0570, 3c9fc488 and fixes in rounds 6-11): desktop 1-9, 11, 13; phone 1-14; Grid 1-11; not now: desktop 10, 12 |
| 39 | Opening a task from search shows a blank page | done (1ab36eb9) (navigation resolves bare ids for every caller) |
| 40 | Desktop submenus open on hover | done (1ab36eb9: flyout with a safe triangle; touch drills in) |
| 41 | Transcript view does nothing on a running task | done (1ab36eb9) (v1 renderLiveTranscript: timeline so far above the working panel, no end row; seen on the mock peer) |
| 42 | Theme plugins never apply their partStyles | done (ui-shell, 2026-11-17: `plugins.styles` + `plugins.changed`, the shell's @layer plugins sheet, one allow-list with the kernel check; `wisp plugin trust`) |
| 43 | Long threads (wisp task d8ee0a207d52, plan docs/v2-long-threads.md): Notes in a Thread tab, the note before each follow-up, Fresh thread, health, compaction audit, output offload | done (8ee10b59, 77c0966e, dd1215c0, baf6cebd): Notes, wisp_notes, `wisp notes`, note before follow-ups, offload (Claude; Codex in Full auto), health, Thread tab (variant A), Fresh thread, compaction audit; left by ADR-0097: opencode offload once checkable |
| 44 | Keep this list and check it every job | done (this file) |
| 45 | The project selector does nothing when clicked (owner, 2026-11-18) | cause found 2026-11-18: not the selector (it opens in Chrome and WebKit, both kinds); the dev app (Vite, wisp serve, the desktop window) ran as a child of the lead's shell and died at each session restart, so the open window's clicks went nowhere. The dev app now runs in its own session (/tmp/devrestart.sh, setsid); recheck in the restarted window |
| 46 | A crew member's task row: its title and details don't line up with a normal task's (dot) rows (owner, 2026-11-18) | done: the face sits centred on the dot's spot (18 px over the 7 px dot, as v1's crew dot), titles and details line up at x 100 on every row, 7 px gap (Chrome, WebKit) |
| 47 | Desktop: on the composer page (Home / New task) the window can't be dragged from the top; the task page can (owner, 2026-11-18) | done: a drag strip in Home's top padding on desktop and in the browser (not on phones); pressing it asks the window to move (start_drag), as the task head does |
| 48 | Separate parallel agents check performance and find problems; fix until a round finds nothing new (owner, 2026-11-18) | in progress: server round 1 fixed 9/10 (an answer cache bounded, CI bench lock check, worktrees/machine/startup/list/share/health/ls paths; #6 list paging not now: the list goes compressed, 4.9 MB → 224 KB); UI round 1: style recalcs −67–83 %, open task 369 → 123 ms, side panel 359 → 60 ms, ⌘K 240 → 69 ms; round 2 (this commit): server 8/8 fixed (patch p99 after a client burst 273 → 105 ms, blame 7×, ls newest 50); UI ⌘K 940 → 61 ms, submenu hover 255 → 29 ms, picker reopen 0 requests, Settings 2nd visit 163 → 47 ms; first-screen gate landed as a ratchet (ADR-0105: 173/167 KB JS, 30/40.5 CSS, target 120/30); left: task open 150 ms at 4×, row rebinding on scroll, heap while streaming, the title shimmer's recalcs |
| 49 | Settings → Agents: many bugs; adding something is slow; signing in to other accounts expected; thorough audit (owner, 2026-11-18) | done (c0d655ad): account rows had the wrong id (every account control dead), sign-in progress live, status checks in parallel, Add another account as v1, gh setup-git |
| 50 | Be more thorough: check every action in the app end to end, especially orchestration and agent setup (owner, 2026-11-18) | audit A's ~60 failing actions fixed (c0d655ad): Restore only in the task's folder, merge keeps unsaved worktrees, fork/rerun/compare get their own worktrees, attachments and the team reach the agent, /side apart, automations edit/pause/delete, setup F1-F33 (one not reproduced), phone swipes run; audit B (2026-11-19, on c0d655ad): tasks 10, orchestration 19, setup 13 findings, all fixed (this commit; three #19 smells left on purpose: a WebKit RO not reproduced, v1's Needs you count kept, MCP listing per ADR-0107); audit C (2026-11-19, on 928fb5f3): tasks 5 new + 1 left from B, all fixed (this commit); orchestration C: 18 new (4 major: wisp_launch drops worktree/project, quick follow-ups lost to a SQL race, check-ins/triggers make a worktree each, In place turns worktrees off globally) + 4 left from B, all fixed; setup: 9 new, all fixed (this commit); audit D next |
| 51 | Settings → Agents sign-in looks unstyled (long OAuth link, Codex code shown twice); Antigravity Sign in errors (owner, 2026-11-19) | done: v1's sign-in box in the kit (SettingsSignIn), one panel per account, agy signs in under a pty on macOS, never-finished accounts read Signed out; tested on the real dev app with the owner's accounts |
| 52 | Check Remove account and Sign out (owner, 2026-11-19) | done: Remove asks, then the row goes and its folder and running sign-in go (real app, a throwaway Codex account); Sign out answers in 3 ms, sticks when the CLI agrees, and says why when it doesn't (agy). Fixed: Sign out during a running sign-in left it running. Your real Claude/Cursor/Grok logins were not signed out: tested with fakes |
| 54 | Links from the desktop app don't open in the browser (owner, 2026-11-19) | done: orphaned headless QA Chromes had become the front Chrome and swallowed every URL open (stopped); links now open inside the click (04cd03b7). QA scripts must close their browser and never use perl alarm |
| 53 | The task side panel: too many bugs, audit it; show the tabs (Changes, PR, Shell, Preview …) by default, labelled, as v1 (owner, 2026-11-19, screenshot: Shell open, one unlabelled tab, a big empty terminal area) | done (this commit): v1's tabs labelled by default (Changes, PR, Shell, Preview), icons only when out of room; 12 bugs fixed (docs/qa/audit-side-panel.md) |
| 55 | Website and docs: never say v2; every feature from CLI, TUI and apps; desktop + phone apps as headline features; phone app waitlist by email; show why wisp is the new way to build with agents; all Linear guides (TRY-8/9/10/20/25) + more; great SEO, responsive, fast (owner, 2026-11-19) | done (this commit): new landing and Get the app page, ~25 guides with App/TUI/CLI tabs incl. TRY-8/9/10/20/25, phone waitlist on the Grid, measured numbers only, SEO tags, 0 broken links, phone first paint 980 → 308 ms; Pages publishes only the built site (internal notes were public). Opened for the owner once the desktop self-update lands |
| 56 | The desktop app can't update itself: Update fails with "updates itself when it restarts" and stays on the old version; fix it like v1's fetchApp, check detect against Tauri's layout, F-upd-1 partial until seen end to end (owner, 2026-11-19) | in progress (fixer): download, sha256, stage per OS and relaunch wired with tests (plugins/update/host/src/app.rs, tests/app.rs); detect knows `resources/app`; the relaunch waits for the real shell pid; reviewer-r177's 5 fixes (Windows helper leaves the shell's job, Linux waits for the old shell, no digest refused, macOS sets the old bundle aside beside itself, sh paths single-quoted) and `WISP_UPDATE_FEED` for a local fake feed; not yet seen end to end in the packaged app |
| 57 | Site: show the desktop app's way when the visitor is on a computer (owner, 2026-11-19) | done (this commit): Desktop app · Phone app · TUI · CLI tabs; Desktop first on computers with real desktop screenshots, Phone first on phones, remembered across the site and docs |
| 58 | Docs: clicking sidebar items does nothing (owner, 2026-11-19) | done (this commit): every sidebar group was empty (Starlight matched pages by a src/content/docs path ours never has); fixed, and the docs build now fails on an empty group |
| 59 | After this round, one subagent at a time (owner, 2026-11-19) | in effect: audit F's 24 fixed by one coder (this commit) |
| 60 | Formulas: declare goals by name and reference them from tasks; a `default:` under `tasks:` (and `goals:`) gives defaults to all of them (owner, 2026-11-19) | done (this change, ADR-0110): `goals:` declares goals by name with `goals.default` (the singleton `goal:` gone), `tasks.default` under every declared task's run, a task's `goal: <name>` checked by `wisp validate`; `wisp "…" --goal <name>` / `--goal-text`, `wisp goal set <task> <name>`, `wisp_launch`'s `goal` (both MCP servers), Goal… in New task and the reply box lists the declared goals; guides (software factory §4, Goals and judges) and the kinds reference updated |
| 61 | Run with a formula everywhere: `wisp "prompt" --formula f.yml` (plain launch), `wisp run <declared-task> --formula f.yml` by name without applying, task files that reference formula files/modules (`formula: ./wisp.yml`) with names resolved against them (agent, goal…), the app's New task opens a task file or picks a formula, MCP launch takes `formula`; and everything atomic and referenced: every kind (agents, skills, connectors, MCP servers, projects, goals, tasks, prompts, crew, teams, triggers, schedules, recipes, channels, budgets, settings) declarable on its own with an address, every field that names another thing takes a reference (inline still allowed), resolved the same in formulas, task files, CLI flags, MCP and the app; validate refuses unknown/circular refs naming what exists — starts with an audit of every kind and field (owner, 2026-11-19) | done (this commit, ADR-0111/0112): references audit (docs/qa/refs-audit.md), every name field checked, --formula everywhere, task files reference formulas/modules; three security reviews closed: agents' formulas read only their task's folder, no secrets/commands, a child never gets more than its parent (one check in runtime.create), agents never raise a mode or change the user's setup |
| 62 | Menus on phones: submenus as a drill-in sheet, never a side flyout off the screen (owner, 2026-11-19, screenshot) | done (uncommitted, coder-r193): the browser on a touch or <720 px screen opens every kit menu as a bottom sheet (PhoneMenu in the web look) that drills into submenus under a ‹ back row; desktop keeps flyouts; phone apps keep their native menus; packages/ui/test/menu-sheet.test.tsx; checked in Chrome and WebKit at 390/360, web touch and mouse, iOS/Android stubs, light and dark |
| 63 | Many goals (and recipes) in the Goal… menu (owner, 2026-11-19) | done (uncommitted, 2026-11-20): recent in this project first then A–Z; past 7 a filter box (name and description, Enter picks the first match), the first 7, All goals… (searchable picker: dialog on desktop, sheet on touch/narrow), New goal… last; Recipes the same; `/goal ` suggests declared goals; `--goal <TAB>` completes in bash, zsh, fish. Seen in Chrome and WebKit at 1440 and 390, light and dark (mock, 30 goals) |
| 64 | The CLI knows the terminal's context so a user can ask there ("check the error above") (owner, 2026-11-19) | done (2026-11-20): guide docs/site/guides/run/terminal-context.mdx, the app page's CLI section and the landing FAQ, `wisp --help` and the CLI reference; tried for real in tmux on a scratch wisp (hook + tmux capture + 1 key masked); fixed: "why did that fail" asked for nothing, the hook's log never dropped week-old lines. Still for the next audit: iTerm2, Apple Terminal, kitty, WezTerm by hand; VS Code has no output source (commands only) |
| 65 | Factories: a user declares a software factory and runs a task through it instead of one agent (owner, 2026-11-20; researched: stations spec→build→checks→review→ship, deterministic gates, human approval at spec and merge, loop back on failure with a limit, durable handoffs) | done (this commit, ADR-0114): factories (spec → build → checks → review → ship, loop back with a limit, built-in default) run from --factory, declared tasks, task files, MCP and New task's Factory row; one row shows the stations; three security reviews: stations held to the starting agent, strict verdicts, checks without secrets and asking unless Full auto, Stop/delete kill checks, runs resume after a restart |
| 66 | (from row 61 review) An agent's setup changes (crew, connectors, projects: v1's wisp_crew_add/edit/remove, wisp_connector_add, projectAdd) ask the user with a card (what, the command it would run, Allow/Deny) instead of being refused; tests never read the real Cursor/opencode MCP config | done (this commit, ADR-0113): agent setup changes are a card showing the exact write (digest-checked), answered only by the user by its id, follow-ups wait behind it, channels answer only for the linked person; test servers never read the real home; threat model: an agent with a shell runs as the user (the sandbox is the boundary) |
| 67 | A crew member works in many folders the user sets, and has fallback models (owner, 2026-11-27) | done (ADR-0139): `dirs` beside `cwd` go to every job; `fallbacks` go to the job's task, and the runtime carries it on with the next one at a usage limit or a model at capacity (editor bar: More folders, Fallbacks; CLI, MCP, wisp.yml) |

## Also found while fixing (not from the owner)

| Point | Status |
|---|---|
| Initial JS over budget | done (1ab36eb9: 117.1 KB; again 120.3 → 116.5 KB in 7f2416b3: logos as files, ship split) |
| PR pane footer says "Checked time.now" (untranslated key) | done (1ab36eb9) (PrPane reads the kit words under `kit.`) |
| Machines: the Mac's installed v1 app shows as a second machine | needs a machine id at registration; goes away once v2 replaces v1 |
| Home's "Sign in to GitHub" tip shows even when gh is signed in | done (dd1215c0) |
| WebKit "ResizeObserver loop" message | done (dd1215c0, 0f43f949: VirtualList, Toolbar, Diagnostics) |
| Server budget: write amplification 44.5× > 44× | done (7f2416b3: 39.8×, ADR-0100) |
| A submenu's items that arrive while it's open (a plugin's later part landing) did nothing when clicked: Task options › Add to crew… in the first second; the test passed after a 4 s wait and timed out on Windows CI | done: the kit's menu keys rows by value, so an open flyout keeps its machine (packages/ui/test/menu.test.tsx an_item_added_to_an_open_submenu_can_be_chosen_*) |
| CI on c0d655ad: Rust targets red (serve_history MCP list, serve_worktree_safety git identity and CRLF, delete_race's fake missed the /btw hang cue, handoff /btw prompt, serve_cli_project path) and a real Windows bug: Bring in skipped stray worktrees (git's C:/ vs wisp's C:\ compared as strings) | done (fixer): tests updated for deliberate changes; Bring in compares folders (plugins/worktrees/core/src/offer.rs) |

## Then

Push, CI green on every OS, merge PR #756, release through release.yml, install the release on this Mac and check it runs.

## Phone app, 2026-11-21

| # | Point | Status |
|---|---|---|
| 1 | New task's dropdowns and menus aren't consistent; Delegate's is the best, use it for all | done: in the phone apps Mode, Runs on, More (⋯), Start later and the harness picker open as Delegate's bottom sheet (handle, title, ✕) on Android and iOS (packages/ui/src/controls/Menu.tsx `SheetMenus`, HarnessPicker in a Sheet; packages/ui/test/composer-sheets.test.tsx). The project chip still opens the ⌘P project switcher (shared with the Tasks bar) |

## Any harness from the Agents page, 2026-12-02

| # | Point | Status |
|---|---|---|
| 1 | A user can set up a harness wisp doesn't support, easily, from the Agents page | done (ADR-0158, `wisp.acp` behind `acp.enabled`): any ACP agent from the registry or a command line becomes a harness; Settings → Agents → Add an agent is mock B (picked 2026-12-02): the switch, the registry inline with search, a command line, and each agent's Test, command, env and Remove in its detail |
| 2 | ACP easier: users never leave wisp to sign in; an agent that won't start is easy to fix (2026-12-04) | done (ADR-0164): the agent's own `authMethods` as *Sign in* / *Add key* rows (browser sign-in through `authenticate`, its login on a pty with link and code, keys to secrets.json), also in the harness picker and Home; a sign-in that took reruns the waiting turn; a failed Test carries one fix button (install Node.js/uv/the agent, try `--acp`, add the key it named, retry) |

## New recipe dialog and /recipes, 2026-12-04

| # | Point | Status |
|---|---|---|
| 1 | Rework the New recipe dialog; give options to pick from | done: mocks A/B/C in `design/mockups/recipe-new.html` (+ PNGs); the owner picked **B** (like New task's box). Built with the kit's new `PromptCard` (`packages/ui/src/composer/PromptCard.tsx`), the `chip` Select and the `title` Input; `RecipeEditor.tsx`; the harness, model and effort are picked in the dialog |
| 2 | Match triggers to it | done: the trigger form's project, recipe/prompt, mode and harness are one `PromptCard` (`AutomationsPage.tsx` TriggerForm) |
| 3 | The dialog shows `/name`, so `/name` must run the recipe from the composer | done: `plugins/automations/ui/src/slash.ts`, a `/` prompt source in New task's box: lists recipes, `/Release 2.4.0 main` runs it (`automations.task.run` `words`, like `wisp run`), a missing field opens the Run dialog filled; tests `slash.test.ts` |

## Phone agent pickers and settings, 2026-12-04

| # | Point | Status |
|---|---|---|
| 1 | Refine and redo the agent pickers and settings in the phone app; easier to navigate and pick | done: mocks in `docs/ux/2026-12-04-phone-agents.md`, the owner picked **A** + S1–S3. The picker is one sheet that steps in (`packages/ui/src/app/HarnessSheet.tsx`; the sheet head's Back, `Dialog` `back`); Task setup closes as it opens (HomeView). Settings → Agents is a list, then each agent's page as a navigation (`SettingsMasterDetail` `phone`, the frame's `upTitle`); choice settings are value rows opening a radio sheet (`PickRow`). Tests `packages/ui/test/harness-sheet.test.tsx` |

## Phone app from inside wisp, 2026-12-05

| # | Point | Status |
|---|---|---|
| 1 | A tip, Home and Settings way to get the phone apps without the site; mocks of the dialog first | done: mocks A/B/C in `design/mockups/phone-waitlist.html` (+ PNGs), the owner said pick the easiest: **C** (rows, one tap when wisp knows the address). `plugins/grid-client/ui/src/panes/PhoneApp.tsx`, Settings → General's row (`PhoneRow.tsx`), Home card off by default |
| 2 | Android says "Request early access", iPhone "Join the waitlist", on the site and in the dialogs | done: `scripts/site.mjs` (button follows the phone), the dialog, the guide and privacy |
| 3 | Automate Android: user adds email, we add them, we send the link | done in code (ADR-0169): the grid adds the address to the Play testers Google Group and emails the opt-in link once; accounts (Google group, service account, Resend) being set up |

## Live guest links, 2026-12-06

| # | Point | Status |
|---|---|---|
| 1 | Share one task live with a guest through a link (t3code's idea, not its code): no account, live, their messages wait as Requests with Send/Dismiss, one browser, 24 h, Stop sharing / archive / a new link end it; through the grid; off by default | done: ADR-0181, mock **B** picked (`design/mockups/guest-links.html`); grid door + grid-client + wisp.share + the stuff UI; seen in the real app on a local grid with a real Claude turn (desktop light/dark, phone widths, iOS and Android looks, guest page) |
| 2 | Found on the way: a guest's Send was refused (wisp.share couldn't write its `wisp.share.guest` slot); raw wisp blocks on the guest page; Send/Dismiss only on hover; a phone's task bar ran its head actions under the title | done: the runtime's sub-slot rule, `without_blocks`, always-shown dock buttons, TopAppBar `data-pins` |

## wisp for Chrome, 2026-12-07

| # | Point | Status |
|---|---|---|
| 1 | A Chrome extension like Wisp Design: point at something on a page, select it, start a wisp task from there | done (ADR-0191): mocks A/B/C in `design/mockups/chrome-extension.html` (+ PNGs); `apps/chrome` + plugin wisp.browser, off by default (Settings → Chrome) |
| 2 | Pick A (Point & ask), the composer looks the same as wisp's | done: the composer is the kit's `Launcher`, `HarnessPicker` and project palette with wisp's CSS and tokens, in a clear frame beside the pick |

## Sandboxes on your own accounts (BYOC), 2026-12-07

| # | Point | Status |
|---|---|---|
| 1 | Implement ADR-0192 (revised): sandboxes on pluggable providers on the user's own accounts (Docker, then AWS, GCP, Azure, Fly, Modal), off by default | wave 1 in PR: the switch `sandbox.byoc`, `sandbox.provider@1`, destinations and their commands, make/drop routed through a provider, the zero-secret claim, `sandbox-http`, `wisp.sandbox-docker`, capability denies, e2e `serve_sandbox_byoc.rs`. Waves 2–4 (seed/TLS/images, one PR per cloud, Settings/CLI/TUI/`wisp.yml`) to do |
| 2 | Docker in wave 1; on Mac/Windows labelled "clean environment, not isolation"; keep the host's guard as it is; a best-effort firewall in the box's entrypoint; strict local auth later in its own PR | done in wave 1 (the label is the destination's status note; boxes start with `WISP_SANDBOX_BLOCK_HOST=1`, its entrypoint is wave 2); strict local auth: to do, own PR |
| 3 | Start wave 2: chunked seed, wisp-cloudsign, self-signed TLS + pinning, the published images and their firewall entrypoint | in PR (stacked on wave 1): all five, plus `PR_SET_DUMPABLE` and a sandbox wisp that refuses to start without its claim (found while writing the image). Publishing: ghcr.io works with the repo's token; docker.io and public.ecr.aws wait for `DOCKERHUB_USERNAME`/`DOCKERHUB_TOKEN` and `AWS_ECR_PUBLIC_ROLE_ARN` |
| 4 | Wave 3: start with the AWS Fargate provider (the first one that uses self-signed TLS) | in PR (stacked on wave 2): wisp.sandbox-aws, keys pasted or from `~/.aws` (SSO too), one-time setup in the account, sandboxes reached by their logged pin; tested on a fake AWS. A real run waits for AWS keys; the CloudFormation one-click link is deferred (needs a hosted template) |
| 5 | Continue (wave 3); test end to end later | Google Cloud (Cloud Run) in PR, stacked on AWS: key or gcloud sign-in, one-time setup, sandboxes as a role-less account; tested on a fake Google. Real runs on AWS and Google later, with the owner |
| 6 | Do all providers | Azure (Container Instances) in PR, stacked on Google Cloud: service principal (the CLI's subscription found), one-time setup, a group per sandbox with no identity, reached by its logged pin; tested on a fake Azure. Cloudflare and Vercel next, each its own PR. Vercel in PR (stacked on Azure): an access token, one-time setup, each sandbox a Vercel microVM running this wisp's version, ended at its deadline; tested on a fake Vercel. Cloudflare in PR (stacked on Vercel): an API token, one-time setup uploads a router Worker, each sandbox one of its containers, ended at its deadline; tested on a fake Cloudflare. All five cloud providers are in PR |
| 7 | Look at Docker Sandboxes; add it as its own local provider beside plain Docker, after Vercel and Cloudflare, with sbx installed to check its real output | in PR (stacked on Cloudflare): wisp.sandbox-sbx, a microVM per sandbox from Docker's `claude` kit (or another), none of this computer's files, skills or MCP servers in it, this wisp's release fetched in it, kept running by a detached `sbx exec` session; tested on a fake sbx and once on real sbx here. Needs `sbx login` and `sbx policy init balanced` (done on this Mac). Plain Docker stays for computers sbx doesn't run on |
| 8 | Start wave 4: destinations in Settings, CLI, TUI and wisp.yml | CLI, TUI `/sandbox @dest`, `wisp.yml` kind and the shared `@dest` parse in PR (stacked on Docker Sandboxes). Settings and New task built as mock A (your pick, "Do A"): Destinations rows, Add destination dialog, Run on's pick and the Sandbox · <dest> pill; TUI Ctrl-K `/sandbox` |

## Free up space progress, 2026-12-09

| # | Point | Status |
|---|---|---|
| 1 | After Remove, Free up space should show it's working and how many folders are left; three options to pick from | in PR: option C (the row expands into its folder list, ticked off as they go, *n to go · size left*, then *Freed …*), ADR-0200 |

## Sandbox start speed, 2026-12-10

| # | Point | Status |
|---|---|---|
| 1 | A sandboxed task took 81 s to start (wake 28 s, copy 52 s): find ways to make it faster | done (analysis: the grid's boxes ran alpha.31, so the thin seed never ran; ADR-0202 context) |
| 2 | Warm sandboxes: make one as soon as Sandbox is picked and typing starts | in progress (ADR-0202, `sandbox.makeAhead`) |
| 3 | Deploy the grid so boxes run the thin seed (ADR-0197) and the refresh (ADR-0202) | todo (needs the owner's OK) |
| 4 | Seed tweaks: `tree_of` from the real index, parallel checkout, a git object cache per user on the grid host | todo |
| 5 | A launch titled like an old sandbox fails ("Sandbox say hi is the name of another machine") | todo |
## Sandbox tasks kept on Done, 2026-12-10

| # | Point | Status |
|---|---|---|
| 1 | Marking a sandbox task done deletes it with its sandbox: save it in the db, and on reopen recreate the sandbox and the session | in PR: ADR-0203, `sandbox.keepTasks` (off by default). The task, its transcript and the harness's conversation log are saved here before the drop, plus the unpushed work (thin bundle and patch). A reply reopens it in a new sandbox. The conversation resumes exactly (Claude, Codex); other harnesses get the hand-off note (owner's pick) |

## Follow-ups join the running turn, 2026-12-13

| # | Point | Status |
|---|---|---|
| 1 | "A follow-up interrupts the session: can we just continue in the harness, if it is supported?" Build it on by default for Claude, interrupt elsewhere | in PR: ADR-0217, `runtime.followUpJoins` (on). Claude Code reads the follow-up into the turn under way (probed on 2.1.345); other harnesses interrupt as before |
| 2 | "Add for other harness … do all of it in one PR, and check every one of them" | in PR #1526: Codex (over `codex app-server`, `turn/steer`), Antigravity (a second `user` event) and ACP agents (a second `session/prompt`) join; checked end to end with the real CLIs: Claude, Antigravity, Grok and OpenCode over ACP join; Grok `-p` and OpenCode `run` interrupt as before (no input after the prompt); Cursor has no `--input-format`; Codex's join waits on a Codex sign-in to check end to end; Copilot isn't installed here |

## Chat feed rewrite, 2026-12-18

| # | Point | Status |
|---|---|---|
| 1 | "A full rework of chat feed in wisp, radical and full rewrite… it's so not optimised; research how other apps do it (Orca, opencode and similar)" | research done: `docs/research/chat-feed-competitors.md` (8 apps), proposal with measurements `docs/research/chat-feed-rewrite.md`, mocks `design/mockups/chat-feed.html` (A Quiet, B Rail, C Phases) |
| 2 | "Full rewrite of everything: how to handle subagents and show them, how to call the harnesses, how to show responses and continuation" | ADR-0221; phase 1 (item model + reducer) done; phase 2 (streaming) done for Claude Code, Codex, ACP, Grok, Antigravity (opencode, Cursor, Copilot, Gemini not yet); phases 3–6 done; all uncommitted |
| 3 | Picks: A as the default, B as the Detailed setting; token streaming for every harness; thinking as a one-line "Thinking 12s" you can open; subagents one level inline; start with the ADR and the item model | ADR-0221 records them; phase 1 in PR |
| 4 | "Keep it uncommitted for now and start phase 2: token streaming for every harness and the Live message" | done, uncommitted: `HarnessEvent::Delta`, masked whole-word live frames on the task's `live` notice (no new wire message), `runtime.newFeed` (off) — ADR-0221 §2 amended |
| 5 | "Start phase 3: the items → rows projection (Quiet default, Detailed), Rust + shared goldens" | done, uncommitted: `wisp_runtime_core::project`, `Row`/`Prefs`/`Density` (+ TS bindings), 12 tests incl. a 400-turn property, 7 golden cases in `tests/goldens/feed/rows.*.json`; ADR-0221 §3 records the rules |
| 6 | "Start phase 4: the client feed store, the TS port of the reducer and projection checked on the same goldens, and the kit Feed component behind runtime.newFeed" | done, uncommitted: `@wisp/client` feed (reducer + projection + live splice, 13 tests on the Rust goldens), kit `ChatFeed`, shell `FeedView`/`turn-feed`, Settings → Chat → New feed + Feed density (`settings.chatFeed`); seen with real Claude turns at desktop, tablet and phone widths, light and dark, Quiet and Detailed, running and finished; ADR-0221 §5 as built |
| 7 | "Start phase 5: subagents inline and continuation" | done, uncommitted: wisp's hand-off joins its `delegate` call (one delegation, one row; Rust + TS + 4 golden cases + property), a delegate's feed opens inline in the hand-off card (`SubtaskFeed`, watched only while open, arrow opens its task), harness subagents say what they do now · count · time, a joined follow-up is your reply bubble, Detailed draws a lone call as its row; seen with real Claude + wisp delegates (running and done, Quiet and Detailed, desktop and phone, dark and light); Claude's own Agent tool is off in wisp tasks, so that path is covered by tests only; ADR-0221 §4 as built |
| 8 | "Start phase 6: TUI, phone app, attach, MCP, QA, switch on, old path out" | done, uncommitted: the reducer and projection moved to `wisp-runtime-api` (`feed_reduce`, `feed_project`) with shared words (`feed_words`) so `wisp tui` (`tui/feed_draw.rs`), `wisp attach` (`attach_feed.rs`) and `wisp_session` ("What it did:", masked) draw the same rows; the phone app is the shell's page, so it has the feed; the switch is gone (streaming always on), the old transcript (`TurnTranscript`, `transcript-group`, Tool calls modes) is out; seen with a real Claude task and a follow-up (Quiet, Detailed, subagent inline, desktop and 390 px, dark and light) |
| 9 | Tool calls in chat vs the new Feed setting: "Map it: Show all→Detailed, the rest→Quiet; drop the old setting" | done: `settings.chatToolCalls` is no longer declared; on start a saved *Show all* becomes `settings.chatFeed = detailed` once, the rest read as Quiet (`plugins/settings/host`, test `a_saved_show_all_reads_as_detailed_once_the_rest_as_quiet`) |
| 10 | "QA and very thorough UI check with separate agents" | done: 4 agents (desktop, phone, agents + text frontends, perf), 17 bugs triaged in `/tmp/wisp-feed-qa/TRIAGE.md` |
| 11 | "Fix all 17 bugs in this PR. A: keep prose written before the tools visible when it's long; B: Detailed draws every call as its own row; C: mask only the .env part of a combined output; D: attach follows Quiet/Detailed; E: keep v1's row heights. Then re-run the QA agents on the fixes." | fixed, uncommitted (ADR-0221 §3 as-built note, CHANGELOG); QA round 2 running |
| 12 | "Fix the one not in the PR also" (the held card's *Trust and start*) | not reproduced in 4 real scenarios (project trust, harness changed, both stacked, built page); a fix would go in its own PR |

## Edit from here, 2026-12-26

| # | Point | Status |
|---|---|---|
| 1 | "Let a wisp user rewind a chat in place": on a message of yours, the conversation back to just before it, its text and attachments in the box, the same task, the files too if you choose; never one the agent doesn't know about | in PR: ADR-0253, `runtime.rewind` (off by default). Native on Claude Code and Codex, told what stayed elsewhere; what left is kept and can come back until the next message |
