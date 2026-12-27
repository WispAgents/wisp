// trywisp.dev's home page: the field (docs/assets/field), and the words over it. site.mjs gives it the shared pieces
// (downloads, screenshots) and puts it in the site's page shell.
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

const WEB_ICON = '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="12" r="9.5"/><path d="M2.5 12h19M12 2.5c3 2.6 4.5 5.8 4.5 9.5s-1.5 6.9-4.5 9.5c-3-2.6-4.5-5.8-4.5-9.5S9 5.1 12 2.5z"/></svg>';
const n = (x) => x.toLocaleString('en-US');

export const homeHead = (v) => `<script>document.documentElement.dataset.theme=matchMedia('(prefers-color-scheme: light)').matches?'light':'dark'</script>
<link rel="preload" href="/assets/field/archivo.woff2" as="font" type="font/woff2" crossorigin />
<script type="module" src="/assets/field/home.js?v=${v}"></script>
`;

/* What the window shows (site-demo.json, taken from one real wisp: design/site.md): the same tasks and crew
   in the app's pictures, in the project's .wisp/ folder and in the command line's own output. */
const DEMO = JSON.parse(fs.readFileSync(new URL('./site-demo.json', import.meta.url), 'utf8'));

/** YAML and markdown, coloured as little as it takes: keys, headings and what's only a remark. */
function paint(line, file, esc) {
  if (file.endsWith('.md')) return /^#/.test(line) ? `<b>${esc(line)}</b>` : esc(line);
  return esc(line).replace(/^(\s*(?:- )?)([\w-]+)(?=:)/, '$1<i>$2</i>').replace(/([{,] )([\w-]+)(?=:)/g, '$1<i>$2</i>');
}

/** The app's window with a picture of it in; a phone gets the app as it is on a phone, in the same box. */
const lights = '<span class="lights" aria-hidden="true"><i></i><i></i><i></i></span>';
function desk({ shot, DESK }, name, pocket, alt, o) {
  const small = ['dark', 'light'].flatMap((t) => ['avif', 'webp'].map((x) => `<source media="(max-width: 700px)${t === 'dark' ? ' and (prefers-color-scheme: dark)' : ''}" type="image/${x}" srcset="/assets/app/${pocket}-${t}-390.${x} 390w, /assets/app/${pocket}-${t}-780.${x} 780w" sizes="90vw" />`)).join('');
  return `<div class="desk">${lights}${shot(name, DESK, [1280, 800], alt, { sizes: '(max-width: 1240px) 90vw, 1120px', ...o }).replace('<picture>', `<picture>${small}`)}</div>`;
}

/* A call, four ways: real pictures of the app, on calls played to it (design/mockups/site-calls/take.mjs). */
const CALLS = [
  ['talk', 'Talk', 'You talk with one agent. It hands the work to others, so it’s always free to answer.', 'A call about a checkout that fails on Safari: the agent says two others are on it'],
  ['look', 'Look', 'Before and after, a live page, or a walk through the code. Ask, and it’s on the screen.', 'A call showing a shop’s page before and after, with a handle to drag across'],
  ['choose', 'Choose', 'Say which one, or press it.', 'A call showing three designs for a checkout to choose from'],
  ['switch', 'Switch', 'Call another task without hanging up. The first one waits on hold, and its agents keep working.', 'Three calls as tabs: one is live, one is on hold, one needs you'],
];
const calls = (kit) => `<section id="calls" class="calls" aria-labelledby="calls-h">
    <h2 id="calls-h">Call it. It shows you.</h2>
    <p class="lead">A live voice call with your agent. Talk through what you’re building, and see it while you do.</p>
    <fieldset class="see"><legend>On a call, you can</legend>${CALLS.map(([k, name], i) => `<label><input type="radio" name="call" value="${k}"${i ? '' : ' checked'} /><span>${name}</span></label>`).join('')}</fieldset>
    <div class="win">${CALLS.map(([k, , , alt]) => `<div class="view" data-call="${k}">${desk(kit, `native-call-${k}`, `native-call-${k}-pocket`, alt)}</div>`).join('')}</div>
    <div class="says">${CALLS.map(([k, , says]) => `<p data-call="${k}">${says}</p>`).join('')}</div>
  </section>`;

/** A team hub's jobs: what starts one, who does it, what comes back. */
const RUNS = [
  ['An issue opens', ['triage'], 'Triager', 'The cause, in a comment'],
  ['A pull request opens', ['reviewer'], 'Reviewer', 'What breaks, in a review'],
  ['Someone asks in Slack', ['fixer'], 'Fixer', 'A pull request'],
  ['It’s Thursday at 9', ['docs', 'release', 'bench'], 'Release check', 'Tests, security, notes'],
];
// A spirit finds its colour by id: with the hero's id, it would lose it on phones, where the hero's twin is hidden.
const own = (code, at) => spiritSvg(code).replace('id="g', `id="${at}-g`).replace('url(#g', `url(#${at}-g`);
const code = (name) => CREW.find((c) => c.name === name).code;
const hub = `<section id="hub" aria-labelledby="hub-h">
    <h2 id="hub-h">Manage your team’s agents and workflows.</h2>
    <p class="lead">Give your team one hub. Everyone uses the same agents, and the work runs there, even with every laptop closed.</p>
    <ul class="runs">
      ${RUNS.map(([when, who, name, back]) => `<li><span>${when}</span><i></i><div><span class="faces">${who.map((w) => own(code(w), 'hub')).join('')}</span><b>${name}</b></div><i></i><span>${back}</span></li>`).join('\n      ')}
    </ul>
    <p class="get"><a href="/docs/guides/declare/team-hubs/" data-cta="team-hub">Set up your team’s hub</a></p>
  </section>`;

/** Where a task can run: open ground, or a sandbox of its own in our cloud or on your provider's account. */
const GROUND = [['This computer', 'Nothing to set up', 'fixer'], ['Another of yours', 'Over SSH, or through the cloud', 'reviewer'], ['One in our cloud', 'With your laptop closed', 'release']];
const BOXES = [['AWS', code('triage')], ['Google Cloud', code('docs')], ['Azure', code('nightly')], ['Cloudflare', code('bench')], ['Vercel', code('spare')], ['Docker', 'blob.teal.happy.smile.beanie']];
// A sandbox: boards the colour of the page's buttons, sand, something to play with, the name on the front.
const DUNE = ['M22 80C48 62 72 68 94 64S140 66 158 80', 'M22 80C42 68 62 60 88 65S138 60 158 80', 'M22 80C50 60 76 69 100 66S142 69 158 80'];
const castle = (x) => `<path class="wet" d="M${x} 86v-17h4v3h4v-3h5v3h4v-3h4v17z"/><path class="wet door" d="M${x + 8} 86v-5a2.5 2.5 0 0 1 5 0v5z"/>`;
const pail = (x) => `<path d="M${x + 2} 70q8-13 16 0" fill="none" stroke="#7c3f2c" stroke-width="1.6"/><path d="M${x} 69h20l-3 18h-14z" fill="#e0694b"/><path d="M${x} 69h20l-.7 4h-18.6z" fill="#f08b6c"/>`;
const flag = (x) => `<path class="wet" d="M${x - 9} 87q9-15 20 0z"/><path d="M${x} 79V52" stroke="#5b4a33" stroke-width="1.8" stroke-linecap="round"/><path d="M${x + 1} 52l14 5-14 5z" fill="#2fb39f"/>`;
const TOY = [castle(130), pail(22), flag(140), pail(134), castle(26), flag(30)];
const crate = ([name, spirit], i) => `<li><svg viewBox="0 -6 180 154" aria-hidden="true"><path class="back" d="M32 56H148V82H32Z"/><path class="side" d="M32 56 8 88V92H32ZM148 56 172 88V92H148Z"/><path class="sand" d="${DUNE[i % 3]}L172 92H8Z"/><ellipse class="shade" cx="90" cy="81" rx="33" ry="5"/>${own(spirit, 'box').replace('width="256" height="256"', 'class="who" x="48" y="1" width="84" height="89.25"')}${TOY[i]}<path class="sand front" d="M8 93C24 85 40 86 58 80S122 76 140 83 162 88 172 93Z"/><rect class="board" x="5" y="92" width="170" height="56" rx="6"/><path class="edge" d="M5 98H175"/><rect class="rim" x="0" y="87" width="180" height="10" rx="5"/></svg><b>${name}</b></li>`;
// Ours: the same box, as wide as two.
const ours = `<li class="ours"><svg viewBox="0 -6 384 154" aria-hidden="true"><path class="back" d="M32 56H352V82H32Z"/><path class="side" d="M32 56 8 88V92H32ZM352 56 376 88V92H352Z"/><path class="sand" d="M22 80C70 58 130 66 192 64S318 60 362 80L376 92H8Z"/><ellipse class="shade" cx="192" cy="81" rx="33" ry="5"/>${own('flame.rose.happy.grin.none', 'box').replace('width="256" height="256"', 'class="who" x="150" y="1" width="84" height="89.25"')}${castle(74)}${pail(262)}${flag(318)}<path class="sand front" d="M8 93C40 84 90 86 140 81S232 76 276 83 352 87 376 93Z"/><rect class="board" x="5" y="92" width="374" height="56" rx="6"/><path class="edge" d="M5 98H379"/><rect class="rim" x="0" y="87" width="384" height="10" rx="5"/></svg><b>Wisp Agents Cloud</b></li>`;
const anywhere = `<section id="anywhere" aria-labelledby="any-h">
    <h2 id="any-h">Run agents anywhere, or each in its own sandbox.</h2>
    <p class="lead">Start a task on your computer, on another one, or in the cloud. Or give it a fresh computer that goes when the task does.</p>
    <ul class="ground">${GROUND.map(([name, how, who]) => `<li>${own(code(who), 'any')}<p><b>${name}</b><span>${how}</span></p></li>`).join('')}</ul>
    <h3>Sandboxes in our cloud, or bring your own provider</h3>
    <ul class="boxes">
      ${ours}
      ${BOXES.map(crate).join('\n      ')}
    </ul>
    <p class="get"><a href="/docs/guides/run/aws-sandboxes/" data-cta="sandboxes-aws">Set up sandboxes on AWS</a><a href="/docs/guides/run/machines/" data-cta="places">All the places to run</a></p>
  </section>`;

/** The window's three views. Radios and CSS: it works before any script, and with the arrow keys. */
function views({ esc, shot, DESK, PHONE }) {
  const inTask = (f) => f.path.startsWith('tasks/');
  const name = (f) => f.path.split('/').pop().replace(/^[0-9a-f]{12}-/, '');
  const pick = (f, i) => `<label class="file${inTask(f) ? ' in' : ''}"><input type="radio" name="file" value="${i}"${i ? '' : ' checked'} /><span>${esc(name(f))}</span></label>`;
  const code = DEMO.files.map((f, i) => `<figure class="page" data-file="${i}"><figcaption>.wisp/${esc(f.path)}</figcaption><ol tabindex="0" aria-label="${esc(name(f))}">${f.text.trimEnd().split('\n').map((l) => `<li><code>${paint(l, f.path, esc) || ' '}</code></li>`).join('')}</ol></figure>`).join('');
  const cli = DEMO.cli.map((c) => `<p><b>$ ${esc(c.cmd)}</b></p><pre>${esc(c.out.trimEnd())}</pre>`).join('');
  // the terminal app's screen, cell for cell: a wide one, and the one a phone's width gets
  const screen = (size, cols) => `<div class="screen ${size}" style="--cols:${cols};--rows:${DEMO.tui[size].length}">${DEMO.tui[size].map((row) => `<div>${row.map(([t, c]) => `<span${c ? ` class="${c}"` : ''} style="--n:${[...t].length}">${/low|high/.test(c) ? '' : esc(t)}</span>`).join('')}</div>`).join('')}</div>`;
  return `<div class="view v-app">
        ${desk({ shot, DESK }, 'native-task', 'native-pocket', 'The desktop app: a finished task that limits /login, with the project’s other tasks beside it', { eager: true })}
        <div class="hand">${shot('native-home', PHONE, [390, 844], 'The phone app: two tasks work, four are finished', { sizes: '230px' })}</div>
      </div>
      <div class="view v-code">
        <div class="tree" role="radiogroup" aria-label="Files in .wisp"><p>.wisp</p>${DEMO.files.filter((f) => !inTask(f)).map((f) => pick(f, DEMO.files.indexOf(f))).join('')}<p class="dir">tasks</p>${DEMO.files.filter(inTask).map((f) => pick(f, DEMO.files.indexOf(f))).join('')}</div>
        ${code}
      </div>
      <div class="view v-cli"><div class="term-in" tabindex="0" role="region" aria-label="The same tasks from the command line">${cli}</div></div>
      <div class="view v-tui" role="img" aria-label="The terminal app: the same finished task, with the project’s other tasks beside it">${screen('wide', 128)}${screen('small', 46)}</div>`;
}

export function homeBody(data, { REPO, DL, GRID, OS_ICON, esc, shot, DESK, PHONE }) {
  const os = [['mac', 'macOS', 'wisp-mac-arm64.dmg', 'mac-arm64'], ['windows', 'Windows', 'wisp-windows-x64-setup.exe', 'win-x64'], ['linux', 'Linux', 'wisp-linux-x64.AppImage', 'linux-appimage']];
  const see = (k, label, on) => `<label><input type="radio" name="view" value="${k}"${on ? ' checked' : ''} /><span>${label}</span></label>`;
  const sits = (...ix) => `<span class="sits" aria-hidden="true">${ix.map((i) => spiritSvg(CREW[i].code)).join('')}</span>`;
  const fact = (n0, what) => `<li><b>${n0}</b><span>${what}</span></li>`;
  const line = (h, t, end, href) => `<li><h3><a href="${href}">${h}</a></h3><p>${t}</p>${end ? `<code>${end}</code>` : ''}</li>`;
  return `<canvas id="field" aria-hidden="true"></canvas>
<div id="tip" hidden><b></b><span></span></div>

<section class="top" aria-labelledby="hero-h">
  <h1 id="hero-h">The control room for your coding agents.</h1>
  <p>Run them anywhere, set them up as code, and track every line they write.</p>
  <div class="cta not-phone" id="install" data-where="hero">
    ${os.map(([k, name, file, dl]) => `<a class="btn primary for-os" data-for="${k}" href="${DL}/${file}" data-dl="${dl}">${OS_ICON[k]}Download for ${name}</a>`).join('\n    ')}
    <a class="plain" href="${GRID}/" data-cta="cloud">Open in the browser</a>
  </div>
  <div class="cta only-phone" data-where="hero">
    <a class="btn primary for-phone" data-for="iphone" href="/app.html#iphone" data-cta="phone-app-iphone">${OS_ICON.iphone}<span>Get the iPhone app</span></a>
    <a class="btn primary for-phone" data-for="android" href="/app.html#android" data-cta="phone-app-android">${OS_ICON.android}<span>Get the Android app</span></a>
    <a class="btn ghost" href="${GRID}/" data-cta="cloud-phone">${WEB_ICON}<span>Open in the browser</span></a>
    <button class="plain" type="button" data-send>Send it to my computer</button>
  </div>
  <div class="stage">
    <div class="rim">${sits(0, 4)}<fieldset class="see"><legend>The same work, seen in</legend>${see('app', 'App', true)}${see('code', 'Code')}${see('cli', 'CLI')}${see('tui', 'TUI')}</fieldset>${sits(1, 6)}</div>
    <div class="win">
      ${views({ esc, shot, DESK, PHONE })}
    </div>
  </div>
</section>

<div class="solid">
  <section id="apps" aria-labelledby="apps-h">
    <h2 id="apps-h">A native app, and a light one.</h2>
    <p class="lead">No browser inside. It’s drawn on your graphics card, on your computer and on your phone.</p>
    <ul class="facts">
      ${fact('22 ms', 'to the first frame')}
      ${fact('2 ms', 'from a key to its letter')}
      ${fact('25 MB', 'on your iPhone')}
    </ul>
    <p class="get"><a href="/app.html" data-cta="app-mac">macOS</a><a href="/app.html" data-cta="app-windows">Windows</a><a href="/app.html" data-cta="app-linux">Linux</a><a href="/app.html#iphone" data-cta="app-iphone">iPhone</a><a href="/app.html#android" data-cta="app-android">Android</a><a href="${GRID}/" data-cta="app-browser">Browser</a></p>
  </section>
  <section id="how" aria-label="How it works">
    <ul class="rows">
      ${line('Declare', '<a href="/agents-as-code.html">Agents as code</a>: they live in a file in your repo.', '<i>fixer</i>: { harness: claude }', '/docs/guides/declare/presets/')}
      ${line('Run', 'Each task on its own branch, here or in the cloud.', 'wisp "fix the flaky test"', '/docs/guides/run/worktrees-and-shipping/')}
      ${line('Track', 'Ask any line why it’s there.', 'wisp blame src/sync.ts:118', '/docs/guides/track/track-agent-work/')}
      ${line('Any agent', 'Claude Code, Codex, Cursor, opencode, Copilot, Grok Build, Antigravity and any ACP agent.', '', '/agents/')}
    </ul>
    <p class="more"><a class="btn" href="/docs/" data-cta="docs-home">Go to docs</a></p>
  </section>
  ${calls({ shot, DESK })}
  ${hub}
  ${anywhere}
</div>`;
}
