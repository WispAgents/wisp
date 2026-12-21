// trywisp.dev's home page: the field (docs/assets/field), and the words over it. site.mjs gives it the shared pieces
// (downloads, screenshots, the waitlist) and puts it in the site's page shell.
//
// Every flower is a real commit of this repo, so the build needs its whole history: fieldData() refuses a shallow clone.
import fs from 'node:fs';
import path from 'node:path';
import { createHash } from 'node:crypto';
import { execFileSync } from 'node:child_process';
import { CREW, spiritSvg } from '../docs/assets/field/spirits.js';

const KIND = { feat: 0, fix: 1, docs: 2, site: 2, marketing: 2, test: 3, ci: 3, chore: 4, release: 4, perf: 5, refactor: 6 };
const AGENT = /claude|codex|cursor|copilot|gemini|opencode|grok/i;

/** The commits, first to last: [hash, date, subject, kind, an agent is its co-author]. */
export function fieldData(root) {
  const git = (...a) => execFileSync('git', a, { cwd: root, encoding: 'utf8', maxBuffer: 1 << 28 });
  if (git('rev-parse', '--is-shallow-repository').trim() === 'true') throw new Error('site: the home page plants every commit, so it needs the whole history (git fetch --unshallow)');
  const commits = git('log', '--reverse', '--date=format:%Y-%m-%d', '--format=%h%x1f%ad%x1f%s%x1f%(trailers:key=Co-authored-by,valueonly,separator=%x2C)').split(/\r?\n/).filter(Boolean).map((l) => {
    const [h, d, s, who] = l.split('\x1f');
    return [h, d, s.length > 120 ? `${s.slice(0, 118)}…` : s, KIND[/^([a-z]+)[(:!]/i.exec(s)?.[1].toLowerCase()] ?? 4, AGENT.test(who) ? 1 : 0];
  });
  const dates = commits.map((c) => c[1]).sort();
  const days = Math.round((Date.parse(dates.at(-1)) - Date.parse(dates[0])) / 864e5) + 1;
  return { commits, total: commits.length, agents: commits.filter((c) => c[4]).length, days, first: dates[0] };
}

/** The field's files change together: one ?v= for them and the commits. */
export function fieldVersion(docs, data) {
  const h = createHash('sha256').update(JSON.stringify(data.commits.at(-1)));
  for (const f of ['home.js', 'field.js', 'spirits.js']) h.update(fs.readFileSync(path.join(docs, 'assets/field', f)));
  return h.digest('hex').slice(0, 10);
}

const n = (x) => x.toLocaleString('en-US');

export const homeHead = (v) => `<script>document.documentElement.dataset.theme=matchMedia('(prefers-color-scheme: light)').matches?'light':'dark'</script>
<link rel="preload" href="/assets/field/archivo.woff2" as="font" type="font/woff2" crossorigin />
<script type="module" src="/assets/field/home.js?v=${v}"></script>
`;

const FEATURES = [
  ['Worktrees and pull requests', 'See the changes, fix conflicts, ship and merge without leaving the task.', '/docs/guides/run/worktrees-and-shipping/'],
  ['Compare two agents', 'The same task on two agents, or twice on one with a setting changed. Keep the better one.', '/docs/guides/run/compare-and-try/'],
  ['Goals and judges', 'An agent keeps going until judges on other harnesses agree it’s done.', '/docs/guides/run/goals/'],
  ['Crew and check-ins', 'Named agents with a role and a schedule. They pick up jobs and hand work to each other.', '/docs/guides/run/crew-and-check-ins/'],
  ['Automations and triggers', 'Run a task on a schedule, on a GitHub event, or when a goal is met.', '/docs/guides/run/schedules-and-triggers/'],
  ['Software factories', 'Agents that take an issue to a pull request, declared in a few files.', '/docs/guides/declare/software-factory-as-code/'],
  ['Slack, Linear, Telegram and more', 'Start tasks and answer your crew from the chat you already have open.', '/docs/guides/run/from-slack-and-linear/'],
  ['Review by another agent', 'A second harness reads the diff before you do.', '/docs/guides/run/review-by-another-agent/'],
  ['Long threads, fresh starts', 'Each task keeps notes, so a new conversation picks up where the old one wore out.', '/docs/guides/run/long-threads/'],
  ['From your own agent', 'Claude Code or Codex can start Wisp Agents tasks and read the results over MCP.', '/docs/guides/run/mcp-from-your-harness/'],
  ['Budgets and usage', 'See each plan’s limits and what every task took. Hold work before it hits one.', '/docs/guides/run/budgets-and-usage/'],
  ['Plugins', 'Add a command, a pane or a channel with the API the built-ins use.', '/docs/plugins/make-wisp-your-own/'],
];

export function homeBody(data, { REPO, DL, GRID, DEMO_URL, OS_ICON, SEND_ICON, FAQ, esc, shot, DESK, PHONE, sh, waitlistForm }) {
  const os = [['mac', 'macOS', 'wisp-mac-arm64.dmg', 'mac-arm64'], ['windows', 'Windows', 'wisp-windows-x64-setup.exe', 'win-x64'], ['linux', 'Linux', 'wisp-linux-x64.AppImage', 'linux-appimage']];
  const get = (where) => `<div class="cta not-phone"${where === 'hero' ? ' id="install"' : ''} data-where="${where}">
        ${os.map(([k, name, file, dl]) => `<a class="btn primary for-os" data-for="${k}" href="${DL}/${file}" data-dl="${dl}">${OS_ICON[k]}Download for ${name}</a>`).join('\n        ')}
        <a class="btn ghost" href="${GRID}/" data-cta="cloud">Open in the browser</a>
      </div>
      <p class="cta-note not-phone" data-where="${where}"><a href="/app.html" data-cta="other-platforms">Intel, Arm, the command line and phones</a></p>
      <div class="cta only-phone" data-where="${where}">
        <a class="btn primary for-phone" data-for="iphone" href="/app.html#iphone" data-cta="phone-app-iphone">${OS_ICON.iphone}<span>Get the iPhone app</span></a>
        <a class="btn primary for-phone" data-for="android" href="/app.html#android" data-cta="phone-app-android">${OS_ICON.android}<span>Get the Android app</span></a>
        <button class="btn ghost" type="button" data-send>${SEND_ICON}<span>Send it to my computer</span></button>
      </div>`;
  const app = (name, alt) => shot(name, DESK, [1440, 900], alt, { sizes: '(max-width: 1400px) 92vw, 1320px' });
  const pocket = (name, alt) => shot(name, PHONE, [390, 844], alt, { sizes: '(max-width: 620px) 44vw, 320px' });
  const tab = (k, name, on) => `<button type="button" role="tab" id="see-${k}" aria-controls="see-${k}p" data-way-pick="${k}" aria-selected="${on}"${on ? '' : ' tabindex="-1"'}>${name}</button>`;
  const way = (k, html) => `<div class="way f-way" data-k="${k}" role="tabpanel" id="see-${k}p" aria-labelledby="see-${k}">${html}</div>`;
  return `<canvas id="field" aria-hidden="true"></canvas>
<svg id="thread" aria-hidden="true"><path/></svg>
<div id="tip" hidden><b></b><span></span></div>

<section data-scene class="s-hero" aria-labelledby="hero-h"><div class="pin">
  <div class="say">
    <h1 id="hero-h">Your coding agents, as code.</h1>
    <p>Declare them, run them anywhere, and track every line they write. Claude Code, Codex, Cursor and the rest, on the plans you already pay for.</p>
    ${get('hero')}
  </div>
  <p class="truth">This marsh is Wisp’s own repo. Each flower is one of its <b>${n(data.total)}</b> commits, and agents helped write <b>${n(data.agents)}</b> of them. <span class="mouse">Point at one.</span></p>
</div></section>

<section data-scene class="s-declare" id="declare" aria-labelledby="declare-h"><div class="pin">
  <div class="say">
    <h2 id="declare-h">Write a name. Someone shows up.</h2>
    <p>Your agents live in a file in your repo. Change the team in a pull request<span class="more">, and <code>wisp plan</code> says what will happen before it does</span>.</p>
    <div class="panel" id="yml"><div class="file">.wisp/wisp.yml</div><pre><i>wisp</i>: 1
<i>agents</i>:</pre><ul>${CREW.slice(0, 6).map((c) => `<li><button type="button" aria-pressed="${c.on}" aria-label="${c.name}, ${c.line}"><span class="face">${spiritSvg(c.code)}</span><code><i>${c.name}</i>: { ${c.line} }</code></button></li>`).join('')}</ul><div class="plan" aria-live="polite">wisp plan: nothing to change</div></div>
  </div>
</div></section>

<section data-scene class="s-run" id="run" aria-labelledby="run-h"><div class="pin">
  <div class="say">
    <h2 id="run-h">Five tasks, five branches, no collisions.</h2>
    <p>Each task gets its own git worktree, on this computer, your others or the cloud. Each comes back as its own pull request.</p>
  </div>
  <ul id="lanes">
    <li><b>Fix the flaky reconnect test</b><span>Claude Code</span></li>
    <li><b>Add rate limiting to /login</b><span>Codex</span></li>
    <li><b>Rewrite the install guide</b><span>Cursor</span></li>
    <li><b>Bump the Android SDK</b><span>opencode</span></li>
    <li><b>Find the slow list query</b><span>Copilot</span></li>
  </ul>
</div></section>

<section data-scene class="s-night" id="cloud" aria-labelledby="night-h"><div class="pin">
  <div class="say">
    <h2 id="night-h">Close the laptop.</h2>
    <p>Your other computers and Wisp Cloud carry on. Your phone buzzes when someone needs you, and stays quiet when nobody does.</p>
    <div class="shift"><div id="clock" aria-hidden="true">23:48</div><ul id="log" aria-label="A night’s work, for example">
      <li data-m="1450"><time>00:10</time>Rate limiting: tests pass, pull request open</li>
      <li data-m="1535"><time>01:35</time>Reconnect test: judges want a second fix</li>
      <li data-m="1622"><time>03:02</time>Reconnect test: 200 runs, no failure</li>
      <li data-m="1750"><time>05:10</time>Android SDK: needs your OK to sign</li>
    </ul></div>
  </div>
  <div class="handset"><picture><source type="image/avif" srcset="/assets/app/ios-task-dark-780.avif" /><img src="/assets/app/ios-task-dark-780.webp" alt="A finished task in the Wisp Agents iPhone app: what was asked, what the agent did and the diff" width="390" height="844" loading="lazy" decoding="async" /></picture></div>
</div></section>

<section data-scene class="s-track" id="track" aria-labelledby="track-h"><div class="pin">
  <div class="say">
    <h2 id="track-h">Ask any line why it’s there.</h2>
    <p>Every task stays beside the code it wrote. Months later, one command finds it<span class="more">, and another picks it up again</span>.</p>
    <div class="panel" id="blame"><div class="b-cmd">wisp blame src/sync/peers.ts:118</div><p class="b-what">The task that wrote the line, and what it was asked</p><p class="b-when"></p><p class="b-who"></p><div class="b-go"><button id="another" type="button">Pick another</button><a class="b-link" href="/docs/guides/track/track-agent-work/">See the commit</a></div></div>
  </div>
</div></section>

<section data-scene class="s-dawn" aria-labelledby="dawn-h"><div class="pin">
  <div class="say">
    <h2 id="dawn-h">${n(data.days)} days, and it remembers all of them.</h2>
    <p>That was the whole repo, first commit to last. Plant yours.</p>
    ${get('close')}
  </div>
</div></section>

<div id="hud"><span id="date"></span><button id="sound" type="button" aria-pressed="false">Sound off</button></div>

<div class="solid">
  <section id="see" aria-labelledby="see-h">
    <h2 id="see-h">What you’ll actually look at</h2>
    <div class="f-tabs" role="tablist" aria-label="Ways in">${tab('desktop', 'Desktop app', true)}${tab('phone', 'Phone app', false)}${tab('tui', 'TUI', false)}${tab('cli', 'CLI', false)}</div>
    ${way('desktop', app('desktop-task', 'The Wisp Agents desktop app: a list of tasks on the left, and a finished task with its report: what the agent did, the diff and the tests'))}
    ${way('phone', `<div class="phones">${pocket('ios-list', 'The task list in the iPhone app')}${pocket('ios-task', 'A finished task in the iPhone app')}${pocket('android-task', 'The same task in the Android app')}</div>`)}
    ${way('tui', `<pre class="term">${[sh('wisp tui', 'every task, in the terminal'), sh('n', 'a new task, Enter to send'), sh('1 to 9', 'answer an agent’s question'), sh('d', 'the diff'), sh('/ship ship', 'open the pull request'), sh('g h', 'what agents did in this repo')].join('\n')}</pre>`)}
    ${way('cli', `<pre class="term">${[sh('npm install -g wisp-agents'), sh('wisp "fix the flaky reconnect test"', 'runs in its own worktree'), sh('wisp "audit the auth flow" --compare claude,codex'), sh('wisp attach last', 'follow it live, reply after'), sh('wisp ship <id>', 'commit, push, open the pull request'), sh('wisp blame src/sync/peers.ts:118', 'the task behind that line')].join('\n')}</pre>`)}
    <p>Runs <a href="/agents/">Claude Code, Codex, Cursor CLI, opencode, Copilot CLI, Grok Build and Antigravity</a>, plus <a href="/agents/acp.html">any ACP agent</a>. It’s in alpha: expect rough edges, and <a href="${REPO}/issues">tell us what breaks</a>.</p>
  </section>

  <section id="everything" aria-labelledby="everything-h">
    <h2 id="everything-h">The rest of the job</h2>
    <ul class="f-list">${FEATURES.map(([t, p, h]) => `<li><h3><a href="${h}">${esc(t)}</a></h3><p>${esc(p)}</p></li>`).join('')}</ul>
  </section>

  <section id="apps" class="f-two" aria-labelledby="apps-h">
    <div><h2 id="apps-h">Answer from the bus</h2><p>The iPhone and Android apps show what your agents are doing and what they need from you. The agents stay on your computer or in the cloud.</p></div>
    <div>${waitlistForm('home')}</div>
  </section>

  <section id="hubs" class="f-two" aria-labelledby="hubs-h">
    <div><h2 id="hubs-h">Give the whole team one marsh</h2></div>
    <div><p style="margin-top:0">A team hub runs your shared agents and triggers day and night. Declare them in a folder in your repo, plan each pull request and deploy each merge.</p>
    <p>People join with a link or your identity provider (OIDC, SAML, SCIM), each with a role, and an audit log says who did what. Use Wisp Cloud, or run the Grid on your own server.</p>
    <p class="f-links"><a class="btn primary" href="/docs/guides/declare/team-hubs/">Set up a team hub</a><a class="btn ghost" href="/cloud.html">About Wisp Cloud</a></p></div>
  </section>

  <section id="fast" class="fast" aria-labelledby="fast-h">
    <h2 id="fast-h">Quick enough to forget it’s there</h2>
    <dl><div><dt>55 ms</dt><dd>from a cold start to the first answer, holding 5,000 tasks</dd></div><div><dt>0.95 ms</dt><dd>to read the first page of that list</dd></div><div><dt>103 ms</dt><dd>for an agent’s step to reach every connected app (p99)</dd></div><div><dt>102 MB</dt><dd>of memory at rest</dd></div></dl>
    <p>Measured on 19 November 2026 on an Apple M2 with the repo’s <a href="${REPO}/tree/main/spikes/server-budgets">own benchmark</a>. The same budgets fail the build when they slip.</p>
  </section>

  <section id="demo" class="f-two" aria-labelledby="demo-h">
    <div><h2 id="demo-h">See it on your own repo</h2></div>
    <div><p style="margin-top:0">Thirty minutes on a call with the people who build it. Bring a repo and the agents you use.</p><p class="f-links"><a class="btn primary" href="${DEMO_URL}" target="_blank" rel="noopener" data-cta="demo-section">Pick a time</a></p></div>
  </section>

  <section id="faq" class="f-faq" aria-labelledby="faq-h">
    <h2 id="faq-h">Before you ask</h2>
    <div>${FAQ.map(([q, a], i) => `<details${i ? '' : ' open'}><summary>${esc(q)}</summary><p>${esc(a)}</p></details>`).join('\n    ')}</div>
  </section>
  <div id="sleepers" aria-hidden="true">${CREW.map((c) => spiritSvg(c.code.replace('.visor.', '.dots.'), true)).join('')}</div>
</div>`;
}
