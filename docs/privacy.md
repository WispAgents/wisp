# Privacy policy

Last updated: 2026-12-07

This policy covers Wisp Agents: the `wisp-agents` app you run on your own computers, the Wisp Agents phone apps
(Android `dev.trywisp.mobile`, and iPhone), the wisp for Chrome extension, Wisp Agents Cloud (`grid.trywisp.dev`) and this site (`trywisp.dev`).
Wisp Agents is open source ([github.com/WispAgents/wisp](https://github.com/WispAgents/wisp)), so everything
below can be checked in the code. Questions or requests: **[hello@trywisp.dev](mailto:hello@trywisp.dev)**.

**The short version:** wisp runs on your computers. Your prompts, code, file paths, project names
and agents' output stay there and are never sent to us. wisp sends anonymous usage counts, which
you can turn off. wisp Cloud keeps the account details it needs to sign you in.

## What wisp never sends us

- Your prompts, your code or the agents' replies and reports.
- File paths, project or repository names, repository URLs.
- Passwords, SSH keys, or the sign-ins of your coding agents (Claude Code, Codex and the others).

## Anonymous usage stats

wisp (on your computer, on a wisp Cloud computer, and the page the Android app shows) sends
anonymous usage events to [PostHog](https://posthog.com) (US). They help us see which features are
used and what breaks.

- **What's in them:** wisp's version, your OS, CPU architecture and Node.js version, which coding
  agents are installed and their versions, and events such as a task starting or ending (agent,
  model, mode, how long it took, token counts and cost, how many files changed, and whether it was started
  from the app, the terminal, an MCP client or an API key), an MCP client calling one of wisp's tools (only the
  tool's name, whether it worked and how long it took, never what was asked or answered) or a trigger starting a
  task (only what kind of source started it, such as an issue or a schedule, and whether it ran). Error reports
  include the error's type, message and stack trace with paths removed.
- **Who it's tied to:** a random ID made on install. No name, email or account, and PostHog keeps
  no person profile for it. PostHog sees the IP address the events come from and uses it for a rough
  location. On a wisp Cloud computer that would be the server's, so the computer sends the address
  you reach it from instead.
- **Turning it off:** Settings → Privacy → *Anonymous usage stats*, or run wisp with
  `WISP_TELEMETRY=0` or `DO_NOT_TRACK=1`. It's always off in CI.

## Feedback you send

When you rate a task or send feedback (`/feedback`, *Send feedback*), we receive your rating and
what you wrote (your home folder replaced by `~`), wisp's version and your OS. A rated task also
includes the agent, model, mode and how the task ended. Feedback has its own random ID and is never
linked to your usage stats. Run wisp with `WISP_FEEDBACK=0` to turn feedback off.

## The Android app

- **On your phone:** the computers you add (name, address, user, port), the app's SSH keys,
  the host keys of computers you've connected to, and for wisp Cloud a device token. They live in
  the app's private storage, are not backed up, and are deleted when you uninstall the app.
- **Passwords** are used once to add the phone's key to your computer, then forgotten.
- **Connections:** the app connects over SSH to the computers you add, and to wisp Cloud if you
  sign in. To start wisp there, your computer may download Node.js (nodejs.org) and wisp (npm).
  The app itself contains no analytics or ads. The wisp page it shows comes from your computer,
  and sends the usage stats above unless you turn them off there.
- **Permissions:** notifications (a task finished, asked something or needs approval) and a
  foreground service that keeps the connection to your computer open while you're connected.

## wisp for Chrome

The extension talks only to your own wisp (its address, `http://127.0.0.1:4477` unless you change it). It sends
nothing to us or anyone else, and contains no analytics or ads.

- **What it reads, and when:** only the tab you point from, and only after you press its button, its shortcut or
  its right-click item (Chrome's `activeTab`). Of the part you pick it reads the address and title of the page, the
  element's tag, a selector, its text, its HTML (scripts, event handlers and the values typed in form fields left
  out) and some of its styles, plus a screenshot of what you picked. Text you select and right-click is read the same
  way. All of it goes to your wisp, with what you write, to start the task, and stays there.
- **What it keeps in Chrome:** your wisp's address, the key wisp gave this browser when you allowed it, and the
  draft of the task you're writing until you start it. Disconnect (or removing the extension) deletes the key, and
  wisp stops accepting it at once.
- **Permissions:** `activeTab` and `scripting` (draw the picker on the tab you point from), `storage` (the above),
  `contextMenus` (the right-click item), and access to `127.0.0.1` and `localhost` (your wisp). If your wisp runs on
  another computer, Chrome asks you before the extension may reach that address.

## wisp Cloud

When you sign in to wisp Cloud with Google or GitHub, we store:

- **Your account:** email, name, profile picture URL, your Google or GitHub account ID and
  GitHub username, and the handle of your address (`<handle>.grid.trywisp.dev`). We ask Google
  for `openid email profile` and GitHub for `read:user user:email`.
- **Sign-ins and devices:** sessions (with the browser's user agent) and the devices you allowed,
  such as the Android app. Tokens are stored only as hashes. Sessions end after 30 days unused.
- **Your cloud computer:** your files, wisp's data, and the sign-ins of the agents you use there.
  They stay on your computer's disk and aren't read by the service, but whoever runs a server can
  technically access what's on it. Secrets wisp Cloud keeps for you are encrypted.
- **Computers you add to it:** each one's name (its host name), its address under the grid, which
  device added it, and when it was last connected. What you open on one passes through the grid
  on its way (HTTPS to the grid, then the tunnel the computer holds open); the grid forwards it
  and doesn't store it.
- **A record of account actions** (signing in, linking a sign-in method, allowing or removing
  a device) for security.

wisp Cloud runs on [Hetzner](https://www.hetzner.com) in Germany. It uses three cookies, only to
keep you signed in: `__Host-grid`, `__Host-wisp` (30 days) and `__Host-grid_oauth` (10 minutes,
during sign-in). It may also count events such as sign-ups, sign-ins and computers starting or
sleeping, with your account replaced by a one-way hash. For a team's hub it counts the team being made,
invite links made and used (with the role), deploy keys made (plan or deploy), a secret being set (never
its name or value), GitHub connected or disconnected, a deploy's outcome and roughly how much it changed,
and webhooks reaching the hub, with the team, too, replaced by a one-way hash: never its name, repos or
deploy notes. Its sign-in page counts visits and clicks
with PostHog like this site, and the steps of a sign-in (sent to Google or GitHub, back signed in,
or turned away and why) are counted as that page's anonymous visitor, never as your account.

A wisp Cloud (a *wisp Grid*) run by someone else on their own server is theirs, under their
policy, not this one.

## Delete your wisp Cloud account

Delete it yourself at any time: at the bottom of your account page on
[grid.trywisp.dev](https://grid.trywisp.dev), choose **Delete your account** and type your handle.
That deletes at once your cloud computer and its files (your agents' sign-ins included), your
account, sign-ins, devices, the computers you added (wisp on them keeps running, just not through
the grid), stored secrets and the record of your account's actions. Your agents'
sign-ins stay valid at Anthropic, OpenAI or GitHub until you sign out of them there. Server backups
that still contain them are overwritten within 30 days.

Or email **[hello@trywisp.dev](mailto:hello@trywisp.dev)** from the address you sign in with and ask us to delete your account.
Within 30 days we delete your account, sign-ins, devices, stored secrets, your cloud computer and
its files, and the record of your account's actions, and we confirm by email. Server backups that
still contain them are overwritten within a further 30 days.

You can also remove devices and sign out everywhere yourself in wisp Cloud at any time.
Uninstalling the Android app deletes everything it stored on your phone.

## This site

trywisp.dev uses PostHog to count page views and clicks, such as copying the install command,
sending the page to your computer or opening wisp Cloud, how far down a page you read (by
section), and whether you're on a phone or a computer. Joining the phone app waitlist is counted
without your email address. It sets no advertising cookies and loads no tracking pixels.

### Book a demo

**Book a demo** opens our Cal.com booking page (`cal.com`); this site loads nothing from Cal.com. If you
book, the name, email and time you enter go to Cal.com, which sends us and you the invite. We use them only to
hold the call and follow up on it.

### The phone app waitlist

When you ask for the phone app with **Get the app** on the site, or from inside wisp (Settings → General → Phone
app), your email address (and the phone you picked: iPhone, Android or both) goes to wisp Cloud
(`grid.trywisp.dev`, in Germany).

- **iPhone (early access):** we use it for one thing, to send you one email with the app's TestFlight link. Joining
  in TestFlight is between you and Apple, under Apple's own policy.
- **Android (early access):** wisp Cloud adds the address to the app's testers group (a Google Group, through
  Google's Cloud Identity API), because that's how Google Play lets testers in, and sends you one email with the
  opt-in link through our mail provider (Mailgun). Google and Mailgun get the address for that and nothing else.

Not to PostHog, never sold or shared. To be taken off the list or the testers group, email
**[hello@trywisp.dev](mailto:hello@trywisp.dev)** from that address.

## Services wisp works with

These receive data only when you use them, under their own privacy policies:

- **Your coding agents** (Claude Code, Codex, opencode, Cursor, Grok, Antigravity, Copilot) send your
  prompts and code to their makers with your own account. wisp starts them; it doesn't see that
  traffic.
- **Phone alerts** through [ntfy](https://ntfy.sh) or Telegram, if you set them up, carry task
  titles and summaries.
- **Google and GitHub** for signing in to wisp Cloud. **npm** for checking for wisp updates
  (`WISP_UPDATE_CHECK=0` turns that off).

## Children

wisp is a developer tool and isn't meant for children under 13. We don't knowingly collect their
data.

## Changes

We'll update this page when what wisp collects changes, and note it in the
[changelog](https://github.com/WispAgents/wisp/blob/main/CHANGELOG.md). Contact:
**[hello@trywisp.dev](mailto:hello@trywisp.dev)**.
