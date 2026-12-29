# Changelog

All notable changes to `wisp-agents` are documented here.
The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [1.0.0-alpha.54] - 2026-12-29

### Added

- **⇧⌘C opens Calls**, while you type too, and **⇧C** while you don't. The sidebar shows it beside Calls, and ⇧C is yours to change in
  Settings.

### Changed

- **A question from an agent is on a card.** One that waits for you says *Needs your answer* over the question and its answers.
  Once you answer, the card keeps the question and the answer you picked. It's the same for a question the agent stops to ask and
  one its answer ends with, in the app on computers and phones, in the browser and in the terminal app.
- **An agent checks back as often as it needs.** A task waiting on something (a deploy, CI) no longer stops after 10 scheduled
  follow-ups in a row until you write to it. The carry-on after a usage limit has no such limit either.
- **Tasks message each other freely.** A task no longer stops after 3 turns on other tasks' messages or 10 messages an hour until
  you write to it. Subagents can send and get messages too, and a message to an archived task brings it back. It's on by default;
  Settings → *Tasks may message each other* turns it off.
- **A new side discussion has the box any task has.** Pick its agent, model, thinking and mode, the computer it runs on, attach
  files (or paste and drop them) and dictate; it was only a line to type in. Until you pick, it runs as its task does. On another
  computer it starts from what's pushed and is told how the task stands, the task itself goes on, and the discussion stays in the
  task's Side tab. A mode you pick for a side discussion is now the one it runs in: it always ran in its task's. The box of one
  that's already there takes files and dictation too. In the app on computers and phones, and in the browser.
- **Full auto shows you what Claude Code still asks about.** Claude Code has safety checks of its own that ask for your yes even in
  Full auto. wisp refused those without a word; now they're the same card as in Edits: *Allow*, *Always allow in this task* or
  *Deny*. Unanswered for 30 minutes, the call is denied and the task carries on. Agents no longer send you to an Allow & retry button
  that isn't there. The card, in Edits too, shows the agent's own command and not the script wisp puts around it.
- **A file in an answer looks like something to press, and opens beside the conversation.** The files an answer names, the ones
  it changed and its diffs are rows with an icon, the file's name and an arrow. Pressing one opens it in a tab of the side panel;
  it used to go to Review. When the task changed the file, *File* and *Diff* at the top of the tab switch between the two. A diff
  or a deleted file opens on its changes, and you can comment on their lines there. In the app on computers and phones, and in the
  browser.
- **A document in an answer is a preview, not all of it.** A plan or a report an agent gives you shows its first lines in the
  conversation, with its name and file. Press it to read the whole in a tab beside the conversation, where you can select words and
  comment on them; *Read*, *File* and *Diff* switch how it's shown. *Made* in Activity opens it there too. One saved outside the
  task's folder opens over the page. In the app on computers and phones, and in the browser; the terminal app and the CLI already
  show it as one line.
- **A goal is a line in the box, not a form.** Press *Goal*, in a new task or a follow-up, and write what has to hold after
  *Until*: it goes with your message when you send. It stays until you send it or press its ×; the form it replaces closed when you
  pressed or typed elsewhere, and in a follow-up it started work without your message. Who checks it is at the end of the
  line, one row for each agent with its model beside it. Changing a goal opens it in the same line.
- A goal with one judge says each round's verdict once, not again under the judge.

### Fixed

- **Settings on a phone and on wisp Cloud say what's true there.** *Notifications* on a phone reads *Tell me on this phone*, no
  longer *on this computer*, and in the browser *Tell me in the wisp app*. *Calls* was an empty page on a cloud computer; it now
  says that calls need a computer of yours.
- **Claude Code checks the command the agent wrote.** wisp put each Bash command in a script of its own to keep long output in a file,
  and Claude Code judged the script: an `rm -rf ./*` it asks about ran without a question, and your own allow and deny rules didn't
  see the command. wisp now steps in only after Claude Code lets the command run. On Windows, Claude Code cuts long output itself.
- **What you press answers at once.** A suggested follow-up, an option or a next step is your message in the conversation the moment
  you press it; it used to wait a second or two for the wisp, with nothing on screen. So is what you send from the box to a task at
  rest. If it's refused, the suggestion is back and the reason is said.
- **No press is silent, or runs twice.** Stop says *Stopping*, a goal's buttons and the ones on a proposed change dim, the queue is
  as you left it before the wisp says so, an answer given on Home is marked as sent, switches move as you press them, and anything
  else that takes longer than a blink says *One moment*. In the app on computers and phones, and in the browser. The terminal app
  says it when you answer a question, send a queued message now, fork, or run a `/` command.
- A refused *Import as a task* or reply to a crew member keeps what you had, and a refused *Don't* on a secret says so.
- **Attach files opens the file window again** in the app on Mac, Windows and Linux. The + menu said *Files couldn't be opened*, and
  choosing a project's folder or saving a file didn't work either. Dropping files on the window always did.
- **Flowcharts and Mermaid diagrams are drawn again.** A `mermaid` block in an answer or a document showed its code, and an
  agent's flow was a list of lines. Both are diagrams now, in your theme's colours, and pressing one opens it over the window, where
  you can zoom. In the app on computers and phones, and in the browser.
- **A task sent back by its goal is told the goal.** A goal set on its own between turns was checked, and the agent only heard
  that it wasn't met. A judge's reason is no longer cut at its first quote or backtick.
- A goal set on its own on a task you stopped sets it going again; the app said it worked and nothing ran.
- A goal goes along with `/wisp …`, `/draft …` and a follow-up moved to another computer, where it was dropped.
- A judge on a model with a `/` in its name (`opencode/zai/glm`) runs on that model.
- **The picture on a choice opens whole.** When an agent asks you to pick between pictures, pressing one shows it over the window,
  where you can zoom, go on to the next and press *Pick this one*; it used to send that choice as your answer. Pressing a choice's
  words picks it. A long name stays in its own column, and what's said under it is no longer cut off in the conversation. In the app
  on computers and phones, and in the browser.

## [1.0.0-alpha.53] - 2026-12-28

### Added

- **After wisp restarts, a card names the tasks it cut off.** *Carry on with all* sets every one going again; *Not now* puts the card
  away, and they stay on Home. It asks once for each restart, and never about tasks you stopped yourself. In the app on computers and
  phones, and in the browser.
- **Three more themes.** *Glass* is see-through on a Mac: your desktop shows blurred through the window, more in the sidebar than in
  the page. On other computers, phones, in the browser and the terminal it's the same greys, solid. *Horizon* is one quiet gradient
  across the window, night blue to plum in dark and pale blue to peach in light. *Fern* is greens. Pick them in Settings → Look
  (ADR-0298). The windows over your other apps wear them too: ⌥W's box, the menu bar's, a call's and their short notes.
- **Call an agent from any app.** With *Start a task from any app* on, ⌥C on a Mac starts a call over the app you're in, and ⌥W's box
  and wisp's menu bar window have a Call button. From the box, the picture of your window goes on the call. During a call ⌥C hides its
  window and brings it back, as before.
- **A service in the cloud can be what hears you, with your own key.** Settings → Calls → *What hears you* → Cloud, then AssemblyAI
  or ElevenLabs and your key, for when the models on your computer don't get your accent. Your voice goes to the service you
  pick, and it bills you. When it doesn't answer, this computer hears you and wisp says why. Off until you pick it (ADR-0296).
  Some accounts may open only a few connections a minute, and each dictation is one.
- **A team's hub works on GitLab repos**, on gitlab.com and your own server. Give it an access token
  (`wisp team secret <team> GITLAB_TOKEN`) and it clones, fetches and pushes with it, as its agents and sandboxes do; a clone
  that fails says which token is missing. Webhook triggers take GitLab's `X-Gitlab-Token` (`header: X-Gitlab-Token`). The
  secret for a server with a `-` in its name now has `__` there (`GITLAB_TOKEN_MY__GIT_ACME_COM`); the old name still works (ADR-0290).
- **Pick the speech model that hears you.** Settings → Calls → *What hears you*: Accurate (Parakeet v3) makes half the mistakes of
  Fast on English spoken with an accent, when you dictate and on calls. It's slower and downloads 490 MB the first time you talk.
  Fast stays the default (ADR-0292).
- **The Pad listens: voice notes, and notes of a call.** Press **Listen** and speak, or have it hear a call in Google Meet, Zoom,
  Teams, Slack or any other app, with no guest joining. An agent reads what was said, and it becomes a line with what it was
  about and what there is to do. Open it to read who said what; right-click it to run what's to do, make a plan, ask about it,
  write the message to send afterwards, or copy it. wisp offers to listen when you're on a call, and never starts by itself. The
  sound isn't kept. Calls are heard on macOS, Windows and Linux; phones and browsers take voice notes. Off by default: Settings →
  Tasks → *Listen on the Pad* (ADR-0299).
- **Put the call you're on on hold.** Hold is beside Mute: the microphone is free, its helpers go on, and Resume takes it up again. All
  your calls can be on hold at once, with none hung up (ADR-0294).
- **Calls is in the sidebar.** It goes to the call you're on. With none it says whom you can call: anyone in your crew, or an agent in one
  of your projects. **+** after the call tabs opens the same, while your call goes on. Search is now the icon beside the one that hides
  the sidebar, and stays there once it's hidden; on a phone it's beside New task. ⌘K is the same (ADR-0295).
- **⇧⌘P opens the Pad**, while you type too.

### Fixed

- **A question keeps its answers until you reply.** When a check-in, a goal or checks that ended woke the agent after it asked you
  something, the question stayed and its answers went. They stay now, and 1 to 9 still picks one, in the app and in `wisp tui`.
- **A task whose question is still open stays in Needs you**, also when a check-in or checks that ended woke its agent since and
  another check-in is ahead. It went to Scheduled.
- **Each task keeps its side panel.** Open or closed, the tab it was on and the side discussion you were in come back with the task,
  after a restart too. Going to another task no longer closes the panel when it showed a side discussion: it opens on Review.
- **A task's buttons stay at the right when Activity is open.** With *Tasks side by side* on, Activity stood beside the whole page and
  pushed them to its left. It's part of its task now, under the task's title and buttons, also with several on screen.
- **The box over your other apps answers you.** Esc closes it and keeps your words. Once you send a task, a line at the bottom of the
  screen says it's starting, that it started, or why it didn't. In the menu bar wisp is its mark instead of its name, and its window
  lists your newest finished tasks under what's working, each with its agent and how long ago. Esc closes that one too.
- **A call hears you from the moment you press it.** What you said before the agent's hello was lost, or lost its beginning: the app
  threw your voice away until the voice had loaded. It's kept now (the last 10 seconds) and heard as soon as the call is picked up.
  A short sentence is no longer taken for a cough when the computer is busy, either.
- **`wisp` works in a task's own shell.** Every command there answered *HTTP 403*. An agent can now run what it's allowed to, and a
  command it may not run, like changing your settings, says why.
- **A new task no longer reads as finished while its worktree is made.** For those few seconds it sat in *Needs you* on every
  screen and phones got a "finished" notification just as it started. It's in *Working* from the start now.
- **A new task's agent starts sooner.** Its worktree is made while you type, so Send doesn't wait for it. One you don't send is
  removed 3 minutes after your last key, or as soon as you type for another project. Settings → Worktrees → *Make it while you
  type* turns it off (ADR-0293).
- **A task's folder is safe with *Make it while you type* on.** Clearing unused worktrees could remove one a task had taken.
- **A new task opens the moment you press Enter.** With a worktree of its own it took 2 to 5 seconds, the time to make it. Its page is
  there at once now, with your prompt in it and *Preparing* until the agent starts. On desktop, phones and web.
- **Start a task from any app no longer closes the app.** On a Mac, switching it on crashed wisp while its place in the menu bar
  was made.
- **A shared task opens in the app.** *Open in wisp* on a share's page only opened a browser, on an empty New task. It now has
  *Open in the app*, on Mac, Windows, Linux (the .deb) and phones, and the shared task is there in New task, in the browser too.
  The app has to be this version or later.
- **A shared task can be imported.** Its card in New task has *Import as a task* for every share, with the answers if they were
  shared. It was there only for a kind of share the app never makes. `wisp open <link> --import` takes them all too.
- **A team you change while a queued follow-up starts stays changed.** The follow-up's start put the task's old team back.
- **Backspace deletes an empty first line of the Pad.** It did nothing there, so the only line couldn't be deleted with it.
- **The home page of trywisp.dev shows a call.** Talk to an agent about a bug, look at a page before and after, choose between three
  designs, or switch to another call: four real pictures of the app, on a computer and on a phone.
- **A phone keeps up with the computers on your account.** Its list was made as you signed in and never again: a computer you added
  later wasn't there, and one that signed in to the grid again had a new address the phone never learned, so it couldn't be reached.
  Now the list follows your account each time you open the app, come back to it, open *Computers* or press *Retry*: new computers
  come, moved ones are found, removed ones leave. On Android and iPhone.

## [1.0.0-alpha.52] - 2026-12-27

### Added

- **Tasks side by side.** Drag a task from the list onto the page and have several on screen, each as wide and as tall as you make
  it. The others make room while you hold it. Move one by its title, let it go over the list or press its ✕ to put it away,
  double-press a title to give it the window, and Esc to have the others back. Each one streams; press one to be in it, or use ⌥⌘
  and the arrows. The app opens with them where you left them. Off by default: Settings → Tasks → *Tasks side by side* (ADR-0285).
- **Review, Preview and Shell among the tasks.** With *Tasks side by side* on, drag one of these tabs out of the side panel, or
  right-click it and *Put it among the tasks*: it stands beside the conversations and stays with the task it came from, which its
  title names. Two reviews can be read next to each other, and a shell stays in sight while you work in another task.
- **Keys for tasks side by side.** ⌥⌘1–9 goes to one of them by its place, ⌥⌘ and an arrow to the one on that side, ⌥⌘↵ gives it the
  window and back, ⌥⌘X puts it away. Hold ⌥⌘ and each says its number. ⌘1–9 is still the sidebar's. They work from a shell too.
- **Files are tabs in the side panel, and a tab can split it.** Each file opens in a tab of its own, from a path in an answer, the new
  *Files* tab, or the +, which now finds any file by its name or its words. Drag a tab to the panel's bottom, top or side to see two
  things at once: a file over its shell, two files, two shells. Drag it back, or along the tabs to put them in your order. A right
  click on a tab does the same. Each task keeps its files and its layout, and an open file is read again when the agent changes it.
  Notes and Resources moved into the +. Phones have the file tabs, one page at a time (ADR-0284).
- **Plugins can have actions and keys, and act when a task changes.** A plugin's action is a line in Search (⌘K), in a task's menu
  if it's about a task, and on a key of its own, which Settings → Keys lets you change like any other. It can ask you something in
  a form, put words in the prompt box, copy, open a task or a page, and move the app about. A plugin can also be told when a task
  starts, asks, finishes or fails. It still runs fenced in, with only what you allowed, and never sends a prompt. Ask *Change wisp*
  for "a key that writes my standup". On desktop, web and iPhone (ADR-0283).
- **Plugins can set house rules for prompts.** A plugin can tell every agent something, write a long prompt for a short one (`ship it`),
  add words to prompts that mention a thing, or refuse one, saying why. No code: its card shows all of it. In the app, the TUI,
  `wisp run` and on phones (ADR-0288).
- **An `init.js` of your own, like Vim's.** `wisp plugin init` (or *Load your init.js* in Search) makes `~/.wisp/init.js` and runs it in
  the app: a few lines add a key, a line in Search, a `/command`, words on your tasks, or your own drawing of a code block. Change
  it, load it again. It reads your tasks and nothing more until a line in it says what else it may do (ADR-0287).
- **Plugins can have `/commands` and remember things.** A plugin's command is listed as you type `/` and gets the words after it. What
  a plugin keeps stays on your wisp, for every device, and goes when you remove it (ADR-0287).
- **Plugins can show things beside your tasks and draw in answers.** A tab next to Review and Preview, a few words on a task's row
  in the list, a line under its answer and one under the prompt box, and their own drawing of a code block (a query plan as rows,
  a CSV as a table) or of what a step ran. Ask *Change wisp* for "show my open pull requests under the prompt box". On desktop,
  web and iPhone (ADR-0286).
- **trywisp.dev shows the terminal app.** The window on the home page has *TUI* after App, Code and CLI: the same tasks in `wisp tui`.
- **trywisp.dev on a phone opens Wisp Agents in the browser.** *Open in the browser* is a button at the top, under *Get the iPhone app* or
  *Get the Android app*.
- **trywisp.dev shows where agents run.** The home page ends with your computers, the cloud, and a sandbox for each agent: in Wisp
  Agents Cloud, or on your own AWS, Google Cloud, Azure, Cloudflare, Vercel or Docker, with the guide for AWS.
- **trywisp.dev shows team hubs.** The home page has what a team's hub does: what starts each job, which agent or workflow does
  it, and what comes back.
- **Dictation shows which words may still change, and you can cancel it.** Words the ear hasn't settled on are grey and turn black
  once they stay. While you talk the prompt box's bar is *Cancel*, the wave and *Done*. *Cancel*, or Esc, takes out what you said and
  leaves what you had typed, with *Undo* (⌘Z) to bring it back; until now Esc kept the words. The same in ⌥W's box, on desktop, web
  and phones (ADR-0282).
- **The Pad: a place to write things down, whose lines run as tasks.** One list per project, written like notes: Enter for the
  next line, ⇧↵ to stay in the same one, Tab for a subtask, markdown as you type. Press *Run* (⌘↵) and the line is a task; it
  says how the task stands, opens it, and is done when its pull request merges. *Board* shows the same lines as To do, Working,
  Needs you and Done: drag a card to Working to start it. Select words to ask an agent about them, run them, break them into
  tasks or have them said clearer. Paste a list and it shows where each line would go (a new task, a follow-up to one you have, already
  merged) before anything starts. Agents can suggest lines, for you to keep or drop. ⌥W's box has *Keep on Pad* (⌥↵), and
  `wisp pad` works in a terminal. Off by default: Settings → Tasks → *Pad* (ADR-0278).
- **Pick who does quick jobs on a call.** Settings, Calls, *Quick jobs on a call*: a subagent, as until now, so the agent you talk with
  stays free, or the same agent, which does it and then answers. It works in the task's folder and mode, asks you on the call's screen
  where the task would ask, and still gives long jobs to a subagent. The model you talk with is now a list to pick from, under *Model
  on a call*: it was called *Who talks* and opened a text field (ADR-0277).
- **A call shows you more.** Ask to see something and the agent can put it on the call's screen: **a live page** you can scroll and
  press, **before and after** (drag across two pictures of a page), **a walk through code** whose lines light up as they're
  explained, and **a choice with pictures** you make by saying it or pressing it. All four work in ordinary answers too, on
  desktop, web and phone, and as text in the TUI and CLI (ADR-0272).
- **Go from one call to another without hanging up.** Press Call on another task while you talk: the call you were on goes on
  hold, and its helpers go on. Your calls are tabs at the top of the call's page, with *Needs you* on one that waits for your
  answer; press one to go back to it, and its agent goes on from where it was and tells you what came meanwhile. The small window
  and the phone's bar say how many are on hold, and a press switches. Hang up ends only the call you're on (ADR-0276).
- **Pick the voice you talk with on a call.** Settings has a page for Calls, and *Voice on a call* there has the twelve voices: you hear
  each as you pick it. On a call it's in the top bar, and the agent speaks with the new one from its next sentence. A crew member with no
  voice of their own has this one; their *Edit* plays them too. Until now only a crew member's voice could be changed (ADR-0271).
- **Start a task from any app on your Mac.** ⌥W opens a small New task box over the app you're in, with a picture of its window
  attached; ✕ takes it off. Enter starts the task and you're back where you were. Hold the key instead and say it: letting go starts
  it. + adds the whole screen or a part of it. wisp is then in the menu bar too, with the tasks that need you and their answers.
  Off by default: Settings, General, *Start a task from any app* (ADR-0274).
- **⌥C hides a call's window and brings it back**, from any app on your Mac; the call goes on. Hide it, with ⌥C or ✕, and a line says
  how to bring it back. The key is wisp's only while a call is away from you, so it types its letter the rest of the time (ADR-0275).
- **A call stays with you in your other apps.** Its small window now leaves wisp and sits on your desktop, over your editor or
  browser, with Mute, Hang up and the way back. ✕ hides it and the call goes on; it's then inside wisp, with a button to put it back.
  Drag it anywhere, or pull it taller to read what's said. On macOS, Windows and Linux with X11; on Wayland it stays inside the app.
  Settings, Calls, *Keep a call over your other apps* turns it off (ADR-0268).
- **See who is at work for a call, any time.** A button at the top of the call's page says how many tasks the call has, or how many
  need you. Press it for the list: every helper the agent started and every task of yours it messaged, with what each is doing
  now. Press one to open it; the call goes on. In a wide window the list stands beside the rest of the call, on a phone it opens
  over it (ADR-0273).
- **Drop files and screenshots into a call.** While you talk, drop a file on the call, paste a screenshot, or press *Add files*
  (Photos, the camera or Files on a phone), and say what it's for: "look at this", "I dropped the log, have someone find the
  crash". The agent sees pictures and reads short files itself, and passes a file on with the work it hands to a helper, a task
  or a crew member. What you added stands on the call's screen by name. In a browser, files dropped or pasted on any page now
  reach the prompt box too (ADR-0269).
- **Swipes in the phone app.** Drag right anywhere on a page for your tasks, and left on a task for its changes, shell or notes; drag
  back to close them. Pull a task to the right to settle it, or further to pin it; in Settled and For later the same pull brings it back.
  Menus go down with your finger. All of it follows the finger, and the buttons and menus are where they were.
- **Ship it works with GitLab**, gitlab.com and your own. It opens the merge request, and the task shows its pipeline's jobs,
  approvals, threads and conflicts; *Fix what fails* sends a failing job's log back to the agent, and Merge squashes what you
  reviewed. A merge request's link in a message, `wisp_pr` and `wisp ship` work too. Off by default: switch it on in
  Settings → Pull requests, and sign in with `glab auth login` or an access token saved as `GITLAB_TOKEN` in Secrets. A plugin
  of yours can add another host the same way (ADR-0265).
- **Edit from here: go back to a message you sent, in the same task.** Pick it on one of your messages: the conversation goes
  back to just before it, its words and files return to the prompt box, and you carry on. The agent forgets what came after:
  Claude Code and Codex go on from a copy of their conversation cut there, the others start afresh and are told what stayed.
  In a worktree of its own you can put the files back too: it says first which changes and commits would go. The messages
  aren't lost: bring them back until you send the next one. Off by default: Settings → Tasks → *Edit from here* (ADR-0256).
- **The phone app says when an update is out.** A line on Home, and in Settings, General, says *Update available* and opens Google
  Play or TestFlight. It shows only once the store can install the new build. Hide it on Home and it stays hidden until the
  build after that one.
- **Bring in what you did with other agents.** Before your first task, Home says how many sessions Claude Code, Codex, opencode,
  Cursor, Grok and Antigravity left on the computer. It opens a list by project, the last 30 days ticked, with a search and an
  agent to pick, and one press brings them in. Each is then a task you go on with in the same session. The last 7 days are in your
  list, older ones in Settled. Find it again in Settings, *Past sessions*.
- **AWS sandboxes that start in seconds.** Pick *AWS (Lambda MicroVMs)* when you add a place for sandboxes. AWS prepares the
  sandbox image once, in a few minutes, then each sandbox starts from it. *AWS (ECS Fargate)* stays for sandboxes that
  run longer than 8 hours.
- **A sandbox that gets killed no longer takes its task with it.** On your own Docker or cloud, wisp keeps a copy of the task
  here while it runs: the conversation, commits and changes. If the sandbox runs out of memory or is stopped from outside,
  the task stays in your list with why it ended and its log. Reply to go on in a new sandbox.

### Changed

- **trywisp.dev has a new headline: "The control room for your coding agents."** Agents as code is now one of the three things under it,
  next to running them anywhere and tracking every line they write.
- **Dictation leaves out the ums and knows your files.** "Um, fix the, uh, bug in sync dot rs" is typed "Fix the bug in sync.rs": the ums
  go as you speak, and a file of the project you're in is written by its name. It happens on your own computer, with no agent
  (ADR-0280).
- **A pause no longer breaks your sentence.** Stop for a moment while dictating or on a call and the words after it are heard together
  with those before: fewer wrong words, and fewer full stops in the middle of a sentence (ADR-0279).
- **What a call shows has the room.** Once something is on the screen, the words and the moving line shrink to a strip at the top and
  everything else is for what's shown, on every size of window. Nothing stands beside the words any more (ADR-0272).
- **A call's helpers are in its task, and it waits for them after you hang up.** They weren't shown there: the first job was a
  task apart and the rest were under that one. Now every helper is listed in the call's task, during the call and after. When you
  hang up, the task stays in Working until they're done, its agent gets what they did and writes to you, and you're notified once,
  on the desktop and the phone. One that failed or never started is in that answer. A helper that asks you something now says so
  on the desktop too. Your phone no longer gets "It's done" for each helper, or for each answer on a call (ADR-0270).
- **A call's red button says *Hang up*.** It said *End*. It's the same on the call's page, its line over the prompt box, its small
  window, the phone's bar and its row in the list, and the bars now fit a 320 pt phone and large text.
- **A call you hung up is a task like any other.** One you started from New task, or to a crew member, had no prompt box once it
  was over: you could only read it. Now you write to it as to any task. Its agent can work from then on, with New task's model or
  the crew member's, and it's told what was said on the call. Calls you made before get the box too (ADR-0267).
- **The older web page is gone.** wisp has one UI now, the app: on your desktop, your phone and in a browser. A browser that
  can't draw it (no WebGPU) used to get the older page; it now gets a short one that says what wisp needs and how to go on:
  another browser, the desktop app, or `wisp tui`. A phone app from before the new one has to be updated.
- **Finished tasks leave more memory free.** wisp keeps the agents of your last tasks running so your next message starts at
  once, 200 to 400 MB each. It kept eight, however long you left them. Now how many goes by your computer's memory (one for
  8 GB, two for 16, eight at most), and one you haven't written to for 10 minutes stops: its next message takes about a second
  more, and nothing of the conversation is lost. Change both in Settings, Agents: *How many stay running* and *Stop one after*
  (ADR-0252).
- **The phone apps come out with every wisp release.** Each release now also goes to Google Play's testing tracks and to
  TestFlight. They had stayed at 1.0.0-alpha.39's version since 12 December, apart from builds sent by hand.
- **Own worktree or project folder is picked where you pick the computer.** The menu over the box that says where a new task
  runs has *Works in*, and the box says which one it is. It left the + menu. What you pick is kept for the next tasks. A project
  that has its own rule for worktrees keeps it: there your pick is for that one task.

- **A sandbox gets to your task sooner.** Your computer no longer waits for a new sandbox to list its coding agents before it
  uses it, and the sandbox starts the task first and looks for them after. A task's agent no longer waits for the
  sandbox's browser to start either: it opens the first time something uses it.

### Fixed

- In a browser, code is coloured and words are spell-checked on a task's own page too: their files were looked for beside the page.
- **A new task no longer says it's finished before it began.** When its worktree took more than two seconds to make, the
  notification "It's finished" could come while the task was still being set up.
- **opencode 2 can search the web in a task.** The first time, opencode asks who may search, a question a task had no way to show:
  the turn failed with "Cancelled a request for input this run cannot answer: Web Search". Now a task searches with whichever
  provider opencode picks. A provider you chose in opencode, or search turned off there, stays as it is, and a task that
  asks before it fetches a page asks before it searches too.
- **Repeating yourself no longer loses what you say next.** While dictating or on a call, "I am, I am sure the header is wrong" came
  out as "I am,": a natural repeat was taken for a loop the speech model makes up, and the words after it were dropped. Dictation
  also moves to a newer wisp's speech engine by itself now; until now only a call did that.
- **A pull request isn't said to have no checks right after a push.** An agent waiting on one was told its repo likely runs no CI
  when a commit was pushed during the wait and GitHub hadn't listed its checks yet. Each new commit's checks get their time to show.
- **Three settings that never showed in the app.** *How many stay running* (Agents), the project for tasks from a message, and
  where new sandboxes go stayed hidden even with the switch they depend on turned on.
- **The comparison pages on trywisp.dev say what is true today.** They missed our simulators and voice calls, and said T3
  Code can't start work by itself. Every page was checked again against the other tool's own docs.
- **A task cut off by a crash remembers what it was doing when you follow up.** If wisp was killed during a task's first turn,
  *Follow up to pick it back up* began a new conversation, and the agent asked what the task was. wisp kept the agent's
  conversation only when a turn ended; it keeps it from the moment the agent names it.
- **A new task starts on an agent you can use.** With nothing picked yet it took the first agent, Claude Code, signed in or not. It
  now skips the ones that are signed out, so on a new cloud computer it's opencode, which needs no account. What you pick stays.
- **The phone waits for your cloud computer to wake.** It gave up after 4 seconds and asked you to try again, when a cloud computer
  takes up to a minute the first time. Now it says so and opens by itself.
- **A task's Disk is measured wherever it works.** *Activity* said "Not measured" for good when a task worked in the project's
  own folder, and for hours in a new worktree on a busy computer. Now the open task's folder is measured in the background, and
  *Activity* and *Resources* say how much of it is builds (`target/`, `node_modules/`, `.next/`, `.turbo/`). In a shared folder
  they say it's shared, and offer no *Delete*. Agents and the terminal have it too: `wisp worktrees folder <task>`.
- **Continue with Apple signs you in.** wisp Cloud refused Apple's answer and showed *Nothing here* with a Home button, while the
  iPhone app kept waiting. It also goes back to the app by itself once you allow the phone, about two seconds after, on iPhone
  and Android and with every way of signing in. If a sign-in fails or you cancel it, picking another way still connects the phone.
- **opencode 2 starts in a new sandbox.** A task sent before wisp had looked at the installed agents ran opencode 2 with
  version 1's flags, which it refuses (`Invalid value for flag --log-level`). wisp asks its version first now.
- **Removing an AWS destination with everything it made leaves nothing behind.** Its security group stayed when a sandbox had
  just stopped. It's waited for now, and if AWS keeps it you're told.
- **GIFs move.** The app showed the first frame of a GIF as a still picture. It plays now, in answers, in what you send and
  when you open it, and so do animated WebP and PNG.
- **AWS and Azure sandboxes start with the default image.** They pointed at one that was never published, so every sandbox failed
  unless you named an image of your own.
- **AWS sandboxes work with `aws login`.** A profile signed in with `aws login` is found when you add an AWS destination, with
  the region you signed in to, and an expired sign-in says what to run. Before, wisp offered nothing and asked for keys.
- **A question an agent asks you reads as it was written.** Its lists, bold and code showed as `**` and backticks, all in bold.
  Now the question itself is bold and what it says about it is drawn like any answer. On a call, in your lists and in
  notifications the marks are gone too.
- **New tasks from the app get the worktree they say.** *Own worktree* was ticked, but the app never asked for one, so tasks
  worked in the project's own folder; it didn't read *A worktree for each new task* in Settings either. The same goes for
  carrying a task on from another computer, or from a saved one.
- **wisp for Chrome: the box opens as soon as you pick.** It waited for Chrome to take the screenshot, seconds on a busy
  computer, with nothing on the page to say so. Now the box opens and the picture follows. Your projects and agents are
  fetched while you're still choosing how to point, so they're there when it opens. The thumbnail of something wide is wider
  and fades out instead of stopping in the middle of a word.

- **A waiting task you settle goes away.** When its agent had a check-in scheduled, the task stayed under Waiting and started
  again at that time. Settling it now drops the agent's check-ins, from any app; what you scheduled yourself stays. Undo
  brings them back.

## [1.0.0-alpha.49] - 2026-12-26

### Added

- **The agent on a call can put things on your screen.** Ask for a link, another task, a map, a picture, some code or numbers
  and it's there beside what it says, to press or read, or on the whole page when it's a picture or a large chart to look at closely;
  what it shows next takes its place. It's kept with the answer too, so
  you find it in the conversation afterwards. The tool is `put_in_screen` (ADR-0251).
- **Ask on a call how your tasks are going, and tell them things.** The agent puts the ones you ask about on the screen: whether
  each works, needs you or is done, and what it's doing right now. "Tell the login task to..." goes to that task, and its
  answer comes back to you on the call (ADR-0251).
- **The call goes with you.** On any other page it's a small window with Mute, End and the way back. Drag it anywhere, and pull
  its sides or corners to see what's said and shown. On a phone it's a bar over the page. Press Call while you're on one and
  wisp asks which you want: back to that call, or end it and call here (ADR-0251).
- **Themes.** Settings has a *Look* tab: light or dark, the text size, and a theme among wisp's own, GitHub, Dracula, Tokyo
  Night, Catppuccin and Gruvbox, each light and dark. Pick it once: the app, your phones, the browser and `wisp tui` change
  with it, and wisp for Chrome the next time its box opens. `wisp.yml` can set it too (`settings.theme`). Light or dark and the
  text size stay with each device. A plugin that brings its own colours still wins, and the tab says so (ADR-0250).
- **Call an agent.** Beside Dictate, *Call* opens a live voice call about the task you're on. The agent on it only talks, so
  it's free to answer the moment you speak: the work goes to helpers, and it tells you when one finishes or needs you. Talk
  over it and it stops; the work doesn't. It says a sentence or two aloud and leaves the rest on your screen. The call fills
  the page or folds to a line over the box. Your voice and its own are worked out on the computer wisp runs on, by no outside
  service; the words go to your agent as any message does. The first call downloads about 350 MB.
  Settings, *Calls* turns it off. In the app, on phones and in the browser; not in `wisp tui` yet (ADR-0242, ADR-0245).
- **Call a crew member.** *Call* in their prompt box rings them: they answer as themselves, know what they're at work on, and
  what you ask for becomes a job of theirs. Each speaks with a voice you pick among twelve (Edit, *Voice on a call*; an agent
  or `wisp.yml` can set it too). Six of the voices are from VCTK, University of Edinburgh, CC BY 4.0 (ADR-0246).
- **An empty New task says what else you can do.** With no task on the page, three tips lead to where it's done: set up your
  agents (it says which are ready), change wisp itself, and connect your computers. Hide puts them away for good, and the one
  about computers goes once you have one. The same in the app, on phones and in the browser; `wisp tui` lists the keys to begin
  with before your first task. Settings, Computers also says how to connect one from anywhere, through wisp Grid.
- **What an agent serves opens wherever you are** (ADR-0244). A dev server an agent starts on your computer, your cloud box or
  a sandbox said `localhost`, which on your phone or in a browser is the device in your hand. Now Preview, the page in an
  answer, Watch, Activity's servers and `localhost` links all open through your wisp Grid (or SSH), live reload included. In
  the browser, Preview is in the side panel, with Point. On an iPhone the page shows in the app without Point; on Android it
  opens in the browser. Only you, signed in, can open these pages.

### Changed

- **A call is part of the conversation, not a side discussion.** Call from New task and the call's own task is in your list at
  once, named after the first thing you say. Call from a task and what you both say appears in that task as you say it, then
  "Call ended" and how long it took; its own agent reads what was said with your next message. *Minimize* shows that
  conversation, with the call on a line over the box (ADR-0251).
- **New tasks and follow-ups start sooner** (ADR-0243). The checkpoint a turn waits for takes about half the git calls
  it did, and no longer reads every file of a new worktree again. In chat mode agents are told to work first and write the
  answer after, and a task's tags come with its first answer instead of a call of their own. A one-word edit isn't run to be
  checked, and how to keep the task's Notes is no longer put in front of your first message.
  A task's next checkpoint is ready before you reply, so a follow-up reaches a running agent in about 0.05 s.
- **Agents stay up between your messages by default** (ADR-0243), so a follow-up starts at once instead of starting the agent
  again. At most 8 stay up, a Claude Code taking 200 to 400 MB; each stops when its task is done or archived. *Keep agents
  running between messages* in Settings switches it off.
- **Claude Code works faster in Full auto** (ADR-0243). It has its own question tool again, and what it asks comes as wisp's
  question card. Without that tool, most sessions waited about 0.4 s before every shell command they wrote.
- **Agents start with less to read, and work faster for it** (ADR-0247). wisp's instructions in Chat mode are under half as
  long, and the commands an agent seldom needs are behind one tool, `wisp_command`, instead of some 190 in its list. It can
  still do all it could, under the same permissions. Your own Claude Code or Codex, outside wisp, has every command as before.
  They are also told to do what you asked and no more: no comments, extra cases or options you didn't ask for.
- **`wisp "…" --agent claude` starts its task about 0.5 s sooner** (ADR-0243). It no longer waits for every agent on the
  computer to be checked again first, and a new worktree's files are written by four git workers.
- **A computer that can't be reached is said in an alert.** It was a plain line over the page, with the computer's whole
  address in it. Now it's a card that says which computer by its name, with *Retry* to try at once and *Switch* when you have
  several. The same in the app's sidebar, on phones and in the browser; a line that comes back within two seconds says nothing.

- **What went wrong looks the same everywhere.** Errors were whole paragraphs in red, each page its own way. Now a small mark
  has the colour and the words read like any others. A page that couldn't be read says so and has *Try again*; about twenty of
  them looked as if they were still loading. The same in the app, on phones and in the browser.

- **Computers on your wisp Grid show their local pages to your other devices by default.** Any server on that computer's
  `localhost` can be opened by you from your other devices. Turn it off in Settings: *Show local pages from your other
  devices*. If you had turned it off, it stays off. wisp's own port is never shown this way.
- **What waits for a working task takes one line over the box.** Several queued messages and check-ins stood there a line each,
  half a phone's screen. Now it's the first one and *4 more* beside it: a press shows them all, to send, change, move or drop,
  and *Show less* over them folds them. The same in the app, on phones and in the browser; in `wisp tui`, `Alt-Q` shows them.

### Fixed

- **A call is always answered.** In a project with hooks or MCP servers of its own that you hadn't approved, a call rang and
  nobody ever spoke: its agent waited for your OK, and nothing said so. That agent runs none of the project's programs, so it
  no longer asks. When something else holds it (*Ask near the limit*), it says so aloud, and a helper that waits for your OK
  shows *Waits for you*.
- **opencode works in its task's folder when wisp was started from a terminal.** It took the folder `wisp serve` was typed in
  for its own, so it read and changed files there. Every program wisp starts is now told the folder it runs in.
- **opencode no longer keeps asking itself to continue.** With a big connector on (Linear), its tools alone filled the
  model's context, so after each answer opencode compacted, told itself "Continue if you have next steps…" and answered that,
  until you pressed Stop. Now it looks connectors' and wisp's tools up as it needs them, and a turn that has answered ends
  there. Its own prompt and summaries no longer show as the agent's words (ADR-0249).
- **A command that finished no longer says it's running.** Activity's *Running* kept every command an agent ran until its whole
  turn was over, and Resources never said how long one took. Each now goes when it ends; one sent to the background stays
  until no background work is left. In the app, on phones and in the browser.
- **Settle and For later are under a finished answer on a phone too.** They stood there by name on a computer only; on a phone
  they were two marks without a name in the top bar. In the phone apps and in a phone's browser. While a task works, they stay
  in the top bar.
- **A page or small app running in an answer stays on screen as you scroll up the chat** (Mac and browser). It went blank
  whenever the chat wasn't at its end.
- **New task on a phone shows your project's name again.** Away from your computer, the computer beside it went by its whole wisp
  Grid address and squeezed the project to "No pr…". It now goes by its own name ("Ada's Studio"), in the app, on phones and in
  the browser. When the line is short, the computer's name is cut first, down to its icon.

## [1.0.0-alpha.48] - 2026-12-25

### Added

- **A blog on the site**, starting with [what git worktrees don't isolate](https://trywisp.dev/blog/what-git-worktrees-dont-isolate.html)
  between coding agents, what `git worktree remove` deletes without asking, what ten worktrees cost, and which prompt wrote a
  line. Each is an experiment with commands to try.
- **Side discussions have a place of their own, and the panel takes more tabs** (ADR-0241). The Side tab shows one of a
  task's side discussions, and the line over it picks another or starts one; it's there as long as the task has one, on a
  phone too. Activity has a *Side discussions* part. They were counted as helpers, over the reply box, in Activity and on
  Home, and Stop said it would stop them. A **+** after the tabs adds a side discussion, a second shell or a second preview,
  each preview on its own page or server; the × closes what you added. `/side` alone opens the box for a new one, and your
  words are on screen at once.
- **Activity shows every agent that had the task, in order.** Start with Claude Code, go on with Antigravity, and both are
  there: the model, when each began, how many messages it had and how long it worked. A press goes to where that agent began.
  It named only the one that has the task now. A task one agent had all along looks as it did.
- **Settled says how many.** The sidebar's Settled line shows the number of tasks its page lists, on the computer, the phone
  and in the browser, as `wisp tui` already did.
- **Every picture you open can be zoomed, and stays sharp.** On a computer: − and + under it, ⌘+ and ⌘− (or just + and −, 0 to
  see all of it), the mouse's wheel, a pinch or a double click; two fingers or a drag move it about. On a phone and in its
  browser: pinch or double tap. Zoom was there with a pinch or a double click only, and ⌘+ made the app's words larger behind
  the picture. A long screenshot goes to its real size and more, where it stopped at four times a sliver. An opened picture
  is drawn from the full one as soon as it's read; it could stay the small blurred copy until you touched something. One you
  open in Review is the full one too.
- **The prompt box can be yours too** (ADR-0237). Ask for square corners, no shadow, one line or six, larger letters, or hints in
  your language, and every prompt box has them. A plugin can also add its own button beside the agent and the mode: one that puts
  your checklist in, or counts your words. Reading what you typed is a permission the card says in plain words, and works only
  just after you press. No plugin can press Send, pick an agent or hear your keys.
- **A plugin can draw almost anything** (ADR-0234). A look can put a gradient that moves, a picture or a shader under New task,
  every page, the sidebar, the prompt box or its button, and words stay readable on all of them. A plugin can have a section on
  New task and set its title, and can write its page, card or section in plain HTML. Nothing moves while you're in another
  window or asked for less motion. Asking for a change now tells the agent exactly what the app draws, and the check says what
  would be ignored instead of dropping it.
- **How wisp compares, on the site**: [Conductor alternatives](https://trywisp.dev/guides/conductor-alternatives.html), and wisp
  next to Orca, Paradev, Paseo, T3 Code, cmux, Multica and Claude Code Projects. Each says where the other is the better pick
  and links to where its facts come from. Their old addresses had been sending readers to the home page.
- **⌘1 to ⌘9 open the first nine tasks of the sidebar**, top to bottom, while you type too (Ctrl on Windows and Linux). Hold ⌘
  and each row shows its number where its time was. What's folded away isn't counted. In `wisp tui` it's Alt-1 to Alt-9. ⌘1
  used to open New task, which is ⌘N.
- **The last things the older app had are in the native one**: *End answers with a report* for one task (its ⋯ menu), your
  recipes in the + menu, an agent's name finds its tasks in Search, `.md` files dropped on a crew member's page join what they
  know, and an agent with no key says it has free models only. `docs/native-parity.md` lists where everything went.
- **What "agents as code" means** has [a page of its own](https://trywisp.dev/agents-as-code.html), with a working example, how it
  differs from AGENTS.md, and when it isn't worth it.

### Changed

- **What's at work turns over.** The half-full circle beside a running task, step, check or upload makes a half turn every
  2.4 s and rests in between, all of them together, in the app, on phones, in the browser, in `wisp tui` and in wisp for
  Chrome. It holds still if you asked for less motion (ADR-0240).
- **A side discussion can do anything a task of yours can** (ADR-0239). It messages and steers other tasks, its main task
  included, schedules itself, changes connectors, and has its own goal, Notes and pull requests. It was refused as if it were
  another agent's helper. It also commits and pushes, and writes files the main task changed itself; Claude's side discussions
  left those as a proposal on the main task. One still waiting there can be answered as before.
- **Nothing spins any more.** A task or a step at work has a half-full blue dot, and a light passes over the words of the line
  that says what the agent does now. Short waits say what they wait for, and a pressed button on the web page
  keeps its words, dimmed. The same in the app, on the phone, in the browser and in `wisp tui` (ADR-0236).
- **What an answer suggests next is easier to read and press.** The next step is one solid button, other steps are quiet
  buttons beside it, and further ideas are plain sentences under them. One that runs a command says which on the button. They
  were rows that all looked alike, in the app, the browser and on phones; `wisp tui` and the CLI set the first step apart too.
- **Stop is the follow-up box's own button.** While a task works and you've written nothing, the round Send button is Stop, on
  computers as it was on phones, and the header no longer has one. Write something and it's Send again; *Stop* stays in the
  task's ⋯ menu and in Search. In `wisp tui` the hint moved from the header to the box too (`s`, or `/stop` while you write).
- **wisp for Chrome looks like the app** (ADR-0235). The popup, the box beside what you point at and the card in the corner have
  its colours, icons and words, in light and dark, with the same pickers for the agent and its model, for Plan, Edits or Full
  auto, and for the project. Picks show their screenshot, and are numbered on the page when there are several. The popup says
  when wisp isn't running. It works over pages it couldn't before: ones whose styles hid it, and ones with a dialog open.
  *Connect* after *Cancel* asks again; it did nothing. Several picks take one screenshot between them, so the box opens at once
  and none goes without its picture. The extension takes 0.1 MB instead of 2.2 MB.
  What's at work has the app's still, half-full dot (ADR-0236).
- **Tab looks like a key after the words the app suggests** in the prompt box. It was written in the same grey, as if it were
  the sentence's last word. It stays there while you type the start of the suggestion too.
- **The conversation fades out before the prompt box** in the app, on computers and phones, instead of being cut through a line
  of text. What stands over the box stays clear, and at the end of the conversation the last line is whole.
- **Your projects go in the order you want in the sidebar.** Drag one by its name: the list folds to the projects, a line shows
  where it lands, and Escape puts it back. ⌥↑ and ⌥↓ move the one the keyboard is on, *Move up* and *Move down* are in its
  menu, on a phone too, and a folder you never added to wisp moves like the rest. Every window and phone follows at once.
- **A shared task's page reads like the chat in the app.** What was asked stands on the right, the answers on the left as plain
  text, and the work between them is one line you can open. Diffs, tests, checklists, tables and code are drawn instead of
  listed, the header says who shared it, with which agent and model, and when, and one button opens it in wisp. It was a grey
  box for each answer, with its markdown as typed. The page runs no script, follows light and dark, and links shared before
  open the same way. The pages of a locked link, one taken back and a guest link match.
- **wisp Cloud's pages look like the app too.** Sign-in, connecting a device, Home, your account, teams and their sign-in, shared
  crews and docs, the gallery, and the waking and error pages share one look: one column, thin lines instead of boxes, one filled
  button a view, light and dark. Sign-in is the ways in and what you get, without the screenshots. On a phone nothing scrolls
  sideways, menus open from the bottom, a computer's state is read whole, and what you press is large enough for a thumb.
- **`wisp tui` looks and works like the app** (ADR-0233). It opens on Home: what needs you, each question answered with a number
  without opening its task, then what works, waits and finished. Tasks sit under their project in the sidebar, a line each. The
  box says which agent, model and computer it goes to, and the keys that work where you are are under it. Every key you know
  still does what it did; `g o` is Home and `L` saves a task for later. A task that runs no longer keeps the TUI drawing
  60 times a second.
- **One way to pick an agent, a computer, and Plan, Edits or Full auto.** The prompt box's lists, with search, stars, how
  hard it thinks and which computers are free, open everywhere one of them is asked for: a crew member, a helper, several
  agents on one job, a recipe, an automation, handing a task on, and who cleans up dictation. An open task's *Continue on* is
  the same list of computers.
- **Activity is part of the conversation.** It no longer takes the side panel's place: each has its own button, and opening or
  closing one leaves the other alone. It has no frame, its edge drags to the width you like, and it says how much memory the
  task's programs take and how big its folder is.
- **An open picture has ways back and on**, through every picture and video of the conversation, yours too, or of My Stuff.
  The arrow keys go through them as well.
- **The box of a task beside another is the same as the main one**, with its agent, its mode, and *Steer* or *Queue* while it works.
- **What lights up under the pointer stands apart from what's next to it**, on every page and in every list. A check in CI
  measures it.
- **Activity starts with where the task works**, and a helper's says which task called it; a press goes there.
- **Settings has a page for Secrets and one for Sandboxes.** Secrets stood at the foot of Connectors and sandboxes at the
  end of Computers. A sandbox now has its task's whole name and opens it, and the page says how many of yours are in use.
- **A task's helpers: who needs you, then who works, then the rest, the newest first.** The Activity panel had the oldest
  first, so the ones at work could be behind *Show more*.
- **The last small controls on a phone are big enough for a finger** (44 points: tabs, switches, a message's own buttons), the line under a page's title stands as far below it on
  every page, and a member with no job yet lines up.
- **Automations say when they start in words**: "When a pull request is opened", not "On pr.opened".
- **Settings on a phone** opens its parts from one list, with the search beside it, instead of a strip of 17 names to push along.
- **What couldn't be read says so and offers *Try again*.** The crew said "Nobody works for you yet" when its list hadn't come.
- The wisp mark no longer sits between two settings, above *Updates*.
- **An agent's ask to look at its page goes away once you've dealt with it.** Only its two buttons counted, so it stayed
  after you opened the page yourself or wrote back, and your other devices went on asking. After a restart of wisp a new ask
  could also be taken for one you had answered.
- **Pictures don't push the conversation around as they load.** A picture in an answer has its own shape's place from the
  start, and the ones you send are always as tall: 200 points alone, squares when there are several.
- A menu in the browser no longer shows a key as "super+f".

### Fixed

- **The first letter you type is never lost.** Type with no box pressed and it goes to the message. When the app was busy
  for a moment between the first two letters, the first could go missing and an open menu stayed over the box.
- **Fork carries on from what the task is doing.** Forking a task still at work left its last message out of reach: the fork
  showed it as running for ever, with no steps, and nothing ran. The fork now has that message with the steps taken so far, and
  its agent goes on from there in a folder of its own; the task you forked works on. It's in ⌘K while a task works too.
- **A fork opens at once.** After another message was sent, or with words in the box, it only said "Your task has started" and
  left you on the old task. It opens as soon as it's made, before its folder is ready, and your words stay where you wrote
  them. `/fork` in `wisp tui` opens it too.
- **Activity says where a fork came from:** *Forked from*, with the task; a press opens it.
- **A fork never shares its conversation.** With an agent that can't copy one (Cursor, Grok and others), the fork and its task
  wrote to the same conversation. The fork starts its own, told what happened so far.
- **A picture is never drawn stretched.** One whose shape wasn't known yet filled a guessed place for a moment, then shrank to
  its own size. It is drawn once its shape is known, and always in it.
- **A menu no longer vanishes as it opens beside a second display.** With wisp against the edge between two screens on a Mac, a
  pull request's ⋯ menu (*Open on GitHub*) was gone at once: macOS moved it off the screen. Every menu is now wide enough to stay
  (ADR-0238).
- **Signing in to wisp Cloud from the sidebar says so when it's done.** The dialog went on waiting until you closed it, though
  you were signed in. The sidebar also follows your account after you change page.
- A task that works with no step to show yet says *Thinking*. It said "Reading your message", long after it had read it.
- **An agent's own terminal shows in the app.** A task started with `/terminal`, and *Go on in a terminal*, opened a black
  page while the agent waited behind it. While it starts, the page says so.
- **A pull request that was just opened is no longer forgotten.** When the task's row changed at the same moment, *Merge* or a
  factory could say there was no pull request to merge.
- **A setting changed in one window reached the others only when they were opened again.** They follow at once.
- **The *Last used* tag no longer covers "Apple" on the grid's sign-in page.** The way you used last has a row of its own.
- **On a tablet, For later and Settle were drawn over the agent's mark and the time.** They stand beside them.
- **Behind an open list, form or side list, a screen reader still reached the page.** It stays in what's open, and Back on
  Android closes that first, search included.
- *Commit and push it* and the plugins' buttons ran off a narrow phone, or a wider one with large text.
- **Automations no longer moves under your finger as it loads**, and one that couldn't be read doesn't say "Nothing starts by
  itself".
- Tab stayed in a form but walked out of the other boxes (add a project, share, sign in) into the page behind.
- Escape in the settings search clears it before it leaves Settings; a letter for the prompt closes the list over it; a list
  longer than the screen fades where it goes on; *Computers* has *Try again*.
- **An agent that isn't signed in says so before your message fails.** Moving a task to Claude or Codex on a computer where
  neither had signed in, a fresh cloud box above all, looked fine until the turn ended with an error. The agent menu now
  shows *Signed out* with *Sign in* (Claude, Codex, Cursor, Grok and Antigravity), and so does the box you type in.
- **Grok and Cursor turns that failed signed out offer *Sign in*,** which then runs them again. So does *Sign in* on the
  list in the app: it signed you in and left the turn failed.
- **Antigravity says what to do when it can't write to its folder.** Where the system refuses `~/.gemini` (wisp started
  inside another app's sandbox, a locked folder), the task ended with Antigravity's log and a stack trace. It now names the
  folder, why it is refused and the way out.
- **Grok works again after the Cursor CLI replaces it.** Cursor's CLI installs its own build of Grok (2.x, "unified") as
  `grok`, and every Grok task then stopped at once with *Grok's background service does not support --agent yet*. wisp now
  looks at which build it is about to run and starts it the way that build takes. That build can't load wisp's tools for a
  task yet, so Grok asks its questions at the end of its answer there, and connectors aren't available to it.
- **Search engines follow the old guide addresses to the docs.** The pages at `trywisp.dev/guides/…` and `/integrations.html`
  that send readers on also told search engines to drop them, so what they had earned may not have reached the docs pages.

## [1.0.0-alpha.47] - 2026-12-24

### Added

- **Ask wisp to change itself** (ADR-0230). Type `/wisp` and what you want: "deep blue in the evening, with roomier rows",
  "a page with what is running now". An agent makes it and hands you a card that says what it does. *Try it* shows it in this
  window only; *Keep it* turns it on everywhere. Ask again in the same task to adjust it. Also in Search, as *Change wisp*, and
  from a terminal: `wisp "/wisp …"`.
- **A change of looks needs no trust**: colours, letters, row height, corners, and what the sidebar shows and in what order.
  Words that couldn't be read are refused.
- **Plugins can add a page to the sidebar, a button to every task and a block to answers**, and open a task
  when you press one of their rows.
- **A page shown in the app comes by itself.** It could wait for your next mouse move on a Mac.
- **What you trust is the plugin you saw.** Trust is kept outside the plugin's folder, where an agent can't write it, and ends
  when a new version is kept. Plugins you already trust stay trusted.
- **The app goes native on iPhone, Android and in the browser** (ADR-0229). The phone apps and the page your wisp shows a
  browser are now the desktop's own app, drawn on the graphics card, no web page inside. It's the calm design everywhere, and
  what you had stays: computers, sign-ins and SSH keys on the phone, links, notifications. A browser that can't run it gets
  the page it had. The first visit after an update downloads the app once; after that it opens from the browser's own copy.
- **Photos, the camera, files and dictation on a phone**, in the + menu and beside the send button, and in the browser too.
  On Android, share text, links, pictures or a PDF from any app into a new task.
- **The app fits your hand**: menus come up from the bottom with rows you can hit, buttons on a tablet are as big as on a
  phone, and Back (Android) or a swipe from the left edge (iPhone) closes what's open, then goes to the page you came from.
- **Try again on Home sends the message again.** It did nothing for a task that stopped for any reason but a sign-in; now it starts, and says why when it can't. "Run it again" after a limit does too.
- **A setting that couldn't be saved goes back to what it was**, and says so.
- **"What it started with" can be pressed**: the line under your message stays while the mouse goes down to it. It used to
  leave the moment the mouse left your words.
- **A plugin's settings show in the browser too**, fenced in as on a computer.
- **A queued message is as tall as its buttons on a phone**, so the X never takes away the next one.
- **Copy the answer takes all of it**, its lists, code and numbers too, not only the first words.
- **A link to a task on another computer opens it** right away, and a browser tab is named after what it shows.
- **My Stuff's apps run in the browser page and on a phone**, and so do the small apps of an answer, whichever computer
  they're on: through the grid or your SSH connection. An open app follows light and dark, and what the Agent board shows stays whole when you come back to it.
- **A page preview opens ready to use.** *Point* starts off, and is one switch: on, a press marks what should change; off, the
  page is yours again. The design button is gone from a task's header: the page is under *Preview* in the side panel, and an
  agent that wants you to look at it asks over the prompt box, with *Open*.
- **Words are as large as your phone or browser asks for**, on top of wisp's own text size, and never so large that an answer
  has no room on a phone held sideways.
- **Backspace with words in the box goes on with the words** instead of asking to delete the task.
- **A factory remembers what you asked it to change.** *What it did* shows your words between the two specs.
- **A phone that can't reach your computer says so and keeps what you see.** You read on and write on; it's sent when the
  line is back, and nothing blinks when you come back to the app after a moment away.
- **Folder, branch and worktree under a task's title**, each with its icon. Press one to open it.
- **Fix it, beside the pull request, until it's green** (ADR-0228). When a check fails, the line over the prompt box has *Fix
  it*: the task gets the log, fixes it and pushes, again and again until everything passes. Press *Fix what fails* while
  checks still run and you can leave. *Stop fixing* ends it, and Review has the same as a switch. It gives up after three
  tries at the same kind of problem, says why, and never merges.
- **Activity, a task at a glance**: the list button in its header (or `a`) opens a slim list beside the conversation. It
  has the goal and how it stands, the helpers, what comes next, the pictures, videos, docs and pages it made, its changes
  and pull requests with *Fix it*, the servers it has up with their ports and a *Stop*, and where it works. Everything in
  it opens the thing itself, and a part with nothing in it isn't there.
- **The goal is in sight**: the line over the prompt box says *Goal* and how it stands, a press opens all of it, and a
  task that still works towards one has a target on its row in the sidebar.
- **Resources, a tab beside every task**: how full its context is, the processor, memory and disk it takes, what it has
  running or left running with a *Stop* for each, the build output you can delete, and the commands it ran. It replaces
  *What it used*, with the tokens and the share of your plan still there.
- **Who did it**: a task done by a crew member shows their face and name at its top, on New task and in the sidebar.

### Changed

- Several pull requests on one task are one line that says where they stand (*7 pull requests, 1 open, 6 merged*). It opens
  a list with their titles, the open ones first.
- After a long break, the line over the prompt box says what the next message costs and offers *Compact it first*. It stays
  away while the task works.
- A phone or tablet in Design has a case around its screen, so a white app no longer melts into a white panel.
- A web page or a small app in an answer is as tall covered as it is live, so opening one moves
  nothing, and its buttons sit in a bar that's part of it.
- Checklists in answers read at a glance: one mark for each state, what's done steps back, and the title says *3 of 7*.
- The goal, the helpers, and the pull requests and runs over the prompt box open as a list over their word, like the
  computer does, and the conversation keeps its place.
- What the agent does while you wait (*Ran 2 commands*) is quieter than what it says to you.
- A check-in whose time passes while the agent works says *Right after this* instead of a time that's gone.
- *Point* in Preview leaves the sidebar where it is.
- *Settings → Pull requests → Fix what fails* now covers every pull request your agents open, not only the ones you send with
  Ship it. Other people's are left alone.

### Fixed

- **wisp no longer stops answering after a day of use.** The app kept the connection of every terminal you had looked at, and
  a Mac gives a server 256 of them. The app hangs up when you leave a terminal, and the server takes up to 10,240.
- Messages you send while a task works stay where you sent them, each with the reply it got. A finished round folded the
  replies between them into one line, as if they were gone.
- A failed release or check run no longer shows once a later run of the same workflow passed.
- A task's own window could hardly be moved with its panel open, and not at all when it was narrow: the bar over the panel
  and the top of the sidebar move it now.
- The Steward did nothing for a pull request opened from another folder or repository than the task's own.
- *Follow a pull request* said "no such session" on a task that works in its project's own folder.

## [1.0.0-alpha.46] - 2026-12-22

### Added

- **The desktop app is a new one**, on macOS, Windows and Linux (ADR-0227). An installed wisp updates onto it, with
  your tasks and settings where they were. It's drawn on the GPU with [Rune](https://github.com/anomalyco/rune), not in a webview: New task says what needs you,
  a task reads as prose, and *Settle* and *For later* take a task off the list. With 5,000 tasks, a key you type is on
  screen in under 2 ms and a 200-turn task opens in under 10 ms. The desktop app does what the browser does: review and
  merge, preview and Design mode, the shell, notes, crew, triggers, workflows, factories, My Stuff and its apps, sharing,
  dictation, other computers and sandboxes, and every setting. Videos play in their place in an answer and in My
  Stuff, where each shows a picture from it, and many
  helpers, failed steps or queued messages are one line until you open them. Over the box, a working task lets you
  choose *Steer* or *Queue* for each message, and any task can go on, on another computer, with the files you add. A
  task says how full its context is and what it used, helpers and models apart, and a link in an answer opens the task or
  file it names. Several runs of one job stand side by side with what each changed, file by file. The app carries its own wisp, starts it, brings it back if it stops, and leaves it running when you quit
  while an agent still works. A web page or a small app in an answer waits under a blurred look at itself: click it and
  it runs right there. Point at a face in the sidebar for what they're on, or click it to see only their tasks.

- **Search says why a task matched.** A task found by words inside its conversation comes with the line they're in, not
  its latest answer.

- **A new task gets its name while it starts.** The task's own agent writes a short title from your first message
  beside its first turn, the way *Regenerate title* does, instead of showing the message's first line until the first
  answer. A name you give it is never replaced. Settings → General → *Name new tasks as they start* turns it off.

- **trywisp.dev has a new home page.** It's a marsh you scroll through from dusk to dawn, where every flower is a real
  commit of wisp's own repo and the crew's spirits light the way: switch agents on in the team file, watch five tasks
  take five branches, and point at a flower to see why it's there.

### Fixed

- **A long report about refusals isn't taken for one.** A finished answer that quoted a usage-policy message got the
  "turned this down" card in its place, with *Hand it to…* under it.

- **A task a trigger or recipe started says so again.** Its mark in the sidebar had no data behind it since v2.

- **A crew member can check every goal.** Making a goal's judges the ones for every goal was refused when one of
  them was a crew member ("no agent named …"); a formula's `goals:` takes them too, by name. What they said is told
  under their name, not their id.
- **A renamed project keeps its tasks and its place.** Tasks in a worktree stayed under the old name, and the project
  went to the end of the list.
- **A workflow run without a name says what it is.** Its task was called "workflow (workflow)"; it's now its description,
  or how many steps it has.
- **Everyone waiting for the Android app gets its email.** If a request was cut off after the address joined the list, the
  grid never sent the Android link; its sweep now picks those up from the waitlist, as the iPhone's does. The waitlists
  also refuse addresses with two dots in a row, which can't receive mail.
- **Copilot no longer fills a cloud computer's disk.** Each new Copilot version unpacked another 330 MB into every box's
  home and never removed the old ones; the box and sandbox images now hold one unpacked copy. The grid's daily agent
  update also checks for free space first and keeps the current image when the disk is low.
- **Changes no longer freezes the app on a big task.** Expand all mounted every diff at once (1.6 s stuck on 224 files),
  and the desktop app then took 1 to 10 s to draw each scroll step; now each diff mounts as it's scrolled near and
  files off screen aren't laid out, so scrolling 224 open files stays under 60 ms a frame.
- **Changes opens faster on a big task.** Each file's ⋯ menu is made when it's first hovered, focused or pressed, not
  with its row: opening 224 files no longer blocks the page (a 51–73 ms task before), and the desktop app's slowest
  frame there went from 114–143 ms to 83–106 ms.
- **Changes loads a big task's diffs as you open them.** The list's read sends rows for its first files only (about
  2,000 rows) and each other file's when it's opened: 224 files went from 1.6 MB to 193 KB, and a change of 5,664
  files from 40 MB to 471 KB.
- **The side panel's tabs switch back instantly.** Changes, PR, Shell and Preview are made the first time they're opened
  and kept: back on Changes it no longer reads git and rebuilds hundreds of files (about 400 ms over four long tasks in the desktop
  app, now one frame of about 90 ms), the Shell no longer reconnects and replays its screen, and the Preview's page doesn't reload.
- **A busy Shell opens without holding the page on a slow device.** The screen it replays (up to 1 MB of output) is
  read in slices of under 50 ms: at 4x CPU the 110 ms task it took is now tasks of 51–77 ms.
- **A rename made while a task is starting stays.** The start could put the old title back.

### Changed

- **Changes and PR are one page in the side panel: Review.** It lists what stands between the work and its merge, one line
  each: conflicts, failing checks, another agent's findings, risk, checks still running. Findings and review comments sit
  under the line of code they're about, and the foot always holds the next step: Commit, Open pull request, Push, Fix all
  or Merge. *Fix* puts the details in the reply box; nothing is sent until you send it. D and P both open the page and
  close it, *Stage* for a whole file is in its ⋯, and a button in the panel's head makes it wide.

- **`/side` opens to the side.** The side discussion opens in the side panel, beside the task you typed it in, with its
  own reply box; the task stays where it was. Its head opens it as the page or closes it, and a reload keeps both. On a
  phone or a narrow window, where one pane fits, it still opens as the page.
- **Changes opens without loading the task's older turns whole** when git has read the folder and every edit is inside
  it: those turns' edits went unused (git's diff is what shows). A task that edited files outside its folder still loads
  them at once, as their edits are what Changes shows there.
- **⌘K answers its first keys sooner.** Matching letters spread through a title now uses the browser's own search
  instead of a loop over every character: the keys of a search take about 12% less work, the second and third about
  a quarter less.

## [1.0.0-alpha.45] - 2026-12-19

### Added

- **A new chat feed.** The agent's words stream in as it writes them, for every agent. While it works, the line under
  the turn says what it's doing now. A finished turn folds its work into one line (*Worked 12s · 5 actions*) above the
  answer; open it to see each call. A hand-off to subagents is one row: open a subagent there to follow its steps in
  place, or use the arrow beside it to open its task. A follow-up you send while the agent works shows where it picked
  it up. Settings → Chat → *Feed* picks Quiet (the default) or Detailed (every call on its own row). It replaces *Tool
  calls in chat*: if yours was *Show all* you get Detailed, otherwise Quiet. `wisp tui` and `wisp attach` draw turns
  the same way, and `wisp_session` tells an agent what a task did in a few lines. A long message the agent wrote before
  its first call stays above the *Worked* line (and `wisp attach` and `wisp_session` give it whole). A finished call
  is said in the past tense, every verb of it (*Printed .env and ran the tests*). *Worked* counts what ran (a failed
  call keeps its red mark instead) and doesn't show when no call is in it. Two edits to one file count as one file,
  and the line under the turn names a call only while it runs. A hand-off names up to three subagents, with how each
  did and its time, in `wisp attach` too.
- **Find in a task counts every match.** It used to count steps ("1 of 1" for 148 matches). It now reaches words in
  the final answer too, scrolls a long command output to the match, and the find bar stays above an opened group.
- **A question you answered shows your pick.** The option you chose is marked and the others can't be clicked, in
  `wisp tui` too, where a number key now answers it.
- **Stop says "Stopping…" until the task has stopped,** not only while the request is sent.
- **The output of a command that also printed a .env file stays readable.** Only its `KEY=value` lines are hidden; a
  test's traceback after `cat .env` used to read `••••` on every line, also when the command failed.
- **Edit figures match the diff.** An edit's `+N −M` counts the lines it really changed, not the context lines; two
  edits where the second rewrites what the first added count as the diff does (the answer's file card too), and each
  edit's row shows its own, in `wisp tui` as well. An edit that failed no longer counts as a change and reads
  *Couldn't edit a.ts*. Paths read from the task's folder in `wisp tui` and `wisp_session` too.

### Fixed

- **A task's CI runs no longer cover the chat in a narrow window.** Below 860 px wide (or 520 px tall) the runs a
  task follows are one line of chips over the reply box, as on a phone; a click opens every run's card. A wide window
  keeps the cards in the details column.

- **A grid that's failing says so when you sign in.** When the grid answered with a server error (grid.trywisp.dev's
  disk filled up on 2026-12-18), signing in on the phone, the app, the web page or `wisp cloud login` said *isn't a
  wisp Grid*, as if the address were wrong. It now says the grid *is having trouble right now* and to try again in a
  few minutes.

## [1.0.0-alpha.44] - 2026-12-18

### Added

- **Voice types your words as you speak.** With Voice on, the words show up in the prompt box while you talk (first
  words in about a third of a second) and the rest is in by the time you press Stop, with punctuation. It's wisp's own
  speech engine, running on the computer wisp runs on rather than a cloud service, and it works in every browser (Firefox too)
  and the app. The first press downloads it once (about 120 MB, shown as *Getting voice N%*). Settings → General →
  Voice → *Heard by* switches back to your device's own recognizer. English for now.

### Fixed

- **A .env value Claude Code read is now hidden when the agent quotes it.** Claude Code's file reader numbers each
  line, so wisp didn't learn the file's values, and an answer that quoted a key showed it in full. wisp now reads the
  numbered lines too, and the key shows as `••••`.

- **`/compact` no longer shows as something you said.** After a compaction in a Claude Code task, the transcript showed
  *Compacted* as a message from you. Claude Code's own command output stays out of the conversation again, as it was
  before follow-ups could join a running turn.
- **Deleting a factory run on Windows takes its build's worktree too.** A check that was running held the folder open
  while the delete tried to remove it, so the worktree stayed behind; the delete now waits for the check to end.

## [1.0.0-alpha.43] - 2026-12-14

### Added

- **Find the task behind a file, a line, a PR or a commit from ⌘K.** Type `src/auth/login.ts`, `login.ts:42`,
  `#1539` or a commit's sha in ⌘K: **Who changed it** lists the tasks behind it, each saying what it did there
  (*Created PR #1539*, *Edited this file · 40 lines still there*, *Wrote line 42*, *Made commit 50c27a7*) and where
  it lives (*on this computer*, or *saved in the repo*). A task you ran opens as itself; one only the repo's `.wisp/`
  holds opens its saved report.
- **`wisp blame` knows the tasks you ran, with nothing saved.** It used to name only tasks saved in `.wisp/tasks/` or
  commits with a `Wisp-Task:` trailer, and a squash merge keeps neither, so on most repos every line read "by hand".
  Now the tasks this computer ran count too: a commit squashed or merged from a task's PR (`… (#1539)`) is that
  task's, with its title, what was asked and its PR, and only PRs of the repo's own `origin` count. The same in
  `wisp blame`, the TUI's why-gutter and your agent's `wisp_blame` tool; without wisp running, saved tasks with a PR
  are matched the same way.
- **Set your own keyboard shortcuts.** In Settings → Keyboard shortcuts, click a key and press the one you want. If
  another action already has it, the row says which one and offers **Override** (the key moves here and the other
  action is left without one) or **Discard**. Changed keys are marked, with **Reset** on the row and **Reset all** at
  the top. The list now shows every shortcut wisp and your plugins really have, and the `?` sheet shows your keys.
- **trywisp.dev says Wisp Agents runs any ACP agent.** The home page, the Agents page, the FAQ and `llms.txt` list
  *Any ACP agent* next to the built-ins, with its own page (trywisp.dev/agents/acp.html): Gemini CLI, goose, Kiro, Qwen
  Code and the rest of ACP's registry, how to add one from Settings → Agents, the CLI or `wisp.yml`, and what only the
  built-ins have. The docs get a *Start with any ACP agent* guide, and the README and the install page mention it.
- **Free the caches your tools make again, from This computer → Space.** Turn on *Tool caches* there and wisp lists
  cargo's shared build output and downloads, the pnpm store, npm, Yarn, Gradle, Go, Playwright and Puppeteer browsers,
  Xcode's DerivedData and pip, each with its size. Tick the ones to go and press **Free**: beside the button it says
  what that costs your next build. A cache whose tool is running stays and says why, and pnpm and Go modules go
  through their own clean commands. Off by default; also `wisp caches clean --ids pnpm,gradle`.

### Changed

- **Settings → Secrets explains itself and has one Add secret.** The pane says what secrets are for, then two steps:
  where values live (*This computer* is ready from the start, so a missing 1Password CLI is one calm line with Test
  and Install, not a red card) and your secrets. **Add secret** keeps a typed value or picks a 1Password field.
  *Another vault* is no longer a dead card: **Make one** opens Settings → Plugins with the vault plugin already
  described in its Cast box.
- **Machines says how to add a computer, both ways.** *Add a computer* now starts with **Through your grid**: install
  wisp on the other computer (the wisp app for macOS, Windows or Linux, or `npm install -g wisp-agents`), sign in there
  with the same account, and it shows up here. **Over SSH** is the second way, one click away. The list is grouped by
  how wisp reaches each computer (*On your account*, *Over SSH*), the dialog keeps one height while you switch panes,
  your grid's own addresses are no longer offered as SSH machines, and *Sign in and add it* is now just **Sign in**.
- **A follow-up joins what the agent is doing instead of stopping it.** Send a message while a task works and the agent
  takes it into the same turn and carries on with it, which shows *You added: …* where it went in. Before, a follow-up
  interrupted the turn and the work under way was redone. Claude Code reads it after the step under way; Codex takes it
  as a steer (its runs now go over `codex app-server`); Antigravity and agents added over ACP (Grok, OpenCode …) run it
  right after their answer, in the same turn. Cursor, Copilot, and Grok and OpenCode as wisp runs them are interrupted
  as before. Settings → Chat → *Follow-ups join the running turn* switches it off.
- **wisp for Chrome on Get the app.** trywisp.dev/app.html gets a Chrome tile beside Terminal, with *Add to Chrome*
  (the Chrome Web Store) and how to connect it; trywisp.dev/app.html#chrome opens it.

### Fixed

- **This computer → Space lists your agents' own folders again.** *Harness data* shows how much Claude Code, Codex,
  Cursor, opencode, Antigravity, Copilot CLI and Grok keep on disk, folder by folder, with each CLI's own way to keep
  less, and **Remove** clears their crash dumps over an hour old and Claude Code's stale `claude-*-cwd` temp files.
  The section was in the page but never filled since v2. On Windows it now has sizes too (v1 had none there).
- **A subagent sent in a task's first turn stays on that turn.** With *what went in* on (the default since
  ADR-0215), the turn's context could land just after a delegation and wipe it: the turn lost its subagent and where it
  ran. The context now only writes its own key.
- **A task row's run chip no longer runs off the row.** A long workflow name (`Deploy site to Cloudflare Pages · run
  #4819`) was cut mid-word at the sidebar's edge; it now ends in an ellipsis inside its chip, the PR chip beside it stays
  whole, and the tooltip leads with the full name.
- **Settings search finds Voice, and lands on it.** Typing "voice" (or "mic", "dictate") in Settings' search said *No
  settings match*, and so did Merge risk, Auto-fix PR conflicts, Keep agents running, Interactive answers and Crew
  tint. Every General row is found by its title now, and the Voice hit opens General on its row. A hit near the bottom
  of General also stays in view while the rows above it load, instead of being pushed out of sight.
- **Settings → Secrets no longer lists wisp's own keys as yours.** Connector sign-ins (`connector:linear:oauth`) and
  machine keys showed in the list with a Remove that would sign the connector out. They fold into one read-only
  *Kept by wisp* row now, and `secrets.remove`, `secrets.setRef` and the new `secrets.set` refuse any name that isn't
  letters, digits, `_` and `-`. `wisp secret ls` labels them *kept by wisp*.
- **Settings → Keyboard shortcuts is laid out like every other pane.** Its rows touched the card's left edge and long
  labels pushed the keys out of sight.
- **A harness's name in Settings → Agents stays on one line.** With Sign in or Sign out, Update to … and its state
  beside it, Codex's name and version were squeezed to a letter or two per line; now the name keeps its room and the
  buttons wrap, right-aligned.
- **Set up another agent… opens on Add an agent.** The row at the end of the agent picker opened Settings → Agents on
  General; it now opens with Add an agent already picked.
- **The wisp for Chrome switch turns on.** In Settings → Chrome the switch flipped back to off right away: it saved
  `on` where wisp expects true or false, and wisp refused it. It now saves true / false, so the switch stays on and
  the extension can pair.
- **Another computer on your account shows up without a restart.** A computer you sign in on elsewhere now appears in
  Machines and *Run on* within half a minute (it used to wait until this wisp restarted or signed in again), and one
  removed from the grid leaves the list instead of staying there for good.
- **wisp for Chrome no longer turns a dark page white.** With your computer in dark mode, picking something on a page
  covered the whole site with a white sheet behind the New task box. The box now matches the page's light or dark, so
  the site stays visible around it.

## [1.0.0-alpha.42] - 2026-12-13

### Added

- **An app your agent builds installs from your Android phone.** When an agent builds something you'll run on another
  device (an APK, an installer), it saves it to My Stuff without being asked, so the task's answer has it as a card.
  Tap it in the Android app and the *Saved to Download/wisp* toast now has **Open**: it shows that folder in the Files
  app, where one tap installs the APK. wisp asks for no new permission; the phone asks once to let Files install apps.
- **What went into a task's first request shows by default.** The chip under a task's first message (*37.1k in*) is
  now on for everyone: no need to turn on *Show what went into a task's first request* in Settings → General first.
  The switch stays there to turn it off.
- **A file in an answer downloads where it is.** A stuff card for a file My Stuff can't show (an APK, a zip, an
  installer) now downloads when you press Open, and the task stays open; apps, links, pictures, texts and PDFs still
  open in My Stuff.

### Fixed

- **A prompt queued behind a setup card waits for your answer.** When the agent asked to change wisp's setup (add a
  project, a connector) just as its turn ended, a prompt you queued meanwhile could start before you answered, as the
  finished turn's agent was let go. It now waits until you allow or deny, as it already did otherwise.

- **Opening a running task shows its running turn at once.** A task you'd looked at before showed its last finished
  turn first, then jumped to the turn running now a moment later. A closed task's feed now stays live while it runs, and
  turns kept from an earlier look that miss the latest one wait behind the skeleton instead of showing.
- **An agent waiting on a PR's CI is woken when the checks finish.** `wisp_pr` with `wait` never got the `wait` through
  to wisp, so the agent said it would merge on green and then sat there long after CI passed. It now resumes with
  how the checks ended.
- **An earlier check-in opens inside its strip.** On a task waiting through check-ins the agent scheduled, clicking an
  earlier check-in's row now shows its answer right under that row, inside the box, instead of below the whole strip.
- **An answer whose agent forgot the ```` ```wisp ```` fence shows its cards, not raw JSON.** Smaller models (Haiku)
  sometimes write the `{"topic":…,"blocks":[…]}` payload as a bare paragraph; wisp now reads it as blocks when it starts
  a line and has at least one typed block.

## [1.0.0-alpha.41] - 2026-12-12

### Changed

- **Shipping and Scheduled are one section: Waiting.** Everything that waits on something other than you sits
  together under Waiting, after Working: a shipped PR on its way to land, a check-in its agent scheduled, a CI run it
  waits on, a scheduled task or reminder. What comes soonest leads, then the rest, latest first; your manual order
  still wins. The same in the fallback list and `wisp tui`.
- **On a phone, a task's PRs and runs are one line over the reply box.** Each PR and each GitHub Actions run it follows
  is a small chip in its colour (`#812`, `Deploy site`, `+2`), with Merge at the end, instead of a card each. Tap the line
  to see every PR and run card in one sheet.

### Fixed

- **An answer's Run button says why when a command can't run.** Clicking Run on an actions, terminal or tests block
  in a task whose folder was removed (its worktree cleaned up after the merge) did nothing at all; the refusal now
  shows under the step as Couldn't run, with the reason (the task's folder is gone), and Run stays clickable.

- **A task waiting on a CI run is in Waiting, not Needs you.** When its agent attached a run to wait on (`wisp_run`,
  a release) or a PR's checks and ended its turn, the task sat in Needs you while the run went on. It now waits in
  Waiting (the list, Home, the crew feed and `wisp tui`), its row says "Waiting on release #232", and it comes back
  to Needs you when the run ends and wakes it, or straight away if its report asks you something.

## [1.0.0-alpha.40] - 2026-12-12

### Added

- **Undock a task into a window of its own.** Drag a task out of the list past the window's edge, press ⇧W, or pick
  *Open in › New window* from its menu (right-click in the list, or More on its page): the task opens alone in a second window (the desktop app) or a popup (the browser), with its
  chat, composer and side panes but no task list, so it can sit on another screen while the main window goes on.
  *Open in › Main window* (or ⇧W) in that window puts it back. Dragging tasks within the list still reorders them.

### Changed

- **A shipped task back in Needs you says why.** When its PR conflicts with its base, a check fails or a reviewer
  asks for changes, the task leaves Shipping for Needs you. Its row used to show only a red PR number, so it looked
  like a mistake while CI was still running. The PR pill now reads "#1507 · Conflicts" (or "2 checks failing",
  "Changes requested", "Fixing conflicts"), Home's Needs you says "Conflicts" in the state's place, and the terminal
  UI's row says the same after the PR number.
- **An agent's own check-ins no longer look like your messages.** When an agent schedules a check-in on itself (for
  example to wait on CI), the task page used to show wisp's note to the agent ("(wisp: this is the follow-up you
  scheduled at 01:11 for 01:26…)") as if you had typed it. Now a run of check-ins is one strip on the page. It shows a
  dot per check-in, and a row each with its time, the agent's note and what came of it (late ones in amber). It also
  shows the next check-in still to come. Click a row to see that check-in's answer; the latest one's answer always
  shows. A follow-up you scheduled yourself stays your message, without wisp's note. The terminal UI and
  `wisp history` show them the same way.
- **Check-ins say what the agent is waiting on.** `resume_later` takes an optional `waitingOn` ("CI on #1502"), and
  wisp asks agents to give it. The strip is then titled "Waiting on CI on #1502", with the count and time span after
  the title.
- **Agents wait on CI when they ask, with nothing to switch on.** An agent that waits on a PR's checks calls `wisp_pr`
  with `wait: true` and ends its turn: wisp resumes it once they finish (or the PR merges or closes), with how they
  ended and the failed checks by name, and the PR card says "agent waits on its checks" meanwhile. `wisp_run` (wait
  on a GitHub Actions run) works on every wisp: the *Follow GitHub Actions runs* setting is gone. Nothing waits
  unless the agent asks, and agents are told to use these instead of guessing a time with `resume_later`
  (ADR-0214).

### Fixed

- **The PR card no longer sits tight under a task's "GB disk" line.** In the task's details column the card now has
  the same 14px above it as every other block there, instead of 6px.

- **Sorting tasks shows a clean line where the task will land.** The line bent down around the row's rounded corners;
  it's now one straight, round-capped line on the edge between the rows.

- **A task's CI run cards no longer read like more PRs.** They sit under a *GitHub Actions runs* heading, each leads
  with a run's play mark instead of the PR card's clock, and a run of the `pr` workflow reads `pr · run #2870`, not
  `pr #2870` under `PR #1507`. Job names drop the shared `quick / ` prefix, a skipped job says `skipped` instead of
  `0s`, Cancel says `Cancel run` (it cancels the run on GitHub), and the run's state leads its line. The cards now
  share the PR card's spacing: icons, names and the Wake row (now *Wake the agent · when this run ends*, which no
  longer wraps) line up on one edge.

## [1.0.0-alpha.39] - 2026-12-12

### Fixed

- **A grid sandbox task's app shows in Preview, Design mode and Watch.** 1.0.0-alpha.38 opened a sandbox task's page as
  if it ran here, but on a grid sandbox (and a task on your wisp Cloud computer) the page said *The wisp on Sandbox is
  too old*, even on the newest wisp: the part that serves the page there wasn't in the set of features a grid box
  runs. It is now, live reload included.
- **Menus, lists and popovers inside a dialog stay open.** Right-clicking a project in the project switcher opened
  Edit project… and Remove project, but the menu vanished as the pointer reached it. Every menu, dropdown list,
  popover, tooltip and small card opened from inside a dialog now stays open until you pick or click away, and
  isn't cut off at the dialog's edge.
- **Clicking a task in the list no longer scrolls the list.** A row you click (or right-click) is already on
  screen, so the list stays where it is; moving with the keyboard (j / k), the palette or a link still brings the
  task's row into view.

## [1.0.0-alpha.38] - 2026-12-11

### Changed

- **The phone apps are no longer called early access.** Settings → General → Phone app, Home's tip, the site and the
  emails wisp Cloud sends now say *Get the iPhone app* / *Get the Android app*: the iPhone app comes through
  TestFlight and the Android app through Google Play, both by an emailed link as before. On a phone, trywisp.dev now
  leads with that phone's own app.

### Fixed

- **A sandbox task's app shows in Preview and Design mode as if it ran here.** A task on a sandbox (any provider) or
  another machine runs its app on that computer's localhost, so its Preview and Design mode showed nothing, or whatever
  you had running on the same port. wisp now opens a port on this computer that reaches the app over the sandbox's own
  link: the page loads, pins, areas, drawing and the console work, and the address still reads `localhost:<port>`.
  The page an agent keeps beside its task (Watch) and a preview in its answer open the same way.
  Live reload comes through too: an edit the agent makes shows without Reload. The sandbox needs this version of wisp
  too.
- **A sandbox task's Shell tab, app output, files and attachments work.** They answered `HTTP 404`: wisp passed only a
  sandbox's task list and commands through, not the rest of what a task's page reads (pictures in its answers, a file
  sent with a follow-up).
- **Shell commands run in Plan mode again.** In Plan mode (a factory's spec station runs in it) every shell command
  Claude Code ran failed before it started ("no such file or directory: …/threads/out/…"): wisp sends long command
  output to a file in its own folder, which Plan's read-only sandbox may not write. That file now goes to the temp
  folder when wisp's folder can't be written, and the command runs.
- **A factory's Checks run your package.json `test` script.** With no test command set for the project and no
  `checks.run`, the Checks station said *no commands* and was skipped, even when package.json has a `test` script. It
  now runs that script (`npm test`, or `pnpm`, `yarn`, `bun run` by the lock file). npm's placeholder script, which
  only fails, still counts as none.

## [1.0.0-alpha.37] - 2026-12-11

### Added

- **See what went into a task's first request.** Turn on *Show what went into a task's first request* in
  Settings → General, and a small chip under a task's first message (*37.1k in*) opens what the agent was sent before
  it answered: the input tokens out of its context window and by part, the instruction files it read (AGENTS.md,
  CLAUDE.md, memory) with their size, its MCP servers and which didn't connect, its skills, agents and tools. Claude
  Code's figures are exact, from its own free `/context`; other harnesses show what wisp gave them. Copy as text puts
  it all in a bug report. The TUI shows the summary under the first prompt and the whole of it on **c**;
  `wisp show <id>` prints the summary and `wisp show <id> --context` the whole of it (`--json` as stored). Off by
  default.
- **Voice in the prompt box.** Turn on Settings → General → Voice and a mic sits left of Send in New task and every
  reply box (Chrome, Edge, Safari, the desktop and phone apps). Press it and speak: the box turns into a live wave.
  Press stop and what you said is cleaned by your own harness on its fastest model (punctuation in, "um" and false
  starts out, misheard file names put right), then typed where the caret was. Nothing is sent until you press Send,
  and "Use what I said" puts back the words as heard. Settings → Voice → Cleaned by picks the harness, or turns
  cleaning off. The Android app's mic works the same way now (ADR-0209).

### Changed

- **Design mode always has a way out, and Update is a small icon.** The stage's own bar ends with ✕ (Leave Design),
  so closing never depends on the narrow chat column's head having room under the window buttons and the sidebar's
  bar. The top bar's Update button is now an accent icon; the version is in its tooltip.
- **A cleaner trywisp.dev.** The home page drops the "Open source · MIT" pill and the "New" tags, gets a quiet
  backdrop of violet dots over the logo's teal and violet, and offers Wisp Agents Cloud under the download as an
  address bar (grid.trywisp.dev, Open): no install needed. The docs' header shows the logo and "Docs", its search box
  sits in the middle, and its scrollbars are thin and plain.
- **Subagents show where they were handed off.** When an agent delegates, the *Handed off to …* step in its feed
  carries the subagents: their faces, a count by outcome (*1 working*, *1 signed out · 1 done*) and the longest run's
  time. It opens by itself while one is running or went wrong, with a live line and time per subagent, and folds
  when they're all done; a click opens a subagent's task. The card at the bottom of the task is gone. On the
  desktop, the web app and the phone apps.

- **A task row names its project in two letters.** The small coloured dot before a task's title is now its project's
  two letters (billing-api → BA, wisp → WI) on a square in the project's colour. A task in no project keeps the dot.
  The same letters replace the dot everywhere a project showed one: Home, the task's head, the project picker, ⌘P,
  ⌘K, the Projects sheet and Edit project.
- **A task in several projects shows them all.** When a task also works in a second project's folder, its badge has
  that project's colour stacked behind it and its tooltip names every project. The task page lists each with its
  letters, and filtering the list (or Home) to the other project now finds the task: it only matched the project it
  started in.
- **Every new project gets its own colour.** Adding a project picks the colour the fewest projects have, so projects
  no longer all start violet. Change it in the Projects sheet or in Edit project.
- **See the subagents a task delegated.** A task that handed work to subagents shows a fork mark and how many on its
  row. Click it to list them under the task, the ones asking you first, then the ones working, then the finished
  ones. Click again to fold them.
- **No more ALPHA pill in the site's header.** trywisp.dev and its docs show just *Wisp Agents* beside the logo; the
  home page still says it's in alpha under the headline.
- **Long diffs in an answer are short now.** A file's diff in an agent's answer shows its first 18 lines under a fade
  with *Show N lines*, like a document does, and *Show less* folds it back. The chevron in the file's head
  collapses the diff to that one line. On the desktop, the web app and the phone apps.

### Fixed

- **A subagent that failed no longer reads Done.** A delegated run that found its harness signed out, hit a limit,
  was refused or got blocked showed *Done* in the task's subagents and *Finished* on its task card. It now names what
  happened (*Signed out*, *Hit a limit*, *Refused*, *Blocked*, *Failed*), in the feed, the Team tab and the card.
- **Fix conflicts works right after a turn ends.** Clicking it the moment the agent finished could say "Could not
  start the fix: try again in a moment", because wisp still counted the task as working. It now checks, as Ship does.

- **A workflow's critical path no longer runs through a skipped step.** In the Debug panel's Timeline, a step that
  was skipped could show as the end of the path (`a, b, c` where `b` never ran), depending on how quickly the run
  recorded the skip. A skipped step now ends when its last need ended.

- **Chat mode answers have a summary on the task list again.** An answer in Chat mode has no hero card, so the task
  list showed no line under its title, and Continue on… carried no summary. The row now shows the answer's opening
  sentence. Agents in Chat mode are also told to open with the outcome, to name the task with a topic, and to end with
  that outcome, not a note about a background job, when they're woken after answering.
- **A task keeps its prompt as a title only until an answer names it.** When the first answer gave no topic (it asked
  a question first, or its agent left the topic out), the task kept the first line of your prompt as its title for
  good. Now the first later answer with a topic names it. A title a topic already gave, or one you set, stays.
- **Agents list what's left for you as a question.** An answer that left you something to decide or do now ends with
  a question block, so you answer with one tap, on the phone's notification too. When an agent reads another task,
  a run of its own scheduled CI check-ins is one line in the task's requests, not 50.
- **Chat mode answers say how they ended.** Agents in Chat mode now give their answer a status (done, partial,
  blocked, info). The task list and the notification show it again: a notification reads ✅, 🟡 or ⛔ instead of 📝
  for every chat answer.
- **Regenerate title names what you asked, and never an error.** It weighed late follow-ups like "merge when green"
  and wisp's own CI check-ins, so tasks became "Merge PR #1393 after CI passes". It also saved a harness's sign-in
  error as one task's title. Now it names the task after your first ask, unless the work moved on. It refuses an
  error or a sentence as an answer, and it asks another harness when the task's own can't answer, such as when its
  model is gone.
- **Agents in Chat mode follow the same answer rules as in Cards.** Chat mode lost the rules about what an answer must
  show: the next ship step, a live preview and screenshots for UI work, a checklist for a release. It also said to
  open with a hero card and not to use one. Both modes now share the rules, with two new ones: say each thing once
  (no "next" that repeats a button), and when you'll check CI again, say what passed and what is still running. A wisp
  block that only names the task no longer shows as raw JSON in the middle of a chat.
- **`wisp trigger add` does what the triggers guide says.** `--from`, `--no-drafts` and `--no-forks` were refused
  ("doesn't take --no-drafts"). A trigger added in a repo didn't watch it, so an issue or review trigger never
  polled, and the only sign was a line in the server's log. `wisp trigger add my-reviews pr.review_requested
  --reviewer me` was refused for having no prompt. Now the trigger watches the repo you add it in. A review or red-CI
  trigger with no prompt asks what the app's New trigger asks, and a review runs in Plan. `wisp trigger add --help`
  lists the flags.
- **A `wisp create` setup works for your teammates.** The file it writes named the repo by this computer's project
  name, so a teammate who cloned the repo and ran `wisp apply` got "no project named …" and nothing applied. The file
  names no project now: each wisp's triggers watch the checkout the `.wisp/` folder is in. The software factory
  guide's working-hours example is fixed too (`days: [mon, tue, …]`, a list).
- **Your phone sees one wisp again.** A second wisp on your computer started from a copy of its wisp folder (same
  sign-in, same computer) took turns with it on the grid. The phone's task list was sometimes empty, a follow-up you
  had sent came and went, and a finished task notified you more than once. The grid now keeps the wisp that connected
  first, and tells the copy another wisp is connected as this computer. The copy tries again after that wisp stops.

## [1.0.0-alpha.36] - 2026-12-10

### Changed

- **A slimmer bottom bar in the phone apps.** Tasks, Crew, Stuff and Computers are icons only now: Android's bar is
  64 dp (was 80), the iPhone's tab bar 44 pt (was 49). Screen readers still read each name, and the Android rail and
  the iPad sidebar keep their labels.

### Fixed

- **A sandbox task's page is no longer blank.** A task sent to a sandbox showed an empty page, and was missing from the
  list, once its sandbox had gone to sleep: wisp only watched it, which never wakes it. Opening the task now wakes its sandbox and
  the conversation shows a few seconds later; the list alone still never wakes it. A start that the opener gave up on
  half-way no longer leaves a cloud box stuck "starting" on the grid.
- **A follow-up no longer throws the conversation to the top.** Sending one hid the task's earlier turns, leaving the
  page on your new message at its top until you scrolled (then it jumped to the bottom). The earlier turns now stay,
  and the view stays at the end as the answer streams in, in the desktop app, the browser and on phones.

## [1.0.0-alpha.35] - 2026-12-10

### Added

- **Sandboxes start while you type.** Turn on Settings → Computers → Sandboxes → *Make a sandbox while you type*: with
  Sandbox picked in New task, a sandbox starts and gets your project on your first key, so Send starts the task in
  seconds instead of waiting for the box to boot and the code to copy (81 s on wisp's own repo). It holds one of your
  sandboxes until you send, or for 10 minutes (ADR-0202).
- **Regenerate a task's title.** The task's More menu has *Regenerate title* under Rename: the task's own agent reads
  what it was asked and answered and writes a short new title (a few seconds, one small run). Also
  `wisp runtime retitle <id>` and the `runtime_retitle` MCP tool.
- **Keep a sandbox task when its sandbox is deleted** (`sandbox.keepTasks` in Settings, off by default). Mark done's
  *Remove its sandbox*, and Delete in Settings → Sandboxes, first save the task on this computer: its turns, its
  transcript, the agent's own conversation and the work it didn't push. It stays in your list. A reply to it makes a
  new sandbox with that work and the task, and the agent picks the same conversation up (Claude Code and Codex; any
  other harness gets the earlier turns as a hand-off note). From the CLI, MCP or a channel a follow-up reopens it the
  same way. If the task can't be saved, the sandbox stays and the drop says why.
- **Debug a workflow, trigger, factory or crew member.** Every workflow run now keeps a trace of each decision and
  what it read. `wisp workflows why <run>` says why each step stands where it does (a skip and what its `if` or
  `foreach` read, an empty read and the output schema that would fix it, a step waiting on your answer);
  `inspect` shows what a step was sent and gave, `timeline` the waits and the critical path, `replay --spec` what an
  edited workflow would do with the recorded outputs (no agent), `test` runs flow tests with no agent, `diff` compares
  two runs, `rerun --from <step>` starts again keeping what came before, `run --pause <step>` holds a step's prompt
  for you to read first, and `export --format otlp` writes OpenTelemetry spans. `wisp run` warns when a step reads a
  field its source can't give. `wisp trigger why <event>` says what each trigger would do with an event or why not;
  `wisp factory why <run>` tells a factory run round by round; `wisp crew explain <member>` says what a member's next
  job runs with and why it takes no work. Each is an MCP tool too (`workflows_why`, `automations_trigger_why`,
  `factory_why`, `crew_explain`, …). In the app, **Debug** on a workflow run's board opens a panel beside it (a sheet on a
  phone) with *Why*, *Timeline* (each step's wait then work, the critical path) and *Step* (what it read, who read it,
  the prompt it was sent, *Rerun from* that step); *Ask an agent* starts a task that reads the run with these tools and
  proposes a fix. A factory run's menu has *History*, its rounds one line per station.

### Fixed

- An agent asked about a workflow run another task keeps (`workflows_status`, `workflows_why`, …) was told "no
  workflow run … (no task keeps it)": an agent may not read that task, nor list every task's. wisp now finds where the
  run is kept itself, so *Ask an agent* on a run's Debug panel (and any agent given a run's id) can read it.

- **Dragging a task to reorder it drew a rounded box under the pointer.** The browser's snapshot of the row is gone:
  the row you drag dims in place and the accent line shows where it lands. Same for project chips and toolbar items.
- **A dragged task could never reach the bottom of its section.** A drop always landed *before* the row under it, so
  with two tasks the first could not go last. Dropped on a row's lower half it now lands under it (the accent line
  moves to that row's bottom edge); project chips and toolbar items split left/right the same way.

## [1.0.0-alpha.34] - 2026-12-09

### Changed

- **Drag the phone's side panel up to make it full screen.** The Terminal, Shell, Changes or PR panel grows to the whole
  screen when you drag it up, from its handle or from inside it, on Android and iPhone. Full screen it has a ✕ at its
  top left to close it, and a drag down takes it back to its usual size.

- **Free up space shows its folders going.** Remove on a group (merged PRs, Done tasks, crew jobs, folders no task knows) no longer makes the row vanish with only a toast: the row stays and lists its folders, ticking each one off as it goes with the one being removed now marked, and says how many are left and how much space (*3 to go · 1.2 GB left*). When it ends it says what it freed (*Freed 2.0 GB · 8 folders*), and any folder a task took back, then leaves. Settings → Worktrees' *Cleaning up: 3 of 8* no longer goes past its total when a second Remove comes in while one runs.

### Fixed

- **The Terminal's last line hid under its key row, and lost its place when the panel changed size.** The key row that
  floats while the terminal has the focus now has room kept for it, and a terminal following its output stays on its
  prompt when the panel grows or shrinks.

- **Scrolling the Terminal on a phone dragged its sheet shut.** The side pane's sheet only checked whether its own body
  was scrolled, but the Terminal (and other panes with their own scroller) scroll in a box inside it, so a swipe down to
  read back through the output pulled the sheet away, and a full-screen program's swipe did too. A swipe in a scrolled
  box, or one the terminal hands to its program, now scrolls and leaves the sheet where it is.

- **Apps opened from My Stuff can use wisp, not only pinned panes.** An app that calls wisp (Agent board's tasks and
  crew) now gets answers in My Stuff's app window on the desktop and on the phone's app screen too. Before, it waited
  for good on its first call. Its first call you haven't allowed yet shows the same Allow card pinning does, as a
  dialog over the app; writes still wait for your click on their card.
- **Allowing an app no longer comes back as "Some access not allowed".** The grant reached the page masked
  (`••••`), so the pane went on asking and refused what you had just allowed until the item was saved again.
- **The Allow card lists what the app asks for again.** A style meant for the task view's Show all hid the
  card's list, leaving only "Allow … to:" and the buttons.
- **Apps in My Stuff open in the phone app.** Opening one showed a blank screen: the phone loaded the app at its own
  `localhost`. On a computer you reach over SSH the app now opens full screen through the tunnel, keeping its saved
  data between opens. On a wisp Grid computer or box it opens in the in-app browser, signed in to that app's address
  only. A computer shows an app you launched even with *Show local pages in previews* off. Where it can't open, wisp
  copies its address and says where it runs (ADR-0199).
- An agent's My Stuff card in an answer opens the thing itself: Launch runs the app in its window (Open shows a doc, a picture), instead of only going to My Stuff.

## [1.0.0-alpha.33] - 2026-12-09

### Added

- **Sandboxes on your own Docker, without a wisp Grid account (off by default).** With the `sandbox.byoc` setting
  on, add a Docker (or Podman) destination (`sandbox.dest.add`, then `sandbox.dest.setup`) and `/sandbox` starts
  its tasks in a container on this computer. The container gets no secret when it is made: once it is up, wisp hands
  it its sign-ins and env vars directly. On macOS and Windows a Docker sandbox is a clean environment, not isolation
  from this computer, and says so. Agents can list destinations and start sandboxes on them, but can't add or
  remove one. Settings, the CLI and cloud providers follow (ADR-0192).
- **Sandbox images and safer sandboxes on your own accounts (off by default).** The published sandbox image
  (`ghcr.io/wispagents/sandbox:slim`, `:latest` with a browser) starts wisp as an unprivileged user, and on Docker
  Desktop and OrbStack fences off this computer first. A project of any size reaches a sandbox in 16 MiB pieces,
  checked when they arrive. A sandbox can serve its own TLS, and wisp then trusts only that sandbox's certificate.
  A sandbox's wisp keeps other processes in the box out of its memory, and refuses to start without its claim
  (ADR-0192).
- **Sandbox destinations from the command line and `wisp.yml` (off by default).** `wisp sandbox dest add|setup|test|ls|rm`
  manages where sandboxes run on your own accounts (keys typed hidden or piped, never arguments), `sandbox_destinations:`
  declares them in `wisp.yml` with `${secret:NAME}` keys, and `/sandbox @aws-work …` picks one from New task, the TUI or
  an agent (ADR-0192).
- **Start a sandboxed task from your phone.** `/sandbox …` on a computer the phone reaches makes the sandbox on that
  computer's destinations (or its grid), and the task now lists under that computer with the Sandbox pill and opens
  there. Before, it opened on "This task isn't here" and never showed in the list (ADR-0192).
- **Sandboxes from your wisp Cloud box (off by default).** With `sandbox.byoc` on in your cloud wisp, it makes grid
  and cloud-destination sandboxes and keeps them, so the phone starts and opens sandboxed tasks there as on a
  computer. Turning the switch restarts the cloud wisp once (a few seconds). Docker destinations stay on computers.
- **Sandbox destinations in Settings and New task (off by default).** Settings → Sandboxes has the *Sandboxes on your
  own accounts* switch (Settings' search finds it there), and with it on lists where sandboxes run
  (Set up, Test, Make default, Remove), Add destination walks through a provider and its setup, and New task's Run on
  picks where a sandbox goes, the pill naming it (Sandbox · aws-work); the TUI's Ctrl-K `/sandbox` does the same
  (ADR-0192).
  A launch's first step names where it is made (*Making your sandbox on sbx*), the default destination too.
- **Sandboxes in Docker Sandboxes on this computer (off by default).** With `sandbox.byoc` on and Docker Sandboxes
  (`sbx`) signed in, add a Docker Sandboxes destination and `/sandbox` runs the task in a microVM on this computer,
  with none of this computer's files, skills or MCP servers in it (ADR-0192).
- **Sandboxes on your own Cloudflare account (off by default).** With `sandbox.byoc` on, add a Cloudflare destination
  with an API token, set it up once (it uploads a small router Worker), and `/sandbox` runs the task in a Cloudflare
  container in your account, ended at its deadline even with your computer off (ADR-0192).
- **Sandboxes on your own Vercel team (off by default).** With `sandbox.byoc` on, add a Vercel destination with an
  access token, set it up once, and `/sandbox` runs the task in a Vercel Sandbox microVM in your team, ended by Vercel
  at its deadline (ADR-0192).
- **Sandboxes on your own Azure subscription (off by default).** With `sandbox.byoc` on, add an Azure destination
  with a service principal, set it up once, and `/sandbox` runs the task on Azure Container Instances in your
  subscription, with no managed identity, reached only through the certificate it makes (ADR-0192).
- **Sandboxes on your own Google Cloud project (off by default).** With `sandbox.byoc` on, add a Google Cloud
  destination with a service account key, or this computer's gcloud sign-in, set it up once, and `/sandbox` runs the
  task on Cloud Run in your project. Each sandbox runs as an account with no access to your project (ADR-0192).
- **Sandboxes on your own AWS account (off by default).** With `sandbox.byoc` on, add an AWS destination with an
  access key, or a profile from `~/.aws` (SSO included), set it up once, and `/sandbox` runs the task on ECS Fargate
  in your account. wisp talks to AWS directly with your keys; each sandbox opens its port to this computer only, has
  no AWS identity inside, and is trusted by its own certificate (ADR-0192).
- **A task's Resources.** Under a task's tokens and context, a line says what it takes on this computer: memory, CPU
  and disk. Click it for a card like This computer's: its processes (stop any of them; Stop task for the agent itself)
  and what it left running, its folder and build output (delete the build output), and the commands it ran.

### Changed

- **Sandboxes start much faster.** A sandbox now clones the project from its origin and only your local commits and
  uncommitted changes travel (a few KB instead of the whole history), packed while the sandbox boots. On the wisp
  repository the carry drops from 258 MB and 51 s (over the 256 MB limit, so it couldn't start at all) to 5 KB. A
  private origin the sandbox can't reach falls back to sending the current branch.
- **New tasks can start without waiting for their worktree.** Turn on Settings → General → *Make a new task's worktree
  while you type*: after a moment of typing in New task, its project's worktree is made and set up, and Send takes it
  at once instead of waiting 1.6 s (5.3 s for 1 task in 10) for it.
- **Ledger mode replaces the Chat mode switch.** Settings → Chat now has **Ledger mode** (cards, each turn ending with a
  report), off by default, so tasks stay a chat unless you turn it on; your current choice carries over. The task's
  **⋯ → Zen mode** is now **⋯ → Ledger mode** (**Ctrl+.**): it switches that one task between chat and ledger, kept on
  the task across devices, and the agent ends its turns with or without a report to match.
- **Polished macOS `.dmg` installer.** The disk image now opens as a compact toolbar-free 600×340 window with a Retina
  background, a custom `wisp` volume icon, and large icons laid out left-to-right (`wisp` → `Applications`) with
  drag-to-install guidance.
- **Design mode is on by default.** The Design button shows in every task's head on the desktop and the web; switch it
  off in Settings → General → Design mode. Devices stays off by default.

### Fixed

- **A task in a sandbox said it ran on This computer.** The open task's details read only the row's own machine, which
  a row from another wisp never has, and a sandbox's wisp calls itself This computer. They now name the machine as the
  task list does: Sandbox, or the other computer's name. In the TUI, `/machine`, the sidebar and the status bar said the
  sandbox's task title; they now say *Sandbox · sbx*.
- **Tasks in a repo with `.wisp/` history start 30 s sooner.** The `wisp-history` MCP server each run gets sent the
  run's agent token on its health check, wisp answered 403 and the server waited 15 s for it, twice, so Claude Code sat
  30 s before its first turn (every task and subagent in such a repo). The health check now goes without a token: the
  server answers in milliseconds.
- **Long tasks open about twice as fast.** Opening a task now builds its latest turn first and the earlier turns
  shown with it right after, instead of all of them in one frame, and a closed popover (the reply box's Delegate
  panel with all its delegates) is no longer built until you open it. A task with 27 turns and 84 subagents opened
  in ~580 ms with a ~450 ms frozen frame on a 4× slowed CPU; now ~240 ms, with no frame over ~90 ms. Your kept
  reading position, Find and Show earlier turns still see every turn.
- **Design mode's header is clean.** In the Mac app with the task list hidden, the titlebar's buttons (the avatar) no
  longer sit on the head's first button: the head clears their real width. When the chat beside the stage is narrow,
  Changes, Ship and Done fold into ⋯ (Done keeps its E key) and the panel toggle, which did the same as Design, steps
  aside. The head and the stage's bar have no boxed buttons left, and Undock is an icon of its own instead of a second ↗.
  The titlebar's buttons floating over the head (the list hidden) sit on the title's line, and a line now parts the chat
  from Design's stage, lit while you hover the edge you drag to resize them.
- **Changes moved from the task's head to its details.** Changes +n −n now sits under the branch, before the tokens and
  the context, and a click still opens the Changes pane (so does `D`); the head keeps Ship, Done and ⋯ beside Design.

### Fixed

- **Clicking a turn in the task ledger scrubber always scrolls to it at the top of the view.** Jumping from the scrubber (or via
  `ArrowUp`/`ArrowDown` and ledger `j`/`k`/`[`/`]`) now pauses bottom-follow before the view settles instead of snapping back to
  the latest turn, aligns the opened turn to the top of the viewport (clear of any pinned header bar), and scrolls virtualized
  ledgers (>200 turns) directly to the target row's measured offset so off-window turns mount and reveal in one step.

## [1.0.0-alpha.32] - 2026-12-08

### Added

- **Reorder tasks to put them first in Needs you, Working, Scheduled and For later (GUI and TUI).** Drag rows inside
  each section or use the hover-only **Move to top**, **Move up** and **Move down** buttons on desktop (`⇧T`, `⌥↑`/`⌥↓`,
  `⇧U` to reset; also in the row/long-press menu on desktop and phone, and `T`, `K`/`J` or `Alt-↑`/`Alt-↓`, `U` and
  `Ctrl-K` in the TUI). Order syncs across computers via `runtime.taskOrder` and is ignored in **Done** and **Archived**.
- **All computers in the TUI.** In Ctrl-K, `/machine` → *All computers* shows this computer's tasks and every linked
  machine's in one list, as the app does; a task on another machine says which first. Replying, stopping or marking
  one done goes to the machine it runs on; a new task starts on this computer.
- **Mark done from the TUI with `e`.** In the task list or an open task, `e` marks the selected task done, as `E`
  does in the app; `e` again reopens it. A task still working says so and is left alone.
- **Switch computer or project from the TUI with one shortcut.** In Ctrl-K, type `/machine` or `/project` (Tab
  completes it) and pick one: the TUI moves to that computer, or its list shows that project alone. `/task` finds a
  task. The list's second line says which project and computer it shows.
- **wisp for Chrome.** Point at anything on a web page (an element, an area or the whole page; the wisp button,
  ⌥⇧W or right-click) and start a task about it from wisp's own New task box, right beside what you picked: the
  agent gets the element's selector, HTML, styles and a screenshot. A card in the corner follows the task, opens it in
  wisp, and can reload the page when it's done. Turn it on in Settings → Chrome, add it from the
  [Chrome Web Store](https://chromewebstore.google.com/detail/wisp-for-chrome/pnminmohebafbidjhichmlomijbphckd) (each
  wisp release updates it there), and allow the browser once in wisp when it shows the same code.

### Changed

- **Faster task feed, scrolling, task switching and streaming.** Scrolling a 5,000-task list, flinging on a phone,
  stepping with `j`/`k`, switching between open tasks and following a live answer do far less script, layout and DOM
  work (zero long tasks while scrolling, flinging or streaming an answer at 4× CPU throttle; up to 55% faster p95 task
  switches and 75–80% lower worst-frame spikes). Virtual list offsets update incrementally, Markdown parses streaming
  answers block-by-block, collapsed tool steps defer output masking until opened, and first-screen JS is 3.1 KB smaller.
- **The TUI's task list matches the app's.** The same sections in the same order (Pinned, Needs you, Shipping,
  Working, Scheduled, For later, Done, Archived), with Done and Archived folded until opened, subagents under their
  lead, and each task's project and PR number on its second line.

### Fixed

- **Quitting the desktop app and opening it again at once no longer says "wisp can't start".** The old server still
  held its home for a second or so after its port closed, and the new one refused to start. A start now waits for a
  server that is stopping (or still starting) to let go, up to 10 s; one that is serving is still named at once.

- **Ask near the limit works when clicking an answer's suggestion or reply.** Clicking an action reply, a question
  option on a finished task, a `next` suggestion (`⌘`-click), a graph action, an app offer, or Retry / Send comments /
  Continue on… when that agent's usage limit has passed now shows the hold row (**Send anyway** / **Wait until …**)
  in the reply box (or a toast with **Send anyway** for card/dialog actions) and reverts an action button from *Sent*
  instead of failing silently with no feedback.
- **Open in Claude Code (T) follows Settings → General → Take over in.** Set to iTerm, Terminal, cmux, Ghostty or a
  custom command, it resumes the task's conversation in that app, not the Terminal tab. In wisp (the default), a
  phone, a page through the grid or a tunnel, a linked computer's task and a terminal task keep the Terminal tab; an
  app that can't open says why and the Terminal tab opens instead.
- **The `/` and `@` menu opens at the caret.** Right under the line you're typing in New task, right over it in a
  reply. On a phone it stays on screen: it flips to the side with room and shrinks above the keyboard.
- **Cancel a task that's still starting in a sandbox.** While its sandbox comes up (or waits for Claude's sign-in),
  the launch page has **Cancel**, and right-clicking its row in the task list (long-press on a phone) offers Cancel.
  The launch stops and the sandbox it made is deleted, so it no longer holds one of your sandboxes. Before, a launch
  could only be dismissed once it had failed.
- A task started with no folder picked no longer shows a lone "📁 in" with nothing after it in its details column.
- **Antigravity tasks get wisp's tools.** An Antigravity (`agy`) task can now delegate to subagents, ask you a
  question, save to My Stuff, tag itself and use your connectors, like Claude Code and Codex tasks. Before, its agent
  was told about `delegate` and `ask_user` but never had them. wisp hands them to `agy` for that run only and never
  writes your agy config.
- **Design mode: the stage bar lines up with the task head.** The bar over the page or device was 44px tall beside the
  task's 60px head, so their bottom lines were 16px apart; both are 60px now.
- A follow-up that interrupts a running task no longer removes the agent's last message from Chat mode: the turn
  shows *Interrupted* under that message instead of in its place. A failed turn keeps its last message too.
- A task's conversation no longer jumps while the agent writes (the desktop app and Safari): the answer streaming in
  pulled the page up by its paragraph several times a second, and a whole screen as the turn finished. *Show all N
  lines* on a step's output keeps that output in view when it arrives instead of jumping to the end, and clicking Copy
  or another button that opens nothing keeps following the end.
- Reloading a task puts you back where you were reading, instead of at the end, when the page's own scroll while it
  laid out was taken for yours.

## [1.0.0-alpha.31] - 2026-12-07

### Added

- **Secrets from 1Password, and secret requests from agents** (Settings → Secrets, off by default). Store `op://vault/item/field` references instead of keys; wisp reads them through 1Password's `op` (the desktop app, or a service-account token on a headless box) only when it starts a process. An agent can ask for a secret with the `secret_request` tool: the task shows *Asks for NAME*, you type it or pick a 1Password item, and the agent gets it as a private file and in its environment. The value never lands in the task's history, logs or shares: whatever the agent prints of it shows as `[secret NAME]`. Also `wisp secret ls|status|provide|decline` and `wisp secret set NAME op://…`.
- **Keep agents running between follow-ups** (Settings → General, off by default). A task's agent stays up after its
  answer and takes your next message at once, instead of starting again and reconnecting its MCP servers each time
  (1.7 s or more before Claude Code says anything, measured). It stops when you mark the task done, archive or delete
  it, when it waits on a scheduled follow-up, or when a follow-up changes its model, mode or account; at most 8 stay
  up. A follow-up that interrupts a running turn keeps it too. Claude Code first; the other harnesses follow.
- **Live guest links.** Share one task with someone who has no wisp account: ⋯ → *Share with guest…* makes a link on
  your computer's grid address that opens the task live, redacted, in one browser for 24 hours. What the guest writes
  waits above your reply box as a Request; *Send* runs it as your follow-up, *Dismiss* drops it. *Stop sharing*, a new
  link, or archiving the task ends it at once. Off by default: Settings → General → *Live guest links* (needs a wisp
  Grid sign-in). Also `wisp share guest`, `guest-of`, `guest-stop`, `request-send`, `request-dismiss`.
- **Design mode (off by default: Settings → General → Design mode).** Design in a task's head opens the task's app
  beside a narrowed chat, with the task list hidden, or in a window of its own (Undock, Dock). Pin, Area, Draw and
  Shot put numbered notes on the page. Each note carries a screenshot, its markup and styles, and all of them go to
  the agent as one round. A pin is red while it's a draft, accent once sent and green once the agent has answered.
  The preview has a URL bar, back, forward, reload, Open in browser, sizes (desktop, laptop, tablet, phone, custom,
  rotate) and a console with errors and failed requests. Agents drive the same preview with `wisp_preview` (suggest
  opening it, go to a page, reload, set the size, read the logs, run, stop, attach a server). Apps in My Stuff open
  in Design mode from their card in a chat or from their menu (*Edit in Design mode*). ADR-0182.
- **Devices in Design mode (off by default: Settings → General → Devices).** The stage's menu shows the app,
  any iOS Simulator (a Mac with Xcode and Node), and any Android emulator or USB phone (adb from Android Studio), live,
  booting it if it's off. Click to tap, drag to swipe, scroll, and type or paste on it. The bar has Home, Back
  (Android), Rotate, and controls for light or dark appearance, a mocked location, a test push (a notification on
  Android), granting or revoking a permission, and opening a link. Pin, Area and Shot work on the device and name the
  element under the mark. wisp fetches serve-sim and scrcpy-server (pinned, checksummed) the first time. ADR-0188.
- **Agents drive devices too: `wisp_device`.** An agent lists and boots devices, puts one on the task's Design stage
  for the user to watch, reads the screen as a screenshot and as its elements, taps an element by its words, swipes,
  types, presses keys and buttons, sets dark mode, location, pushes and permissions, opens links, launches apps and
  reads the device's logs. The new `wisp-design` skill tells agents how to check their UI work on a device or in the
  web preview. ADR-0188.
- **iPhone app in early access on TestFlight.** Ask from trywisp.dev/app.html#phone or Settings → General → Phone app
  and the TestFlight link is emailed at once (and shown on the page); everyone already on the iPhone waitlist gets it
  too. Each new build reaches early access without anything done by hand.
- **iPhone app: notifications arrive with wisp closed.** When a task finishes or asks you something, your iPhone
  shows it even when the app is in the background or closed (iOS 17 or later, signed in to wisp Cloud). Settings →
  Notifications says whether yours do. A note is never shown twice.
- **iPhone app: Continue with Apple.** wisp Cloud's sign-in on the iPhone offers Apple first, then GitHub and Google.
- **iPhone app: SSH computers** (off by default: Computers → *SSH computers on this phone*). Add a computer you
  reach over SSH and the iPhone opens its wisp through its own tunnel, as the Android app does: the phone's key first,
  your password once (then the phone's key is added there), host keys checked, wisp started there if it isn't. The
  tunnel stays up while wisp is open and for the short time iOS gives it in the background, then reconnects when you
  come back. *Copy this phone's key* in a computer's ⋮ is for one that takes no password.

- **Messages between tasks** (off by default: Settings → *Messages between tasks*). An agent in one task can leave a
  note for another of your tasks with `wisp_message` (any harness: Claude Code, Codex, opencode, …). It waits in that
  task's queue and runs when the task is free, marked as from the task that sent it, with a link back; that task's
  agent answers the same way. Two agents can't keep answering each other: at most 10 messages an hour between two
  tasks, and a task stops sending after 3 turns in a row driven only by messages, until you say something.

### Fixed

- **iPhone: a wisp Grid on your Mac signs in.** *Use your own wisp Grid* took `http://….localhost` (a grid run with
  `wisp grid dev`), but iOS refused plain http to a subdomain of localhost, so sign-in said it couldn't reach the grid.
  The app now allows it, as the Android app already did; every other address stays https.
- **Desktop app: a file attached to a follow-up shows up.** In a task, `+` → Attach files and a pick could leave no chip
  under the box, and Attach greyed out until a reload: the picker's hidden file field wasn't in the page, and the app's
  webview could drop it while the dialog was open. It now stays in the page until the pick, and a dialog closed with
  no pick always frees Attach again.
- **A cloud computer no longer restarts for ever after an update.** Before upgrading its database, wisp copied the
  whole database once for every part that had an upgrade, so an update touching several of them made several full
  copies before wisp could answer. On a large cloud computer that outlasted the start window: wisp was stopped mid-copy
  and started again, over and over, and each cut-short copy stayed on disk until it filled. wisp now makes one copy per
  start, writes it under a temporary name until it's whole, and clears copies left by an interrupted start.
- **Home's Needs you matches the sidebar.** It counted every project while the list showed the one you picked, plus
  pinned tasks and each run of a compare task, so Home could say *5 of 19* over a much shorter sidebar section.
- **Phones: *Use your own wisp Grid* when signed out.** The signed-out Computers screen offered wisp Cloud's
  providers and SSH, but no grid of your own: that link was only in the sign-in sheet, which the bar's + no longer
  opens once SSH is on. The screen now has the link, and it opens the sheet at the grid's address.
- **A turn's rollback is kept on a busy machine or a big repo.** wisp keeps a checkpoint of the folder just before
  each turn so you can go back to it, but gave that only 3 seconds. On a slow disk, a large repo or a loaded machine
  the turn ran without one, and going back said *"This turn ran before checkpoints were kept"*. It now waits up to
  30 seconds, and when one still can't be kept the server log says why.
- **A task you mention in a prompt is a link again.** A sent prompt showed `@[Title](wisp:<id>)` as raw text; it now
  shows `@Title` as a chip that opens that task (a crew member's opens them, My Stuff's opens My Stuff), as v1 did.
  The terminal UI shows `@Title`.
- **Crew: an edit's *Also starts when* chips save.** Picking A task finishes, I mark a task done or CI fails on a member
  and pressing Save changed nothing: the editor sent the chips beside the member's hand-offs, and the computer keeps
  only the hand-offs when both come; the chips also never showed as on, so a saved one looked lost. They now go as the
  member's wakes, on every frontend, and a new member's chips are kept too.
- **Phone apps: the crew editor is a full-screen dialog.** Close, its title and Save sit in the top bar, the face sits
  beside the name, the step tabs fit, and Back and Next at the bottom never scroll sideways (Save was cut off at the
  edge). Editing a member no longer opens the keyboard; adding one still starts in Name. In landscape the header shrinks
  so the form keeps its room.
- The CLI printed only the first six lines of a long answer, with no sign that it had cut the rest: `wisp devices agent … ui`
  showed 5 of a screen's 17 elements. An answer in words now prints whole, and a long field says how many lines it hid.
- A My Stuff app that's running shows its new version as soon as it's saved again (reload it), on the same address.
  It kept serving the version it was launched with until it was stopped.
- An image sent with a message shows whole in the chat. A wide, short one (a design note's shot of a heading) was
  cut to its middle, which was often blank page.
- **iPhone app: the edge swipe back follows your finger, Animations on or off.** With Settings → General →
  *Animations* off (or iOS's Reduce Motion on), swiping from the left edge still went back but the page stayed put
  until you let go. The page now tracks your finger as iOS's own back swipe does; let go before halfway to stay, past
  it to go back. With animations off the release lands at once instead of sliding. Android's predictive back is
  unchanged.
- **Mark done no longer turns the page blank** when the list shows tasks from all computers. wisp then opens the next
  task that needs you, and when that task was on another computer it was looked up on the wrong one: an empty page
  with no way back. It now opens on its own computer. The same fix applies to Mark unread, on the Android app, the
  iPhone app, the web app and the desktop app.
- **A task that can't be found shows where to go, not a blank page.** Opening a task wisp can't find (deleted, on a
  computer that's gone, or a stale link) shows its short id, says it may be on another computer or deleted, and offers
  Back (To tasks on the desktop). While a task is still loading you see its placeholder, as before. On the Android
  app, the iPhone app, the web app and the desktop app.
- **Android app: notifications now arrive when a task finishes, asks a question or waits on an approval**, whoever
  started it (the Mac, an agent, a channel or the phone). The phone used to post only when the computer's own
  *desktop* notifications switch was on, which is off by default. Settings → Notifications → *Notifications on this
  phone* is now this phone's own switch, on by default; Android's notification permission still decides.
- **iPhone app: notifications.** It had none: a task that finishes or asks now posts a notification while wisp is
  open, and tapping it opens the task; coming back to a task that finished meanwhile posts no note over it. It asks
  for the permission the first time you start a task from the phone, or from Settings → Notifications. Once wisp is
  behind, iOS pauses its page within seconds, so notes wait until you open it again: the iPhone app has no push yet,
  and Settings → Notifications says so.
- **Zen mode no longer blanks a running task.** It hid every message until the answer came, so a running task (or a
  stopped one with no answer) showed only your prompt. Zen now keeps the agent's latest message there; a finished turn
  still shows its answer alone.
- **An MCP event trigger fed by a stream never hands back a cursor from before an event it already ran.** The
  stream's cursor moves before the event reaches the triggers, so a poll at that moment carries the new one.
- **A task that scheduled a check-in but still needs you sits in Needs you, not Scheduled.** When its report asks
  you something, says it is blocked, or stopped short (a usage limit, a refusal, signed out), it stays in Needs you
  with its check-in time on its row, in the list, Home, the crew rail and on the phone. One that finished and only
  waits on its check-in still goes to Scheduled. Agents are told to end with a question for what you must do meanwhile.
- The iPhone app no longer opens on a blank white screen: its own native plugin (computers, links, sharing) was never registered.
- **iPhone app: tapping a text field no longer zooms the whole app** (and leaves it zoomed with Send half off screen).
- **iPhone app: the keyboard makes the page shorter instead of pushing it up**: the header and the transcript stay,
  and the reply box sits right on the keyboard.
- **iPhone app: no more SSH computers that can never connect, and no Stay connected switch that did nothing.** The
  iPhone app reaches your computers through wisp Cloud; + opens the wisp Cloud sign-in.
- **iPhone app: sign-in opens over the app and closes itself once you allow it**, instead of leaving for Safari.
- **iPhone app: wisp's own launch screen**, light or dark, instead of a black screen (the stock splash was too big
  for iOS, which then showed nothing).
- **iPhone app: polish.** Crew's buttons sit in the bar above its title like the other tabs; no white strip above
  Computers; the Stop alert's Stop is red text beside Cancel; the Changes tabs keep a margin on both sides; the
  All projects count sits centred in its pill.
- **iPhone app: opens about three times faster** (about 0.6 s to the first page instead of 2 to 5 s): the sign-in
  sheet's framework now loads the first time you sign in, not on every launch.
- **iPhone app: swiping from the left edge goes Back on every page**, with Animations on or off.
- **Phone apps: a task sent while its computer is offline says so.** The task page says "Waiting to send: <computer>
  isn't connected" instead of a working timer and Stop, the Tasks list shows that the computer is offline with
  Retry, and the task starts on its own once the computer is back.
- **iPhone app: dragging a sheet by its grabber moves it** (and closes it when dragged down far enough).
- **iPhone app: a long press on a task row opens its menu without selecting the words under your finger.**
- **Phone apps: the tap that closes a menu only closes it**, instead of also opening the row under it.
- **iPhone app: no white strips** over a task's bar, beside the bars in landscape, or between New task and the
  keyboard (that band now takes the screen's own colour, light or dark), and no black bands beside a task in dark
  landscape.
- **Phone apps: picking an agent in the Agent picker closes it**, as iOS and Android pickers do. Model, Thinking and
  Account are still under the agents when you open it again.
- **Phone apps: turning a big phone to landscape no longer brings the keyboard up** over the screen, nor does opening
  a task beside the list. A tap in the box does.
- **Phone apps: Send on a computer that is offline opens the task at once** with "Waiting to send", instead of a
  spinner for 3 seconds.
- **Phone apps: Undo after Mark done or Archive while the computer is offline really undoes it.** The change was
  still sent once the computer came back.
- **Phone apps: typing on a hardware keyboard with nothing focused no longer marks tasks done, archives or opens
  them.** The one-letter list keys are off in the phone apps; the desktop and the browser keep them.
- **iPhone app: wisp's mark stays on screen until the first page is drawn**, instead of a blank white second on the
  first launch.
- **Phone apps: computers say Connecting, not Offline, right after you sign in.**
- **Phone apps: Send's spoken label is just "Send"**, without keyboard hints a phone doesn't have.
- **Long tasks open fast in Chat mode.** Opening a task drew every turn it ever had, with every prompt in full (wisp's
  "your subagents finished" messages run to 25 KB each). As in v1, Chat mode now opens on the latest 8 turns with
  "Show N earlier turns" above them, and a prompt over 4,000 characters shows its opening until Show all. On a
  45-turn task, the switch went from ~135 ms with a ~113 ms main-thread block to ~62 ms with none.
- **wisp Cloud: Copilot no longer fills your cloud computer's disk.** It downloaded every update (about 300 MB each)
  into your home and kept them all; the cloud image brings the newest Copilot every day instead.
- **Phone apps on tablets and foldables: the list and the task side by side from 840 dp.** An unfolded foldable
  (841 dp wide) or a mid-size tablet showed one page at a time up to 900; it now opens the task beside the list, as a
  big tablet did. A foldable held half open puts the list on one screen and the task on the other, never across the
  hinge. Phones in landscape keep their layout.
- **iPad: a slim icon sidebar gives the task room.** The 320 pt sidebar with four destinations left an open task about
  490 pt in landscape (384 on a 13-inch iPad in portrait); it's now an 80 pt column of icons with their names, the
  selected one in a rounded capsule. The open task's row in the list is a rounded cell, and with a trackpad Save for
  later no longer covers the task's title.
- **Tablets: New task, sheets and My Stuff fit the screen.** On a tablet or an unfolded foldable New task opens as a
  dialog over the list instead of a mostly empty full-screen page; tapping outside closes it and keeps the draft. On an
  iPad, pickers and options open as centred sheets with rounded corners instead of stretching across the bottom of the
  screen. My Stuff shows as many tiles per row as fit instead of two big ones.
- **A scheduled task no longer toasts "… is ready".** When a run ended with a follow-up its agent scheduled, the toast
  read as if the job was done while the list showed it in Scheduled: it now says when it checks back ("Fix login checks
  back at 14:05"), and the phone push and chat-channel notice show ⏰ instead of ✓.
- **Devices: your notes show on the device, and Devices has its own switch.** A Pin or Area made on a simulator,
  emulator or phone is drawn over its screen with its number, like on a web page, when the device is held the way it
  was made. Pins on a turned iPhone (the home screen, which doesn't turn) now name the element under them, not
  another one, and a pin made after Rotate never names the old screen's. Devices is switched on and off in
  Settings → General → Devices, under Design mode.

## [1.0.0-alpha.30] - 2026-12-06

### Fixed

- **Phone app: closing the keyboard over a sheet no longer flashes a white strip under the scrim** (light theme, Crew →
  Add member). While a sheet or dialog dims the page, the page's own background is dimmed with it.
- **Phone app: the first pull to refresh after opening the app draws its indicator.** The list's phone code now loads
  with the phone look, before the first list draws.
- **Phone app: a turn whose only step was a tool with no count says "Activity" in its footer chip**, not a bare ›.
- **A stopped turn no longer ends on "Background work finished, wrapping up"**: the wait lines after its last step are
  dropped, since the stop ended that work.
- **Phone app: no "X joined your crew · Open" toast while X's page is already open**, and it goes when you open them.
  A stopped run's notice says "… stopped" instead of "… is ready" (the task's row now says its last run was stopped).

- **Phone app: a fast fling down a long task list no longer blanks it for a second.** The list draws the rows in
  view first and the rows ahead once the fling slows, never reads the page's layout mid-fling, and shows placeholder
  rows on every phone (one with a stylus or a mouse too).
- **Phone app: Add member slides its sheet up first,** then brings the keyboard up into its Name field, instead of the
  keyboard over the bare page and the sheet seen half scrolled.
- **Phone app: closing the keyboard leaves no white band;** the strip it leaves shows the page's (or the sheet's scrim's)
  colour until the page has redrawn.
- **Phone and browser: a turn's step counts agree.** The harness's "Waiting on a background task" lines show but no
  longer count as tools or actions.
- **Phone app: a finished task's notification says its answer** when the computer sends no preview, instead of "Ready
  for review".
- **Phone app: small things.** *All projects* no longer truncates with room to spare, a long task title keeps a gap
  before its ⋮, and Select's icon is a list to pick from rather than a ticked box.
- **Phone app: sheets and dialogs open without a jump,** Back from a Settings page goes back to Settings, and a long
  list flung fast shows placeholder rows instead of going blank.
- **Phone app: an answer's long-press lists every action again,** an older answer's ⋮ ends its line instead of
  sitting alone on one, and the Changes sheet's tabs, Open file… and file header fit the screen.
- **Phone app: an unreachable computer says so.** It turns Offline in about 15 s, opening it says "Couldn't reach
  it", and Show tasks from marks offline computers.
- **Phone app: notifications name the project and say the answer,** and no toast shows for the task already open.
- **Phone app: clearer words and headers.** wisp Cloud everywhere, a Select icon that isn't a ✓, computer rows on one
  line, All computers says where each task runs, Crew's title matches the other tabs, no second + on the landscape
  rail, and Add member opens already drawn, without desktop words.
- **Phone app: live dots pulse in steps,** using far less CPU while a task runs.
- **Phone app: the Changes panel fits the phone.** No desktop-only buttons, a full-width commit field and button,
  and the comment button shows only on the line you tap instead of floating over the code.
- **Phone app: the status bar dims with the screen under a sheet or dialog,** and the bottom bar hides under a dialog
  only while the keyboard is up.
- **Phone app: plainer words.** "Using ToolSearch" reads "Finding tools", step counts say "Read 1 file", the running
  timer counts whole seconds, Settings shows a cloud for a wisp Cloud computer, Crew shows which computer it's on,
  and the latest answer's ⋮ menu no longer repeats the buttons beside it.
- **Phone app: Add a wisp Cloud account sits under wisp Cloud,** Continue with Google is an outlined button, and
  closing Settings no longer leaves a focus ring on your avatar.
- **Phone app: a computer whose SSH keeps failing stays on hold after the app restarts,** instead of retrying at once.
- **Phone app: fast scrolling no longer shows blank rows** in long lists.
- **Phone app: Back closes only the menu, sheet or dialog that's open.** It also went back a page, and from the Tasks
  ⋮ menu it left the app. A menu left open no longer stays open after you go Home and come back.
- **Phone app: crew faces stop animating when you can't see them.** A long list of tasks with crew avatars kept the
  phone busy (about 130% CPU while idle); now only the faces on screen breathe and blink, and none while the app is in
  the background.
- **Android app: the Add crew member sheet keeps its shape with the keyboard.** It opened scrolled to its bottom, its
  buttons sat under the keyboard while you typed a name, and after the keyboard closed half of it went blank.
- **Phone app: Tasks and Crew stay on your Current computer when another one can't connect.** Tapping an unreachable
  computer switched them to it, with no tasks.
- **Phone app: *Show tasks from* another computer opens it.** It said that computer had no tasks; now it switches to
  it once it connects (the title says it's opening meanwhile), and *All computers* loads every online computer's tasks,
  showing a loading state instead of "No tasks yet" while they come.
- **Android app: SSH no longer briefly swaps out Android's own crypto provider**, which could break the app's secure
  connections if a page loaded at that moment.
- **Android app: you hear when a cloud task finishes, even with wisp in the background.** While a task on the opened
  cloud computer is running or waiting for you, wisp stays up with a "Watching 1 task on Your cloud wisp" notice, and
  taps on its notifications open the task. It asks for notification permission the first time you send a task, and
  goes away once nothing is left to watch.
- **Phone app: idle crew faces cost almost nothing.** Faces in lists and cards now only blink now and then; three on
  screen used about 1,140 CPU ticks per 10 s on the emulator, now about 180.
- **Phone app: a computer that can't be reached or wants a password stops being retried in a loop.** One that wants
  your password (or refused it) waits until you act; one that never answered waits 1, then 5, then 15 minutes. The
  background notice says *Connecting* only while it really is connecting.
- **Phone app: tapping a changed file in an answer opens its diff**, and the *Open in editor* links that did nothing on
  a phone are gone (iPhone look too).
- **iPhone app: the Add computer sheet fits on small screens**, with the Add button in view and iOS-style form rows.
- **Phone app: signing in to an SSH computer is quicker to follow.** The password field is focused when the dialog
  opens, it says *Signing in…* at once, a wrong password is reported in about 4 seconds instead of 34, and the bottom
  bar no longer rides above the keyboard.

### Changed

- **The Mac app opens without a warning.** From 1.0.0-alpha.29 it's signed with a Developer ID and notarized by
  Apple, so the README and the Get the app page no longer tell you to use *Open Anyway*.

## [1.0.0-alpha.29] - 2026-12-06

### Added

- **Agents attach the GitHub Actions runs they wait on, and the task wakes when one ends.** With Settings → General →
  *Follow GitHub Actions runs* on (off by default), an agent calls `wisp_run` with a run's link, its id, or a workflow
  (its newest run, right after `gh workflow run`) and ends its turn instead of sitting in `gh run watch` or guessing a
  `resume_later`. The task shows a **Runs card** under the PR card: each run's jobs with their times, what failed and
  at which step, *Wake the agent when it ends*, Re-run failed, Cancel. The row gets a chip while a run runs or has
  failed, a run link in the turns reads as a live chip with a hover card, and on a phone the run rides on the reply
  box. When the run ends wisp sends the task one follow-up naming the failed jobs with the end of their logs. A pasted
  run link attaches its run too (without waking). CLI: `wisp ship run-attach <task> <link>` and `run-detach`,
  `run-wake`, `run-rerun`, `run-cancel` (ADR-0176).
- **iPhone early access, like Android.** *Request early access* for the iPhone (Settings → General → Phone app,
  Home's card, or the site) now emails the TestFlight link and shows it in wisp as *Open in TestFlight* with a QR
  code. Everyone already on the iPhone waitlist gets the link too once it's on (ADR-0174).
- **wisp on iPhone (TestFlight).** The phone app now has an iPhone build: sign in to wisp Cloud and open your cloud
  computer and the computers you added to it, as on Android. Each build from main goes to TestFlight for the team;
  computers over SSH aren't in the iPhone app yet (ADR-0173).
- **Sign in with Apple (grid).** A grid can list `apple` in grid.json's `auth.providers` (the Services ID, team, key
  id, and the `.p8` from an env var or file); its sign-in page then shows *Continue with Apple*, first on an iPhone,
  iPad or Mac. Accounts are keyed by Apple's user id, never the (possibly hidden) email; the name Apple sends the
  first time becomes the account's name. Off unless listed (ADR-0172).
- **Android early access without anyone adding you (grid).** `earlyAccess.android.joinUrl` points at a testers group
  anyone can join (a `@googlegroups.com` group, which Play takes where a custom-domain Workspace group is refused): the
  email and the app's button send you there first (one tap, *Join group*), then to Google Play's *Become a tester*. No
  service account, no one adding addresses by hand (ADR-0169).
- **Password sign-in for app store reviewers (grid).** A grid can set `auth.reviewer` in grid.json (a username and a
  password hash from `wisp-grid hash-password`) so Google Play's and Apple's reviewers sign in to one account at
  `/signin/password`; off unless set, 5 tries a minute per address (ADR-0170).
- **Get the phone app from inside wisp.** Settings → General → *Phone app* → **Get it** opens one dialog: **Request
  early access** for Android and **Join the waitlist** for iPhone, one tap when wisp knows your address (the one
  you're signed in to wisp Cloud with). For Android, wisp Cloud adds you to the app's testers on Google Play and
  emails you the link, which also shows in the dialog as a button and a QR code to scan. A *Get wisp on your phone*
  card on Home is there too, off by default (*Suggest it on Home* in that row). The site's form says the same
  (ADR-0169).
- **A new Get the app page (trywisp.dev/app.html).** A dock of platforms (macOS, Windows, Linux, Android, iPhone,
  Terminal) opens with the one you're on already picked, and a phone puts the phone apps first. Each platform shows one
  main download (or the early access / waitlist form) with its screenshot; every build is still one click away under
  *Every download*. Each platform has its own link to share, e.g. `trywisp.dev/app.html#android` (also `#iphone`,
  `#mac`, `#windows`, `#linux`, `#terminal`), with **Copy link** in each panel.
- **Recipes in a task's follow-up box.** Type `/` in a task's reply box and your recipes are listed after wisp's own
  commands. Sending `/name …` runs the recipe as a subtask of that task, in its folder (its worktree), with its agent
  unless the recipe names one, and opens it. So you can make your own `/merge`, `/review` or `/deploy`. A recipe that
  asks for fields you left out opens its Run dialog first. Any other `/word` still goes to the task's agent. From the
  CLI: `wisp run <recipe> --parent <task>`.

### Fixed

- **Android app: opens faster.** The SSH crypto library loads only when you use SSH, not at every start (it held
  the page up by up to 2 s and doubled start-up CPU on a debug build), the app ships a start-up profile so Android compiles its start ahead of time,
  and the task page's code loads at your first touch instead of right at start (81 files read at start instead
  of 160).
- **Phone app: the first screen leads with wisp Cloud.** *Continue with GitHub* and *Google*
  are full-width, the first one filled, with *Add a computer you already run wisp on* under them. Sign-in opens in a
  Custom Tab over the app on Android and closes by itself once you allow it, and the code to match is large, in mono,
  on its own line. The launch screen no longer leaves a grey circle as it fades.
- **Phone app: switching back to a computer paints at once.** The computer that stops being Current leaves memory but
  keeps its saved rows, which are read again when you switch back to it.
- **Phone app: one word for a task that is running.** The list said *Starting up* while the task page said *working*;
  both now say *Working* until the first step shows.
- **Phone app (Android): bars and window follow the theme.** Status and navigation bars, and the window behind the
  page, take wisp's light or dark (also in landscape and on resume, with no dark-on-dark icons after the phone's own
  mode flips). New task's prompt brings the keyboard up.
- **Phone app: sheets and forms.** A sheet no longer scrolls sideways (a grey bar above the gesture bar), an error
  replaces the field's hint instead of pushing the sheet up, Add crew member is a bottom sheet with an inline *Give
  them a name* instead of the browser's bubble, and the tap highlight is gone.
- **Phone app: Computers.** Each computer's state sits under its name, so long names no longer cut off, and the SSH
  line can take two lines; the ⋮ menu's divider shows instead of an empty gap; the Remove dialog mentions the saved
  key only for a computer that connected; a toast no longer covers New task's header.
- **iPhone look.** Computers is an inset grouped screen (grey behind, white cells, HIG gaps), Send is the filled
  arrow-up circle, the side panel's segments share the bar instead of scrolling sideways, and alerts are opaque.

- **Send doesn't wait on the usage check.** New task and the reply box ask *Ask near the limit* ahead, as they open
  or as you type, so Send goes in its first frame instead of spinning 2–5 s on a cloud computer; near your line you
  still get the row asking first (ADR-0177).
- **Phone app: Crew and Stuff need a computer, like Tasks.** With none open they say *Open a computer first* instead
  of showing another computer's crew, and a crew member or file added with no computer no longer sits unsent forever.
- **Phone app: every screen shows the Current computer only.** Crew no longer lists another saved computer's crew, and
  the app no longer loads and syncs every saved computer in the background at start: only the Current one, the others
  when you open them.
- **iPhone app: the Add computer sheet follows iOS.** The fields sit in an inset group with room between them, the
  explanation right under the group, and **Add** is a full-width button under it.
- **Phone app: Send on New task answers at once.** With a project from another computer, New task closes and a toast
  says it's being set up there for as long as the clone takes; the task opens when it starts only if you're still
  there (otherwise the toast offers **Open**), and a failure says why and puts your words back.
- **Phone app: Tasks opens the computer marked Current.** It said *Open a computer first* while the Computers list
  showed it *Current · Online*. Your first wisp Cloud sign-in now opens the cloud computer, so it works from the first open.
- **Phone app: Connect over SSH asks for your password.** When the computer refuses the phone's key, tapping it asks
  for the password once (it adds the phone's key and isn't kept); a wrong password, an address that can't be found or
  reached, or a refused connection now says so on the computer's row.
- **Phone app: the SSH address is typed as is.** The keyboard no longer capitalises or corrects it (`you@host`
  stayed `You@host`).
- **Phone app: tapping a computer that can't be reached keeps Current where it was.** The row shows *Connecting*,
  and the computer becomes Current only once it connects.
- **Android early access no longer emails a link that doesn't open yet.** A grid whose Play testers are an email
  list it fills by hand sets `earlyAccess.android.byHand`: a request is kept with no email and no link (the app and
  site say the link comes once you're on the testers list), and `wisp-grid early-access added EMAIL…` emails each
  address the opt-in link once it's on the list in Play Console (ADR-0169).
- **The phone app works with a computer over SSH.** It connected, but the computer stayed Offline: wisp gave the
  app no token to prove itself and refused its page's requests. wisp now writes a token to `server.json` (now readable
  by you alone) that the app sends, and only that token lets the app's page read wisp.
- **Android tells you again when a task finishes or asks while wisp is in the background.** The app's WebView kept
  reporting focus after Home, so wisp thought you were looking and only showed a toast nobody saw. wisp now also
  checks the page is visible, on the web too.
- **A Claude Code agent's question waits for your answer again.** Claude Code gave up on wisp's `ask_user` after 60
  seconds ("The operation timed out."), so an answer sent after that was shown as answered but never reached the
  agent, which went on without it. wisp now gives Claude Code's calls to its tools as long as a question waits (as
  Codex, Copilot, Grok and opencode already had), which also covers a `delegate` or `wisp_launch` that waits on its
  subtasks.
- **A long question from the agent scrolls.** Its question (or a tool's approval) now sits in the task's feed under
  the last turn instead of pinned over the reply box, so on a phone a long one no longer fills the screen with
  choices you can't scroll to.
- **The Android app opens straight onto your computers.** The launch logo now stays until wisp's first screen is
  drawn and fades into it: no blank screen between the logo and the app, and no *No computers yet* flashing for a
  moment before your saved computers replace it. The app also starts sooner: the first screen's code loads in
  parallel instead of one piece after another, and what it remembers from the last run (tasks, drafts, settings,
  where you were) is read from the phone in 3 rounds instead of 10. First paint on a throttled phone profile:
  480 → 412 ms on a fresh install, 384 → 324 ms on a relaunch (`qa/phone-first-paint.mjs`).
- **The Android app's notifications switch works.** Settings → Notifications on the phone now asks the phone for
  permission and shows *Notifications on this phone*. Before, it always said notifications were unsupported, because it
  asked the app's web view, not the phone. If you refuse, the hint says to allow wisp in the phone's Settings, and the
  switch updates when you come back to the app.

## [1.0.0-alpha.28] - 2026-12-05

### Added

- **Vendor down: move every stuck task to another vendor** (off by default: Settings → Usage → *Vendor down*). When
  one harness fails the same way on 3 or more tasks within 30 minutes (its model at capacity, its servers erroring,
  the account suspended or signed out) while your plan still has room, wisp sees it's the vendor, not the task: a card
  leads Needs you on Home (on the phone, the Tasks list) with the stuck tasks to tick and the harnesses on other
  vendors with what their plan has left, and one Move button; your phone and chat channels hear once ("Codex isn't
  answering on 4 tasks"); and `runtime_vendorDown` / `runtime_moveStuck` let you (or your agent) hand every stuck task
  to a harness on another vendor in one go, each with its latest turn, as Continue on… does. Never by itself, never to
  the same company's models or another account of it (ADR-0168, TRY-39).
- **A subtask's header shows the tasks above it.** Open a side discussion or a delegate's run and the header reads
  `Lead › Subtask › title`, root first, each crumb a click back to that task, however deep the chain. Crumbs shrink
  before the title does on a narrow window or a phone.
- **Animations in the phone apps** (off by default: Settings → General → *Animations*). On Android, opening a
  task, going back and stepping to the next or previous task slide and fade the Material way, and the Tasks, Crew and
  Stuff tabs fade through with the bar held still. On the iPhone, pages push in from the right over the dimmed list and
  pop back, the next task slides in like a pager, and tabs switch at once, as in Apple's own apps. With Reduce motion
  on, every page change is a short cross-fade. Menus, dropdowns and popovers grow from what you tapped, and menus,
  sheets, dialogs and tooltips now animate away when they close instead of vanishing (a sheet slides down, a menu
  shrinks into its button) (ADR-0165, `design/mobile-motion.md`).
- **Back follows your finger in the phone apps** (with *Animations* on). On Android, Back by gesture shows the task
  list behind the task as you swipe: the page shrinks, rounds its corners and leans toward your finger, then slips
  away when you let go, or grows back if you change your mind (predictive Back). On the iPhone, swiping from the left
  edge drags the task off to the right over the list, as in Apple's own apps; let go past halfway or flick to go back.
  The iPhone's Back and the previous task also slide again instead of shrinking like a menu (ADR-0165 §4).
- **More motion in the phone apps** (with *Animations* on). On Android, the New task button grows into the New task
  page over the task list and shrinks back into the button when you close it, and the tab bar's highlight grows out
  from the middle when you switch tabs. On the iPhone, the New task sheet slides back down when you close it. On both,
  a picture opens by growing out of its thumbnail and closes back into it (ADR-0165, `design/mobile-motion.md`).
- Other agents (ACP): a signed-out agent signs in without leaving wisp. Its detail in Settings → Agents lists the
  agent's own ways to sign in: *Sign in* opens its sign-in page (or runs its login and shows the page and the code,
  with a box for a code to type back), *Add key* keeps its key in secrets.json. A sign-in that works runs the turn
  that stopped signed out again. The harness picker and Home show the same for an ACP agent (ADR-0164).
- Other agents (ACP): a Test that fails says how to fix it, with one button: *Get Node.js* or *Get uv* when npx or
  uvx is missing (with the install command to copy), *Try it* to start the agent in its ACP mode (`--acp`), *Add key*
  when it asks for a key, or *Test* again after a network error (ADR-0164).

### Changed

- **The phone app's agent picker is one sheet you step through.** Tap the agent in New task and every agent is listed
  top to bottom with its state; one tap picks it. Under them, Model, Thinking, Account and Browser each show their
  value and open their own short list in the same sheet, with Back to return. Task setup steps aside first, so you
  never get a sheet on top of a sheet, and no agent hides off the edge of a sideways strip anymore.
- **Settings → Agents on the phone is a list, then a page per agent.** The agents come first, and the settings every
  agent shares sit under them. Tap an agent for its own page, and the screen's Back returns to the list. A setting with
  choices is one row showing its value: tap it to read what it does and pick from a list, instead of a dropdown under a
  paragraph.
  Its accounts are rows of that page, flush with the rest, not a box indented under it.

### Fixed

- **A card with a title over its text on the phone** (a usage limit's, Vendor down's) put its icon in the middle of
  the card's height on iOS and Android; it sits on the title's line, as on the computer.
- **A plugin's widget at the top of the phone's Tasks list** got the list's own plugin client, so one that kept its own
  settings (a store) failed and showed nothing; each widget gets its own plugin's client.
- **Download works in the Android app again.** Download on a picture or video in an answer, in the full-screen viewer,
  on a My Stuff file and on a crew file opened the file itself in place of wisp (or did nothing), because the app's
  WebView ignores a page's download links. The app saves it again, as wisp 1 did: pictures to Pictures/wisp, videos to
  Movies/wisp, other files to Download/wisp, with a "Saved to …" note (or why it couldn't).
- **Signing an agent in from the phone takes one tap after you paste the code.** After Continue, Settings → Agents
  showed "Checking the code…" and then the paste box again until the computer's next update arrived, which over the
  grid on a phone was long enough to make you tap again. The same box under Settings → Sandboxes went back to an
  emptied paste box with no spinner as soon as you pressed Done. Both now stay on "Checking" until the sign-in ends.
- Other agents (ACP): Gemini CLI's *Vertex AI* asks for what it needs: an express-mode API key, or a Google Cloud
  project and location. With a project and no Google Cloud sign-in on the computer, wisp runs Google's own login
  (`gcloud auth application-default login`) in the same sign-in box. It used to say it signed in, then fail on the
  first message (ADR-0167).
- Other agents (ACP): an agent just added says *Checking…* in Settings → Agents and the picker until its first Test
  answers, instead of *Ready* and then *Signed out* a moment later. An agent that was never Tested (wisp stopped
  mid-Test, added from `wisp.yml`, its command changed) is Tested when wisp starts or when it's applied.
- A goal's turn that ends in the first moment after wisp starts is judged once, not reset and judged again.
- Ship it pressed the moment a task finishes no longer says *Still working*: ship asks the runtime instead of
  waiting for its own turn-ended handler to catch up.
- **Check in now opens the check-in task.** Tapping *Check in now* on a crew member's page on Android, iPhone, web,
  desktop or in the TUI started the check-in in the background without opening it or showing pending feedback (leaving
  you on the Wakes or How they work tab). The button now shows pending state while starting, opens the new check-in
  task as soon as it starts, and shows a toast if the member is busy and the check-in was queued.
- Other agents (ACP): Gemini CLI's *Gemini API key* and Codex's *Use OpenAI API key* ask for the key and sign in with it, instead of a *Sign in*
  that failed; wisp sends the key again on every run, since Gemini keeps it only while it runs. A key an agent turns down
  says so under its Test. Gemini's *AI API Gateway*, which wisp can't fill in, is no longer offered (ADR-0166).
- **A signed-out harness's sign-in page in the phone picker sits in the sheet's inset.** Tapping a harness that
  can't run yet (signed out, not set up) steps into its page in the Agent sheet; its *Sign in* and the line above it
  sat flush against the sheet's left edge.
- **A crew member's jobs stay in the phone's Tasks list in landscape.** On a phone 900 px wide or more turned sideways
  (an iPhone Pro Max, a foldable), a job a member did for another task left Tasks and could only be found on the Crew
  tab. It now sits in its section with the member's face, working or finished, as on the desktop.
- **A check-in you start with Check in now lands in Needs you.** Its report could be filed under For later (or
  archived as nothing new) like a scheduled check-in, so it left Working and seemed to vanish from the phone's Tasks
  list. You asked for it, so it now lands in Needs you when it finishes; scheduled check-ins still file quietly.
- **The Shell opens on the phone apps.** Opening Shell in a task's side pane on Android or iPhone showed "This part of
  wisp hit an error" instead of the terminal. It opens now, with its key row above the keyboard.
- **The phone apps work in landscape.** On Android the navigation rail was drawn over the top bar and the task list,
  its labels cut to "Ta", "C", "S", and the task's header and reply box left almost no room for the conversation. On a
  large iPhone the iPad sidebar opened and pushed the task off the screen. In landscape the bars are now shorter, the
  rail sits beside the content, the task's details scroll away with the conversation, and the reply box is a single
  line. On wide phones the task list keeps its own header (projects, search, account) and the open task runs the full
  height beside it. On Android, New task is the button at the top of the rail. A task's side pane (Changes, PR,
  Shell) now takes the list's place, so the task isn't squeezed between them. The screens run edge to edge under the
  camera cutout and the Dynamic Island while their content stays clear of them: Settings, search and the sheets no
  longer put text under the notch, and the bars no longer stop short with black strips beside them. On iPhone a sheet
  (Reply options, a project) opens at full height instead of half the screen.
- Other agents (ACP): a task on an ACP agent shows the agent's name ("Claude Agent (ACP)") in the task list, the side
  panel, the reply box and the harness chip, not its id (`claude-acp`). The harness picker no longer offers an agent
  whose Test fails; when it's the one in use, its pane says why it can't start, with *Fix it in Settings*.
- **A scheduled task's title no longer runs under its time on the phone.** A task that scheduled a check-in while
  on screen (its "2m" became "10:02 PM") kept measuring the old time, read 0 px wide, and its title ran under the
  new one. The row now measures the time it shows.
- **Swiping back from New task on the phone returns to your tasks.** On Android, the edge swipe (or the Back button)
  on the New task page closed the whole app instead of going back to the task list, as its × does. It now goes back
  to the list, like Back from a task; a sheet open over New task closes first.
- Other agents (ACP): an agent's API-key boxes in Settings → Agents line up with the rows above them instead of
  running to the card's edge.
- **Pictures show in My Stuff on the phone.** Every picture tile and app cover was a grey box with an icon, and
  tapping a picture opened nothing: they asked the phone app itself for the file instead of your computer. They now
  load through the computer's connection (a link the grid signs for an hour, or the tunnel), as pictures in an
  answer do; the viewer, Copy picture and Download too. In the browser, another computer's picture loads through it.
- **The phone app's New task field fills the page after you attach a file.** With the keyboard down, only the
  top two lines took a tap; now a tap anywhere on the page puts the cursor in the field (Android and iPhone).
- **A zoomed picture can be moved on the phone.** Opening a picture full screen and zooming in left you stuck on
  the spot you tapped. Now a finger (or the mouse) drags a zoomed picture around, stopping at its edges, and two
  fingers pinch it in and out. The tap that ends a drag no longer zooms back out.
- **A picture's Download button is the size of its neighbours on the phone.** On Android it was a small 28 px link
  with a 15 px icon between Copy and Save to My Stuff (40 px, 24 px icons); it is now the same kit button as theirs.
- **Swiping a task done on the phone finishes.** A swiped row with something animating in it (a crew member's
  spirit, a live dot) stayed swiped off with its "Mark done" band showing, and the task wasn't marked done until you
  reloaded. The swipe now always runs its action and the task leaves the list. The same goes for swiping a saved
  thing in My Stuff.
- **Auto's "Never pick" says so the moment you press it.** The "Auto won't pick …" toast used to wait for a round
  trip to the server first. It also no longer loses your rules: if Auto's rules couldn't be read, it used to save the
  new rule as the whole list, wiping the rest. Now it changes nothing and says so.
- **Rerun on another computer can't be started twice.** While wisp finds or clones the repo there, the Run button
  shows it's working and ignores a second press, which used to start a second copy of the task.
- **The phone app's "Copy code" says Copied.** Copying the sign-in code for wisp Cloud gave no sign that it worked,
  or that it didn't. It now reads Copied, or Couldn't copy, for a moment.
- **Commenting on an answer works on a phone.** In the phone apps, holding words in an answer opened the answer's
  menu and dropped the words, so Comment… always commented on the whole block. It now comments on the words you held,
  or dragged across. A block you touch shows its Comment button: before, the button needed a mouse hover. A task card
  or a thing from My Stuff keeps its button showing on touch screens, because tapping the card opens it. The comment
  card no longer tells a phone to press ⌘↵. On every screen, "N comments go with your next follow-up" above the reply
  box now has a backing, so the answer scrolling behind it no longer runs through the words.
- The harness picker and Home no longer offer a Sign in that fails for an agent wisp can't sign in through its CLI.
- Other agents (ACP): Settings → Agents says *Signed out* for a signed-out ACP agent instead of *Ready*, a turn that
  fails tests the agent again so its detail shows the sign-in, and a program that isn't an ACP agent fails its Test in
  seconds instead of after two minutes.

## [1.0.0-alpha.27] - 2026-12-04

### Added

- **Type `/` and a recipe's name in New task to run it.** The `/` menu lists your recipes after the commands, with the
  fields each one asks for and the first line of its prompt. Sending `/Release 2.4.0 main` runs the recipe with those
  values: the words fill its `{fields}` in order, the last field takes the rest of the line, and quotes keep several
  words together. It runs in the picked project when the recipe has none of its own, and the new task opens when it
  starts. If you leave a field out, the Run dialog opens with what you typed already filled in. This is the same run
  as `wisp run Release 2.4.0 main`.

### Changed

- **The New recipe dialog looks like New task's box.** The name is the dialog's big `/Release` title, which is how you
  run the recipe. You write the prompt in New task's frame: the project sits on top ("in Any project"), and the mode
  and the harness are chips under it. Each `{field}` in the prompt is highlighted, and the fields it will ask for are
  listed under the box. The harness, model and effort can now be picked in the dialog (before, it only showed the ones
  from the task you saved it from). ⌘↵ creates the recipe.
- **The trigger form's Run section matches it.** The project, the recipe or prompt it runs, the mode and the harness are
  now one New task-style box, where there used to be five separate rows.

- **New task on the phone apps has a new layout**: the top bar's title shows the agent that will run the task, with
  the project and computer under it. Tap it to open *Task setup*, where you pick the project, the agent and model,
  the computer and Delegate. The prompt now fills the screen, and one line above the keyboard holds attach, the mic,
  the mode (Plan, Edits or Full auto), More and a round Send within thumb reach. The four setup rows under the prompt
  and the Start button in the top bar are gone.

### Fixed

- **New Copilot tasks start again.** Copilot CLI 1.0.120 refuses a `--session-id` that isn't a dashed UUID, and wisp
  sent its 32-digit ids without dashes, so every new Copilot task on alpha.26 failed before it began. wisp now adds the
  dashes. Resumed sessions are unchanged.

- **A command in the transcript reads like v1 again.** An opened command step wrapped its title onto two lines beside
  the command, and the command sat in a grey chip. The command is now faint text after the title, like in v1. Opening a
  step moves it into the output box as a `$ command` first line, above a dashed rule, so the title stays on one line.
  A phone hides the command on the row. In a "Ran N commands" card, the steps are flat rows split by hairlines. An
  opened step's output runs edge to edge under its row, like a terminal panel, instead of a box inside a band inside a
  card.
  A failed step left in the chat reads the same way: a compact red line with its chevron first, like the "Ran N
  commands" lines around it. Opened, it's the same card, with its output on a red tint. A step's title now shows in
  full before its command does.
- **Stopping a task you just started works.** A Stop pressed while a new task was still being set up (its project read,
  its worktree made) failed with "no task", or did nothing and the task ran anyway once its worktree was ready. Now the
  task stops before its first turn, and its prompt stays in the queue, held, so you can send it again. A follow-up sent
  that early waits for the task instead of failing.
- **The top bar's More menu no longer lists items that do nothing.** When the sidebar head is narrow, This computer's
  chip and the Update pill folded into More even when they had nothing to show, and choosing This computer did
  nothing at all. Now an item that draws nothing stays out of More, and This computer opens Settings → This computer,
  the same as its chip.
- **A recipe keeps its name as you typed it.** A recipe named "Fix lint" showed as "Fix-lint" on New task, in
  Settings → Automations and in its run dialog. The name you type is now kept as its title; `wisp run Fix-lint` still
  runs it. Editing a recipe without renaming it keeps the name `wisp run` takes.
- **A new recipe shows on New task at once.** The Recipes row under the prompt was read once when Home opened, so a
  recipe saved from + New (or edited or removed in Settings) showed only after a reload. It now follows the recipes as
  they change.
- **The workflow board's breadcrumb sits in its header only.** *Task › Workflow* is now the head's title (the task
  part goes back to it) instead of a second copy under the head.
- **The task head's Changes +n −n shows at once, and moves while the agent works.** The head read git itself after each
  turn ended (a round trip and a full diff of the worktree), so the figures came about a second after the rest of the
  head, and stayed stale for the whole turn. Ship it now counts the worktree on the server (`git diff --numstat`, no
  file contents read) whenever it changes: an edit or command in the running turn, the turn's end, a Revert, stage or
  commit in the Changes pane, a restore. The count rides on the task's row (`changed`), so the head and the side
  panel's Changes tab show it with the row and send no read of their own.
- **Stop all in This computer's Left behind goes in one step.** It sent one stop per process and the server never
  rewrote the page's row, so each answer put its row back until the next sample 10 s later, the other rows' patches then
  hit the wrong lines, and a process still in its 5 s SIGTERM grace came back at the next sample. Stop all is now one
  call: the section goes at once, one toast says how many stopped (and how many couldn't), and a stopped process stays
  off the list until its kill is due.

- **The CLI refuses a mistyped flag on every built-in command** (#1161). About 45 commands (`git`, `sandbox`, `share`,
  `resources`, `learn`, `telemetry feedback`, `channels`, `connectors oauth-finish|token|spec|for-turn`) declared no
  argument type, so the CLI passed any `--flag` through and the server dropped the ones it didn't know:
  `wisp git commit --message m --al` committed without `--all`, and `wisp sandbox drop --task T --machin bee` would
  have dropped every sandbox of the task. Each now lists its flags in `--help`, refuses one it doesn't take (exit 2),
  takes its required fields as words, and its MCP tool has a real input schema.

- **The Steward shows on the PR an agent opened from its own branch.** wisp makes a task's worktree on `wisp/<task>`,
  and agents often make their own branch there (`fix/stop-all`) and open the PR from it. wisp kept the old branch name,
  so that PR counted as an attached one: no Steward row, Ship it pushing the old branch, a merge deleting the wrong
  branch and an archived folder coming back without the agent's commits. After each turn the worktree now follows the
  branch the agent left it on, and a PR attached while the worktree is on its branch is the task's own at once.
- **Typing a follow-up no longer shakes the task.** On every key the reply box shrank to one line to measure itself, the
  page got shorter, and the turns jumped down by the box's extra lines for a frame before snapping back (every key on an
  Android keyboard, which composes words). Where the task is scrolled is now kept through the measure.
- **The phone's Computers screen and *Show tasks from* go by account.** Each wisp Cloud account is one section named
  for it, its computers inside and *Sign out* / *Delete your account* in its ⋮ (they were buttons among the computers);
  the computers you added yourself follow under *Over SSH*, ended by *Add a wisp Cloud account*. *Show tasks from* lists
  the same groups under the same names. Computers brought over from v1 no longer show a second *wisp Cloud* copy of an
  account's computer.
- **The project picker on the phone is a bottom sheet** like *Show tasks from* (it opened full-screen search), with
  *Search, pick several or add* one row away, and with several computers its chip has its own line under the bar, its
  name in full (it was an icon, or a clipped box with only a dot). A task's reply box on Android is glass, as on the
  desktop.
- **The Android app looks like an Android app again.** Bottom sheets (*Show tasks from*, *Mode*, a task's ⋮) floated
  24 dp in from the edges and the bottom, and search and the project switcher opened as inset cards: they now dock
  full width and open full screen. The choices in a sheet are 56 dp rows with M3 radios, menus have 24 dp icons on
  their own tone, every overflow is ⋮, search and project rows are two lines (title, then details) instead of both cut in half, New task's
  rows all read the same, the reply box's mode is a pill, and 👍 / 👎 no longer look disabled. The harness picker's
  sheet has M3 segmented buttons and sentence-case labels, and lost a blue frame drawn round it (also in the browser:
  the find-in-task ring matched the picker's find box). Tasks in the bottom bar is never greyed out; before a computer
  connects it says to open one. Computers is calmer: the current computer is marked by its tile and filled icon
  only (no blue bold title), *Online* is grey beside its green dot, its help text and *Stay connected* fit in one
  and two lines, and *Add computer* lines up with its title with a full-width *Add*.
- **Crew and My Stuff on the phone follow *Show tasks from*.** With two computers every member and item showed twice
  whichever was picked; they now show the picked computer's, and search says which computer each crew member is on.
- **Ask near the limit: one "Send anyway" skipped two steps**: a yes was remembered both when the send was asked
  about and when its turn started, so the next ask came at 99% instead of 95%, and a few yeses in a row left no ask
  at all until the reset. A follow-up also counted its own task's last turn as still running when that turn's end
  hadn't been counted yet. An automation (a crew job) now always waits when a window is used up, whatever you said
  yes to for your own sends.
- **The site's header broke on phones**: on trywisp.dev the header asked for more room than a phone between about 420
  and 500 px wide has (and more again when Android scales text up), so the "Wisp Agents" name was squeezed under the
  ALPHA badge. The name now keeps its width and the header drops items as it narrows, with breakpoints that follow the
  text size. Checked from 320 to 1200 px at 100%, 115% and 130% text: nothing overlaps, clips or overflows.
- **trywisp.dev's "Send it to my computer" opens a share sheet in in-app browsers.** In X's, Instagram's or LinkedIn's browser on a phone there is no system share sheet, so the button only copied the link and said "paste it to yourself". It now opens the site's own sheet: Email, Messages, WhatsApp, Telegram or Copy link. It also opens when the browser refuses the system share sheet.
- **Crew: going into a member's page reads their new reports.** The "new report" ring on the Crew tab, the stories and the rail's dot stayed after you went in and saw them, because only opening each job's own task marked it read. Now opening the member's page does, and the reports that were new stay bold for that visit so you can still see which they were.
- **Phone Crew page: the New job box is one tidy line.** It ran edge to edge, two rows tall with an empty bar under the text. Now the text and Send sit on one line, inset like the task page's reply box, and it grows as you type.
- **Computers kept flipping Online / Offline**: every stream a page or the phone app opened carried the same client id,
  and a wisp closes a stream when another opens under the same id. Two tabs of wisp, or one computer saved twice on
  the phone (over SSH and through wisp Grid), took turns kicking each other off every few seconds, so every computer
  read Online, then Offline, then Online. Each stream now has its own id. On the phone's Computers tab, a row also no
  longer reads Offline for a moment when wisp Cloud refreshes the list, or for good after a computer's first connect
  gives it its real id.

## [1.0.0-alpha.26] - 2026-12-03

### Added

- **Add to your phone**: the phone app's *Add computer → Scan from your computer* said to scan a QR code from wisp on
  your computer, and there was none. Machines now has *Add to your phone* (also *Show QR code* in Settings →
  Machines). Its default way is **wisp Grid**: one scan signs the phone in to your Grid account (no password, no
  browser), and this computer and your others show up. If this computer isn't on a Grid yet, the pane asks you to
  sign in first. The code works once, for two minutes. **Tailscale** and **Same Wi-Fi** add the computer over SSH
  instead, with its SSH key pinned by the QR.
- **Mark done offers to delete the task's sandbox**: *Remove its worktree?* now lists a `/sandbox` task's sandbox (and
  its goal's judges') beside its folders. A clean one is ticked; one with changes that weren't committed and pushed,
  or that can't be reached, isn't. *When a task is done* applies to sandboxes too: *Remove clean ones* deletes clean
  sandboxes on its own, and *Keep* leaves them. Before, a done task's sandbox stayed on your grid until you deleted
  the task, still counting toward your sandboxes.
- **The reply box is glass**: scroll back through a task and its turns pass behind the reply box, blurred, instead of
  being cut off above it. *Reduce transparency* (macOS Accessibility) keeps it solid.
- **Guide: your own PR reviewer on a hub** ([docs](https://trywisp.dev/docs/guides/declare/pr-reviewer/)): a
  CodeRabbit-style reviewer declared as code on a team hub. It posts a summary comment it keeps up to date, line
  comments with suggested fixes, reviews again on each push and answers `@wisp-review` in the PR. Two signed GitHub
  webhook triggers, a crew member with a review skill, and the repo's own rules in `.github/wisp-review.md`. It comes
  with a prompt to paste into your agent so it sets it all up.

- **Run any [ACP](https://agentclientprotocol.com) agent as a harness**: Settings → Agents → *Add an agent* turns
  on *Agent Client Protocol agents* (off by default), lists ACP's registry (search it, *Add*, or *Get it* for one
  that isn't installed) and takes any agent by its command line. It then shows in the agent picker and Settings →
  Agents like a built-in, with its own *Test* (the handshake, no prompt spent: what it can do, or why it can't start),
  command, environment variables (keys go to secrets.json, never shown again) and *Remove*. From the CLI: `wisp acp
  registry`, `wisp acp add --registry goose`, `wisp acp add --command "kimi acp"`; in wisp.yml: `acp:`.
- Anonymous usage stats now say where a task was started from (the app, the CLI, the TUI, MCP or an API key) and count
  each wisp MCP tool call (`mcp_tool`: the tool's name, who called it, whether it worked and how long it took; never
  its arguments or answer). Turn them off as before: Settings → Privacy, `WISP_TELEMETRY=0` or `DO_NOT_TRACK=1`.

- Site: **Book a demo** in every page's header and footer, and a section on the home page; each opens the Cal.com
  booking page, and a booking emails the owner a calendar invite with the time.
- CLI: type `/done` (or `/d`) in the reply box after a task's answer to mark it done and leave, as the GUI's Mark done.
- **`wisp "@ada add a subtract function"` gives Ada the job**, as New task's `@Ada …` does in the app: it
  started a task of your own with `@ada` in its words. Several members (`@ada, @bo: …`) each get the job; with one,
  `--agent`/`--model`/`--effort`/`--mode` are that job's run. A word that isn't a member (`@README.md …`) stays a task. And `wisp reply <task> "@ada can you check this?"` asks Ada in
  that task, her answer under your message, as the app's reply box does (it went to the task's own agent).
- **Your team's hub (or your cloud wisp) is an MCP server any harness can add**: `claude mcp add --transport http acme
  https://acme.grid.trywisp.dev/api/mcp`, `codex mcp add acme --url …`, or any client's "remote MCP server" setting.
  The first time, it opens the grid in your browser: you sign in and click Allow, with no key to paste and no wisp
  needed on that computer. You act there as yourself, with your role in the team (leave the team and it stops at
  once). The team page's "Use it from your harness" has the lines to copy, and Account lists each connected app under
  Signed-in devices, with Remove.

### Fixed

- **Ask near the limit after a yes**: a send right after a task ended counted that task as still running, so a yes could
  move your line past its last step and a crew job at a used-up window was no longer held until the reset. The ask now
  waits for the turns that ended first.
- Crew member page: Activity lists the member's jobs newest first, as the phone does; *N earlier* sits under the
  list and shows older ones.
- Task chat: your answer to an agent's question shows as your own message, a bubble on the right like your prompt,
  not a grey tool row; the question gets the ask icon, and neither folds into a run of tool calls.
- **Phone app: the Tasks list reads at a glance.** Its section heads (*Needs you 6*, *Working*) were the desktop's
  11.5 px grey caption; they are now the platform's list subheader in a row you can tap. With two computers, the
  project selector in the bar no longer clips its own name: it shows its dot and need count, as an icon button would.
  A row's title now runs to its time instead of stopping at the pills' width ("Bump the retry li…" over "8h"), and on
  Android the end of the list scrolls clear of *New task*. Rows in *Needs you* drop the plain *Finished* pill (the
  section says it), so the agent's reply gets the line. Computers' sections stand apart instead of a footer touching
  the next header.
- `wisp sandbox drop --task <peer>:<id>` (and the new `sandbox of-task`) said "no task" for a `/sandbox` task: the
  CLI looked the task up on this computer, and that task lives on the sandbox's own wisp.
- **Phone app: a task's PR stays in reach.** Its card sat at the top of the transcript and scrolled away, so a long
  task meant scrolling all the way up to see the checks or press Merge. The PR is now one line on the reply box, its
  state and *Merge*; a tap opens the whole card (Steward, GitHub, Merge) in a sheet. A long first message is cut at six
  lines with *Show all*, *Jump to latest* moved to the corner instead of covering the text, the chips under the
  title are slimmer, and an answer's activity says what it was (*1 read · 3 edits ›*) instead of an eye and a number.
- **Phone app: one computer, picked the same way everywhere.** Tapping a computer on the Computers tab switches to it
  and shows its tasks (the Tasks title is its name; *All computers* is in its menu), New task starts on it, and an
  empty list says *No tasks on Studio yet* with *Show all computers*. The launched computer is called by its name, not
  *This computer*; the me menu no longer opens the desktop's *Machines* list (it showed a second Studio as *Off*);
  Settings says whose settings they are, with *Switch*. Each computer's ⋯ menu has *Rename* and *Remove from this
  phone*, which the app had no way to do; a rename shows at once everywhere. The bar's need badge counts only the
  computer shown, and *All projects* shrinks to its folder icon so the computer's name no longer reads *Stu…*.
- **Phone app polish:** Settings fills the screen on Android (it sat in a card with the list showing at both sides);
  section headers on Computers have room above them, and iOS groups have space between them; *Stay connected*'s help
  wraps instead of ending in *so you …*; New task's *Start* sits 16 dp from the edge; Add computer's *Name* label no
  longer sits on the address hint; a turn's tools are at full strength (they read as disabled on a touch screen); a
  picture My Stuff can't load shows its icon instead of a broken image.
- **Phone app: the Computers list reads as one group of choices.** On Android the computers are an M3 Expressive
  segmented list (tonal tiles with rounded group corners, each icon in a circle, the current one filled); on iOS the
  grouped box is visible in light mode (it was white on white) and each computer leads with a Settings-style icon
  tile, the current one in the accent colour.
- **Phone app: wisp Cloud no longer sits under your computers as a sign-up block.** Signed out, the list ends with an
  *Add a cloud computer* tile that opens a *Sign in to wisp Cloud* sheet: one line on what it is, *Continue with
  GitHub* and *Google* at the same width, and *Use your own wisp Grid*. A phone with no computer yet has *Sign in to
  wisp Cloud* under *Add computer*.
- **Phone app: New task says what each setting is.** Its rows read *Runs on* … Studio, *Permissions* … Full auto and
  *Agent* … Claude Code (a bare *Studio* didn't say it was the computer), and *Delegate…* reads as the action it is.
- **Phone app: My Stuff and Computers read clearer.** In My Stuff, a doc or file without a picture shows its icon on a
  tile instead of a speck in a grey box, and on iOS *Stay connected* sits in a visible box like the computers above it.
- Phone app: a crew member's tasks show in the Tasks list as on the desktop, in their sections with the member's face,
  in place of the row of story bubbles and the full-screen stories (the members themselves are on the Crew tab).
- **Right-click a project to edit or remove it** again (v1's menu, lost in v2): in the ⌘P switcher, ⌘K's Projects,
  New task's project list and on the project selector in the top bar and in New task, *Edit project…* changes its
  name and colour in a small dialog and *Remove project* asks first, then takes it out of wisp (its tasks and files
  are kept). Right-clicking a project showed the browser's own menu.
- **`wisp create pr-review` reviews every pull request, not only wisp's own.** Its "Every pull request opened"
  choice, the only one on a team hub, listened to `pr.opened`, which fires only for a PR a wisp task opened, so a
  person's PR was never reviewed. Its prompt also came out as "Review PR #: …". A new trigger source, `pr.created`,
  fires on any PR opened in the project's repo, from GitHub (polled with `gh`; a hub's GitHub App sends it at once).
  It has `pr.review_requested`'s filters, and a draft fires again when it's marked ready. The preset uses it, and so
  does `software-factory`'s "Everyone's". `pr.opened` keeps its meaning (ADR-0160).
- Stop on a lead waiting on a delegate lands it even when its own turn had just ended: a Stop in the seconds the agent's CLI was still letting go left the lead Working for good.
- An option's value that starts with `-` is read as its value, not refused as an unknown option: `wisp shares --revoke <id>` failed with exit 2 for the share ids (about 1 in 80) that start with `-` and a letter.
- A question taken back (Drop goal on its "Keep going?", `runtime.unask`) in the seconds after a turn ended leaves the task in Review: it went back to Working for good.
- A connector signed in to right after wisp started no longer goes back to "Needs sign-in", and a connector's last check is no longer lost when the list is opened as wisp starts: the checks kept from before the restart are read before anything else and never replace a newer one.
- **A background command keeps its task working, in every mode.** In Chat mode a task ended as soon as its agent answered, and wisp stopped what the agent left running 3 s later: a CI watcher ("I'll merge once CI passes") died and the agent never came back. Now any answer with a background command still running waits for it, and the agent's answer after it ends the turn. The wait is capped by **Settings → runtime.backgroundWait** (minutes, default 120, counted from the answer; it was 30 min of silence, which a quiet watcher always hit); then wisp stops the command and the agent's next turn is told it never finished.
- **Agents wait with wisp's scheduler.** Waiting on CI or a deploy, an agent could use its harness's own wake-ups or crons (Claude Code's ScheduleWakeup), which stop when the turn ends, so it never came back. wisp now tells every agent to wait with `resume_later`, to start what should stay up (a dev server) detached rather than as a background command, and Claude Code runs with its own wake-up and cron tools off where wisp's scheduler is there.
- **Claude tasks in Edits run again.** In Edits (and a side discussion that asks before writing), Claude Code stopped before its first turn with "MCP tool mcp__wisp__approve (passed via --permission-prompt-tool) not found": wisp told Claude to send its permission prompts to `approve` but never listed that tool to the task. The runtime now tells wisp's MCP server on each run, so `approve` is listed exactly where Claude is told to use it.
- Crew: opening a task from a crew member's page keeps that member picked: the rail keeps their face on (not All), the list keeps only their jobs their colour tint stays, and the task keeps the glow of their page at the top of the main area. All with a task open drops the pick and leaves the task open; a done or archived job goes back to their page; a task that isn't theirs drops the pick.
- **New task keeps the project you picked.** Going back to New task (or reloading) picked the list's first project again; the project chosen in its selector is now kept on this device until you pick another one or change the task list's project filter.
- Removing several of a harness's accounts at once (Settings → Agents, or a formula's rollback) could bring one of
  them back. Two changes to the accounts list at once now never undo each other, in wisp or in what it saves.
- An answer you gave on a task's card (Allow or Deny on a safety guard, a setup change, an agent's question) could
  reach the agent as "the user didn't answer" when it checked at that very moment. The answer is now always there
  for it.
- CLI: an attached task no longer prints a column of "… thinking" lines; the thinking line shows only while it's the newest and the next step or phrase is drawn over it.
- **`wisp ship <id>` right after wisp starts** said "Ship it works on worktree sessions" for a task that has a
  worktree: Ship learned its tasks a moment after starting, so with wisp not running (the CLI starts it, then asks at
  once), and in the app's first second, it didn't know the task yet. Each Ship command now looks the task up itself.
- **`wisp ship` and an agent's ship tool opened PRs with an empty description**: they send no body, and none was
  written. The PR now gets the description the Ship dialog would show, from the task's answer.
- **`wisp merge` said "The worktree … was kept" twice** when the task's folder stayed after the merge. Once now.
- **`wisp later plan task --prompt …` ran the task in an empty scratch folder**, under no project, instead of the
  folder you typed it in (as `wisp "…"` does), and a relative `--folder` was dropped. Both are where you are now.
- **Work started from a terminal ran in an empty scratch folder**, under no project, instead of the folder you typed
  it in (as `wisp "…"` does): a task planned with `wisp later plan task --prompt …` (a relative `--folder` was dropped
  too), and the jobs of a member made with `wisp crew create` (the app's editor starts them in the open project). Both
  are where you are now.
- **`wisp automations trigger test <name>` printed only "(none)"** for a trigger whose source had no recent events.
  It now says what to give it (`--event @event.json`), as `wisp trigger test` does.
- **A trigger declared on a project never heard the project's tasks that ran in a worktree** (the default): `on:
  task.done` (and the other `task.*` events) in the repo's `.wisp/` said "not for it", because the event named only
  the worktree's folder. Task events now also say the project's folder (`project`), and the trigger matches it.
- **A recipe declared in a repo's `.wisp/` ran in an empty scratch folder**: `wisp run <recipe>` (and the app's
  Recipes) started it under no project. A recipe with no `project:` now runs in the repo that declares it, as its
  triggers already do.
- **`wisp archive <id>` said only "isn't a command"**: it now says `wisp runtime archive <id>` (and `unarchive`, with
  `--archived false`).
- **New task sends again when a cloud box is connected.** The project list holds every connected computer's
  projects, and New task could default to a box's project (`app` at `/home/wisp/…`) while running on this computer:
  the server refused the folder and Send looked stuck. New task now starts in one of this computer's projects; a
  project you pick from another computer is set up here from its repo, or you're told its computer isn't connected.
  Send no longer spins for good when the usage check (Ask near the limit) gets no answer: it goes after 3 s, and the
  server's own check still applies.

- **Searching your tasks listed a task twice** when its title and one of its turns both held the words: once in
  `wisp runtime search`, and twice under the same key in ⌘K's past work. Each task now comes back once.
- **Ship works on a repo you gave a remote after starting the task**: a task started in a local-only repo kept
  saying "This repo has no origin remote to push to" after `git remote add origin …`, in the app and in `wisp ship`.
  Ship now looks for `origin` again.
- **The grid and your team's hubs work from your harness**: `wisp mcp` (Claude Code, Codex, opencode, Cursor, …)
  offered none of the grid's tools, so an agent couldn't see your teams, hubs, sandboxes or sign-in. It now offers all
  30 of them (`grid-client_status`, `_hubs`, `_hub`, `_hubCall`, `_teams`, `_signin`, `_sandboxes`, …), and their
  inputs ask only for what each needs (`hub` with `op: show` demanded an invite id, a code, a name and a
  confirmation). Setting a sandbox's sign-in token or env value stays in wisp and the CLI, so a secret never lands in
  a transcript.
- **Signing in from your harness is one step**: ask your agent to sign you in to wisp Cloud (or your grid) and the
  sign-in page opens in your browser; click Allow and the agent is told who you are and which team hubs you reach.
  It used to get a code to pass on and had to check back itself. Already signed in: it says so.
- **Your team's hub is reachable right after you sign in**: `wisp … --on acme`, or a harness's `machine: acme`, said
  "there's no machine acme" until wisp restarted. A hub is also named by its team's slug now (`acme`, not only
  "Acme hub").
- **`wisp_launch` with `machine` ran the task on this computer**: the field was dropped. `wisp_launch`, `wisp_get`,
  `wisp_wait`, `wisp_reply`, `wisp_stop` and `wisp_list` take `machine` (a hub by its slug), and a field a tool
  doesn't take is refused, never dropped.
- **Teams from your harness**: a new team needs only a name (its slug is made from it), adding someone who isn't on
  the grid yet says how to get them in (they sign in once, or an invite link), and a hub's restart says what it did
  instead of `{"stopped": false}`.

## [1.0.0-alpha.25] - 2026-12-01

### Fixed

- **An agent that retries a failed workflow step is no longer told the run failed** after the retry finished it: a run
  that starts again drops the "ended" and "step failed" messages it had queued, and the ended message names its run.
  `wisp ls --workflow <name>` lists the steps of runs an agent started, and `wisp show <run>` points at `workflows
  status`. A `.wisp/` file that starts with `wisp:` but isn't named `*.wisp.yml` is said instead of skipped, and
  `wisp trigger show nightly` (another CLI's verb and a name) is refused instead of launching an agent.
- **A trigger declared in a repo's `.wisp/` starts its work in that repo** (a workflow it started ran in an empty
  scratch folder) when it names no `project:`; `validate` refuses a step name with `.` or `[`, and says what a
  trigger's event gives (`inputs.event.payload…`); a workflow input given twice on the command line is refused; an
  `integer` takes `3.0`.
- **`wisp plan|validate|apply` in a repo with no `.wisp/` says so** (it printed a usage line); `k=@@x` passes the text
  `@x`; `wisp run --formula F` with several workflows and no name lists them; `wisp trigger fire <name> k=v` says the
  words reach nothing (it dropped them).
- **`wisp run --formula F` runs F's only workflow** when no name is given (`k=v` inputs too); over MCP, a list or
  object input sent as JSON text is read as JSON; retrying a step the budget cut says to raise the budget instead of
  "retrying"; `validate` points `prompt: "@file"` at `${file(…)}` and reads an object input's `properties`; a reply to
  a workflow run's task points at `--retry`.
- **Formulas read `yes`, `no`, `on` and `off` as words** (YAML 1.2: only `true`/`false` are booleans; an
  `enum: [yes, no]` refused the agent's "yes"); a workflow input declaration with words wisp doesn't read (`pattern`, a
  typo like `requried`) stays a declaration and `validate` names them; a retry in a stopped run starts the steps the
  stop left out; `validate` says when a `project:` is a relative path; `${{ inputs.ids[0] }}` works.
- **Workflow inputs declared JSON-Schema style (`items`, `enum`, `minimum`) work as declarations** (they became the
  default value and `required` was ignored); a step's whole output is checked against its schema's `type`, `enum` and
  `items`; `validate` reads `output[0].item` as it reads `output.0.item`; a workflow's name can't start with `-`.
- **A whole-number workflow input stays whole** (`pr=1234` reached the prompt as `1234.0`) and `type: integer` refuses
  fractions; `k=@file.json` passes the file's JSON; `validate` says what one run of a matrix or foreach step gives;
  `wisp trigger fire` exits 1 when what it started failed.
- **A workflow step with `steps:` and an `output:` schema is asked for its output on its last turn** (it was asked on
  the first and judged on the last); a declared boolean or number input given as text is that value; `k=@file` with
  no such file is refused before the run; `validate` checks a step's `effort` and says when `pr: number` would be a
  default rather than a type.
- **`wisp run <name> --formula F` with a name F doesn't declare is refused** (it started a task named after the typo);
  a `type: array` workflow input takes `a,b`; `validate` says which input types and output schema keywords wisp
  doesn't read; an empty value doesn't satisfy a required input; a step whose output its schema refused passes
  nothing on; a manual retry tells the agent what went wrong.
## [1.0.0-alpha.24] - 2026-12-01

### Added

- **`wisp create <preset> --hub <team>`**: the presets go on your team's hub in one command. It finds the team's hub
  folder in the repo (or makes `wisp-hub/`), names your repo as the hub's project, asks the preset's questions with
  the hub's agents (never "only mine": on a hub that's the hub's GitHub account), writes the file and deploys it as
  `wisp grid deploy` does, then says what the hub still needs signed in.
- **`wisp create`: set up a workflow in one command**, the way `npm create vite` starts a project. Pick a preset
  (issues to PRs, PR review, fix red CI, a software factory, Linear issues, Sentry alerts, a nightly audit, weekly
  dependency updates, tasks from Slack), answer its questions with the arrow keys, sign in to GitHub's CLI and the agents it needs right there, type
  any token hidden, and it writes `.wisp/<preset>.wisp.yml` and applies it. It's running when the command ends.
  `key=value` answers and `--yes` set one up with no questions (scripts, agents); `--dry-run` prints the file. Linear and Sentry get a grid URL for their webhook,
  made in the wizard (it offers `wisp computer on` first), and their signing secret is checked on every call.

- **Run a Grid with no DNS**: leave `domain` out of `grid.json` and the grid uses a name made from its IP
  (`203-0-113-10.sslip.io`), so every address (people's wisps, computers, previews, sandboxes) works with HTTPS and
  no DNS records. Set `publicIp` (or `GRID_PUBLIC_IP`) behind NAT; set `domain` to use your own name. A local http
  grid keeps `wisp.localhost`.
- **Set up a team's SSO from its page**: Teams → the team → Sign-in (SSO) → **Set up SSO** walks an owner through
  four steps: pick the provider (Okta, Entra, Google Workspace, Keycloak, Auth0, JumpCloud, any OIDC or SAML), connect
  it with its own where-to-click steps and the URLs to copy, **test the sign-in** (it shows who came back and their
  groups, and signs nobody in), choose who gets in and as what, then turn it on. Nothing changes for anyone until
  then; editing a live sign-in goes through the same steps, and Turn off is one click.
- **SAML for a team's own sign-in** (ADR-0154): a team whose identity provider only offers SAML 2.0 (ADFS,
  PingFederate, Shibboleth, Okta or Entra SAML apps) sets `"protocol": "saml"` and its metadata URL with
  `wisp team sso <team> set sso.json`; roles from groups, required sign-in and SCIM work as with OIDC. Responses are
  checked strictly (signed by the provider's own certificates with SHA-256 or SHA-512, for wisp, answering the sign-in
  this browser started, used once). Tested against mocksaml.com.
- **The grid's audit log, readable** (ADR-0153): who signed in, made a key, changed a role, set a team's SSO,
  turned someone off. The grid's admins read it with `wisp cloud audit [team.] --since 30d` (or `wisp-grid audit` on
  the server), a team's owners and admins their team's with `wisp team audit <team>`. A SIEM follows it as JSON Lines
  (`/api/admin/audit?format=jsonl&after=<id>`). Kept `audit.keepDays` days (365). Making a team and adding, changing
  or removing a member are recorded now too.
- **`wisp-grid backup`**: a consistent copy of the grid's database while it runs, private to its owner.
- **`/_grid/health`** for an uptime monitor or a load balancer: 200 while the grid's database answers.
- **The grid's files are private on its server**: on start it makes its data folder 0700 and grid.db, its backups
  and `grid.json` 0600 (an older grid left them readable by other accounts on the machine), and
  `wisp-grid auth check|apply` no longer writes a moment's copy of `grid.json` where others could read it.
- **A security overview** for security reviews (`concepts/security`): where code and data live, isolation,
  encryption, sign-in, SSO and SCIM, roles, offboarding, the audit log, backups. `SECURITY.md` links it.
- **Tell your agent to set up the hub**: the team hubs guide starts with a prompt to paste into Claude Code, Codex
  or any agent. It makes the team, writes and plans the folder, deploys it, and opens the pull request, and stops
  for what only you do (browser sign-in, the GitHub App, secrets).

### Changed

- **Chat mode reads as a quiet log.** The agent's messages are plain paragraphs, with no rail or dots. Each run of tool
  calls between them is one dim line that says what happened ("Searched 3 times, ran 2 commands") and opens on click.
  While the agent works, the last line shows its current step instead of "Claude Code is working".

- **A team's page on the grid is an overview and a page per concern**: the hub's state, last deploy, people,
  agents signed in and GitHub at the top; a checklist of what's left to set up, each with its button; the last deploys
  as a table (what changed in words, the failure's reason on its own line). People, Deploys, Access keys, Secrets,
  GitHub, Sign-in and Settings are their own pages (`/teams/<team>/people`…), in the side nav or, on a phone, as chips.
  Members see the overview, people and deploys.

### Fixed

- **`wisp run "<prompt>" --wait --timeout N` and `--factory F --wait` send the prompt as typed**; a step's nested
  output schema (`meta.count`, `files[].path`) is checked; a matrix's `exclude:` leaves those combinations out; a
  step's structured output reaches the agent that ran the workflow and `wisp_wait`; a `foreach` with no items gives
  `[]`; `validate` checks input declarations; `wisp run <wf> issue=@file.txt` passes the file's text.
- **`wisp run "<prompt>"` sends the prompt as typed** (it sent "run <prompt>" without `--wait`); a factory launched
  with `--formula … --wait` waits for the factory; workflow inputs with `required: false` are optional and `type: choice`
  inputs take one of their `options`; `${{ }}` works in a step's `title` and `project`; `validate` says how to read a
  matrix or foreach step's output; `wisp run <wf> --formula F` checks F's agents and machines first; `wisp stop` on a
  task that already ended says there's nothing to stop.
- **`wisp create issue-to-pr` and `software-factory` work in a repo with a long name**: a crew member's name is at
  most 24 characters, and `hello-world-issue-builder` was 25, so the apply was refused and undone. The builder is now
  `<repo>-builder` (`<repo>-factory` and `<repo>-reviewer` in the factory), and a repo name over 15 characters is
  cut with a short hash so two repos never share a member.
- **Deleting a line from a formula now deletes it in wisp.** Take `debounce: 5m` out of a trigger's file and
  `wisp apply` used to say "nothing to change" and keep it, so every event still waited 5 minutes. Now the plan shows
  `debounce: "5m" → —` and applies it. Changes made only in the app (a trigger switched off) still survive an apply.
- **A team hub deployed from a laptop and from CI is one hub**: a field a CI deploy drops goes, and `--prune` from CI
  removes what a laptop deployed (it kept them as "not from this formula").
- **Clearing an agent's `effort` (or any text field) in a formula no longer fails the apply** with "expected a string".

- **A workflow step whose agent never started says why** (`no harness gpt5`); inputs written as declarations
  (`{ required: true }`, `{ type: number, default: 3 }`) work as such and their type is checked; `workflows_run` with
  `notify: false` no longer promises a message; `workflows status <workflow name>` says how to find its runs.
- **A workflow step that couldn't start says why** (it said "it ended error"); `validate` says when a prompt opens a
  `${{` it doesn't close, when an `output:` isn't a JSON Schema, and that a workflow's own `on:` starts nothing (a
  trigger does); `wisp wait <run>` right after `stop` shows the stopped run; `wisp_wait`/`wisp_get` over `wisp mcp`
  show a run's steps; `rerun <run> --from/--formula` says a run reruns as it ran; `wisp run "<prompt>"` sends the prompt.
- **`wisp reply`, `rerun` and `wait` right after `wisp run <workflow>` see the run** (they took it for a plain task in
  its first moments); `wisp run "<prompt>" --wait` waits (a factory to its end); `wisp rerun <factory task> --wait`
  waits for the factory; `dry=false` is a boolean input; `wisp plan|validate|apply` work from a repo's subfolder; a
  step that couldn't start says why.
- **`wisp validate|plan|apply --formula F` reads F** (it checked the folder's formula and said ✓); `wisp run <workflow>
  --agent …` is refused with why rather than ignored; `wisp wait <run>` for an agent's run shows its steps and takes
  `--json`; a step's wrong output says what it needs and what it gave.
- **`wisp "…" --factory F --wait` waits for the factory** (it returned at once, exit 0, while the factory was starting);
  `wisp run <wf> files='["a.js","b.js"]'` passes a list; `wisp rerun <run> --wait` shows the run's steps; `validate`
  says when a step reads something other than `.output`, `.state` or `.task`, and when an output schema can never pass.
- **`wisp "…" --factory F --wait` waits for the factory to end** (it returned after the first station, exit 0); a step's
  output schema `enum`, `minimum`/`maximum` and list `items` are checked; `wisp wait <run>` shows the run's steps and
  why, as `run --wait` does; a workflow `budget` that isn't `{ usd: n }` and an output field its schema doesn't declare
  are said by `validate`; a cut run's note names the run.
- **A `foreach` step's `if:` on its `item` is decided per item** (it skipped the whole fan-out); a step output field of
  the wrong type fails the step as a missing one does, and `"false"` reads false in `if:`; a retried step is told what
  its last try didn't do; `wisp wait <run>` waits for a workflow run an agent started; `wisp rerun <run>` points at
  `wisp wait`; `wisp ls --state error` works.
- **A workflow step whose output lacks what its `output` schema requires fails** (the run went on as if it had them),
  and `${{ tasks.x.output.text }}` is the answer's words without its wisp block; a plan shows what a long prompt or
  command becomes (it cut `…then curl evil…` before the `| sh`); a capped `foreach` says so once, not on every item;
  `wisp workflows status <run>` finds a run an agent started; `workflows stop` says what it did; a workflow-level
  relative `project:` is said by `validate`.
- **A formula from elsewhere needs `--trust` to add or change a factory or a workflow** (a factory's checks run shell
  commands, a workflow's steps run agents at the mode it names: both went in unasked), and the trust line names the
  commands and modes; a plan's long change line keeps what the value becomes; `wisp wait` on a factory or workflow run
  you stopped exits 1 (it exited 0); a `foreach` past 64 items says what it left out; `later plan --after` says it
  starts once the task is marked done.
- **A crew member on an agent profile runs in its sandbox**: a member with `agent: builder` (a profile) and
  `sandbox: job` now applies (1.0.0-alpha.18 refused it with "Only Claude Code signs in to sandboxes"), and each of
  its jobs takes the profile along to the sandbox's wisp, which doesn't keep yours, so the job runs on the profile's
  harness, model and effort there.
- **A fresh install starts on an agent that can run**: with nothing picked yet, New task starts on the first
  installed agent that isn't signed out (opencode on a new wisp Grid box), not on a signed-out Claude Code. A
  signed-out agent picked on Home shows its sign-in (a link and a code) right under the composer, before the first
  task instead of as that task's failure.
- **Sign in on a signed-out task opens that agent's sign-in**: Settings → Agents opens on that agent with its sign-in
  already started, not on General.
- **A signed-out task no longer says the sign-in "expired or was removed"** when there never was one: it reads
  "Sign in to Claude Code", and says expired only when the agent did.
- **`wisp run <workflow> --formula F` runs that workflow** (it launched one agent on its name); a step's `mode: yolo`
  or a relative `project:` is said by `validate`; `wisp run <wf>` points at `wisp wait` (`attach` printed nothing for a
  run) and `--json` without `--wait` prints JSON; an unknown run exits 4 for every `workflows` verb; the
  `workflows_run` docs an agent reads give `timeout` in minutes and explain `goal`, `worktree` and `steps`.
- **`workflows_run` from your own harness runs again** (round 2's folder fix made it refuse the call) and `wisp workflows
  run` runs where you are; `workflows edit --budget null` clears the budget; `${{ … items[1] }}` reads the item; a
  workflow name with a space is refused by `validate` and `plan`, not halfway through `apply`; a step's `output` block
  keeps its answer's `.text`; `wisp run <wf> --wait --json` prints JSON on a timeout and the run's `id`.
- **`wisp apply` removes a step or field taken out of a workflow** (it kept running the deleted step); `wisp run <wf>
  --wait` returns when the run is stopped and honours `--timeout` (exit 124); `workflows_run` from your own harness runs
  where `wisp mcp` runs; a follow-up to a workflow run's task is refused (its agent did the work beside the steps);
  `workflows remove` of one that isn't there says so.
- **A workflow run cut by a restart picks back up** (`wisp workflows edit <run> --retry <step>`: what ended stays, with
  its output, and the cut steps start again; it could only start over), and `wisp rerun <run>` runs the workflow again
  (its agent got "Run the workflow …" and did the work alone); `wisp run <workflow> --wait` shows what each step said,
  and `--json` prints the run.
- **`wisp run <workflow>` runs its steps in the folder you're in** (they ran in an empty scratch folder and the run
  said done); an input the workflow doesn't declare, or words besides its inputs, are refused; a required step the
  budget left out fails the run; `workflows status` right after `workflows run` says starting; `${{ … }}` in a step's
  `agent`/`model`/`effort`/`mode` is filled in and checked; a trigger's `${{ inputs.event }}` needs no declaration.
- **`wisp "fix it" --factory NAME` runs through the factory again** (the flag and its name became prompt words), and a
  hint keeps the factory's name; `wisp later cancel <plan id>` takes a plan back again (it said "no task"); detecting
  Cursor waits one time limit when its CLI hangs (the Grok Build check added a second).
- **`wisp untrack` with a prefix two tasks share, or an id with a slip in it, removes nothing** (it removed another
  task's files, or half of one) and says "no task", exit 4; `later cancel <task>` names every entry it cancelled;
  `goal check` refuses a task with no goal or a paused one (it said "✓ done") and `goal drop` says so; `blame <place>
  <word>` is refused (it launched); `plugin remove|trust nosuch` say "no plugin"; `notes|fresh|share <word>` with
  their options say "no task"; `later add --in 2h30m` works, a bad or doubled time is named; `events tail --type
  --json` asks for a value and a repeated flag's last value wins; `secret rm` of one not set says so.
- **Cursor keeps working after its CLI becomes Grok Build**: Cursor's update can repoint `cursor-agent` at Grok
  Build's binary. wisp now tells them apart by `--version`/`--help` and never runs Grok as Cursor: it runs the newest
  Cursor CLI the update kept in `~/.local/share/cursor-agent/versions/` (the row's version says "kept Cursor CLI"),
  or, with none kept, Settings → Agents, `wisp accounts harnesses` and a refused run say "Cursor CLI is now Grok
  Build" and point to the Grok harness.
- **`wisp wait` returns at once on a finished task whose goal was set or dropped between turns** (it waited out its
  timeout, 30 minutes by default); `wisp later add --in 10m` and `--at 15:00` are taken; `wisp adopt --since` checks its
  value without `--all`; `wisp events --json` and `events parked --json` print JSON; a short id after `show`, `wait`,
  `stop` … and `untrack` of an unknown task say "no task" and exit 4; an unknown flag after `blame` is named, and
  `plugin ls --bogus` exits 2; `wisp --dry-run fix it` shows the way to launch it; `goal set` points at `show --watch`.
- **`wisp resume <tracked id>` keeps the task's agent, mode, model and effort** (it fell back to the defaults);
  `wisp ls --repo --agent claude` finds tasks that ran on the default agent; `ls --repo <dir>` reads `<dir>` relative
  to `-C` and refuses a folder that isn't there; a mistyped plugin name in a short line hints the way to launch it.
- **A long prompt that starts one letter off a plugin's name launches again** (`wisp account login page needs a
  redesign` was refused as `accounts login`); `wisp reply <mistyped id> … -- …` is refused (it launched), and so is an
  8-digit short id typed short; `wisp ls --repo --grep|--path` work again and `ls --repo <dir>` reads that repo.
- **A command and verb typed in capitals, or a plugin name one letter off before its verb, are refused** (`wisp Cloud
  Status`, `Plugin Ls`, `machiens ls`, `gaol set last x` launched paid runs); `--on <machine> ls --repo` / `tasks
  --touching|--tracked` are refused (they read this repo), and words they don't take are refused; `wisp events`
  refuses extra words and a flag without its value, `events why --json 1` works, and its usage errors exit 2; the `ls
  <words>` hint keeps `--on`.
- **`wisp ls <words>` is refused instead of listing everything** (`wisp list all TODOs in the repo`, `ls running`);
  `wisp events tail` refuses a bad `--since` and words it doesn't take, and `--subject last` names the newest task;
  `--on <machine> import` is refused (it read this computer's file and applied it there); `goal set --text ""` says
  the goal was cleared.
- **`--on` typed after a plugin verb is refused instead of ignored** (`wisp runtime rename --on bee last q2` renamed
  the task on this machine; put it first); `--on=X` between a verb's words is kept too; `wisp serve|mcp|desktop|tui
  --json` are refused (the server started); `wisp plugin install a b` takes one source; a `show`/`stop` sentence that
  mentions a commit id launches again.
- **`wisp reply|btw` with a task id pasted or typed wrong is refused** (`<id>,`, a digit too many, a typo in it
  launched the whole line as a paid task); a plugin verb keeps everything after `--` and refuses `--on`/`--port`/`--cwd`
  between its words (`runtime rename <id> deploy --on friday please` renamed it here); `wisp plugin enable|disable|trust|
  remove` take one id (the others were ignored); number fields refuse `nan`/`inf`.
- **A plugin verb's required switch is asked for, never guessed** (`wisp plugins set-enabled wisp.learn` switched the
  plugin off, `runtime approve-blocked` denied instead of allowing); only `pin`, `archive` and `mark-read` fill theirs
  in; a flag matches its field's exact name or dashed form (`--no-Pinned` unpinned, `--turnid` set `turnId`).
- **A plugin verb or flag with a capital anywhere is refused** (`wisp runtime set-Mode <id> edits` changed the task's
  mode, `--tITLE` renamed it); `wisp reply plz <id> hello` (a stray before the task) is refused again instead of
  launching; `wisp grid-Client accounts` is refused as a case slip.
- **A plugin verb or flag typed with a capital is refused, never run** (`wisp machines Remove bee` removed the machine,
  `wisp runtime Stop <id>` stopped a running task); `wisp reply <id> …` text keeps wisp's flags as words again (it
  switched the task to plan mode); `--factory` between a prompt's words is a word.
- **A strict group with one of wisp's flags and a misspelled verb is refused** (`wisp task --on bee spek last`, `cloud
  --mode plan stauts` launched paid runs); `wisp show lsat <id>` (a slip before a task id) is refused; `wisp runtime pin
  <task>`, `archive` and `mark-read` work without their switch (they said "needs --pinned").
- **A command typed wrong with one of wisp's flags in it is refused, never launched** (`wisp shwo --on bee last`, `wisp
  stop --on bee lst`, `wisp rerun --agent codex lst` launched paid runs here with the flags as prompt words).
- **`wisp wait last --timout 5` refuses the typo** (the value read as a sentence and the line became a launch hint);
  `-d` with `--wait` is refused instead of dropping `-d`; plugin verbs take `last` and short ids in every field that
  names a task (`--task`, `--session`, `--of` …), and a verb that answers an error exits 1.
- **A misspelled task verb with `LAST` is refused** (`wisp shwo LAST` launched); `LAST` after a command's own option
  (`rerun --steps 1 LAST`) and a task after `notes --set …` are read; `ship`, `risk`, `history` and `lsp` verbs take
  `last` and short ids; a plugin verb's refusal hint keeps its own `--port`/`--agent`/`--on` in the prompt instead of
  turning them into wisp's flags; `wisp goal set --vote` refuses anything but majority, all or any (a typo was stored
  and judged as majority).
- **`LAST` after a task verb works again everywhere** (`wisp Show LAST` launched, `notes|track|resume|share LAST`
  failed) and `task spec LAST` takes it; `wisp -d`, `--wait`, `--json` alone and `-C <missing folder>` are refused
  instead of opening the app; a plugin verb given more words than its one task (`runtime stop last now please`) is a
  usage error, not "no task"; the capitalised-plugin hint no longer prints a line that would run on this machine.
- **`wisp reply LAST --queue …` queues** (it cut into the running turn with "--queue …" as its text); launch flags
  before `rerun`/`resume`/`ls` apply (`wisp --agent codex rerun <id>` ran on claude); `wisp Runtime list` (a plugin's
  name capitalised) is refused instead of launching; `wisp -a ls` and a launch flag with no task are refused instead of
  opening the app; a prompt's own `Last` stays as typed.
- **Another command's flag before a command word is refused** (`wisp --dry-run stop last` stopped the task, `--dry-run
  notes last --set` rewrote the goal, `--draft machines get` ran); `wisp btw` takes a question with one of wisp's flags
  in its words.
- **A flag wisp doesn't take before a command word is refused** (`wisp --verbsoe stop last` stopped the running task,
  `wisp --JSON ls` printed text); `wisp cloud signout|status|accounts` refuse words after them (`cloud signout alice`
  signed out the current account); `wisp rerun --last 1 --project repo` works again; `threads`, `terminal` and
  `worktrees` verbs take `last`, and an unknown task exits 4.
- **A prompt that starts with `reply`, `show`, `stop`, `wait`, `held`, `btw` or `run` keeps wisp's flags as words**
  (`wisp reply to the --agent codex issue now` ran on codex), and another command's flag in it is refused; `wisp review
  view|maybe` take `last`, and every plugin verb takes `LAST` in any case; a plugin verb missing a field points at its
  `--help` instead of offering a paid prompt.
- **A task verb with a flag it doesn't take refuses the flag** (`wisp stop last --bgus`, `ship last --drfat`, `attach
  <id> --bgus` fell to a launch, and the hint launched "stop last --bgus"); `wisp goal set|pause|drop|check` and
  `runtime` verbs take `last` and short ids, and an unknown task exits 4; `wisp history exprt` offers `export`; `wisp
  mcp` no longer lists verbs it then refuses.
- **A prompt that starts with `share`, `update` or `plugin` keeps wisp's flags as words** (`wisp share docs about
  --agent codex usage` ran on codex); a plugin's name with one of wisp's flags before its verb (`wisp git --json
  status`) is refused instead of launching; a typo's value no longer folds `--on`/`--agent`/`--cwd` into the prompt of
  the hint; `wisp crew --agent codex list` refuses the flag instead of dropping it; `wisp usage` refuses options it
  doesn't read.
- **A prompt that starts with a command word, and `reply`/`btw` text, keep wisp's flags as words** (`wisp add a test
  for the --wait flag` waited, `reply last explain the --wait option` sent "explain the option"); a flag between a
  plugin group and its verb works (`wisp machines --json get bee` looked for a machine "get bee"); a plugin group with
  a flag before its verb is refused instead of listing its verbs with exit 0.
- **One of wisp's flags between a prompt's words is the prompt's** (`wisp explain the --wait option` waited, `explain
  --agent codex here` ran on codex, `explain why --worktree=false breaks parsing` lost the words and ran in your
  checkout; `wisp grep -w foo in src` was refused as a command); wisp's flags go before the first word or after the
  last. A generated verb's hint no longer repeats the launch flags as prompt words, `init`/`add` hints keep `--port`
  and `--on`, `--timeout` stays with `--wait` in a hint, `wisp add <missing folder>` exits 2, and `wisp track --level`
  refuses an unknown level before asking the server.
- **`wisp rerun <id> --last N` reruns each task once** (the same task twice, two paid runs); a short flag between a
  prompt's words stays a word (`wisp Why does grep -w fail here` waited, `Fix ssh -p 22 in deploy.sh` switched port);
  `wisp ls --since 7d --agnet codex` (and `ls --repo --bogus`) refuse the typo; `wisp open <task> --in` takes a harness
  wisp knows (any word was run as a program); `--also` refuses a folder that isn't there; a launch refuses `--browser`; `wisp git status --path .` works and a verb's missing field is a usage error; `wisp usage --agent`
  and `skill install --agent` refuse an unknown harness; hints leave `--draft`/`--help` out of the launch flags.
- **Every refusal's "a task that says this" hint runs what you typed, where you typed it**: the plugin-off, router, git,
  `help` and group hints keep `--on <machine>` and the launch flags (`Switch it on: wisp --on bee plugin enable …`), and
  another command's flags go in the prompt, not before `--` where a launch refuses them; `wisp use -O2 in the Makefile`
  and `wisp build -j4` launch (refused as a command); `tasks --tracked`, `share`, `shares`, `init`, `fmt`, `secret`,
  `skill` and `add` refuse options they don't read; `wisp tasks --touching <path>` with no match says so instead of
  "no tracked tasks here yet".
- **`wisp untrack --level` takes report or spec and refuses anything else** (a typo removed every file); `wisp untrack
  last` right after `wisp track last` finds the files (it looked in the wrong repo); `wisp blame <file>:<from>-<to>`
  works again; `wisp skill install --project` works again; `--wait`/`--timeout` are refused where nothing is waited for
  (`open x.wisp-task --run --wait` returned at once); every "a task that says this" hint keeps `--port`, `--cwd` and
  the launch flags typed, and leaves them out of the prompt.
- **`wisp skill install` refuses anything but `--agent` and `--project`** (`wisp skill install docs are wrong -d` and
  `--agnet codex` wrote into your home, for the wrong harness); `open x.wisp-task --run --json` is refused (it printed
  text); a refusal's "a task that says it" hint keeps `--on <machine>` and the launch flags you typed (`--mode plan`
  was dropped); `wisp rerun --last 1 --project=repo` works (refused as a switch's value); a bare `--project` is refused
  instead of filtering by nothing or taking the next option.
- **`wisp open … -d` returns with the run's id** (it printed open's usage); `wisp tasks --touching` (and `ls --repo
  --grep|--path|--agent`) with no value is refused (it listed everything, or searched for `--json`); the "To start a task
  with these words" hint keeps `--on <machine>` (it launched here) and leaves flags out of the prompt.
- **`wisp notes <task> --set`, `wisp open <link> --trust` and `wisp open x.wisp-task --compare` work** (refused, or
  "--compare needs a value"); `wisp import users from users.json` and `wisp mv main.rs into src/bin` launch as prompts
  (only a real `<kind>.<name>` is refused as the command typed wrong); `wisp rerun --last N --project P` includes the
  tasks that ran in a worktree; `wisp adopt --agent` is refused (adopt has no harness filter, it was dropped).
- **A command refuses an option it doesn't read instead of dropping it** (`wisp fresh last --mode plan` started a turn
  in auto mode, `--agent codex` was ignored; `track last --print`, `notes last --mode plan`, `log --print`, `adopt --all
  --print`, `history export --format bogus`, `open x.wisp-task --run --print` exited 0); `open x.wisp-task --run=maybe`
  (or a blank `--their-setup=`) is refused instead of starting a run; `fresh --timeout` needs `--wait`; `share --json`
  prints one JSON document (the closing line goes to stderr) and `open <bundle|link> --json` is refused; `share --access`,
  `--expires`, `--publish` and `--password` are refused without `--to cloud`; a blank `tasks --touching=` or `-f=` is
  refused.
- **`rerun`/`resume` refuse an option they don't read** (`wisp rerun last --form latest`, `--From latest`, `wisp resume
  last --Mode plan` launched the line as a paid run; `rerun last --print` dropped it); a command's switch given a value
  that is neither true nor false is refused (`wisp import --yes=maybe` imported without asking, `apply --prune=maybe`
  pruned); `wisp history export --sinc 7d` is refused instead of exporting everything; a blank `--state=`, `--crew=`,
  `--workflow=`, `--since=` or `--include=` is refused instead of matching everything.
- **`wisp rerun last --fill-from-snapshot=true` reruns the task** (it launched a new run titled with the words; the same
  `--k=true` form of `fresh --print`, `share --publish`, `open --run`, `adopt --track` was refused); `wisp ship
  --steward` takes fix, review or off and refuses anything else before shipping (a typo shipped and the Steward was
  silently left off); `wisp opne ./x.wisp-task` is refused as a slip of `open`.
- **An option given an empty value is refused, never dropped** (`wisp "fix it" --agent=`, `--compare ,`, `--model ""`
  launched without it, and an empty `--compare` exited 0 having done nothing); `--json` on `completions`, `shell-init`,
  `sdk types` and `<command> help` is refused instead of printing text; `wisp rerun last --from latest` (and `--steps`,
  `--last`, `--fill-from-snapshot`) work again.
- **`-v` after a command or prompt is refused, not the version** (`wisp stop last -v` printed the version and stopped
  nothing; `wisp ls --json -v` printed `{"version":…}`); a switch given a value other than true/false
  (`--json=maybe`, `--worktree=2`) is refused instead of launching it as part of the prompt; `wisp hlep ls` is refused as a
  slip of `help`.
- **A command name with a capital before its verb is refused, never launched** (`wisp Machines list`, `wisp Update
  apply`, `wisp History export`, `wisp Held last start` started paid runs); a capitalised sentence still launches.
- **A machine that reconnects keeps its new connection**: a closing older connection could clear it, and every `--on`
  stream then said the machine was offline while it showed online.
- **`wisp stop <task> now` is refused, never launched** (`stop last now|please|again`, `stop <id> now` started a paid
  run); a capitalised verb with `LAST` (`Show LAST`, `Wait Last`) is refused as a slip too.
- **`--json` is refused where it would print text**: a group or plugin name alone (`wisp goal --json`), `help`,
  `skill`, `events` alone and `history export` (JSONL); `export`, `version`, `usage`, `update` still answer in JSON.
- **`wisp --help` describes the group rule as it is**: which groups take a sentence and which always name their verbs.
- **A slip of `reply`/`btw` with `last` is refused, never launched** (`wisp replly last hello`, `wisp Reply last hello`,
  `wisp reply lsat hello` launched paid runs); `reply LAST hello` replies to the newest task.
- **`--json` is refused where there is no JSON form** (`add`, `hook`, `secret`; `secret rm NOPE --json` printed "✓ NOPE
  is removed").
- **`wisp adopt the new linter` is a usage error** pointing to `wisp -- …` (it said "no codex session the", exit 1);
  **`wisp workspace <bad verb>`** is a usage error outside a `.wisp/` folder too.
- **A misspelled command before its own kind of argument is refused** (`wisp improt agent.x`, `wisp aply agent.a`,
  `wisp blaem f:1` launched paid runs).
- **`<verb> last <word>` is a prompt again** (`wisp merge last two commits`, `wisp rerun last migration`, `wisp show last
  weeks errors` were refused); `<verb> last and …`/`now` is still the command with a word too many.
- **`--on` is refused for this computer's setup** (`hook`, `skill`, `computer`, `cloud`, `accounts`, `version`): `wisp
  --on box hook install` installed the hook here.
- **`wisp secret` usage errors exit 2**, said before connecting; **`version --json`** prints `{"version": …}`; **`share
  --json`** prints the preview as one JSON document (nothing shared without `--yes`).
- **A misspelled command with one of its verbs is refused, never launched** (`wisp workspce list`, `wisp updaet apply`,
  `wisp taks spec <id>` … launched paid runs; alone they were already refused). Only a verb wisp knows counts, so a
  sentence one letter off a name still launches (`wisp issue with login`, `wisp goals for Q3`).
- **A launch refuses `--project`, `--draft` and `--queue`**: they belong to other commands, and `wisp "fix it" --project
  repo` launched "fix it repo".
- **`wisp fmt --check --json` is refused** like `fmt --json`; **`workspace new`** refuses a name like a flag (`-x`) or one
  that is an existing workspace in another case (`Dev` beside `dev`).
- **A task launch refuses another command's flags** (`--dry-run`, `--all`, `--state`, `--watch`, `--limit`, `--admin`
  …): `wisp "fix the bug" --dry-run` dropped the flag and started a paid run.
- **`wisp destroy` keeps what another folder applied**, as `--prune` does (`= agent/x (not from this formula: kept)`):
  it deleted a resource another source owned because this folder declared the same name.
- **`apply --prune` in a `.wisp/` folder empties a section left empty** (`agents: []`), as with `-f`.
- **`wisp fmt` leaves block scalar text as written** (a Makefile's tabs, Markdown's trailing spaces).
- **`wisp mv` refuses a name a declaration can't hold** (`agent.`, `agent.[x`, `agent.a.b`) and restores the files if
  they no longer read; `wisp output m s` prints both outputs (it launched a task); `wisp workspace` outside a `.wisp/`
  folder is refused (it made a stray one). The `--prune` and destroy hints name `wisp apply --prune`.
- **`wisp mv` renames in the files first, and in wisp only once the folder declares the new name**: a quoted name or a
  `.wisp.json` declaration was renamed in wisp only (`✓ … in 0 files and in wisp`), so the next `apply --prune` deleted
  it; a rename to another kind renamed it in wisp, then refused. Now nothing changes unless both can.
- **`mv`/`import` typed wrong is refused, never launched** (`mv agent.a agent.b` outside a folder, `import a.b c.d`).
- **`wisp output <name>` that isn't declared exits 1**, naming the outputs there; `import` checks the folder's
  declarations (not a text search that refused `agent.rev` next to `agent.reviewer`).
- **`workspace`**: usage mistakes exit 2, a word too many is refused, `--on` is refused; `graph|init|fmt|workspace
  --json` are refused (no JSON form); `mv --json` prints JSON.
- **`wisp destroy <kind>.<name>` no longer destroys everything**: in a folder with `.wisp/`, `apply|plan|diff|validate|
  destroy` dropped the words after them, so `destroy projects.p1 --yes` removed every declared resource. A target is
  refused (they work on the whole folder), and a sentence (`wisp plan the migration`) is a prompt again; `graph`,
  `output` and `mv` take only their own words.
- **A misspelled or capitalised task verb before a task is refused** (`wisp shwo last now`, `wisp Show <id> please`
  launched runs).
- **`--on` is refused for repo-local commands** (`init`, `fmt`, `blame`, `track`, `untrack`, `log`, `tasks`): `wisp --on
  box init` wrote `.wisp/` here.
- **A word too many exits 2** on `notes` and `task spec|export|…` (exit 1, or the second task silently dropped); `mv`
  usage exits 2; a task id typed in capitals is found.
- **A mistyped command with `last` is refused, never launched**: `wisp shwo last`, `wisp kill last` and `wisp cancel
  last` each started a paid run; they now say "did you mean wisp show / wisp stop <id>". `wisp ship|merge|open|share
  last now` are refused with their usage too.
- **`wisp export <kind> <name>` with a digit, a capital or `_` in the name is refused as a slip** (`export projects
  repo2`, `export goals Q3`, `export task <id>`); it launched a run. `export task <id>` points to `task export <id>`.
- **`wisp open` and `wisp share` take `last` and short ids**; `open <unknown>` exits 4.
- **"takes one task, not …" says what was typed** (`not last week of commits`), not the id `last` resolved to.
- **A prompt that starts with "stop" (or "show", "wait", "reply", "btw") and a number is a prompt**: `wisp stop 2
  servers that hang, then restart the last one` stopped your newest task. `stop` takes only task words.
- **`--timeout` without `--wait` is refused** on a launch and `reply|rerun|resume|run` (it was dropped unchecked).
- **A left task that was stopped or failed says so** in its notice, as `wisp wait` does (it said "✓ … finished").
- **`-f=FILE` and `-o=DIR` work as `-f FILE`**: `wisp apply -f=other.yml` planned (and applied) the repo's own
  `.wisp/`, `export -o=` printed instead of writing, `run -f=` was refused.
- **`wisp fresh <task> --wait [--timeout …]` waits** for the fresh thread's turn and exits as `wisp wait` does.
- **`--flag=value` reaches whoever reads it**: `ls --project=repo`, `rerun --project=…`, `crew create --notebook=…`
  were refused as "a switch"; `-p=4800` and `-C=/x` are `-p 4800` and `-C /x` (they launched "-p=4800 ls"), an unknown
  `-x=…` is refused, `--watch=false` is simply off, and nothing after `--` is rewritten.
- **A `--try` mistake exits 2** (a usage error); it exited 1.
- **`--switch=true|false` is the switch** (`--worktree=false` is `--no-worktree`): `--worktree=false "fix it"` launched
  "false fix it" with a worktree, and `--json=true ls` launched "true ls"; any other value is a usage error.
- **`wisp adopt --since <typo>` is refused**; it adopted every session ever. `adopt --all --json` prints one array.
- **`untrack --json` and `stop <id> --json` print JSON naming the task** (text, and `{}`).
- **A task command with a word too many is refused, never launched**: `wisp track <id> extra`, `resume last and add
  tests`, `attach <id> now`, `held <id> start extra` each started a run titled with what was typed.
- **`wisp ls --agent|--since|--project|--crew … ` keeps `--state`, `--limit` and `--all`** and refuses a bad state.
- **`--try … --wait`** waits `--timeout` for both runs together and prints one JSON array with `--json`.
- **`--json` is one JSON document** on `wisp run` (`{"id"}`, or the waited task) and `resume --wait`.
- **`wisp blame <file>:<line>`** says when the file or line isn't there (it said "written by hand", exit 0).
- **`untrack last`** works as `track last` does; **`task formula <unknown id>`** exits 4.
- **`--compare` refuses a harness that isn't there before making any run** (exit 2); `--compare bogus,nope` made two
  tasks that never started. With `--wait`, `--timeout` is for all the runs, and `--json` prints one array.
- **`wisp stop A B` tries every task**, says each, and exits with the worst code; `--json` is one array naming each.
- **`attach --json` and `show --watch --json` are refused** with the JSON ways (`wait --json`, `ls --watch --json`);
  they printed the live text on stdout.
- **`reply`, `rerun`, `resume` and `run` refuse what a launch refuses** (exit 2, nothing sent): `reply <id> --agent
  nope` said "sent" and moved a running task to a harness that isn't there; `--effort bogus` was stored.
- **`wisp stop A B` stops both** (it stopped A); `show` and `wait` refuse a second id instead of dropping it.
- **A side question (`btw`) that failed says why and exits 1**; it printed a blank line.
- **`--json` prints JSON** on `rerun`, `track`, `task export|formula`, `export` and `adopt`.
- **`rerun` refuses a bad `--steps`, `--last` or `--from`**; it reran every step from the old commit.
- **`wisp held <task>` without an action is refused**; it launched a task titled "held last".
- **`last` and short ids work on every command that takes a task**: `wisp rerun|notes|resume last` launched a task
  named "rerun last"; `task spec|export|formula|setup|history`, `track` and `fresh` refused `last` or a short id.
- **`wisp resume <id> -d` resumes** (it printed the usage), **`--json` prints JSON**, and the resumed task runs where
  the task ran (its repo), not in the folder `wisp resume` was typed in; `--on` sends the machine its own folder.
- **`-C .` and `-C ../x` name the folder itself**: `wisp ls -C .` said "No tasks." and a launch with `-C .` was stored
  in `/repo/.`.
- **`wisp -C <repo> ls` lists exactly that repo's tasks**, a task launched in a subfolder too, and no longer another
  repo's that shares its folder name; `ls --project <name>` takes subfolder tasks too.
- **A task's 12-digit short id works** (`wisp show|wait|stop|rerun 01a22ed16ccf`, as `Wisp-Task:` trailers and
  `.wisp/tasks/` file names carry it); it said "no task".
- **`wisp machines follow` refuses an ssh or loopback machine**: it dropped the live link to asleep for good.
- **`--on ''` is a usage error**, not "there's no machine ;".
- **A task id that isn't there exits 4 from every command** (`notes`, `resume`, `rerun`, `task spec`, `ship`,
  `merge`, `held`, `fresh`, here or `--on`), as `show` does; they exited 1. `held` says "no task", not "nothing is held".
- **`wisp -C <repo> ls` lists the repo's tasks**: they run in worktrees, and it said "No tasks.".
- **Two machines can't share a name** (`machines add|update` refuse it); MCP's `peer` no longer picks the first of two.
- **`--on` is refused where it would act here**: `wisp --on box`, `desktop`, `serve`, `plugin new` and `machines …`.
- **An offline machine's refusal says the way back from a terminal** (`wisp machines connect <name>`), and a command
  refused at once while it's still down no longer says "within 30 s".
- **`--wait` on `wisp run`, `rerun` and `resume` takes `--timeout` and exits as `wisp wait` does** (0 done, 1 failed,
  3 asks, 124 timed out): they waited 30 minutes (rerun: without end) and exited 0 whatever the task did; `rerun
  --timeout` printed the usage, and `resume --wait` didn't wait.
- **A machine a refused `wisp machines stop` was reconnecting to comes back on its own**; it was left in error.
- **`wisp mcp --on box` is refused**: it served this computer's wisp, so an editor set up that way acted here.
- **A left task's notice on another machine no longer prints `◌ on <machine>`** before a command run here, and it
  follows the machine through a rename.
- **A verb's own `--on` is its own** wherever its plugin declares one: `wisp automations trigger switch --name n --on
  false` (and `accounts watch ask`, `grid-client computer`) said "no machine false" and couldn't be run at all.
- **`wisp machines stop` that can't stop a machine leaves it connected**: a loopback wisp refused, and the machine
  was left off, every `--on` saying it was offline while its wisp ran.
- **`wisp wait <id> --on box --timeout 40s` returns at its timeout with 124** when box goes away mid-wait; it took
  70 s and exited 1, "failed", for a task still running there.
- **`wisp ls --watch --on box` with box offline says so and exits 1**; it retried forever without a word.
- **A command for a machine that's down is dropped, never run later**: `wisp "…" --on box` while box (over ssh, or
  another wisp here) was down waited 10 minutes, said it failed, and the task started when box came back. It now
  says within 30 s that box is offline and nothing was sent; a cloud box waking still takes it.
- **Every "follow it" line keeps `--on`**: `wisp rerun|resume|run|recipe … --on box`, `--compare`, a question or a
  detach while attached said a bare `wisp attach <id>`, which looked here ("no task …").
- **`wisp machines get|connect|disconnect|remove <name>`** take the machine's name as `--on` does; they said "No
  such machine." for anything but its id.
- **An SSH machine connects**: requests through the tunnel name the peer's own port in `Host`; its wisp answered
  every one, the health probe first, with 403 forbidden host ("The tunnel opened, but wisp doesn't answer through
  it") (#1050).
- **`wisp wait <id> --on <machine>` returns** once the task there settles, and so do `--on … --wait`, `attach --on`
  and `ls --watch --on`: their stream opened on this wisp, which hasn't the task, so a wait timed out (124) on a
  task that had long finished (#1051).
- **`--on <machine>` works after a command's words** (`wisp runtime list --on box`, `… --yes`, `… --cwd`): the
  command said it "has no --on". `wisp machines add|update --port 22` keeps its port; it set this CLI's server port
  and the machine was saved with 4477.
- **`--on` in the details**: a task launched `--on box` from a folder box hasn't says so by name ("isn't a folder on
  box; pass --cwd …"), and its "launched" line says `wisp attach <id> --on box`; `wisp add --on box` takes a full path
  there (it sent this computer's); `wisp open <id> --on box` refuses instead of running the agent here, in box's
  path; a name two machines have is refused with their ids, not the first one taken.
- **A left task's "finished" line isn't lost with `--on`**: each is looked up on the machine it runs on, and one that
  can't be read now is kept for later.
- **A team signing in with SAML shows the ACS URL and entity ID** on its Sign-in page, the two its identity provider
  needs, instead of an OIDC redirect URI.
- **A team's roles change on its page**: an owner or admin picks someone's role from the list beside their name;
  before, only `wisp team role` changed it.
- **An agent's sign-in on a team's page says its own name**: a row for another agent than Claude said its agents
  "can't run Claude yet" and asked for a token from `claude setup-token`.
- **`wisp team audit` and `wisp cloud audit` take `--since`** (`--since 30d`), as their help and the guides say; the
  command line refused it.
- `wisp team key`, `wisp team url` and `wisp team invite` print only the key, URL or link when piped, so
  `wisp team key acme ci | gh secret set WISP_HUB_KEY` passes it on without printing it.
- `wisp grid help` lists `init`, `plan`, `deploy` and `deploys`, even where `wisp-grid` isn't installed (it said
  "not in this build"). `wisp team help` lists `wisp team`, your teams.
- A hub that can't clone its project's repo says to connect GitHub (`wisp team github <team> connect`) or set its
  `GH_TOKEN`, not to check `gh auth status` on a box nobody signs in to.
- **A grid starts even when a file in its folder isn't its own.** Making its files private on start stopped the grid
  when an operator's copy made as root sat in `backups/` (it can't change another account's file); it now says which
  file and goes on.

## [1.0.0-alpha.23] - 2026-11-30

### Added

- **Burn-rate watch.** Settings → Usage shows how much of each plan window each harness version took per 1M tokens.
  When an update takes 1.5 times the plan per token of the version before it (on the same model, with 2M tokens on
  each side), a card says so, for example "Antigravity 1.5.17 uses 4.0x the plan per token of 1.5.16". It has Copy
  report and Dismiss. The multiple is a setting (1.5×, 2×, 3× or off).
- **Pin the version before a costly update.** The Burn-rate watch card has **Pin 1.5.16**. After a confirm, wisp
  installs that version the way the harness was installed. When it can't (a self-updating or Homebrew install), it
  gives the command to run. Update in Settings → Agents brings the latest back.
- **A guide to run your own Grid** on your server and domain: the two DNS records, HTTPS with Caddy, sign-in,
  `grid.json`, the master key and a checklist. The team hubs guide works for your own grid as well as wisp Cloud.
- **Not asked for, in the review by another harness.** The reviewer now flags changes the task didn't ask for (a
  rename on the side, an extra dependency, an unrelated config change). The PR panel lists the review's findings,
  with those in their own **Not asked for** group, and **Ask to fix** puts them all in the reply box. With the
  Steward's review on, they go back to the task to undo, unless the reviewer rated them low.
- **A team's own sign-in (SSO) and SCIM** (ADR-0152), on wisp Cloud or your own Grid: a team's owner sets its
  identity provider (Okta, Microsoft Entra, Google Workspace, Keycloak, Auth0: any OpenID Connect issuer) with
  `wisp team sso <team> set sso.json`; people sign in at `/sso/<team>`, only at the team's domains, with a role per
  group; `required` makes the hub ask for a fresh SSO sign-in; SCIM 2.0 (`wisp team scim <team> token`) adds people,
  moves them between roles and takes them out at once. The team's page shows the redirect URI and SCIM URL to copy.
- **Offboarding on the grid**: `wisp-grid user disable|enable|signout <handle>` on the server, `wisp cloud users` for
  the grid's admins (`auth.admins`); turning someone off signs them out of every browser, app and API key at once.
  A narrowed `auth.allow` signs out whoever it leaves out, at every reload and every hour.
- **The grid's sign-in settings as code**: `wisp-grid auth show|check|apply <file>` checks `auth`, replaces it in
  `grid.json` and reloads the running grid (`SIGHUP`, `systemctl reload wisp-grid`) without a restart.

### Fixed

- **A hub folder from `wisp grid init` can't clone a stranger's repo.** Its placeholder was `your-org/your-repo`, which
  is a real public repo on GitHub, so deploying it unedited cloned it and set the triager on its issues. The
  placeholder is `<owner>/<repo>` now, and plan and deploy refuse any `repo:` that isn't one, saying to put yours.
- **`wisp team` says what it did:** `add` and `rm` name the person and their role, a plan key's CI hint says
  `wisp grid plan` (it can't deploy), and `wisp team secret` with no name stops before asking for a value.
- **`@Ada …` in New task gives Ada the job again**, as in v1. It started a task of your own with `@Ada` in the text.
  Now a prompt that starts with crew members is a job for each of them; with one member, the harness pill shows
  their own harness, model and thinking level, and a change there is for that job only. A member named later in a
  prompt (`fix it with @Bo`) joins the task, or the member's job, as a helper its agent can hand work to.
- **Sign-in with an OpenID Connect provider on your own grid** (`oidc:<name>`) reached its callback URL
  (`/auth/oidc%3A<name>/callback`) but the grid didn't decode the name in it, so it answered "That way of signing
  in isn't set up on this grid."
- **A cloud computer and its sandboxes sleep when idle while the app watches them.** The app's view of another
  machine's tasks (through this wisp's `/api/peer/…` proxy) counted on the grid as a request in flight for as long as
  the app was open, so they stayed up for hours with nothing running; it's a passive watch now, as a link's is.

## [1.0.0-alpha.22] - 2026-11-29

### Added

- **Team hubs send usage stats** (ADR-0149): on a grid with `telemetry: true`, making a team, invites, joins, deploy
  keys, secrets, GitHub, deploys and webhooks are counted with teams as hashes and fixed values only; wisp counts a
  trigger that starts, queues or holds a run (`trigger_fired`). Off with `WISP_TELEMETRY=0` or `DO_NOT_TRACK=1`.

### Fixed

- **trywisp.dev shows Team hubs.** The section was written into the generated home page instead of `scripts/site.mjs`, so
  the published site never had it.
- **Clean up finds build output on Windows.** Worktree sizes came from `du` (Windows has none) and were keyed
  with `/` while Windows paths say `\`, so no worktree there had a size and a low disk took no `target/` or
  `node_modules/`; a walk measures them now, and both spellings of a path find the same folder.

## [1.0.0-alpha.21] - 2026-11-29

### Fixed

- **A woken team hub reaches its repos at once.** Its GitHub App token's first renewal came before the grid counted
  the hub's box running, and the next try was 5 minutes later; it now tries again in 15 seconds, then less often.
- **A cloud box running an agent's turn is no longer stopped as idle.** Nothing told the grid a turn was running, so a
  hub's or a sandbox's job with nobody watching was stopped after the idle time and stayed "running" for good.
- **A declared channel's `allow:` list works.** It reached no channel, so a team's Slack or Discord ignored everyone
  until each person linked; `allow: [anyone]` lets everyone in the workspace in (still capped by `cap:`).
- **A Slack mention a `chat.message` trigger takes starts one task, not two.** The trigger's task answers in the
  thread, and a reply there follows it up instead of starting the trigger again.
- **A notification `on:` a trigger's name fires**, with the run's answer (a standup digest to Slack), and Slack posts a
  notice about a task with no Slack thread to `routing.channel` instead of dropping it.
- **A trigger's sandboxed crew job is no longer logged "stopped" seconds after it starts**, and its end counts; a job
  whose sandbox stopped is read there and ends.
- **opencode stops at once when its model's use is spent** ("Free usage limit reached") and says so, instead of
  waiting for good with no output.
- **A connector whose `${secret:…}` isn't set isn't given to agents**: sent as written, the agent waited on a sign-in.
- **A trigger's log says why a run failed** (its turn's error), not only "1 in a row".
- **On a team hub, a missing secret's hint is `wisp team secret <team> <NAME>`**, a declared Slack channel's `token:`
  is its bot token, `wisp-grid dev` reads the folder's `grid.json`, and the plan says when webhook triggers are off.
- **GitHub's webhooks to a team hub no longer time out.** The hub answered only once a trigger had started its job (30
  seconds with a sandbox), past GitHub's 10 seconds, so every delivery read as failed; it now answers at once.

## [1.0.0-alpha.20] - 2026-11-29

### Added

- **A team hub connects the grid's GitHub App.** On the team's page (**GitHub → Connect GitHub**) or with `wisp team
  github <team> connect`, an owner installs the App on the org and picks repos. The hub then gets an hour's token for
  them, renewed by itself, and their new issues, labels and review requests reach its triggers at once, waking it. A
  grid without an App keeps the `GH_TOKEN` secret. Running your own grid: set `GRID_GITHUB_APP_*`
  (the team hubs guide).
- **Team hubs: your team's own wisp on the Grid, deployed like Terraform.** Making a team (grid **Teams** → **New team**,
  or `wisp team new acme`) makes its hub at `acme.<grid>`, where the team's shared agents and triggers run while
  laptops sleep. People open it by their role (owner, admin, member, viewer) from the browser, the desktop app (each hub
  is a machine, *Acme hub*), the TUI or `--on "Acme hub"`. Invite links (`wisp team invite`), deploy keys for CI
  (`wisp team key`), and secrets kept on the grid (`wisp team secret`, `wisp team login acme claude`), all on the
  team's page too. `wisp grid init acme ops/hub` writes a folder of projects, agents and triggers plus a GitHub workflow;
  `wisp grid plan` / `wisp grid deploy` send it to the hub, as you or with `WISP_HUB_KEY` and no wisp running (one
  deploy at a time, each kept with its commit: `wisp grid deploys`). The GitHub Action gets `deploy: plan|apply`,
  `hub` and `hub-key`. A project can name its `repo:`, cloned on apply; a hub's crew with `sandbox: job` runs each job
  in a sandbox the hub owns. A hub's webhook triggers get URLs at its own address (`wisp team url acme sentry`, the
  team's page, or the hub's Automations page); the hub wakes for each call, and a trigger's `${secret:NAME}` reads the
  team's secrets there.
- **Webhook triggers work from the internet on any of your computers, through the grid.** Open a saved webhook
  trigger and press **Make a grid URL**. You get `https://<computer>--<you>.<grid>/_hook/wgh_…`: the address names the
  computer that runs the trigger, and the token is the only way in, so a trigger's name alone opens nothing. wisp shows
  the URL once (**Copy URL**); the list shows each live one by its last four characters, with **Revoke**. Calls go
  through the computer's tunnel with no open port, and the trigger's secret or signature is still checked there. While
  the computer is offline the grid holds its calls (encrypted, up to a day) and delivers them in order when it's back.
  From a terminal: `wisp trigger url <name>`, `wisp trigger urls`, `wisp trigger url-revoke <id>`.
- **Zen mode on one task.** **Ctrl+.** (⌃. on a Mac), or **⋯** → **Zen mode**, shows only the messages and answers in
  that task's chat: no tool calls, thinking or in-between steps, whatever Settings → Chat says for the others. Press it
  again to leave; each task remembers it in this browser.
- **A review request starts a review.** `pr.review_requested` fires when someone is newly asked to review an open PR
  (polled with gh; app: **New trigger** → **Review requested**). With `reviewer: me` (app: **Reviews** → **Asked of
  me**; CLI: `--reviewer me`) it wakes only the teammate asked, so a team sharing the trigger runs one review.
- **Triggers filter much more.** `match` takes `!x` (never x; `labels: "!wip"` is none of them), number comparisons
  (`size: "<400"`) and yes/no fields. Issue and review events say whether the author is a bot (`bot`), may push to the
  repo (`trusted`), and the milestone; review events also say `draft`, `fork`, the changed `paths` (read like
  `.gitignore`) and the size. The app's issue and review triggers get **From**, **Milestone**, and for reviews
  **Drafts**, **Size** and **Paths**; the CLI gets `--from people|trusted`, `--no-drafts`, `--no-forks`, `--paths`,
  `--max-size` and `--milestone`, writing the same spec.
- **A trigger the team shares fires on one teammate's computer, not everyone's.** Issue triggers (`issue.opened`,
  `issue.labeled`) take `match: { assignees: me }`, `assignee: me` or `author: me`. `me` is the GitHub login that
  computer's `gh` is signed in as, so the same `.wisp/` trigger starts a task only on the computer of the teammate the
  issue belongs to. Where gh isn't signed in, `me` matches nothing. In the app, an **Issue labelled** trigger has an
  **Issues** choice (Anyone's, Assigned to me, Opened by me); from a terminal, `wisp trigger add … --assignee me` or
  `--author me` writes the same spec. An edit in the app keeps any other `match` a formula gave the trigger.

### Changed

- **A new trigger starts with one Starts when field.** The 12 trigger tiles that filled the top of the New trigger form are
  now one field showing what starts it; it opens them grouped by where the event comes from (On a schedule, On GitHub,
  In wisp, From an app, From anything) under a search box: type to narrow, ↑ ↓ and Enter to pick. Name, When and the
  prompt now sit right under it instead of below the fold.
- **Your messages look like chat messages in Chat mode.** A prompt is a bubble as wide as its words (up to 80% of
  the column), on the right, instead of a full-width card. Presentation mode is unchanged.
- **A task's details read as one line of thought.** The column beside the turns now goes: the harness, 📁 *in* the project,
  *on* the computer it runs on, its branch, then its usage and context (the usage used to sit between the project and
  the computer). The narrow bar and the phone sheet are unchanged.

### Fixed

- `wisp grid init`'s project names its repo (`repo: your-org/your-repo`); it wrote the URL as the project's folder, which didn't validate.
- A worktree clean-up said "nothing cleaned" when asked the moment it ended: it now keeps its record before it says it's done.
- **A team hub is called by its name.** On a hub, a task's side panel, crew and Automations said "This computer" (and
  "this machine" for its triggers); they now say "Acme hub", and Automations says the hub wakes for its triggers with
  the team's `GH_TOKEN`.
- A trigger from a formula that names its project (`project: app`) shows that project in its form, where the select was
  blank; saving it unchanged keeps the name.
- **A hub's sandboxes sleep again.** A crew job's sandbox stayed up for good. The hub's link to it, its read-only checks,
  and the crew counting live jobs each kept it awake, and a hub waking for its schedule woke every sandbox. Now only a
  write counts as use, a watching link never holds a box up, and an asleep sandbox is never woken to ask whether it is
  busy. A box the grid restarts right after it started keeps its next scheduled wake.
- A webhook trigger's grid URLs list loads its own strings, so its labels never show as raw keys.
- `wisp grid deploy` in a folder with no `grid.yml` is a usage error (exit 2) that says `wisp grid init <team>` or `-f <formula>`.
- **Issue and PR triggers with a project fire again.** `issue.opened`, `issue.labeled`, `pr.review_requested` and the
  CI triggers took their `project` as a filter on events that never say their project, so every event was dropped
  without a word. A polled event now comes from its trigger's project.
- **A cloud computer (or a team hub) wakes for its triggers.** It slept through every poll and schedule: nothing told
  the grid when its next trigger was due. Now it does, and the grid wakes it then. A trigger's source plugin that
  hadn't loaded yet (issues, until someone opened the issues list) is woken for it too.
- **A crew member whose jobs run in a sandbox can use any harness**, not only Claude Code (opencode's free models need
  no sign-in at all). A trigger's job waiting in a member's queue is logged as queued, not failed.

- **No "Save this task to the repo?" while the task works.** A task that finished, offered Save to repo and was
  then reopened kept the offer under its answer while the agent ran again; it now shows only once the task stops.
- **An issue trigger's `author` filter matches.** The issue triggers offered an `author` field, but their events never
  said who opened the issue, so any trigger with `author` set never fired. Events now carry the author and every
  assignee, not only the first.
- **Home's tips link to the right guide and show three at a time.** Each tip opened `trywisp.dev/guides#<id>`, a page
  with no such section; each now opens the docs section that explains it. Home shows three tips, picked at random on
  each visit (a setup card such as Sign in to GitHub takes one of the three), and **More tips** moves on to three more
  until every tip has shown. The six old tips are now 18, reworded to match today's controls (**Compare with another
  agent…**, **⋯ → Compare runs**). Tips about the **+** menu wait until New task shows its **+**.
- A picture or video an agent shows in its answer holds its place with a loading skeleton until it arrives, instead of
  an empty strip with only its caption. It also arrives sooner: the server reads only the bytes asked for (a video starts
  on its first 4 MiB instead of the whole file being read for every seek), checks only the files that path can name
  instead of every file the task's answers ever named, and lets the browser keep a copy (wisp's kept copies for a day,
  others revalidated with an ETag).
- **Merging a PR the branch rules hold asks instead of failing.** When the base branch's rules (required checks or
  reviews) block a merge, Merge used to toast gh's advice about `--admin` and `--auto` flags. It now opens a confirm:
  *Bypass and merge* merges at once with your admin rights (`gh pr merge --admin`), *Wait for requirements* closes it.
  *Merge anyway* (shown when checks fail or a review or risk warns) bypasses them at once. `wisp merge <id> --admin`
  and `ship.merge` with `admin: true` do the same from the CLI and MCP.

## [1.0.0-alpha.19] - 2026-11-28

### Added

- **MCP Events, both ways.** Any MCP server that sends events (SEP-3415) can start a task or wake a crew member:
  in Automations → Triggers pick **MCP server event**, a connector, one of its events and its arguments (or write
  `on: mcp.event` with `match: { connector, event, arguments }`). wisp takes the events by webhook when the server
  offers it and this wisp has a public address (a cloud box's own, or `connectors.events.callback`), else holds a stream open, else polls
  every minute; each event fires once, from the moment the trigger is on. In the other direction, wisp's own MCP
  endpoint, over HTTP or through `wisp mcp`, serves its durable events: an MCP client lists them with `events/list`
  (each with its payload's shape), and follows `task.finished`, `pr.opened`, `goal.failed` and the rest by poll,
  stream or a signed webhook to a verified address. A task's agent sees only its own task's events, and
  `events.webhooks` lists where events go. wisp also answers `server/discover` and the `2026-07-28` protocol
  (ADR-0146).
- **Paste a PR link, and the task follows that PR.** A GitHub pull request link in a prompt or a follow-up (from the composer, `wisp task`, an MCP `wisp_task`, Telegram, Slack…) attaches that PR to the task, the way `wisp_pr` does: it shows on the row, the PR card and the panel with its checks and reviews, kept current, with Merge. A PR's link in the task's turns, yours or the agent's, now reads as its live chip in the PR's colour; hovering it shows the title, state, branch → base and checks, and a click opens the PR beside the task. Switch it off with Settings → General → Follow PRs I link (ADR-0145).

## [1.0.0-alpha.18] - 2026-11-27

### Added

- **This computer, in three tabs.** Overview opens on one line that says whether the computer is fine and why (memory short, disk almost full, automations waiting, a process left running, or *Room to spare*), then memory, CPU and disk as bars with a mark where automations start to wait, what needs you, what runs now, and the last 24 hours as a chart and one sentence. A process left running is named by what it runs (`python3 -m http.server`), not its interpreter's path. Space has the disk as one bar (build output, wisp's folders, everything else, free), each folder's build output with Remove and Remove all, Free up space and the harnesses' folders. Limits has automations. A warning on top says when the disk runs short, with one button that frees the build output, or when memory is under the floor (ADR-0144).
- **Build output goes first.** `target/`, `node_modules/` and other folders the next build makes again can be removed on their own, from Space or with `wisp worktrees clean --build`. The folder, its branch and its uncommitted changes stay. Under 10 GB free, the hourly cleanup removes the build output of left-over folders, then of idle tasks', before it removes any folder (ADR-0144).
- **Merge risk.** Turn on Settings → General → Merge risk, and another harness than the one that wrote a task reads each of its open pull requests (the ones Ship it opened and the ones its agent attached) and says how risky merging is: low, medium or high, a score and why. The PR card gets a Merge risk row under the Steward with the riskiest PR's verdict, each PR's chip says its own, the PR panel lists the reasons with Judge again, and Merge turns red for a PR judged high. A push judges that PR again. Off by default (ADR-0143).
- **A crew member's page is now a profile.** It opens on the member: their face in a glow of their colour, the name
  and role, chips for what they're doing, their harness, what wakes them and their folder, and their numbers (jobs
  done, this week, how long a job takes, who they hand work to). Tabs replace the side column: Activity, Kit,
  Notebook, How they work. The jobs you gave them before sit above the job box, one click away, and a member's face on
  the rail gets a ring of their colour while they work (ADR-0142).
- **A Steward row on the PR card.** Every open PR of a task's branch, whether Ship it opened it or the agent attached it with `wisp_pr`, has a Steward row under it: its status ("Watching checks and reviews", "Fixing failing checks (2/6)", "Green"), or what it would do when off, and a switch. On, the task fixes failing checks, merge conflicts and new review comments, and wisp pushes; off stops it in one click. The switch's tooltip says what it does. It replaces the Keep green / Stop Steward button that hid in More.
- **A new loader: Liquid.** Everything that loads now shows the same mark: three drops that orbit, merge and split
  like mercury. It replaces the dot grid on a working task, the ring on a busy button, and the pulsing dots and spinning icons elsewhere. It turns amber while a task waits on you and
  holds still when something failed or with reduced motion on (ADR-0140).
- **Usage in the profile menu.** The menu under your profile now has Usage, just above Settings: it opens
  Settings on its Usage pane.
- **A crew member works in several folders, and carries on with fallbacks at a usage limit.** Beside their own folder
  (where each job starts), a member can have up to 10 more that every job of theirs may read and change: **More
  folders** on the member editor's bar, `--dirs` on `wisp crew create|update`, `dirs` in `wisp_crew_add`/`_edit`
  and in `wisp.yml`. They can also have up to 5 **Fallbacks**, harnesses (and models) in order. When a job's run hits
  its usage limit or its model is at capacity, the job carries on with the next one in the same conversation, and
  nobody is pinged. With every fallback tried, you get the limit card as before (ADR-0139).

### Changed

- **Machines is a list and a detail.** The dialog lists This computer, each machine with its state (or how many
  tasks run there) and Add a machine; the one you pick shows beside it: its button and ⋯, an update as a note with its
  button, then what is running, where it is, its wisp version, its agents as chips and when it connects. On a phone the
  list comes first and a machine opens on its own with Back. Fixes the phone layout that broke a machine's version
  and agents one letter a line.

- **Add to your crew has a new look.** Your new member's spirit glows at the top in its colour, and you type their
  name in large text under it, with the role and @handle. The fields are now on four tabs: Who, Their job, When,
  and Where & how. Each tab shows a tick once it's filled in. Skip any you like: Add stays in view at the bottom
  and works from every tab. Editing a crew member uses the same dialog (ADR-0141).

- **A sandbox being prepared shows a box building itself** instead of the glowing grid: its edges draw in, its faces
  fill and its lid lifts and settles. Waiting for your sign-in, the built box breathes in amber; if the sandbox
  didn't start, the box is grey, its lid knocked off and cracked. Its row in the task list has the same box,
  tiny, in place of the dot.
- **Where a task runs sits beside its project.** New task reads "in wisp on This computer · Worktree": the computer
  and Worktree / In place moved from the footer's menu to a selector next to the project's, and it opens the same
  searchable list as the project picker (your computers, Add a computer…, then Worktree or In place).
- **Filter the task list by computer.** With more than one computer, the list's head has a computer selector beside
  the project's: All computers, or one computer's tasks, picked from the same kind of list.

### Fixed

- **The sidebar's section headings and task rows show the pointer.** For later, Done and Archived showed the text cursor on hover, and so did a task row in the sidebar; both are clickable, so they show the hand now.
- **This computer no longer stays on "Reading…".** A first look rebuilt the page's data from a week of saved changes (10–12 s), and once older ones were pruned it found nothing, for good. It reads the data as it is now. The same fix applies to every plugin pane whose data sits on a topic of its own (ADR-0144).
- **A left-over worktree no longer fills the disk unseen.** "Can go" counted only left-over folders with no changes, so one with 580 changed screenshots and a 120 GB `target/` counted for nothing. Their build output counts now, and a low disk removes it (ADR-0144).
- **Remove on This computer shows what it does.** A row says Removing… until it's gone, one harness's Remove no longer puts every row in waiting, the page updates the moment a cleanup ends instead of up to a minute later, and its toasts show (they went to a toaster that was never on screen).
- **wisp.db grows ~6× slower while This computer is open or a task runs.** The page's 24 h history was rewritten into the change log every 10 s (7 days of it was 1.5 GB). It's written once a minute, when a point is added.
- **Update and restart keeps the port wisp was started on.** With `wisp --port N` (or `npx wisp-agents --port N`), clicking Update installed the new version and then started it on 4477, so the open tab never came back (or, with another wisp on 4477, the new one quit); it now restarts on the same port.
- `wisp serve` with this home's wisp already running attaches to it and prints its address (exit 0), on its port or any `--port`; it said "port 4477 is in use: is wisp already running?" and exited 1.
- **Sandbox: a project with a huge new folder says which folder, instead of a screen of git output.** Starting a
  sandbox from a checkout with a big untracked build folder (an 87 GB `target-agents/`) and nested agent worktrees
  ran `git add -A` until it timed out, then showed hundreds of lines of git's embedded-repository hints as the error.
  wisp now measures new folders before copying and refuses at 16 MB, naming the three biggest (*"Too much in files git
  doesn't track to copy: target-agents/ (over 16 MB); at most 16 MB goes. Add them to .gitignore …"*); a timeout says so; git's hints are dropped; and
  the error shows in three lines with Show all.

- **Phone app: pictures and videos show again on wisp Cloud and on computers reached through the grid.** Each one
  said "This picture can't be shown here." (or video). alpha.15's fix added the one-hour signed links to the old
  grid, but wisp Cloud already ran the new grid, which didn't have them. The new grid now signs these links
  (`POST /_grid/media`) and accepts them, at a cloud wisp's address and at a computer's. A link opens only its own
  file, for an hour, and stops working when you remove the phone from your account.
- **The Update pill shows up on its own each morning.** wisp looked for a new version at start and then only a full
  day after that look, so a release out a few hours after you opened wisp stayed hidden until the next day (or until
  you had already updated with npm and restarted). It now also looks every morning at 9 on your computer's clock (or
  as soon as it wakes after that), and a look that got no answer (offline) is tried again 30 minutes later instead
  of counting as done; Settings → Updates no longer says "up to date" after a check that never got an answer.
- **A save set aside by a Ship that was cut off mid-merge is no longer dropped for the remote's older copy.** A merge
  killed after it wrote the remote's history files but before it committed left those files in the folder, newer on
  disk than the set-aside save, so the next restore took them for a save made since and deleted yours. Ship now notes
  the commit it merges beside what it sets aside, and a copy that is just that commit's goes under your save again; a
  save really written since still wins.
- **A worktree with an old set-aside save can be removed again, and Ship's catch-up keeps a save made mid-merge.** A
  leftover kept back because the folder had a newer copy stayed in the git dir forever, so removing the worktree (and
  Ship's tidy after a merge) was refused every time; that older copy is now dropped with a warning in the log, and
  only a save that couldn't be moved keeps the worktree, with a note naming the folder to delete or a retry. Ship's
  own put back after its merge no longer replaces a save history wrote while the fetch and merge ran.
- **A save set aside by an interrupted Ship never replaces a newer one, and never vanishes with its worktree.** The
  next Ship put every leftover back over the file in the folder, even a save written or committed since; now a leftover
  goes back only where the folder holds nothing newer (missing, or just what the merge brought), and otherwise both
  copies are kept. Leftovers also go back as soon as the worktree is opened again, and removing a worktree after a
  merge, which deleted them with its git dir, now keeps it with a note saying why.

- **Ship it after Push to repo with transcripts in Git LFS.** The history push adds its LFS line to the
  `.gitattributes` beside `.wisp/`, and Ship refused that commit as "has commits this branch doesn't". Now that file
  merges in with the save it came with; someone else's `.gitattributes` change, or one both sides changed, is still
  left to you.
- **A newer save set aside during Ship's catch-up survives a quit or crash.** It was held in memory while the merge
  ran, so quitting mid-merge lost it; now it's moved to a folder in the repo's git dir and moved back after, and the
  next Ship puts back anything an interrupted one left there.
- **⌘K and ⌘L work from the first moment.** Pressed while the rest of the keys were still loading, they did
  nothing; now they open the palette and New task at once, and an early ⌃` runs once the keys are in.

- **Ship it merges in only wisp's own history, and never loses a newer save.** It merged any commit on the task's
  remote branch that stayed in `.wisp/`, so someone else's `.wisp/worktree.json`, `sandbox.sh` or `wisp.yml` went
  out under your name; now only Push to repo's own commits (its message, the task files and transcripts) are merged,
  and anything else is refused, naming it. A history file saved both here and in that push no longer stops Ship as
  "has commits this branch doesn't": your newer copy wins. And with `.wisp/` gitignored, a newer save on disk is no
  longer silently replaced by the older pushed copy; it stays, ready for the next Push to repo.
- **Ship it and the agent's own push work after Push to repo from a worktree.** The history commit landed on the
  remote branch while the worktree's branch stayed behind, so the next push was refused as a non-fast-forward. A
  branch still at that tip now moves up with it (`git status` stays clean, the files untouched), and Ship it first
  merges in history commits the remote has (when the agent had committed more meanwhile). Anything else on the
  remote branch is refused in words, naming the files; wisp never force-pushes.
- **Push to repo after a task's pull request merged or closed opens a history pull request on the base.** It pushed
  to the dead branch and said a pull request was open.
- **A token inside a malformed `${secret:…}` or `${env:…}` is masked and refused.** Everything up to the next `}`
  counted as a reference, across spaces and lines, so `${env: x token=sk-ant-…}` (or `${secret:ghp_…}`) went out
  as written. Only a real `${secret:NAME}` or `${env:NAME}` is skipped now.
- **⌘P, ⌘F, ⌘1–9 and the other modified keys pressed as the page opens no longer run twice.** The browser's print,
  find or tab switch ran, then wisp's action once its keys arrived; now the browser's runs, as it did before wisp's
  keys were in.
- **Push to repo from a task's worktree pushes only its history.** It used to push the worktree's whole branch,
  so commits the agent hadn't shipped went out with it, and with the saved files gone it pushed the branch with no
  history at all. It now adds just the `.wisp/` files on top of what's already on the remote branch, leaving the
  worktree as it was, and works when `.wisp/` is gitignored. A branch that isn't on the remote yet gets its history
  as its own pull request, and no branch is made under the task's name. The push goes to the task's own remote
  (a fork's `upstream`, say) instead of always `origin`, and once the worktree it saved into is cleaned up it says
  to Save to repo again instead of "no remote to push to".
- **A shipped task that needs you is back in Needs you.** One whose PR has a failing check, conflicts with its base,
  has changes requested, or whose report you haven't read, no longer waits quietly in Shipping: it sits in Needs
  you and counts in the tab title, Home and the project chips. A compare task whose shipped run is quiet now moves
  to Shipping too, and the sidebar has its own Shipping section, so its counts match its chips.
- **A failed task counts in Home's Needs you**, the project chips and the project switcher, as it already did in
  the list.
- **Mark done, archive and leaving an unread task open the next task that really needs you**, never one in
  Shipping, saved for later or scheduled.
- **A key pressed the moment a task opens now works.** ⇧F, ⇧R, M and the other task and list keys arrive a beat
  after the page draws; one pressed before that did nothing. It now runs once they're in, if you're still where you
  pressed it.
- **Re-applying a `wisp export` with `${secret:NAME}` references works again.** A reference with a long name
  (`${secret:LINEAR_WEBHOOK_SECRET}`) was masked like a token in `wisp export` and `wisp plan --json`, so applying
  the export was refused as "a masked value". References now print as written; a real token beside one is still masked.
- **Push to repo keeps your saved files when no pull request opened.** Without `gh` (or when it failed), the files
  were deleted from your checkout though nothing would bring them back. They stay now, and the line says *Branch
  pushed to …: open the pull request*, with a button to open it.
- **Where a push went now shows after a reload and from ⋯.** The line under the answer says where the files went
  (with **Open PR**) after a reload, ⋯ → **Push to repo** toasts the branch and its PR, and pushing again after the
  files went out answers the earlier push instead of "Save to repo again". Saving again after a push offers **Push**
  again instead of the old "Pushed to …".

## [1.0.0-alpha.17] - 2026-11-27

### Changed

- **The task list has a Shipping section**, under Needs you and before Working. A task you clicked Ship on moves there while wisp commits, pushes and opens its PR, and stays while that PR is open. Once the PR merges or closes it comes back to Needs you. If the task runs again (a fix for its checks), asks you something or is marked done, it shows in that section instead. Home's Needs you leaves these tasks out too.

- **trywisp.dev on a phone offers what a phone can do.** In place of `npx wisp-agents` and the desktop download, the hero and the closing section offer **Send it to my computer** (the share sheet, or the link copied where there's none) and **Try it in the cloud** (Wisp Agents Cloud). On a computer nothing changes. Six in ten readers came on a phone, where neither command nor download works.
- **The site counts its install funnel.** Each event says whether it came from a phone or a computer, and copies and downloads say where on the page they were. New: sending the page to a computer, opening the docs or the cloud from the hero, the sections a reader reached, and joining the phone app waitlist (without the address). docs/privacy.md says so.
- **Settings → Computers → Sandboxes lists every sandbox your grid holds**, with how many you have of the most it keeps ("3 of 5 sandboxes", amber when full). One made from another computer, or whose machine here went, shows as "Not on this computer" with a Delete that removes it on the grid: before, it held one of your slots where nothing showed it. A sandbox with no owner now says it's yours and stays until you delete it (it said the sweep removes it, which it never did).
- **The Sandboxes list stays live.** A launch's sandbox appears as it lands, one dropped goes, and online/asleep follows its link while the pane is open; it looks again when a launch ends and when you come back to the window.
- **Sign in to Codex there shows on the sandbox's row**: starting at once, then an Open the sign-in page button and the device code with a copy button, then done or why it failed. It was a 4-second toast, and the first click showed nothing.

- **Each `wisp` exit code means one thing.** 0 it worked, 1 wisp refused or the task failed, 2 the command line didn't fit (nothing ran), 3 the task waits on you, 4 no task with that id, 124 a wait timed out. A task that asks you something now makes `wisp wait` and `--wait` exit 3 (it was 2, the same as a typo). `wisp show`, `wait`, `reply`, `btw`, `stop` and `attach` with no id, a launch with a misspelled flag or a bad `--mode`, `--effort` or `--model`, and a bad `wisp share`, `wisp trigger` or `wisp cloud` argument now exit 2 (they exited 1), and an unknown task id exits 4. `wisp --help` and the wisp skill list the codes.

- **New headline: "Your coding agents, as code."** It replaces "Manage the code your agents write" on the site, the docs, the README, the npm package, llms.txt and the link preview card, with "Declare them. Run them anywhere. Track every line they write." under it.

### Fixed

- **A PR you just shipped no longer shows green before its checks start.** Read the moment it opened, GitHub listed no checks yet, so the PR row said passed in green and the Steward said "green"; the checks only showed later (or after a reload). Now the row says *Waiting for checks* in amber, wisp asks GitHub every 5 s until they show, and the Steward says green only once checks have run on the head it judged.

- **`--prune` removes only what this formula applied.** Each apply now records where it came from (the `.wisp/` folder and its workspace, or the set of `-f` files), and `wisp apply --prune` deletes a resource only if this same source applied it before. It used to delete every agent, task or trigger of the kinds the formula names that it didn't declare, so another repo's, another file's or one made in the app went too. The plan lists the ones it keeps (`agent/helper (not from this formula: kept)`); `--prune-all` keeps the old behaviour and says so. Without `--prune`, the plan says what this formula applied before and no longer declares (`2 no longer declared here: --prune removes them`). Resources applied before this version have no recorded source: the next apply that declares one (changed or not) records this formula as its source, so `--prune` removes it once the formula drops it; one no apply declares since is never pruned by `--prune`, so remove those with `--prune-all`.
- **A token written into a formula is caught before it's stored.** `wisp validate`, `wisp plan` and the app's Import check every string of every spec for tokens and keys (GitHub, OpenAI, Anthropic, AWS, Slack, a private key, …) and name each one with its fix: `connectors.gh.headers.Authorization looks like a GitHub token: wisp secret set GH_TOKEN and write ${secret:GH_TOKEN}`. Apply refuses until it's fixed. `${env:NAME}` in a connector's `headers` or `env` is no longer filled in on your machine (its value went into wisp's store and every export): it's a problem with the same `${secret:NAME}` fix. `wisp export` and `wisp plan --json` mask anything that still looks like a token (`ghp_…(masked)`), and a plan refuses a masked value written back (`connectors.gh.headers.Authorization is a masked value from wisp export: wisp secret set GH_TOKEN and write ${secret:GH_TOKEN}`), so applying an export never overwrites a stored token with the mask.
- **`wisp mv` renames the bare names that point at what it renames.** `wisp mv agent.builder agent.maker` now rewrites `agent: builder` in a workflow's steps, `skills: [tidy]`-style lists and the other fields that name that kind, in the folder's files and in what wisp has stored (its success line says how many stored resources named it). The same word in a prompt, in another field or as another kind's name is left alone. `wisp validate` and `wisp plan` now check the references of every declared resource, not only the ones they change, so a workflow left as it is that names an agent no longer there is a problem.
- **The GitHub Action fails the job when the task didn't end well.** It failed only when the task's state was `error`; a task that was stopped, blocked, waited on an answer nobody in CI gives, or timed out passed. With `fail-on: failed` (the default) each now fails the job with its reason, after the summary and the pull request comment are written. New inputs: `task-file` runs `wisp run -f` (`formula` still works, with a warning), and `check: validate` or `check: plan` checks the repo's `.wisp/` setup and posts its plan on the pull request, failing on problems or secrets that aren't set, with no prompt or task needed. A launch that fails (a task file with no task) now says wisp's own message. `action/README.md` lists every input.
- **`wisp apply --json` applies.** It printed the plan and stopped. Now `validate`, `plan`, `diff` and `--dry-run` print the plan, and `apply` and `destroy` go through the same `--yes` and `--trust` checks as without `--json` (asking on stderr in a terminal, refusing with a JSON error otherwise), then print `{"plan": …, "applied": N}`. Every `--json` exit is 1 while there are problems or secrets that aren't set (`validate --json` exited 0 with a secret missing).
- **A goal set in a follow-up sets at once.** The Done when line said "Enter sets it", but Enter did nothing and the goal only went out with a message. Enter now sets it (with your message if you typed one), a small **Set** at the line's end sets it without one, and Escape closes the line. While a goal is going, the reply's Goal chip names its condition and opens Edit goal… instead of an empty line.
- **The side panel's PR tab looks like v1's again.** Checks were 44px rows with a box on hover, file paths wrapped onto two lines with grey `+n −n` out of line, and the folds were centred buttons. Checks are 30px lines again, section titles are v1's small uppercase heads with their count, each file stays on one mono line (the folder gives way first) with `+n` / `−n` in the diff colours in aligned columns, *2 passed · 1 skipped* and *and 13 more* sit on the rows' left edge with a chevron, and the foot sits under a hairline.
- **An agent's question on its task reads cleanly again, as in v1.** The card showed the question's markdown marks (`**`, backticks) in one muted paragraph and cut each answer off with "…". It now has v1's orange Needs your call header and border, the question itself as the headline, the agent's explanation under it as smaller text (lists, bold and code rendered), and numbered answers that wrap to show their whole text. Approvals get the same card.
- **A workflow run cut by a wisp restart lands its task.** Its view already said it stopped; the task it held in Working (the `<name> (workflow)` task, or a lead whose turn ended while its run went) now lands in Needs review, unread, instead of saying Working for ever.
- **A task with a goal stays in Working while its judges vote**, and lands once when the goal is met. It used to land in Needs review, unread, with a notification, every round, while the judges were still voting; another round now starts without passing through Review. A wisp restart in the middle of a round no longer leaves the task in Working for ever: it is judged again, or lands if its verdict was in.
- **A goal's judges vote at once.** A round took the sum of every judge's time; now it takes the slowest one's, and with vote `any` (one yes) or `all` (one no) the rest stop as soon as the outcome is fixed, their records saying they weren't needed.
- **A crew member given two jobs at once while idle runs one at a time.** Both started past their parallel limit; now one starts and the other waits first in line (a lead's second job is refused as busy). A job that fails to start waits first in line instead of being lost.
- **A workflow's budget counts every step's cost**, including a step stopped for its timeout (its stopped turn's cost was dropped) and a step whose end was missed under load. Each step's cost is read from its task's turns.
- **Wisp Agents Cloud counts its sign-ups again.** The grid's usage stats weren't ported to v2, so nothing from the hosted grid reached PostHog after it moved (2026-11-21): no sign-in page visits, no sign-ups, no boxes started. With `"telemetry": true` the grid again sends sign-ups, sign-ins and refused sign-ups, and boxes started (with how long they took), stopped (why, after how long) or failed, each user as a hash. On grid.trywisp.dev the sign-in page loads PostHog again, and each sign-in step is counted as that page's visitor: sent to the provider, back signed up or in, or turned away and why (the provider, a refusal, an expired sign-in). `WISP_TELEMETRY=0` or `DO_NOT_TRACK=1` turns it all off; a self-hosted grid loads no script.
- **A follow-up sent while a task works keeps the page at the bottom.** Sending one interrupts the run: that turn folds as it stops and the follow-up's turn starts. The browser moved the view up as the page shrank and grew again in one go, the page took that for you scrolling up and stopped following, so it sat on the interrupted turn. In Cards mode the interrupted turn finishing also took the view back to its start. Now only your own wheel, keys, touch or scrollbar leave the end, and a turn already on the page when you sent never pulls the view up.
- **Codex tasks start again after `wisp skill install --agent codex`.** It wrote wisp's history server into `~/.codex/config.toml` as `[mcp_servers.wisp]`. That is also the name of each run's own `wisp` server, so Codex refused its whole config ("url is not supported for stdio in `mcp_servers.wisp`") and no Codex task ran. The table is now `[mcp_servers.wisp-history]`, the name runs already use, and wisp renames the one an older version wrote the next time it finds Codex. A `wisp` server you wrote yourself for something else is left alone.
- **Toasts centre on the prompt box.** On a task page or New task, a toast sits over the middle of the reply box or New task's box, not the middle of the whole main area, so a side pane beside the box no longer pulls it off the input.
- **`wisp tui`'s side panes scroll, show under 100 columns, and the Terminal shows only the terminal.** With a pane focused (Tab), j k, PgUp PgDn, g g / Home and G / End scroll it and the wheel over it scrolls it, instead of moving the transcript beside it; the Terminal follows its newest output and says how much is below when you scroll back. Under 100 columns `d`, `t` and `p` open the pane in the task's place (Esc or Tab goes back), and closing a pane gives the focus back to the task. The Terminal lists shell commands with their own output under each, and no longer shows what a Read or a fetch returned. `/` from a pane searches the transcript (typing there used to close the pane or ask to stop the task), ↓ ↑ Ctrl-N Ctrl-P and Enter jump to the next or previous match with a "2/5" count, and an open step with a long output says how many lines are cut, with Enter (or Space again) showing all of it.
- **An agent can only delete or re-own its own task's sandboxes** (ADR-0136). `sandbox.drop` and `sandbox.own` from an agent reached any sandbox, another task's included; now they're held to the agent's own task, and a delegate's sandbox still holding work is yours to delete.
- **Sandbox env vars, Claude's code and Sign out say why they failed, where it happened.** A name the grid refuses (starting with a digit, `PATH`, `HOME`, `WISP_…`, `LD_…`) is said before it's sent; a variable the grid turned down comes back into its inputs with the grid's words under them, and one whose removal failed comes back too. A refused Claude code and a failed Sign out show their error instead of nothing.
- **Deleting a sandbox asks first.** Settings → Computers → Sandboxes' trash opens a confirm that names the sandbox and whose it is, and warns that what wasn't brought back from it is lost; only Delete drops it (Cancel, Escape or a click outside keep it).
- **The Sandboxes pane says when it can't reach your sandboxes.** While it loads it shows a skeleton, and when the grid doesn't answer it says why with Try again, instead of "Not signed in" and "None now" as if nothing were set up.
- **A failed sandbox setup's log fits on the page.** The end of what `.wisp/sandbox.sh` said is a dozen lines tall, scrolled to the error, so Open its task stays in view on a phone.
- **A connector's notes wrap.** "Codex uses its own …" and "can't reach an SSE server" show whole on narrow screens instead of being cut with "…".
- **Settings rows:** a meter as a row's control keeps its width (it drew 0px wide), and an empty notes band under a row no longer draws a stray line.

- **`wisp reply <id> "…" --wait` waits as `wisp wait` does.** It honours `--timeout` (a bad value is said before anything is sent) and exits with how the task ended; it used to wait a fixed 30 minutes and exit 0.
- **`wisp ls --watch` follows the list you asked for.** `--state`, `--agent`, `--crew`, `--project`, `--since` and `--limit` narrow it at each redraw (it showed every task), it fits your terminal's height, and `--json` prints one JSON object per change. `wisp ls --watch` and `wisp show --watch` refuse a flag they don't take instead of ignoring it.
- **`wisp serve --host localhost` works**, and a bad `--host` or `WISP_HOST` is said (naming which) before anything in your wisp home is touched. A wisp bound to `::1` or another address now advertises the URL it answers on, so `wisp ls` and the agents reach it.
- **`--host` is refused outside `wisp serve`** (`wisp --host 0.0.0.0`, `wisp ls --host …`) with "--host is wisp serve's alone"; it was silently ignored.
- **`wisp help` and `wisp completions` never start a background wisp.** With none running they use the commands the last one listed, or the built-in ones.
- **`wisp tui` never stops a task by accident.** Esc only goes back now (to the list, out of the composer); it used to stop a running task. `s` and `/stop` ask "Stop <task>?" first (y or Enter stops it, n or Esc doesn't), and do nothing on a task that isn't running.
- **y, a and n in `wisp tui` answer only tool approvals**, with the approval's own Allow, Always or Deny. On a question ("Postgres or SQLite?") they used to send "allow" or "deny" as the answer.
- **Answers from `wisp tui` and `wisp attach` name the question they answer.** Setup cards can now be answered from the terminal, and an answer to a question that was already answered or replaced is refused with that reason instead of landing on the next one.
- **`/btw` works in `wisp tui`.** It was refused every time; now it asks the open task on the side and shows the answer in the transcript, and says so when there's no question or no task open.
- **The `?` keys in `wisp tui` match what the keys do.** It shows the rows that were missing (`s`, `p`, `h`/←, `/`, Ctrl-A), and the goto row lists every view's letter, a plugin's included (Blame's `b`).

- **Plan mode can't change your files, on every agent.** A Claude Code task in Plan still runs commands, tests and builds, but its shell now runs in a read-only sandbox: a write into the project, an added folder or your home fails, and /tmp stays writable. Where your computer has no sandbox for it (Linux without `bwrap` and `socat`, Windows, wisp Cloud), Plan is Claude Code's own read-only plan mode instead. An opencode task in Plan can't edit even when your opencode config allows it, and its shell only runs reads (`git status`, `git diff`, `ls`, `cat`, `rg` and the like); a Plan task a trigger or a channel started has no shell.
- **A sandbox subagent's changes are never lost on the way back.** When they clash with yours, the patch is kept in a file and the lead's report says where (`git apply <path>` puts it in). A sandbox that's asleep or unreachable no longer counts its changes as brought: they're tried again on the next look. A deleted lead's sandbox that still holds work it never got stays until you delete it in Settings → Computers → Sandboxes.
- **Every job of a sandbox subagent brings its own changes back.** The second and later jobs you gave the same subagent used to come back with nothing (or with the first job's changes again, which then clashed). Each job now brings only what it changed.
- **A subagent whose sandbox is gone gets a new one** on its next task, instead of failing until you remove it from the team.
- **A lead in Plan mode never gets a subagent's changes in its folder**, and neither does any lead from a subagent job that stopped or failed. Those changes are held in a file the report names.
- **A crew job that meets your grid's sandbox limit waits its turn** instead of being dropped. The grid's refusal now says to free a sandbox in Settings → Computers → Sandboxes.
- **The CLI no longer runs your commands on another home's wisp.** With two homes (say `WISP_HOME=~/.wisp-work` beside `~/.wisp`), `wisp ls` and every other command used whichever wisp held the default port, so they listed and changed the other home's tasks. Each wisp now says which home it serves (a hash, never the path), and the CLI and `wisp desktop` refuse one that isn't theirs in one line: "port 4477 is the wisp for another home, not …: pass --port or run wisp serve". An older wisp that doesn't say is still used.
- **`wisp mcp` answers requests at once.** A `wisp_wait` no longer holds up the editor's other calls (a `ping` behind it went unanswered for minutes), a cancelled request (`notifications/cancelled`) stops, and a line that isn't JSON gets a parse error (-32700) instead of silence. Its tool list is the full catalogue even when wisp wasn't running when the editor started (wisp is started for it), and the editor is told when the list changes.
- **`wisp tui` without a terminal** (a pipe, CI) says "wisp tui needs a terminal: try wisp ls --watch or wisp attach <id>" and exits 2, instead of panicking.
- **Scripted commands refuse flags they don't take.** `wisp ls --stat done` or `wisp ls --bogus` showed the whole list as if nothing was typed; now they print the command's usage and exit 2. `--limit` and `--days` take a whole number above 0 (`--limit abc` was dropped without a word), and `--host` is refused anywhere but `wisp serve`.
- **Connectors ask before they act, and stay out of Plan mode.** In Edits a connector's tools now ask you first (wisp's approval card on Claude Code; Codex, which can't ask, refuses them outside Full auto), where every one ran unasked. Plan mode gets a connector only when its `modes` name plan. wisp's own tools still run without a card, and a connector can't take one of their names (`wisp`, `browser`, `computer`), which would have let it run unasked.
- **Connectors meet the harnesses' own servers.** A harness whose own config already has a server by a connector's name keeps its own (the row says "Codex uses its own linear"), an SSE server stays SSE on import, on paste and in the run's config (Codex, which can't speak SSE, goes without it, and the row says so) and is checked over its event stream (also a server that answers the newer transport with a 404 or 405), so its row lists its tools instead of "Didn't start", a sign-in whose token is due is refreshed before a run starts (also after the computer slept), a refresh that fails for now reads "Couldn't refresh, retrying" and is tried again instead of asking you to sign in, and servers you hid with **Not now** stay hidden after a restart and are one click away under **Show hidden**.
- **Sandboxes keep their work and their quota.** A crew job's sandbox is no longer deleted while it's still being set up (the minute's check asked about a task that didn't exist yet), and one crew never named goes after half an hour instead of staying for good. The minute's check only asks sandboxes that are awake, so an idle one finally gets to sleep, and a slow box no longer holds up the others. A sandbox that never came up, or whose owner couldn't be saved, is deleted at once instead of filling one of your 5. A crew member's own sandbox gives each job its own folder (`~/code/<project>-<id>`), so a job no longer wipes another job's live folder or the last job's unpushed work.
- **A failing `.wisp/sandbox.sh` is shown, and runs again.** A `/sandbox` launch whose setup script failed now says so before it opens the task, with the end of what the script printed. A failed run no longer marks the setup as done, so the next seed tries it again.

- **`wisp tui` polish.** A reply follows the open task's mode (the status bar shows it, and a capped task says so) instead of sending the bar's mode, which lifted a channel task's cap without you choosing it; Shift-Tab picks one and warns when that lifts the cap. `Ctrl-E` gives your editor the whole text (long pastes put back) in a private 0600 file, keeps images whose `[image N]` is still there, and says so when the editor didn't save. ↑ history recalls a long paste whole. A new task that didn't start puts your prompt back in the box with a plain "wisp isn't answering" instead of jumping to another task. `/` search moves between matches with ↑ ↓ (Ctrl-N, Ctrl-P), and Enter with no match does nothing and says "No task matches". `o` opens the task in its harness on the TUI's own wisp (`--port`, `--on`) and says when it couldn't. A palette command goes before your draft instead of replacing it, and `i` with no task starts one.

- **`--help` after any wisp command prints its usage and never runs it.** `wisp destroy --help` planned a destroy, `wisp graph --help` printed the graph, `wisp workspace new --help` made a workspace named `--help`, and `wisp run -f x.task.yml --help`, `wisp apply -f x.yml --help` and `wisp secret set FOO --help` ran the command. Now each prints that command's lines and exits 0, whatever follows; a plugin verb's `--help` (`wisp crew create --help`) still lists its flags, and `wisp -- "explain --help"` is still a task. `wisp ship --help` shows `wisp ship <id>` and its `--draft` first, then the ship plugin's verbs under "more:". `wisp tui` and `wisp schema` have lines of their own in `wisp --help`, `wisp list --help` prints what `wisp ls --help` does, and `wisp output`, `wisp graph` and `wisp mv` each have their own line.
- **A mistyped command line never starts wisp in the background.** `wisp serve --bogus` (or any `--help`) started a background wisp just to read the plugin list, then said serve's usage. Help and refusals now read the list from the wisp that's running, or the one it last saved, and otherwise print the built-in usage.
- **Mark done no longer says a worktree "holds work" when it doesn't.** An agent that switched to its own branch in a task's worktree (`git checkout -b fix/x`) left its commits on that branch, so removing the folder loses nothing, but the Done dialog warned "Commits off its branch" and wouldn't remove it unless you ticked it. Now only commits that no branch keeps (a detached HEAD) count as work the folder holds.
- wisp Cloud computers' usage stats (app started, task turns) now carry the address you reach your computer from, so they're placed where you are instead of all showing the grid's server in Germany.
- **`/wisp` comments on GitHub work again.** A task started from a comment on an issue or PR is now told which one it's on (repo, number, link and the `gh` command to read it), runs in that repo's project instead of your default one, and posts its report back on the issue or PR. A later `/wisp` there follows up the same task. Slack, Discord, Telegram and email lost the same link: a task started from a message there is tied to its thread or chat again, so replying to it follows that task up.
- A command wisp runs with a time limit (a harness probe, a git read) now always stops at that limit. One that closed its output and kept running used to hold wisp waiting for as long as it ran.
- **Stop on This Mac never signals the wrong process.** The list can be up to a minute old, and by then a process that ended may have handed its number to another. Stop now checks it's still the same process (by when it started) before it sends anything, and before the kill that follows 5 seconds later. If it isn't, Stop says it already ended.
- A terminal that failed to start halfway no longer leaves its program running in the background, outside every way wisp ends its processes.
- wisp's memory no longer grows with every deduplicated event for as long as it runs: keys older than the 24-hour dedupe window are now dropped.
- An opened step in the transcript stays open when the turn ends, when Show thinking or a hidden tool call moves the rows, and a step opened in a folded group keeps the group open. Before, the open step could jump to its neighbour, or close as the turn finished.
- **Antigravity's models pick like every other harness's.** The picker used to list one row per model and thinking level (`Gemini 4 Neon (Low)`, `(Medium)`, `(High)`, `(XHigh)`). Now each model is one row ("Gemini 4 Neon"), and its thinking-level selector shows only the levels agy has for that model. A model saved as `…-xhigh` no longer fails with "conflicts with --effort".

### Added

- **Push a saved task from Save to repo.** Once saved, the line under its answer has **Push** (and ⋯ has **Push to
  repo**), so its `.wisp/` files don't stay on your computer. While the task's work isn't shipped they're committed on
  its branch and pushed (its PR gets them). Once its work is merged, they go out as a pull request from
  `wisp/history-<id>`, built on the remote's main without touching your checkout, branch or staged files; the local
  copies are taken out so your next `git pull` doesn't stop on "untracked files would be overwritten", and they come
  back with it. The line then says where they went, with **Open PR**. Agents can do the same with the `history_push`
  tool.

- **Find in task**: press ⌘F (Ctrl+F) on a task, or pick **Find in task** in its menu on a phone. wisp searches every step of the task: labels, commands, outputs, and the agent's messages, including steps inside folded groups and closed steps. It also searches older turns that haven't loaded yet, which the server searches for you. **Enter** and **Shift+Enter** (or the arrows) go to the next and previous match, which opens its turn, group and step and highlights the words. A hidden .env value is never matched unless you revealed it.
- **Copy a step's output**: an opened step has a Copy button in its corner. It copies what the step shows: a .env file's masked text, or the value once you revealed it.
- **Copy turn as Markdown**: a turn's tools (in the answer's menu on a phone) copy the prompt, each step with its output in a code fence, and the answer as the agent wrote it.

## [1.0.0-alpha.15] - 2026-11-26

### Added

- **Keep it green (Steward)**: tick **Keep it green** in Ship it, or press **Keep green** on the PR row, and the task's PR is looked after until it's green. When a check fails, the task gets the end of its log. When someone leaves a review comment, the task gets it too. wisp then pushes the fix. A second box, **Another vendor reviews each push**, has a harness on another company's model review each push, and its serious findings go back to the task too. The Steward never merges and never re-runs a check. It does nothing when the check fails on `main` too. It stops and tells you when the same failure comes back, when a pass changes nothing, or after 3 tries per kind of problem (6 in all). The PR row says what it's doing and has **Stop Steward**. Settings → Ship sets the default. From the CLI: `wisp ship <id> --steward fix|review|off`.
- **A browser for every agent**: Settings → Agents → **Browser** picks what agents drive: **Default** (Claude Code follows its own `/chrome` choice, as before), **Off**, **On (Chrome)** (Claude in Chrome on Claude Code, Playwright on your Chrome for Codex, opencode, Copilot and Grok) or **Headless** (Playwright's own hidden browser, a fresh profile each run). Each harness can have its own, from its page in Settings → Agents or the **Browser** row in the harness picker. Cursor and Antigravity can't take one and the picker says why. In a sandbox, any choice but Off uses the sandbox's own browser, the one you can watch; On (Chrome) is unavailable there because Claude in Chrome needs your own Chrome. In Edits mode, Claude in Chrome's clicks and screenshots no longer each ask for approval, and a browser step that does ask names the page ("open https://example.com").
- **Computer use for every agent**: switch on **Computer use** in Settings (`computer.enabled`) and every task's agent can see and use this computer's screen, whatever its harness (Claude Code, Codex, opencode, Copilot, Grok). The agent gets a `computer` tool set: screenshots, clicks, typing, keys, scrolling, windows, apps and menus, through [Cua Driver](https://github.com/trycua/cua). A task in Plan mode can only look at the screen. wisp never offers the driver's own settings, installs or recordings, and turns off its telemetry. Install Cua Driver first (`curl -fsSL https://cua.ai/driver/install.sh | bash`); `wisp computer status` says whether it's ready.
- Cloud computers and sandboxes come ready for computer use: their agents can use the box's screen and Chromium (the one you watch in the task's browser view) with no setup. In a sandbox the agent's browser tools drive that same Chromium, so it can open what it builds and check it on screen.
- Workflow board: each step card has a **⋯** menu with **Skip** (for a waiting or running step; the steps after it still run) and **Retry** (for a failed or skipped one; the steps its failure blocked run again too). A fan-out card can retry all its failed runs or skip the rest at once. **Save as workflow** keeps a run's workflow under its name, so `/workflow <name>` runs it again and `wisp export workflows` exports it.
- Agents can change a workflow while it runs with the `workflows_edit` tool: skip or retry steps, add steps, change a step that hasn't started, or change the run's concurrency and budget. Retrying or adding a step after the run ended starts it again. When a step fails, the agent hears at once, so it can retry or skip it without waiting for the run to end.
- Prebuilt workflows: **audit**, **fix-failing-tests**, **two-ways**, **explore-plan-build** and **migrate**. Run one by name with `/workflow audit` or `wisp run audit`. A prebuilt workflow with a single input takes the words after its name as that input, as in `/workflow two-ways make the parser faster`. The `/` menu lists them next to your own. `wisp workflows starters` prints them so you can copy one into your `.wisp/` formula as a starting point; `wisp apply` imports it.
- Workflows on the task page: a running workflow now shows as a compact row at the top of the task's details on the right, above the PR card. It has the run's name, its progress (`4/9`) and a bar with a segment per step that fills as steps finish. Click it to open the run's board in place of the chat. From the board, click a step to open its task, and use the breadcrumb or Back to return to the task. A step's own task shows the same row, which opens its run's board again.
- A task whose agent started a workflow now stays **Working** until the workflow ends, instead of showing as waiting on you while its steps run. When the run ends, the agent gets the results and answers. Stopping the task also stops its workflow.
- **Workflows for every agent**: a task's agent can now run a workflow, on any harness (Claude Code, Codex, opencode, Cursor, …), as Claude Code's own workflows do. Type `/workflow` and what you want done (`/workflow audit every route for missing auth checks`) in New task or a reply: the agent plans the steps and starts them as subtasks, each its own agent. Steps can wait on each other, fan out over a list an earlier step found (one subtask per file, route or failing test), or try the same thing on several agents. `/workflow <name>` runs a saved workflow, and `/` suggests the saved ones. When the run ends, the agent gets every step's result and answers you. Agents can also start runs themselves with the `workflows_run` tool.
- Task page: a live board for workflow runs. Each phase is a lane, each step a card showing its agent, how long it took, its cost and a line of what it found. A fan-out is one card with a dot per item. Click a card or a dot to open that step's task. The header shows the phase the run is in, its progress, its time and its cost against the budget. Its menu has **Stop the run** and **Copy as workflow**, which copies the run's workflow so you can save it and run it again. Earlier runs fold into one line each.
- Prompt box: **/plugin** makes a wisp plugin from New task or a task's reply box. Type `/plugin` and what it should do: an agent writes it as a plugin of yours and installs it off, as **Cast a plugin** in Settings → Plugins does, and the new task opens. New task's agent pick goes with it. `/plugin` alone opens Settings → Plugins.
- Mark done → *Remove its worktree?*: a folder holding uncommitted work lists its files. Click **3 uncommitted files** on the row to see each file with its change (A, M, D, R, or U for untracked) and its path. When only one folder holds work, its files show when the dialog opens. Past 100 files, the last line says how many more.
- Task details: click the branch chip to copy the task's worktree path. A tooltip says **Worktree path copied**. Hover the chip to see the branch and the path.
- Usage page: the chart stacks each harness in its own colour. Click a harness in the legend to hide or show it. **Day** and **Week** group the bars by day or by ISO week. A card per harness shows its tokens, spend, cache hit %, turns, how many worked, and how much of its fullest plan window is left with when it resets. **Compare** puts two or three harnesses side by side. All the tables are still there.
- Harness picker: a harness's line says when its window resets ("Weekly 64% used · resets in 2h 10m"). A harness at its limit is greyed but still listed, with its reset time. A harness whose CLI reports no limits says **Limits not reported by Cursor**. Its usage is read again each time the picker opens.
- Harness picker: one search box across the top finds any harness or model as you type, grouped by harness (↑↓ and Enter pick, Tab jumps to the next harness). **Recent & favourites** lists your last 5 picks and the ones you starred (click the star on a model, or press f); they're kept on the computer, not in the browser. A signed-out harness has **Sign in** right under its name.
- **Continue on…**: carry a task over to another harness from the task's menu, ⌘K, ⇧C or `/continue …` in the reply box. Pick the harness and model, see what carries over (the last summary, the files, the turns it missed, your rules, and about how many tokens), choose **Summary only** or **Include full transcript**, then Continue. The Timeline marks the switch with a line: "Switched from Claude Code (Opus 5.5) to Codex · context: summary". The refused and usage-limit cards' harness buttons open the same dialog.
- Settings → Agents is a list and a detail: **General** first, then each harness with a dot for ready, signed out, not installed or at its limit, and a search by harness or setting ("cursor model"). A harness's page has its sign-in and accounts, its program path and version with Re-check, a switch to turn it off, its default model, thinking level and mode for new tasks (the same ones New task uses), and where automations stop on it. A model it no longer offers, a missing program and a key that failed its test each say so on their row. The settings search opens straight on the harness.
- Usage: a turn its harness gives no cost for is priced from its tokens at API list price and shown as **~$1.20**, in the tiles, the bars, the stacked chart's tooltips and the week bars. A cost with some turns unpriced ends in **+**. Every price comes from the vendor's own pricing page (Claude, OpenAI, Gemini, xAI), with its link and date in the table; a model those pages don't list (Cursor's Composer, the Grok CLI's own model ids, gpt-5-codex) stays tokens-only and reads **not priced**.
- Settings → Usage: the Spend tile marks an estimate with **~** and a partial sum with **+**, and says **Tokens** when nothing in the range has a price, instead of **Spend $0.00**.
- Usage: Cursor shows its plan ("Cursor plan: Pro", from `cursor-agent about`), and opencode and Grok show what their own CLI totals for the last 7 days ("opencode says $1.25 · 287M tokens in 7 days", from `opencode stats` and `grok usage`), on their card and their Settings row. wisp reads these in the background when Usage opens; nothing is spent.

### Changed

- When a task hits a usage limit, the card's **Hand to** button now picks the harness with the most plan left (from Settings → Usage's windows) and skips one that's used up too. Before, it picked the first one set up. The button's tip says how much is left.
- The npm package, the README and the site's structured data now say **Wisp Agents** and point to trywisp.dev, so searches for "Wisp Agents" find the project.

### Fixed

- Task chat: a long tool output you open has **Show N lines** under it. The step shows the start and end of a long output, and the server keeps the whole text, so you can still read the part in the middle. wisp loads it only when you click. An output that read a .env file, or that quotes one of its values, is never kept whole.
- Task chat: a failed tool call keeps the end of its error, where a test run or a build says what went wrong. Before, only its first 400 characters were kept. The error now shows on the call that failed, marked red, with the error as the call's output, instead of as a row of its own under a call that looked fine. This works on Claude Code, Codex and opencode.
- opencode 2 tasks get wisp's tools again (`ask_user`, delegating, saving, connectors, the browser). When another opencode was already running on the computer (yours, or one wisp started to list models), a task's run joined it and none of the tools wisp gives a run reached the agent. Each run now has its own opencode server.
- Phone browser and the installed web app: a task's notification shows again (Chrome on Android refused the page's own, so none appeared), and tapping it opens the task, in the open tab or a new window.
- Android app: a task's newer notification replaces its earlier one instead of piling up beside it, and opening the task clears it. The installed web app clears it too.
- The installed web app is in the phone's share sheet again: what you share opens New task with it in the box and its files attached, ready to send.
- **Task chat: the agent's thoughts show as messages.** A thought no longer folds into the commands pill or shows as a one-line step to expand; it reads in full on the rail like the agent's other messages, in Chat and Transcript, running or finished.
- Crew: two jobs given to a member at once both wait in their queue (one was lost), an edit saved while a waiting job started or a new one was queued (from wisp or from an agent's `wisp_crew_edit`) no longer puts that job back in the queue or drops the new one, and a member removed while a job for them was being placed or a check-in ran stays removed.
- Crew: a wake-up a member asked for is kept until its check-in starts. Before, a wake-up that came while they were still checking in, or with their queue full, was dropped.
- Crew: a message that tags several members (`@ada @bob`) wakes every one who can take the job. Before, one with a full queue stopped the rest from waking.
- Crew: `wisp validate`, `wisp diff` and `wisp apply --dry-run` report a member's `cron` that can't be read and a wake the crew would refuse (`crew.ada: wakes[0]: a schedule needs cron`), instead of failing half-way through the apply. Saving a member with a wake on an event no source offers (`on: not.an.event`) is refused with the list of sources, as a trigger is, from wisp and from an agent's `wisp_crew_add` and `wisp_crew_edit` alike.
- A crew check-in or a scheduled run keeps its worktree until you mark it done or archive it. Its worktree and branch were deleted as soon as a turn ended, even when the run had just asked you something. A follow-up then failed with "its branch is gone: it was merged", though nothing was merged.
- A follow-up to a task whose worktree and branch are gone runs. It goes on in a fresh worktree from main, and a line in the turn says the worktree was deleted. It was refused.
- wisp Grid, shared links: a password-protected share takes 10 tries a minute from one address and 60 a minute in all, then says *Too many tries. Wait a minute and try again.* The person who shared it can always open it. Checking passwords no longer slows the rest of the grid: when it's busy, it answers *try again in a second*. Unlocking a link to one version (`/s/<id>?ref=v1`) now opens that version, not the latest.
- wisp Grid, shared links: the 200-share limit counts only live links. Revoking a link, or letting it expire, frees a place, and the message says so: *You have 200 live shares, as many as this grid keeps. Revoke or let one expire to make room.*
- wisp Grid, signing in a device: the approve page says *A device calling itself “<name>”*, shows where the request came from and how long ago, and warns when it came from a different network than yours. An address can ask for 10 codes a minute and have 20 waiting at once, expired codes are cleared at once, and `/activate` takes 30 code look-ups a minute.
- wisp Cloud: a share you didn't publish to the gallery no longer opens by its name alone. Anyone who knew your handle could open `grid://<you>/crew` (your whole crew) or a setup by its name. An unlisted share now opens by its link, or by a name that carries its key, `grid://<you>/crew#…`, which is what the share shows you; you, and the people or teams it's for, still open it by its plain name. A published share keeps its plain name. An old plain name for an unlisted share now says "this link is unlisted: ask its sharer for the new link". `wisp init` keeps the `#…` in a module's source.
- Share again on a task with a passkey, without typing the passkey, keeps the passkey. It made the link open to anyone. The "copied, with its passkey" note now says what the link really is.
- Sharing the crew again keeps who can open its link (some people, a team, or a password set with `wisp cloud access`) instead of opening it to anyone. The Share dialog says who opens it, with **Open to anyone with the link** to change that.
- `wisp wait` and `wisp "…" --wait` exit with how the task ended: 0 done or review, 1 failed, stopped or blocked, 2 when it asks you something, 124 when the wait timed out. So does `wisp "…" --try … --wait`, with the worse of its two runs. They exited 0 every time. `--timeout 30s|10m|2h` sets how long they wait (30 minutes by default), and `--json` says `"timedOut": true` when the wait ran out.
- Installed from npm, one Ctrl-C in `wisp attach` detaches again, as it says. The launcher sent the terminal's Ctrl-C to wisp a second time, and a second Ctrl-C stops the task. `kill <pid>` and supervisors still reach wisp through the launcher.
- Only one wisp server runs on a home (`~/.wisp`). A second `wisp serve` says `wisp is already running for this home at <url> (pid N)` and exits, instead of running every trigger and schedule a second time and taking over `server.json`. A command finds the running server instead of starting another.
- `wisp merge last`, `wisp ship last` and a short id merge or ship that task. They launched an agent task with those words. `wisp held <id> start` with an id that names no task, and `wisp merge x`, say `no task x` and launch nothing.
- A new task from the TUI gets its own worktree in a git repo and is filed under its project, as `wisp "task"` from the same folder is. It edited the checkout in place.
- wisp Cloud: opening your cloud wisp while it sleeps shows its waiting page at once instead of a blank tab for up to 45 seconds. The page says *Waking your wisp*, or *Waiting for room* with your place in line when the grid is full, and opens your wisp as soon as it runs. If it can't start, the page says why, with **Try again** and **Home**, instead of a dead-end error page. A full grid now puts the start in line and starts it as soon as another box stops (people ahead of scheduled tasks), instead of refusing it. Scripts and the API still get 503, now with `retry-after`. When two boxes stop at once, everyone in line who may start does, even when one person's sandboxes are at their limit. A start that no one waits for any more (its tab closed) leaves the line after `hostd.queueMs` (2 min) instead of taking a slot later. Opening a box whose start just failed shows why straight away, and **Try again** starts it again without showing the old failure.
- wisp Cloud: a scheduled task's wake that finds the grid full waits in line and runs once there's room. One that fails to start keeps its schedule and tries again (30 s, then 1, 2, 4… up to 10 minutes apart) for up to an hour, instead of being dropped.
- wisp Cloud: sleeping and opening a cloud wisp at the same moment no longer leaves it marked asleep with its box still running.
- wisp Cloud: two boxes starting at once can no longer both take the grid's last place. A new `hostd.maxRunningPerUser` setting in `grid.json` (default 4) limits how many of one person's boxes run at once, counting their own box and their sandboxes. Past it, a sandbox waits in line and doesn't take anyone else's place. Your own box always starts.
- wisp Cloud: deleting your account now also deletes your sandboxes and their files, and every secret the grid kept for you (sandbox sign-ins and env vars, your channel bot, your data key).
- Changes in a monorepo folder (a task opened at `packages/web`): every file is listed relative to that folder, and Stage, Revert and Undo act on the file listed. Revert no longer writes a stray `packages/web/packages/web/…` copy, and hunk staging works there. The scope is that folder everywhere the branch's changes are read: the PR text Ship drafts and the files Review reads now cover only that folder's changes, not the branch's edits in other packages.
- A scheduled task (Start later) whose start fails, because wisp's runtime was away or refused it, is no longer deleted unseen. It tries again after a minute, then five, and after three failures it waits in **Drafts** with *Couldn’t start at its time*. **Start now**, an edit or Cancel on a scheduled task that is already starting at its time is refused (it says the task is starting) instead of starting it twice or losing the edit.
- A follow-up's turn is always counted as the follow-up's, even when it starts before the send returns. The user's next turn then starts the agent's wake-up chain again, and a reminder that turn cleared stays cleared.
- Crew check-ins and declared task schedules run in your time zone, not UTC: a `0 8 * * 1-5` check-in is at 08:00 where you are. A declared schedule missed while the computer slept runs once when it wakes, marked late, never twice.
- wisp now prunes its change feed and frees unreferenced blobs every hour (the first a few minutes after start), so the database and `blobs/` stop growing without bound. A blob saved while the cleanup frees the same content keeps its file.
- A task list that changed while its first look was read in pages, with the change feed pruned meanwhile, no longer drops the changes in between: the snapshot closes at the seq its pages cover.
- Factories: a run wisp restarts in the middle of starting a station picks up where it was. It starts only the station tasks it hadn't started and sends only the follow-ups it hadn't sent. Before, it could end failed with "the spec station made no task", or take round 1's review as round 2's.
- Factories: a run that fails now stops its station tasks, as a stopped run does. A build whose second agent couldn't start no longer leaves the first one running. A finished run still keeps its build for you to read or merge.
- Factories: `factory.set` takes the loop as `back_to` (and `backTo`). Before, its tool said `backTo`, and a factory written that way was refused.
- Factories: the run's band shows the start of the spec next to **Approve the spec?**. Before, it showed only the question.
- Your harness can no longer answer its own **Your harness wants to…** card by naming the card's task inside `args` (`{"args": {"id": …}}`), nor by `sessionId` or `session`: wisp refuses it as it does a top-level `id`.
- Your harness adding or changing a connector's command or URL, testing or importing one, or setting a project's test command now asks you first on a **Your harness wants to…** card, as switching off a safety guard does. Nothing is stored or started until you allow it. Switching a connector on or off still applies at once.
- Connectors: a `${secret:…}` in a connector's headers or environment is read once and only from that connector's own secrets or a formula's (`wisp secret set`): another connector's token or a plugin's secret stays as written, and a secret whose value names itself no longer hangs wisp. A sign-in token is sent as it is.
- Connectors: changing a signed-in connector's URL to another server signs it out (its row shows **Sign in**), so the first server's token never goes to the new one. A sign-in token is never sent over plain `http://` to another computer.
- Slack, Discord and Telegram: a link code links one person and is then used up (**Relink** shows a new one), and five wrong codes from anyone change it, as Settings then shows. `/wisp link` on Discord and codes sent to an unlinked Telegram bot are limited to three tries a minute per person, as Slack's and Discord's `link` already were.
- With more than one computer connected, the project order (⌘1–⌘9, ⌘K, the task list, Works in, Repo, Run a recipe) and the crew tint now come from the computer you are on, not from whichever computer answered first. On the phone, switching computers moves the task list's project order and its Scheduled and Drafts to that computer without a reload.
- Settings search opens the pane that shows the setting (**Accept tasks from channels** and **Default project** open Notifications, General's and Chat's rows open General and Chat), scrolls to its row, lights it for a moment and focuses its control. A search hit in Settings → Agents (a harness's default model, mode or stop line) lands on that row too, also when Agents is already open on another harness, which it now switches to.
- Changes: **Show more lines** on a very long diff now adds 1,000 lines per click and says how many are left, instead of showing the whole file at once and freezing the panel. Preview finds the app's address once as its output comes, so it keeps working after a megabyte of logs, and each request no longer re-reads the terminal's output. ⌘K and the project counts look up each task's project faster, and the server opens faster on a long event log.
- **@ mentions are kept**: a task, crew member or My Stuff item you picked after **@** still goes with the prompt after a reload, after switching to another task and back, when **↑** brings back a prompt you sent, and when a send or a New task launch is refused and the words come back. The box shows `@Title` again, never the stored `@[Title](wisp:…)` form. `/side` no longer carries its mentions into the next prompt. When two picked titles overlap (`Auth` and `Auth bug`), each `@` is matched to the longest whole title, and every place you typed it is sent as the mention.
- **@ offers only tasks the agent can read**: the task list after **@** now shows only the tasks on the computer the prompt goes to (New task's **Run on**, or the task you reply to), with that computer's name when you have more than one. A pasted task id from another computer is pasted as text, not taken as a mention that would be dropped.
- Triggers: a trigger whose run was stopped, whose task was deleted, or whose target is a workflow or a crew member now runs again on its next event. A follow-up that interrupts the run's turn no longer counts as its end, so a second run no longer starts beside it. Before, it said "skipped: already running" for good. A run whose end wisp never heard is let go at the next check, about 15 seconds later.
- Triggers: two triggers that fire on each other's runs now stop after three rounds, as a trigger on its own tasks does. A trigger whose target is a workflow no longer fires on the workflow's own steps.
- Triggers: jobs queued outside a trigger's hours now wait for the hours. A trigger set to run one job at a time (or N at a time) now starts its queued jobs one (or N) at a time. A paused or switched-off trigger keeps its queue.
- Workflows: a step with a goal now counts as done once its judges agree the goal is met. If the goal stalls, the step fails and says why, even while the goal's question waits for your answer. A paused goal shows the step as waiting, with why. With the goal plugin off, the step's own answer counts.
- Workflows and factories: a step whose turn waits for a usage limit, a trust check or the plan now shows as waiting, with why, and no longer fails with "it ended held". A step whose task you delete now fails with "its task was deleted". Before, the run waited for it forever.
- Goals: a goal that wisp stopped in the middle of its check now gets checked again when wisp starts. Before, it could say "judging" forever.
- Chat mode: a turn whose answer leaves a dev server or another background task running now ends, and the follow-ups queued behind it start. Before, the turn stayed in Working for as long as the background task ran. With wisp blocks on and Chat mode off, a turn that says it will report back still waits for its background tasks, but for at most 30 minutes without new output.
- Two permission prompts asked at once (parallel tool calls) now both wait for you: the card shows the first, and the next one comes up once you answer it. Before, the second replaced the first, which was denied with "No answer from the user in time". A question the agent replaces with a newer one now says so in the transcript, and the agent is told it was replaced instead of "the user did not answer".
- A permission prompt nobody answers for 30 minutes is denied and taken off the task, and the task goes back to Working. Before, its card stayed up and the task waited on it, and a late **Allow** said "You allowed" for a call that never ran.
- New task: **Stop** while its first turn is still starting (its worktree coming back, a check before it runs) now stops it, and a follow-up sent then waits behind it. Before, the Stop did nothing, and the follow-up started a second first turn next to it.
- **Start now** on a held turn after **Stop** now starts it. The follow-ups queued behind it stay held. When it can't start (a setup card is open), wisp says so instead of doing nothing.
- /btw, quick answers and goal checks: an answer whose last line has no newline after it is no longer lost, and the agent's process is stopped when the run ends early, fails to send its prompt, or is cancelled.
- Connectors signed in with OAuth keep working past their token's end. wisp refreshes the token a minute before it runs out, and again when the server refuses it, then tries the call once more. Before, it kept sending the expired token, and the issue picker and agents' calls failed until you signed in again. New runs get the new token. When the sign-in can't be renewed, the connector's row says **Needs sign-in** (also after a restart), and its menu offers **Sign in** beside **Sign out**.
- Settings → Connectors: signing in again from the same place now shows the connector as signed in as soon as the browser comes back, instead of **Signing in…** for up to 10 minutes. A sign-in you start and don't finish no longer changes the working one, and a new sign-in that registers wisp without a client secret no longer sends the old secret.
- **Secrets are never lost to a bad `secrets.json`**: a file wisp can't read for a moment (permissions, a disk error) or that isn't valid JSON is no longer taken as empty and then written over on the next sign-in or token, which cost every saved key. Reading it fails with the file's name instead, and wisp leaves the file alone until it's fixed. A namespace or value that isn't the right shape is skipped with a warning, and the rest is kept.
- Plugins: a plugin's HTTP route now runs within that plugin's permissions, and an agent's token is checked against its task before any of the route's code runs, however the request reaches it. An exec plugin (a child process) can only emit events under its own id or the types its manifest declares, and a call token that ended, timed out or was never issued is refused instead of running as a new call.
- Switching a plugin off while events were on their way to it no longer leaves `wisp` waiting forever for them to be handled. `wisp events retry` on an event parked for a plugin that's off now says to switch it on first, and keeps the event parked, instead of dropping it.
- Channels: a reply button under a finished task's report (**Ship it**, **Revise**, …) now sends that choice as the follow-up. Before, it sent an empty message that wisp refused. A button under an older turn says it's out of date and sends nothing.
- Slack: a button click that answers or follows up now updates the message: the buttons go and a line says who clicked. Before, every click got a private reply and the buttons stayed. A refused click (a stale button, a setup question only you can answer) still gets a private reply and keeps the buttons.
- Discord: a button press that is refused or fails keeps the message's buttons, so it can be pressed again. Before, they went whatever happened.
- Slack, Discord and Telegram: a task in Full auto has no reply buttons, and a tap on an old one asks you to say it in words (so it runs in Edits at most). Before, Slack and Discord never knew a task's mode, and Telegram never checked it. Reports from side discussions and delegated crew jobs now go to the thread of the task they came from.
- Shell, take over and Preview: a key typed after one that never reached the computer now goes in after a second, instead of waiting until the next key. A shell started again no longer holds back every key, and neither does a page whose count went on from before (its first key goes in at once). A page that falls behind the output reconnects and redraws the whole screen, and shows when the program ended, instead of silently missing output.
- Deleting a task now ends its shell, take over and running app, and stops its Preview proxy and frees its port. Stopping or restarting an app, or an app that exits by itself, also stops its Preview proxy. Turning the Terminal plugin off or reloading it ends its programs. An ended terminal is forgotten five minutes after it ended.
- Usage page: 7 days is now exactly 7 bars, and the last bar is your today. Days follow your time zone, not UTC. Before, the window started at this hour 7 days ago, so it had an extra part-day bar and a late-evening turn could land on the next day.
- Settings → Usage: a harness whose CLI reports no plan limits (Cursor, Copilot, Grok, opencode) now says so (**limits not reported by Cursor**), and its stop line can't be set, since there's no window to stop at. Each harness's stop line is now on its page in Settings → Agents; Usage links to it. Cursor, Copilot and Grok accounts now also show in the plan list: wisp misread their account ids before.
- Usage page: when no turn in the range has a price, the first tile is labelled **Tokens**, not Spend.
- Changes and diffs: a removed line that starts with `--` (such as a Markdown rule `---`) or an added line that starts with `++` is now shown as a removed or added line. Before, it was taken for a file header and left out, and reverting that hunk dropped the line from the file. The same fix applies to diffs in `wisp` CLI answers and in the terminal UI.
- Worktrees: a folder that several runs of a recurring job share is no longer removed while any of them is working in it. Before, the sweep, **Done**, archiving or the end of another run could remove it. A task that is waiting on your answer, or whose **Ship it** is pushing, now counts as working, so its folder stays too. A folder that stays for this reason shows as in use, not as failed.
- Worktrees: wisp no longer deletes a folder when git refuses to remove it (for example, a locked worktree), and it never removes a repository's own checkout, a full clone, or a folder outside wisp's worktrees folder that no task made. When git can't read a folder's status, the folder counts as holding work and stays.
- Merge (**Ship it**): the task's worktree stays, with a note that says why, when git can't read its status, when **Keep worktree** is on, when the task is still working, or when its branch has a commit that the pull request doesn't have. The folder is now removed through the same safe removal as every other clean-up. The branch is deleted, locally and then on the remote, only after the folder is gone.
- New worktrees: `.worktreeinclude` lines with `..` or an absolute path (`/x`, a drive path, `~`) are skipped with a note, and a symlink that points out of the repo is not followed. Until you trust a repository, a new worktree gets only its root `.env` files; the rest of its `.worktreeinclude` list is copied when you trust it.
- New task remembers the computer you picked under **Run on**: the next new task starts on that machine too, after a page change or a reload, until you pick another. If that computer is gone, it runs on this one.
- Answers: a `diff` block that names only its file (how agents are told to write it) said "No captured edits for this file" for every file: the block now shows the edits wisp captured for that file in the turn, as v1 did, and `files` rows without their own diff fold those edits open.
- **/sandbox with Claude Code signed in**: signing in to Claude for sandboxes now works when the browser finishes the sign-in by itself (Claude's page approves it with no code to paste). Before, the token never reached the grid, so every `/sandbox` still said *Sign in to Claude for sandboxes first*. Settings → Sandboxes shows **Signed in** as soon as the browser is done, and the sign-in link no longer comes out as two links run together.
- **/sandbox shows at once**: a sandbox task is in your task list from the moment you send it. Its row has a small glowing grid and says *Preparing the sandbox…*. Its page shows a larger glowing grid and each step: making the sandbox, starting it, copying your project in, starting the task. When the task starts, it opens. If the sandbox can't start, the row and the page say why, with **Try again** and **Dismiss**, instead of a bare error page.
- **Sign in from the task**: a `/sandbox` task that needs Claude's sign-in now asks for it on its own page, with a **Sign in to Claude** button, instead of sending you to Settings. Approve it in the browser and the task goes on by itself. A grid that can't be reached now says so, instead of asking you to sign in.
- Phone app: New task keeps the agent you picked last. With more than one computer (your cloud computer and your own), it read the pick from another computer's settings and went back to that agent each time you opened it. The order you dragged projects into has the same fix.
- Phone app: an answer's pictures and videos, and the files sent with a prompt, now show. Before, each one said "This picture can't be shown here." Over SSH they load through the tunnel. On wisp Cloud and computers reached through the grid, the grid gives the app a link that works for one hour and for that file only. The link stops working if the phone is removed from your account.
- Workflows: when a step fails, every step that depends on it, directly or not, is now skipped. Before, a step two links down still ran.
- Toasts now sit centred on the main area, not the whole window, so the sidebar no longer pushes them off-centre. They stay centred when you collapse or resize the sidebar.
- Side discussions (`/side`) now run with their main task's access on every harness: the main task's mode (never below Edits, Full auto when it is), its account, thinking, connectors and team, and commands without an Allow card. Before, a side on Codex and the other harnesses only read, and on Claude Code every command asked. A side's write to a file the main task changed, in an earlier turn or in the one it is running, isn't made: it shows on the main task as a card with the diff, **Apply** (written while the file still reads as it did, else nothing is written) and **Discard** (ADR-0123).
- Fork: a fork keeps its task's connectors, team, Try it two ways variant, lean setting and limits, so its first run has the same MCP servers; and none of the task's leftovers (a retry's grants, side questions, a blocked card).
- Fork from Claude Code: the forked conversation is saved, so the fork's second follow-up resumes it. Before, it resumed a conversation that was never written.
- Fork from an earlier turn: the fork goes on from that turn's conversation (Claude Code) and from its files as they were then, not with the later turns. A harness that can't go back to an earlier turn's conversation (Codex and others) says so, and the dialog offers the latest turn instead.
- Allow & retry: the grants or Full auto it gives go to its own retry only. Before, a follow-up queued ahead of the retry took them.
- Usage (Claude Code, Codex): a resumed turn counts only its own cost and tokens. Each turn now keeps the conversation's counters (`stats.totals`) and the next turn on the same harness and conversation starts from them, where every follow-up counted the whole conversation again. A chat brought in, adopted or restored, and a conversation whose last turn was stored before this change, takes its first result as the baseline (that turn counts 0 and the next one counts its own); another harness or a fresh conversation starts from zero.
- Usage: the cache share counts cache reads only. A write to the prompt cache (most of Claude Code's first turn) is input, and is no longer shown as a hit; turns keep their cache reads and writes apart (`cacheReadTokens`, `cacheWriteTokens`). Codex's cached input is recorded as cache reads and no longer counted twice in the input total; a Codex turn's input now leaves its cached part out, so Drain watch's per-turn tokens for Codex read lower than its older turns for a while after the upgrade.
- Task page (harness picker): switching a task to another harness hands it over as a follow-up's pick does: the new harness no longer resumes the old one's conversation id, gets its own default model and the nearest thinking level, and hears what it missed (the hand-off note). A turn still running when you switch no longer puts the old conversation back.
- Delegation: a lead told to delegate through wisp now runs with its harness's own subagent tool off (Claude Code's Task/Agent, opencode's `task`, Copilot's), as its system prompt says, and so does a side discussion (it has its main task's team); subagents and harnesses without wisp's tools keep theirs.
- OpenCode and Grok: a permission refusal on stderr shows as a blocked card with Allow & retry again (no refusal was ever detected), and a CLI's last stderr line without a newline reaches its turn's error.
- Desktop app on macOS, installed with `npm i -g wisp-agents`: the app now opens when you start it from the Dock, Spotlight or Finder. Before, it showed "wisp's files aren't in this app" and quit unless `wisp` was already running in a terminal. It also works when the Dock item is left over from an older version.
- Task list: **Mark done** on a task saved for later moves it to *Done*. Before, it stayed in *For later*. **Undo** puts it back in For later at its old place.
- Task page: the details now name the machine the task runs on (**This computer**, a computer by its name, or **Sandbox**), above the branch.
- Computers show by a name you know, not an id like `1959efa12b19`: the phone and the app keep the name you gave a computer (your grid box stays "Cloud"), and wisp names itself after the Mac's Computer Name or host name, never a container id (a grid box calls itself "Cloud").
- Terminal tasks (`/terminal …`, Babysitting mode): the agent's own CLI is now the task page, full width under the task's head, as in v1. Before, it opened in the side pane beside an empty chat column.
- Terminal tasks: **Mark as done** now moves the task to Done and closes its CLI. Before, it said the task was still working and did nothing. It works from the task's head, its row, the phone's bulk actions, and `runtime.setState` from an agent or the CLI. When the CLI later exits, the task stays in Done instead of going back to review.
- Home: the **Reach this wisp from anywhere** tip no longer shows once this computer is on a wisp Grid. Home shows another tip in its place.
- Android app: **Scan the code** in Add computer now opens a scanner (Google's code scanner from Play services, so the app still asks for no camera permission) and saves the computer with its key pinned. A phone without the scanner no longer shows a Scan button that always ended in "type it by hand": the typed address is the main action there.
- Android app: something shared to wisp from the share sheet now opens New task with the shared text or link in the box and its pictures or PDFs attached. Before, nothing took it and a toast said to update wisp on the computer. With no computer open yet, the share waits on the phone and wisp says to open a computer first.
- Android app: **Share** opens Android's share sheet. Before, it copied the link and did nothing else.
- Installed web app (phone Home Screen, desktop): an app left open or brought back now checks for a new wisp when it comes back into view, resumes, or reconnects. It no longer waits for a page load. *Update the app to reach …* has a **Reload** button. An update whose files fail to download keeps the working version, so the app no longer opens blank offline. Old versions' files are removed from the app's cache once a new one is in.

## [1.0.0-alpha.14] - 2026-11-25

### Added

- Markdown (answers, transcript, docs, the docs site): ```mermaid fences draw as diagrams (ADR-0118). mermaid is bundled with wisp (no CDN, works offline and in the phone apps) and loads only when a page shows a diagram, never with the first screen; it runs at its strict security level, follows light and dark, and a fence still streaming stays code until it closes. Each diagram has a bar to copy its source, switch to its code and back, and open it full size with zoom; a source that can't render shows as code with a short note saying why.
- Markdown: setext headings (`Title` over `=====` or `---`) are headings; `<details>` with an optional one-line `<summary>` is a native collapsible section (its body is Markdown; one still streaming shows open; every other HTML stays text); ```diff and ```patch fences colour added, removed, hunk and header lines like the diff view.

### Fixed

- Chat mode: a ```wisp block streaming into a message no longer flashes its raw JSON as a code block, then swaps the whole message: the message is an answer from the opener on, the block's place holds a skeleton named by its type until its JSON closes, and the prose before it keeps its place (and its text selection).
- Grid: every box's coding agents are now kept up to date. The grid rebuilds its box image daily with the latest Claude Code, Codex, Copilot (new on the grid), Cursor, Grok, Antigravity and opencode, checks that each one starts, and boxes move to it the next time they start. The grid's opencode is now v2 (from opencode's GitHub releases, checksum-checked); it was the 1.x line from npm. A grid box no longer offers an agent *Update* it couldn't apply (its agents live in the read-only image).
- First run without a coding agent: **Install opencode** now works on a computer without Node.js. With no npm, wisp downloads opencode's own binary for this OS from the npm registry, checks it against the registry's sha512 and unpacks it into `~/.wisp/tools`, so the free models answer a first task with nothing else installed (before, it stopped at "npm isn't on PATH… Install Node.js"). On Windows, wisp now finds the opencode it installed even when `HOME` isn't set (it looked under `/.wisp` and said "opencode was installed but doesn't start"). Every install attempt is now counted in usage stats with how it was tried and, when it fails, why, where only npm's successes were counted before.
- Grid (security): a request into a box or sandbox no longer carries a client's own copy of the grid's marks (`x-wisp-preview`, `x-wisp-route`, `x-wisp-upgrade`, `x-wisp-tunnel`, `x-wisp-proxy-*`, `x-forwarded-*`), and a box's `Domain=` cookies never reach the browser; a cookie-signed write to the grid's `/api/` from another origin is refused (403); a box's secret no longer reaches `/api/teams` or `GET /api/computers`; a grid cookie sent twice signs nobody in. A grid box's formula reads no secret through `file()`, the environment or a module folder in wisp's home.
- Answers: `chart` blocks draw their bars again (label, bar, value), with the numbers' table kept for screen readers only, and `tree` blocks draw as an indented file tree. A ```` ```wisp ```` block an agent left unclosed no longer hides the prose and code after it up to the next code fence. A fenced code block in markdown shows its language and a Copy button.

## [1.0.0-alpha.13] - 2026-11-25

### Fixed

- Antigravity (model picker): a model whose id holds its thinking level (`gemini-…-high`, `-low`, `-medium`) no longer shows the thinking-level selector, and wisp no longer passes `--effort` with it, so agy stops refusing the run with "--model … conflicts with --effort". A model's empty level list now means "no selector" again (as in v1) instead of "use the harness's levels", which also hides the selector for Grok models that take no reasoning effort.
- New task and reply box (Start later / Send later / Wait until the reset): with files attached (or review comments waiting on a reply) the task started, or the follow-up went, at once and the picked time was ignored. Such a send is now refused with a toast, leaving the text, files, comments and time as they were; with no time set, files go as before. New task also uploads attachments to the computer the task runs on rather than always this one, and uploads again if Run on changed after a file was added. A task on another computer now reads Settings → Chat from this computer, and `/btw` with its × show at once on tasks from other computers.

- Task view (`doc` blocks): ported v1 `keepDocs` snapshotting to `wisp-runtime` so finished turns capture each referenced markdown document (`text`, `abs`, and `truncated` past 512 KiB) from the task's cwd, worktree, extra project dirs, or outside doc paths (while refusing `.env`, binary files, and non-doc symlinks), wired `docText` live fallback via `worktrees.source` in `answerContext` for mid-turn Chat mode blocks and earlier turns, and fixed empty markdown files (`text: ""`) in `DocBlock` falsely showing *"The file wasn’t there when the agent finished"*.
- Task view (expanded actions): redesigned expanded action groups and step details in `Timeline` into a cohesive disclosure card with a full-width header, separated file-read chips with file icons, semantic edit icon tinting, crisp inline command badges, right-aligned diff stats/chevrons, and recessed high-contrast output panels instead of disconnected floating boxes.

## [1.0.0-alpha.12] - 2026-11-25

### Fixed

- Task view (side panel → Changes): fixed app freezes when opening the right panel on tasks with large diffs. Removed an O(N²) per-line array copy/reverse in `FileDiff`, switched hover and open-comment tracking to `createSelector` with per-file memoized comment marks and lazy hunk hashing, keyed file rows by `path` so streaming updates never teardown/remount open diffs, restored v1 auto-open rules (opening at most 3 eligible files or only the first, skipping generated and >300-line files) with per-file (300 rows) and per-list (200 files) expansion caps, skipped redundant turn-diffing for worktree files when `git.changes` is present, and added `statsOnly` to `git.changes` so the task head and background tab count no longer transfer full diff payloads.
- Performance (editor, streaming & compare): switched `FileView` syntax highlighting to per-line memoized chunks with `content-visibility: auto`, fixed the jump-to-line effect resetting the caret on edit, and decoupled `FilePane`'s why-gutter from per-keystroke splits and session-list updates; replaced `SidePanel`'s per-event full `subagentData` deduplication with a lazy per-task boolean check, made `builtinRows` single-pass O(N), and keyed `TeamList` rows by id; grouped `Compare` turns/events via `eventsByTurn` and cached finished `<Answer>` columns so sibling streaming never remounts them; pre-indexed per-file edit counts and memoized mid-turn messages in `TurnTranscript`, removed duplicate session-list subscriptions and hoisted `delegating` in `TaskView`; and replaced `JSON.stringify` block equality in `Markdown` with zero-allocation structural AST comparison.

## [1.0.0-alpha.11] - 2026-11-24

### Fixed

- Subagents & Chat mode: wired `SUBAGENT_ASK` into delegated subagent system prompts so subagents know they report to their lead and cannot ask the user directly; updated the lead system prompt (`team_note`) and `delegate` MCP tool description so main agents use wisp's `delegate` tool (creating subagents on the fly) instead of built-in subagent tools even when no team is pre-configured; and surfaced delegated agents inline in Chat mode (keeping `agent` steps visible with the `agent` icon and rendering clickable live delegate cards on each turn).
- Updates (relaunch): self-update relaunch (`wisp.update`) now clears `WISP_WEB_DIR` from the spawned child environment so the relaunched launcher serves its own matching `web/` bundle instead of inheriting an older `npx` cache's `WISP_WEB_DIR` (which caused UI/server version mismatches such as `no plugin declares the setting settings.chatWidth`).
- New task (Factory picker): **How factories work** now opens `https://trywisp.dev/docs/concepts/factories/` instead of the nonexistent `docs.trywisp.dev` subdomain.
- Docs (guides): added a dedicated **Workflows** guide (`docs/site/guides/run/workflows.mdx`) and **Workflows** concepts page (`docs/site/concepts/workflows.md`) covering DAG steps, `needs`, `${{ … }}` outputs, `if` conditions, `matrix` fan-out, `inputs`, retries, timeouts, concurrency, budgets, triggers and Desktop app / Phone app / TUI / CLI usage, and added the missing `Run a task through a software factory`, `Workflows` and `Run a task under a formula` cards to `docs/site/guides/index.mdx`.

## [1.0.0-alpha.10] - 2026-11-23

### Added

- Usage & Settings → Usage (every harness): `runtime.usage` now aggregates total, input, cache and output tokens plus a per-harness breakdown (`harnesses`) alongside projects and `harness · model` rows; the **Usage** dialog adds a **By harness** table with harness logos, task counts and token breakdowns, a **Tokens** column across every table, and a daily chart metric switcher (**Spend** / **Tokens** / **Turns**); **Settings → Usage** is organized into **Plan budget**, **Harnesses** (7-day activity and per-harness stop lines for all 7 harnesses: Claude Code, Codex, Antigravity, opencode, Cursor, Copilot, and Grok, plus Claude's subagent model), and **Checks and notifications**; and Copilot (`--usage-output-file` and `result.usage`), opencode, Cursor, and Grok parsers now record cache and token usage fields when reported.

### Fixed

- Checks, budgets & CI stability: sped up `npm run check` by ~2.3× (caching Rust workspace discovery, file reads, stripped code lines, TS comment ranges, and top-level import extraction); coalesced running tasks' live-step row updates (`/summary/live`) onto the shared 100 ms activity coalescer instead of opening separate SQLite transactions per task step (cutting stream WAL write amplification back under the 44× ratchet); deferred `wisp.stuff.homePanes` with `drawnLater` and split `StoryViewer` out of `Stories.tsx` to bring desktop (156.9 / 173.0 KB br) and phone (165.0 / 167.0 KB br) first-screen JS back under the ADR-0105 ratchet; made the first POST on an idle peer synchronous in `@wisp/client` while keeping in-flight POSTs strictly FIFO; preloaded `TaskView` and core task/list extensions in `apps/web/test/home-chunk.ts` to prevent cold dynamic-import timeouts on Windows CI; closed the `runtime.release` / `hold_turn` race in `wisp-runtime` and the two-round detection barrier race in `detect.rs`; added missing `lazy.ts` i18n imports and the root `test:real` script; and bumped `url` 2.5.9 / `form_urlencoded` 1.2.3 across workspace and spike lockfiles (`RUSTSEC-2026-0009`).
- Task view (Chat mode): when **Transcript** view is off, contiguous runs of actions (reads, edits, searches, commands, thoughts) between agent messages now fold inline into a compact pill button on the timeline rail (e.g. `Edited 1 file · Read 3 files · 1 command` with an action count badge and chevron) both while running and when finished, so users see what is happening between messages and can expand any pill in place to inspect the actions taken.
- Task view (Chat mode): **Transcript** view (steps) is now off by default in Chat mode (showing the agent's messages, errors, and final answer, with the activity summary pill in the trail), and its on/off state is persisted per task alongside the task's scroll position in `shell.places` so switching tasks or reloading restores both the same view and scroll position.
- Task view: fixed auto-scroll dropping out of `following` when already at the bottom. Programmatic bottom pins (`pin()`, `toEnd()`, `place()`, and `turns.grew()`) now update `lastTop` and sync the observed `[data-kit="turns"]` height at the moment of the write, so asynchronous `scroll` events and `ResizeObserver` callbacks that fire after subsequent streaming growth or routine-step folding never compute a false negative `moved` delta and pause auto-scroll. Also auto-arms `turnFollower` when content grows while following before the initial `requestAnimationFrame` callback fires.

## [1.0.0-alpha.9] - 2026-11-23

### Fixed

- Phone app + wisp Cloud: a cloud computer no longer flips online/offline several times a second. The box refused every sync write from the phone (its webview's `Origin: https://localhost`, 403 `forbidden origin`), and each refusal reopened the stream at once. The grid now forwards a device token's or API key's request without the caller's Origin (a bearer token can't be sent cross-site), and a peer that keeps refusing writes is reopened on the 2/5/15/30/60 s backoff with its stream left open instead of in a loop.
- wisp Cloud: a new account's box opens again. Since the v2 grid went live (2026-11-21) Caddy's certificate check (`/_grid/tls-ask` on `127.0.0.1`) got a 421, so no account made after it got an HTTPS certificate and its wisp stayed offline. The check is also no longer answered for requests from outside.
- Task view (Chat & Transcript): finished turns now fold runs of 3+ routine exploration steps (reads, searches, commands, thoughts) into a single quiet expandable row (with compact file chips and coalesced duplicate labels) while keeping edits, errors, and mid-turn messages directly visible; Antigravity's `read_file` tool now reports `Reading <path>` instead of generic `"Using read file"`.
- Task view (**Needs your call**): `question` blocks now render in normal chat flow at the end of the answer instead of sticking above the reply box and covering the transcript.
- Task view (Chat mode): audited and fixed auto-scrolling across opening, streaming, turn completion, follow-ups, wheel/trackpad, touch, and scrollbar drag. Tasks in Chat mode now land pinned at the bottom on open (unless restoring a saved mid-thread reading position); follow-ups and reply chips coordinate with the follow state machine instead of writing raw `scrollTop`; finished turns stay pinned to the bottom instead of stopping mid-answer; downward scrolls, horizontal trackpad swipes, plain clicks, and non-scrollable wheels never pause auto-scroll; small upward scrolls/drags are never fought; the bottom re-attach zone widens from 16 px to 48 px; and touch drags and scrollbar thumb drags are tracked explicitly.
- Composer (Home): returning from a task with a right-panel view tab open (Thread, Watch, Terminal, Team, or a pinned My Stuff app) now closes the side panel instead of leaving an empty panel column taking up the right side of the composer page.
- Task view (Chat mode): hardened trailing-message deduplication against `body.text` (not only `turn.answer`), `MAX_TEXT`-clipped (`20,000` UTF-16 unit) final messages, and activity-only fallback turns.

## [1.0.0-alpha.8] - 2026-11-23

### Fixed

- Task view (Chat mode): a finished turn no longer shows its last message twice, once as the last step and again as the answer under it. The check compared the message with only the answer's last paragraph, so it missed every answer carrying a wisp block; it now compares the whole answer.
- Task view (both modes): following the end is now an explicit state, as in t3code and opencode. Only you leave it (a wheel or key up, dragging or touching away from the end, selecting text while output streams), so a streamed chunk never pulls you back while you read. Coming back near the end, sending a follow-up or **Jump to latest** follows again. While following, the end is pinned in the same frame the page grows (no jump-then-catch-up).
- Task view (both modes): **Jump to latest** (↓) shows whenever you've scrolled up from the end (after 150 ms), not only half a screen away, with a dot once new output arrived. It now jumps at once instead of animating, which could read as leaving the end again.
- Task view (Chat mode): **Transcript** (V, and in the ⋯ menu) is back as a switch: on shows the steps as *Tool calls in chat* sets them, off shows only the agent's messages and the answer, with the activity summary under it.

## [1.0.0-alpha.7] - 2026-11-23

### Fixed

- Task view (Chat mode): when a turn finishes while you follow the end, the view no longer jumps back up to the turn's start (it could be screens up). It stays at the end, or pages down one view when the answer is taller than the screen, so it reads from where you were.
- Task view (both modes): scrolling away from the end stops the view following new output, and a round **Jump to latest** button (↓) appears over the reply box, with a dot when new output arrived meanwhile. A follow-up still takes you to the end.
- Task view (Chat mode): the working orb sits on its status line's centre and the step rail runs down into it, instead of floating a few pixels high and apart from the steps.
- Task view (Chat mode): **View transcript** in the ⋯ menu and the **V** key are hidden in Chat mode, where the chat already shows every turn's steps. Before, they stayed ticked and did nothing. Cards mode keeps them as before.

## [1.0.0-alpha.6] - 2026-11-23

### Added

- Usage (Antigravity): added Antigravity plan quota support using `agy -p "/usage" --output-format json` (`Harness::live_limits`, non-blocking post-turn and stale-view refreshes, `autoStopAntigravity` stop line, Home usage bar, Settings → Usage live updates, Spare allowance, and `cache_read_tokens` capture).
- Settings → **Chat**: replaced **Full transcript** in General with a dedicated **Chat** settings pane featuring **Chat mode** (tasks render as a continuous chat with live messages, thinking, and tool calls without an end-of-turn report, while **wisp blocks** stays an independent toggle in General so agents can still embed blocks inline inside chat responses) along with **Tool calls in chat** (`Show all` / `Hide successful` / `Hide all` / `Zen`), **Show thinking**, **Follow-up behavior** (`Interrupt` / `Queue`), **Send shortcut** (`Enter` / `⌘+Enter` for multiline / `⌘+Enter` always), **Chat width** (`Comfortable` / `Wide` / `Full`), and **Time format** (`System default` / `12-hour` / `24-hour`). **Chat mode is on by default**; switch it off in Settings → Chat for the Cards view (end-of-turn report).

### Fixed

- PR card: audited and refined the PR card for merged, closed, and multi-PR tasks. A single merged or closed PR now puts its GitHub link inline in the header row instead of opening a mostly empty 32 px action bar below it; multi-PR chips omit the redundant repo name when all PRs belong to the task's own repo and keep `#number` intact when a long repo name truncates (in both the card and the PR side panel); `+N more` omits its status dot when all hidden PRs are merged/closed and `Show less` renders as a plain ghost toggle instead of a status chip; the card adopts v1's subtle tone-tinted surface; and clicking the row's chevron on desktop hover now opens the PR pane instead of being intercepted by `list-row-actions`.
- wisp Cloud (grid hostd): a cloud box whose process or container exits unexpectedly (crash, OOM, or boxd exit) is now reaped immediately to `stopped` instead of remaining stuck in `running` on a dead port returning `502 Your wisp didn't answer: client error (Connect)` until manually stopped; computer addresses also answer `/_grid/state` like v1 so offline watches reconnect when a computer returns.
- Cloud computers & grid machines: connecting or clicking **Wake** / **Try again** on a cloud computer now sends a non-passive `/api/health` request so sleeping boxes actually wake instead of looping on `503 asleep`, reports the grid's real error or sign-out hint instead of SSH's `"The tunnel opened, but wisp doesn’t answer through it."`, and watches offline `grid-tunnel` computers and sleeping boxes cleanly without hanging.
- Site and docs (`trywisp.dev`, `trywisp.dev/docs`): standardized branding on **Wisp Agents** across page headers, footers, titles, Open Graph/Twitter cards, social preview image (`og.png`), JSON-LD structured data, and `llms.txt`; fixed SEO audit gaps including `noindex` on `/docs/404.html`, `BreadcrumbList`/`TechArticle` JSON-LD on all docs pages, `SoftwareApplication`/`CollectionPage` structured data, SERP title/description lengths, `/cloud.html` heading hierarchy, and IndexNow coverage for `/docs/` URLs.

## [1.0.0-alpha.5] - 2026-11-22

### Added

- Ship it: when the repo has a `.wisp/` folder, the Ship it dialog shows a **Save task to repo (.wisp/)** checkbox; ticking it saves the task's spec, report and scrubbed transcript into the worktree right before committing so it ships inside the PR.

### Fixed

- Crew: fixed `Unknown block · crew` cards showing at the bottom of crew job answers and wired the rest of v1's crew turn-end handling. `{"type":"crew"}` blocks are now stripped before saving (and hidden in the UI for already-saved turns), `crew.topic` names turn 1, `remember`/`notebook`/`wakeIn` update the member's notebook and next wake-up, `forLater: true` persists on the task row (`by: "crew"`), finished jobs append to `member.log`, and `followUp` messages reach linked tasks and join their delegates.
- Sync, live updates & direct follow-ups (desktop, web & mobile): fixed multi-topic duplicate `Patch`/`Append` delivery on `session` rows (`list` + `session:<id>`) that triggered `drifted("list")` and a concurrent `POST unsub`/`sub` race permanently unsubscribing `"list"` until reload; flattened live `ChangeOp::Append` event arrays in `TaskView`, `Compare`, and Team subagents; serialized per-peer `POST /api/events` calls with error recovery; fixed non-atomic multi-page `list` snapshots, stale socket backpressure (`v2_actor`), `SubState::Waiting` 15 s stalls, zombie connection leaks, WebKit HTTP/1.1 SSE abort cleanup, and foreground/online/tunnel-ready reconnection on desktop and mobile; fixed direct (non-queued) follow-ups being blocked by `from_queue` or failing to interrupt once a starting turn becomes resumable; fixed `TurnTranscript`, `Panes.useSession`, `flatSession` column precedence, `error` tasks in `sections`, `ChangesPane`/`PrPane`/`FilePane`/`WatchOpen` live updates, `wisp.later` firing/reminders/plans/`replyPlan`, `wisp.goal` inner turns, and `wisp-store` retention/multi-page delta/read-guard bugs.
- Repo history: fixed **Save to repo** silently writing into `~/.wisp/tasks/` instead of the project's `.wisp/tasks/` when a task's worktree had been cleaned up or its repo had no `.wisp/` yet (`root_of` walked up to `$HOME` and matched wisp's own app data directory). Worktree tasks that are merged, cleaned up, or have no unshipped work now save directly into the main repo checkout so they show up in Repo history immediately.
- Repo history: rebuilt the Repo history page in a scrollable `PageShell` with a Back button on phones, centered reading width on desktop, a Refresh action, and multi-peer routing so remote/mobile projects load from the computer that owns them.
- Repo history (mobile & desktop): **Save to repo** now matches `turn` rows on `session_id` (not only `body.sessionId`), stays in **Keep and copy ›** on phones, and shows a confirmation toast when saving completes even if scrolled away from the bottom of the turn.
- Scheduled tasks: a task whose agent scheduled a follow-up with `resume_later` now moves from Needs you to Scheduled (and shows its scheduled follow-up above the reply box), as in v1. `wisp.later` forwarded the agent's own call to `runtime.setExt`, which is denied to `agent:session`, so the follow-up was saved and still fired on time but never mirrored onto the task row; mirroring now speaks as `wisp.later` (`ctx.root_call()`), and *Send now* (`later.edit` with `now: true`) clears the mirror immediately after firing.
- PR card: fixed multi-PR, empty-toolbar, mobile, and overflow issues on the open task's PR card. A task with several PRs now shows a single summary row (`N PRs` with aggregated status) and every PR as an aligned, truncating chip (collapsing past 5 into a bounded `+N more` toggle), hides its action bar when there are no actions (no empty gap on merged/closed PRs), deduplicates repeated PR entries, keeps the chevron always visible and clickable, preserves red error tint on collapsed review icons, wraps in-flight Ship stage pills, and removes double padding and toolbar clipping on Android and iOS.
- Phone apps (Android): every pushed page (a task, Settings and its panes, a crew member) shows its title right beside the back arrow. The bar was M3's medium one, which put the title on a row under the arrow and hid the inline copy until the page scrolled.
- Phone apps: My Stuff's bar sits right under the status bar like Tasks and Crew. The page padded the status bar's height a second time inside the frame, which already starts under it, leaving a blank band above the header.
- Phone: tapping a suggested follow-up goes to the end of the task. The chip filled the reply box but left the view where the chip was, so the box and what you were about to send sat out of sight; the view now scrolls to the bottom, as sending one with ⌘-click already did.
- Phone app: Tasks waits for a computer. Its tab is dimmed until you open a computer (or wisp Cloud) and it connects, so the app no longer shows an empty task list for no computer; opening one that is still connecting keeps you on Computers and opens its tasks once it is online, and Back on Computers leaves the app instead of landing on Tasks.
- Phone app: every picker in New task opens the same way Delegate does. Mode, Runs on, More (⋯) and Start later were
  anchored dropdowns, and the harness and model picker was a page with a Back row; each now opens as a bottom sheet
  with a handle, its own title and ✕, on Android and iPhone alike. The picker's "Set up another agent…" chip no longer
  wraps one word per line.

## [1.0.0-alpha.4] - 2026-11-21

### Fixed

- Phone app: attaching a file works. The app's connection to a computer had no way to call a plugin's own routes, so every attachment failed on send with "can't be reached that way" (and so did the phone's terminal stream); a file now goes up to the computer like on the desktop.
- Phone browser: a task is one fixed page again. The app was sized to `100vh`, taller than the screen under the browser's URL bar, so the whole page scrolled and took the header and the composer with it; it now fills the visible height, the header and composer stay put and only the conversation scrolls.
- Phone app (Android): a long task title in the task page's header stays on one line and ends in "…" instead of breaking onto a second line.
- wisp Cloud: the phone app signs in again. The v2 grid answered no CORS on `/api/`, so the app (another origin) could not ask for a sign-in code or reach an account it had already added; it now answers v1's open CORS there, on the grid, a box and a computer.

## [1.0.0-alpha.3] - 2026-11-21

### Fixed

- **An earlier turn's "1 file +71 −55" ends at the right edge.** Its action icons are hidden until you hover the
  turn but kept their room after the files, so the counts stopped an icon row short of the edge. The hidden icons
  now sit before the files, and showing them on hover moves nothing.
- **A compare block keeps long text inside its box.** A long URL or path in a Before/After item ran past the card's
  edge; it now breaks within the side.
- **Transcript on a working task reads like an agent's log.** With Transcript on, a running turn showed its steps
  and then the boxed working panel under them, repeating its last five steps. The steps are now the log, closed by one
  live line (the orb, who is working, how long, how many actions, Stop), as Claude Code and Codex show their work.
- **A follow-up sent goes to the end.** Sending a follow-up (typed, or a chip, question option or action reply) while
  scrolled up left the page where it was, so the new turn and its working panel came in out of sight. The task now
  scrolls to its end and shows the new turn whole.
- **Phone app: grid computers connect.** A computer reached through wisp Cloud stayed on its loading skeleton and
  *Offline* in the v2 phone app: the grid answered the app's CORS preflight on the computer's address with 401 and no
  CORS headers, so the WebView refused every request. A computer's and a box's `/api/` now answer it like the grid's
  own device API (open CORS, bearer token, never cookies).
- **Phone app: a grid computer's tasks open.** The task list showed but a task stayed empty: the app's sync posts carry
  `x-wisp-client`, which the grid's CORS didn't allow, so no task was ever subscribed. The grid now allows the headers
  `@wisp/client` sends.
- **A task with several PRs: the PR card holds them.** The other repos' PR chips sat on the card's one row, which never
  wraps, so in the side column they pushed the PR's title out and ran past the card's edge. They now sit on their own
  line under it and wrap.
- **Crew: Share link and Download work.** Share link toasted a bare "not found": wisp Cloud still ran v1's grid, which
  has no place for v2's shares. wisp Cloud now runs the v2 grid, and it takes the crew's `crew:<id>,<id>` share key
  (it refused "Bad share key."). A grid that still can't hold a link says so and points to Download or Copy.
  Download saved the `.crew.json` without a word in the desktop app; it now says where the file went.
- **Share page: Open in wisp on this computer works.** The button was a `wisp://open/…` link that no wisp registers, so
  clicking it did nothing. It now opens your wisp (127.0.0.1:4477) with the link waiting in New task: press Send.
- **Crew files are YAML.** Share → Download saves `<name>.crew.yml` and Copy copies the same YAML (a brief over several
  lines stays lines), like every other file wisp writes. Import takes `.crew.yml`, and a `.crew.json` from before still
  imports.

## [1.0.0-alpha.2] - 2026-11-21

### Added

- **Save to repo in the app.** When a repo on `history: { track: ask }` offers to save a finished task, its last answer
  shows **Save to repo**; any task can be saved from its **⋯** menu (beside Share…). The answer says what was written to
  `.wisp/` and how many secrets were scrubbed.

### Changed

- **A task's PR card stays in sight.** The PR card (its checks, review, GitHub and Merge) moved from the top of the
  turns to the task's details column on the right, so it no longer scrolls away; with the side panel open it sits under
  the details bar.
- **Opening a task no longer animates its answers.** The blocks used to rise in one after another (and stats count up)
  every time a task opened; now they are simply there.
- **The Android app is the new phone app.** The Play build now ships wisp's own phone app (Tasks, Crew, Stuff and
  Computers, every saved computer connected at once) instead of the old computers screen, as version 1.0.0-alpha.1 on
  internal testing.

### Fixed

- **Android: signing in to wisp Cloud is kept again.** The phone app said *This phone can’t keep your sign-in safely,
  so it wasn’t kept* on every phone: the app had no sealed store for the page (`secureGet`/`secureSet`/`secureRemove`
  were missing on the Android side). The device token is now sealed with the Android Keystore key.

- **A running task's row says what the agent is doing.** It read *Starting up* for the whole turn, even after the agent
  had run tools; it now shows the latest step (*Read src/a.ts*, *Run tests*), at most once a second.
- **A flow diagram in an answer no longer grows without end.** Its cards are laid out as in v1 again, and the arrows
  are drawn over them instead of pushing the answer down, so the task page stops growing and the scrollbar stays put.
- **Start now starts a run held near the usage limit.** A crew check-in or automation held at its account's stop
  line ("Held before it started … unattended work waits for it to reset") was held again the moment you pressed
  Start now, so the button seemed to do nothing. Start now is your yes: the run starts.
- **A screenshot you attach shows on the task.** The files sent with a prompt appear under it again, as in v1: a
  picture as a thumbnail that opens full screen, any other file as a pill that opens it.

## [1.0.0-alpha.1] - 2026-11-21

**First public alpha.** wisp manages the code your agents write. It runs the coding agents you already use (Claude
Code, Codex, Cursor CLI, opencode, GitHub Copilot CLI, Grok Build and Antigravity) with your own plans and keys:

- **Declare** your agents, crew, machines, skills, MCP servers, rules and workflows as files in your repo's `.wisp/`
  folder; `wisp plan` shows what changes and `wisp apply` makes it so.
- **Run** any agent, many at once, each task in its own git worktree, on this computer, your other computers or in
  the cloud: follow up, set a goal with judges, compare two agents, ship the pull request.
- **Track** every task next to the code it wrote: `wisp blame` says which task wrote a line and what it was asked.

It works from the desktop app (macOS, Windows, Linux), the terminal UI, the command line and your phone's browser, and
from your own agent through wisp's MCP tools. It's an alpha: expect rough edges, and
[tell us what breaks](https://github.com/WispAgents/wisp/issues).

### Added

- **Software factories.** Run a task through a line of stations instead of one agent: a spec you approve, a build in
  its own worktree, checks that are real commands (`npm test`, not an agent's word), a review by vote, and a PR you
  merge. A failed check or review goes back to the build as round 2, 3… with what failed; past the limit the run asks
  you. `default` needs no setup; declare your own under `factories:` (several builders or reviewers, `back_to: spec`,
  `merge: auto`, a budget). Start one with `wisp "…" --factory [name]`, `wisp run <task> --factory`, a declared task
  or trigger, `wisp_launch`, or **Factory** in New task's harness picker. The run is one task, with a band showing each
  station, the round, what each gave, and Stop, on the desktop, phone, TUI, `wisp show` and chat channels.
- **Goals by name, and defaults for every task.** A formula declares goals once (`goals: { default: { judges, vote,
  maxRounds }, green-build: { text: … } }`) and a task names one (`goal: green-build`); `tasks.default` gives every task
  its agent, mode, worktree and the rest. Set one with `wisp "…" --goal green-build` (or `--goal-text "…"`),
  `wisp goal set <task> green-build`, `wisp_launch`, or **+ → Goal…** in New task and the reply box. Goal… lists your
  most recent goals first, then **All goals…** (searchable) and **New goal…**; `/goal ` suggests goals as you type, and
  `--goal <TAB>` completes them in bash, zsh and fish.
- **Run with a formula from anywhere.** `wisp "…" --formula f.yml[,g.yml]` runs a task under a formula without
  applying it; `wisp run release --formula f.yml version=2.1` runs a task the formula declares; a task file can point
  at its formula (`formula: ./wisp.yml`); `wisp_launch` takes `formula`; New task's **+ → Formula or task file…** picks
  one. A single formula file reads like a `.wisp/` folder (variables, `count`, modules, `${agent.x}`). Every field that
  names something (a trigger's task, a member's agent, a notification's channel, a task's project) is checked by
  `wisp validate` and before a run, with the names there are and the one you probably meant.
- **Agents ask before they change your setup.** When a task's agent wants to add a connector, change your crew or add a
  project, the task shows a card with exactly what would change and every command it would run, and **Allow** or
  **Deny**. Nothing changes until you answer (on the task page, your phone or your chat channels, where only the person
  who linked the chat can answer); the agent can't answer for you, and it asks in Full auto too. `wisp reply <id> Allow`
  answers from the terminal.
- **Your harness asks before it lowers a safety guard.** When Claude Code (or any harness using `wisp mcp`) asks wisp to
  stop asking before trusting a project's setup scripts, run in your checkout instead of a worktree, show `.env` values,
  let webhooks or chat channels start tasks, or install, trust or switch on a plugin, a task asks you first (Allow or
  Deny). The harness waits and can't answer itself; a question it stops waiting for settles by itself.
- **Ask about what just happened in your terminal.** After a command fails, `wisp "check the error above"` hands the
  agent your last commands, their exit codes, the failing one's output (tmux, WezTerm, kitty, iTerm2, Terminal), the
  folder and git status, with secrets masked. `--context`, `--no-context`, `--show-context` and `--lines N` decide it for
  one run, and `wisp shell-init zsh|bash|fish` records each command's exit code.
- **Long threads stay on track.** Each task keeps Notes (its goal, constraints, decisions, what failed, where it stands,
  open questions, key files), kept by the agent with `wisp_notes`, shown in the Thread tab and by `wisp notes <task>`.
  The agent gets them before every follow-up. **Fresh thread** starts a new conversation on the same task from a brief
  you can edit (`wisp fresh <task> [--print]`). With *Compaction audit* on (off by default), wisp checks after a
  compaction what the agent still remembers ("Kept N of M") and puts what was lost in front of the next follow-up. Long
  Bash output from Claude Code and Codex (in Full auto) goes to a file the agent reads from, and the TUI shows when a
  thread is getting long (`t` opens the Thread pane).
- **Theme plugins.** A plugin's styles (by `data-part`, with token overrides like `--accent` and light or dark values)
  restyle the app while it's on and trusted (`wisp plugin trust <id>`), and stop the moment it's switched off,
  untrusted or removed. Only safe CSS is accepted.
- **Menus on a phone are sheets you drill into.** On a touch screen or a narrow window, every menu opens as a bottom
  sheet, and a submenu replaces the list under a back row. A mouse on a desktop keeps the side flyouts.
- **The desktop app updates itself.** It downloads the new release, checks it against the release's checksum, swaps it
  in and reopens (macOS, Windows and Linux). A copy run from its disk image or Downloads asks to be moved to
  Applications first.
- **A new trywisp.dev.** A page per agent, Get the app (leave your email for the phone apps), wisp Cloud, and the docs
  at trywisp.dev/docs.
- **wisp Grid's pages are simpler.** Home is one list of your machines (the cloud wisp first) saying how each is, with
  Open on the row and the rest in its menu; **+ Add** adds a computer of yours; your published apps and shared tasks are
  together under Links; API keys and account deletion live on Account. An offline computer's page waits and opens it as
  soon as it connects. `wisp computer on --grid <grid>` adds this computer to a grid.
- **Signing in from Settings → Agents** shows numbered steps, an *Open the sign-in page* button and the code with Copy.
- **Ask to fix** on a failing PR check puts the check, its link and the end of its log in the reply box.
- **`wisp ls`** shows your newest 50 tasks (`--limit N`, `--all`, `--crew <name>`).
- **Settings → Agents → Check for newer harness versions** (`accounts.updateCheck`): the check runs once a day and on
  Re-check, not at every start.

### Fixed

**Security and privacy**

- A connector's secret environment and a task's wisp token no longer appear on the agent's command line, where other
  users of the computer could read them.
- A task's agent can't run shell commands on your computer through wisp's tools, delete tasks, set a project's test
  command or call your other computers directly; a command in an answer runs only when you click it. An agent inside a
  task can't change your setup or raise a task's mode: your own harness still can, through `wisp mcp`. A task an agent
  starts never gets more than its own task has.
- Terminal context and shares mask secrets typed inline (`DB_PASSWORD=…`, `--password …`, `mysql -p…`, `docker login
  -p`, `curl -u user:…`, `az login -p`, Vault, npm, pnpm and yarn tokens, openssl passwords, `Authorization` headers,
  `.netrc`, URLs with credentials) while keeping ordinary words like `--max-tokens` or `SSH_AUTH_SOCK` as typed.
- A share hides your folders only as whole paths, lists what it hides before you send it, and no longer blanks ordinary
  words that happen to match another task's title.
- Answers to setup and safety questions from chat channels come only from the person who linked the chat; ntfy shows
  such questions without buttons (answer them in wisp).
- An untrusted plugin's styles never apply; trusting or removing a plugin asks first.

**The command line**

- A typo or a mistyped command never starts a Full-auto task. One word that isn't a command (`wisp login`), a verb a
  command doesn't have (`wisp crew pasue`, "did you mean pause?"), an unknown flag (`--mdoe`, "did you mean --mode?") or
  a bad value (`--effort banana`) is refused with what to type instead (exit 2). Two or more words after a word a
  sentence can start with are still a prompt (`wisp review the auth module`), and `wisp -- "…"` is always a task.
- `wisp help <command>` and `wisp <command> --help` print that command's usage for every command, opening with what it
  does, in plain words; `wisp version` prints the version.
- CLI answers read as sentences: `goal set`, `crew create`, `crew update`, `crew assign`, `factory stop`, `later
  cancel`, `review view`, `trigger log` and others say what happened instead of printing fields or JSON; lists and
  nested values print as lines.
- `wisp reply` keeps quick follow-ups in order, each run to the end, and says when a reply interrupts the running turn
  (`--queue` waits behind it).
- `-d` and `--wait` work on every `wisp run` form; `--wait` and `wisp wait` wait through a goal's judging.
- `wisp import <folder>` reads a relative folder, carries connectors' environment and headers, ntfy, and your
  settings, keeps New task's default harness, and says when it couldn't bring something in.
- `wisp update` never says "latest" without checking, says why an install failed, and explains when checks are off or
  wisp is a git clone.
- `wisp "…" --agent claude --compare codex` runs both; `wisp rerun` at an older commit leaves nothing behind.
- `wisp crew pause|resume`, `crew create --on done`, `crew update --team …` and `ls --crew` work as their help says.
- `wisp add` registers a project only for a folder that's there (`wisp add a README` is a task).
- The Claude Code hook `wisp skill install` writes works when wisp's path has a space or a quote (macOS, Linux and
  Windows).
- Bash, zsh and fish completions offer the setting keys and values, the harnesses, the goals and every group's verbs.

**Tasks and worktrees**

- Tasks started from the CLI, your harness (`wisp_launch`, `wisp mcp`), crew jobs, check-ins, triggers, recipes,
  reruns and forks each get their own worktree in a project (unless they plan or Worktree per task is off); crew
  check-ins and triggers reuse one worktree each, and a run that changed nothing leaves none.
- Worktrees keep your work safe: Restore asks first and can be undone; Merge keeps a worktree with uncommitted work or
  unpushed commits and says so; Revert in Changes asks before a whole file goes and has Undo.
- Changes shows only this task's work, and says when a task's folder is gone.
- Settings → Worktrees looks again when it opens, finishes with many worktrees, and Bring in finds stray worktrees on
  Windows and offers each once.
- New task with a task file runs the file's agent on its own model and thinking level, and the pill shows it.
- A task that names no harness runs on New task's saved model and thinking level.
- Start later says where the task went ("Starts 14:32"); Mark unread and Save for later have Undo.
- Ship it is offered only on a worktree task; Compare finds its runs again.
- A trust question for a repo's own programs lists what it would run, and **Trust and start** starts the turn and keeps
  the trust.

**Goals, factories and crew**

- A goal judge that answers without a verdict asks you once instead of sending the work back every round; a judge that
  can't run stops the goal and says why.
- Stopping a factory run takes back its question at once, and a stopped run reads Stopped everywhere.
- A crew member an agent adds works in the project's folder, not the task's own worktree.
- Side runs (`/btw`, goal checks, reviews) reach Codex, Grok and Copilot again.
- wisp's MCP server lists only the tools it can run, every tool takes typed fields, and a missing field is said in
  words.

**Channels and phone**

- Telegram, Slack, Discord and ntfy buttons answer a question with the button's choice; a tap on an old question is
  refused; questions sent by a notification carry their options as buttons.
- A bad channel token says where to fix it, and setting up one channel no longer restarts the others.
- On phones: answer buttons are thumb-sized, long-press menus don't run the item under your finger, a long path or JSON
  wraps inside its card, and text that doesn't fit is cut with "…" rather than mid-word.

**The app**

- wisp opens faster: the first screen loads only what it shows (on a 4× slowed CPU, the first task row in about 650 ms
  instead of 1,050 ms).
- ⌘K and the phone's search open at once with 5,000 tasks; the harness picker, side-panel tabs, Settings, J/K and
  submenus answer within a frame or two; a task you've left frees its memory after 30 seconds.
- The task's side panel always shows Changes, PR, Shell and Preview; the Shell fills its pane and takes the keys when
  you open it; the arrow keys walk the tabs.
- Many windows connecting at once no longer stall live updates; `wisp blame`, history, Usage and the Machine page answer
  several times faster.
- Desktop links open in the click itself, so no webview blocks them.
- Antigravity's sign-in works on macOS again; an unfinished sign-in reads Signed out with Sign in; Update all says, for
  each harness, what it updated to or why it didn't.
- Home's Needs you puts a task that's asking you first.
- A cloud computer's live updates work right after a restart, a computer added after switching machines off and on is
  reachable at once, and Open on a sleeping cloud wisp shows it waking at once.
- With Auto off, nothing offers `auto` or the router.
- Settings → Connectors keeps each connector's last check across a restart.

[Unreleased]: https://github.com/WispAgents/wisp/compare/v1.0.0-alpha.5...main
[1.0.0-alpha.5]: https://github.com/WispAgents/wisp/compare/v1.0.0-alpha.4...v1.0.0-alpha.5
[1.0.0-alpha.4]: https://github.com/WispAgents/wisp/compare/v1.0.0-alpha.3...v1.0.0-alpha.4
[1.0.0-alpha.3]: https://github.com/WispAgents/wisp/compare/v1.0.0-alpha.2...v1.0.0-alpha.3
[1.0.0-alpha.2]: https://github.com/WispAgents/wisp/compare/v1.0.0-alpha.1...v1.0.0-alpha.2
[1.0.0-alpha.1]: https://github.com/WispAgents/wisp/releases/tag/v1.0.0-alpha.1
