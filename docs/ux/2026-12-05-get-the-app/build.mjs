// Builds the three /app.html mocks from the live page's head, nav, footer and scripts (only <main> differs).
import fs from 'node:fs';
const here = new URL('.', import.meta.url);
const src = fs.readFileSync(new URL('../../app.html', here), 'utf8');
const head = src.slice(0, src.indexOf('</head>'));
const nav = src.slice(src.indexOf('<body>'), src.indexOf('<main'));
const tail = src.slice(src.indexOf('</main>') + 7);
const DL = 'https://github.com/WispAgents/wisp/releases/latest/download';

const I = {
  apple: '<svg viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M12.15 6.9c-.95 0-2.42-1.08-3.96-1.04-2.04.03-3.91 1.18-4.96 3.01-2.12 3.68-.55 9.1 1.52 12.09 1.01 1.45 2.2 3.09 3.79 3.04 1.52-.07 2.09-.99 3.94-.99 1.83 0 2.35.99 3.96.95 1.64-.03 2.68-1.48 3.68-2.95 1.16-1.69 1.64-3.33 1.66-3.42-.04-.01-3.18-1.22-3.22-4.86-.03-3.04 2.48-4.49 2.6-4.56-1.43-2.09-3.62-2.32-4.39-2.38-2-.16-3.68 1.09-4.62 1.09zm3.38-3.07c.84-1.01 1.4-2.43 1.25-3.83-1.21.05-2.66.8-3.53 1.82-.78.9-1.45 2.34-1.27 3.71 1.34.1 2.71-.69 3.55-1.7"/></svg>',
  win: '<svg viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M3 5.5 10.5 4.5v7H3zM11.5 4.4 21 3v8.5h-9.5zM3 12.5h7.5v7L3 18.5zM11.5 12.5H21V21l-9.5-1.4z"/></svg>',
  linux: '<svg viewBox="0 0 24 24" aria-hidden="true"><ellipse cx="12" cy="14" rx="6.5" ry="8" fill="currentColor"/><ellipse cx="12" cy="16" rx="4" ry="5.2" fill="var(--card)"/><circle cx="10" cy="9" r="1.1" fill="var(--card)"/><circle cx="14" cy="9" r="1.1" fill="var(--card)"/><path d="M10.4 11h3.2L12 12.8z" fill="#f1b52b"/><ellipse cx="8.5" cy="22" rx="2.6" ry="1.1" fill="#f1b52b"/><ellipse cx="15.5" cy="22" rx="2.6" ry="1.1" fill="#f1b52b"/></svg>',
  android: '<svg viewBox="0 0 24 24" aria-hidden="true"><path fill="currentColor" d="M5 10.5a7 7 0 0 1 14 0zM7.3 4.2l1.3 2.2M16.7 4.2l-1.3 2.2"/><path stroke="currentColor" stroke-width="1.4" stroke-linecap="round" d="M7.3 4.2l1.4 2.3M16.7 4.2l-1.4 2.3"/><circle cx="9.3" cy="8.2" r=".9" fill="var(--card)"/><circle cx="14.7" cy="8.2" r=".9" fill="var(--card)"/><rect x="5" y="11.5" width="14" height="8" rx="1.6" fill="currentColor"/><rect x="8" y="18" width="2.4" height="4" rx="1.2" fill="currentColor"/><rect x="13.6" y="18" width="2.4" height="4" rx="1.2" fill="currentColor"/></svg>',
  iphone: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><rect x="6.5" y="2.5" width="11" height="19" rx="2.8"/><path d="M10.5 5h3"/></svg>',
  term: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><rect x="2.5" y="4" width="19" height="16" rx="2.5"/><path d="m7 10 3 2.5L7 15M12.5 15H17"/></svg>',
  down: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M12 4v11m-5-5 5 5 5-5M5 20h14"/></svg>',
  send: '<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M4 12 20 4l-6 16-3-7z"/></svg>',
};
const pic = (name, alt, sizes) => `<picture><source media="(prefers-color-scheme: dark)" type="image/webp" srcset="/assets/app/${name}-dark-${name.startsWith('desktop') ? '960' : '390'}.webp" /><img src="/assets/app/${name}-light-${name.startsWith('desktop') ? '960' : '390'}.webp" alt="${alt}" sizes="${sizes}" /></picture>`;
const win = (name, alt) => `<div class="window"><div class="bar" aria-hidden="true"><i></i><i></i><i></i></div>${pic(name, alt, '60vw')}</div>`;
const phone = (name, alt) => `<div class="phone">${pic(name, alt, '220px')}</div>`;
// A placeholder QR: the real one is an SVG made at site build time from the Play/early-access link
const qr = (() => { let s = 7, cells = ''; const rnd = () => (s = (s * 9301 + 49297) % 233280) / 233280;
  const fin = (x, y) => `<rect x="${x}" y="${y}" width="7" height="7" fill="none" stroke="currentColor"/><rect x="${x + 2}" y="${y + 2}" width="3" height="3" fill="currentColor"/>`;
  for (let y = 0; y < 25; y++) for (let x = 0; x < 25; x++) { if ((x < 8 && y < 8) || (x > 16 && y < 8) || (x < 8 && y > 16)) continue; if (rnd() > 0.52) cells += `<rect x="${x}" y="${y}" width="1" height="1"/>`; }
  return `<svg class="qr" viewBox="-1 -1 27 27" aria-label="QR code to the Android app" shape-rendering="crispEdges"><g fill="currentColor">${cells}</g><g transform="translate(.5 .5)">${fin(0, 0)}${fin(17, 0)}${fin(0, 17)}</g></svg>`; })();

// The mock reads ?device=phone|desktop and ?os=mac|win|linux|android|ios so every state can be screenshotted
const detect = `<script>(function(){var r=document.documentElement,q=new URLSearchParams(location.search),u=navigator.userAgent,p=(navigator.userAgentData&&navigator.userAgentData.platform)||'';
var os=q.get('os')||(/iPhone|iPad|iPod/.test(u)?'ios':/Android/.test(u)?'android':/Win/.test(p+u)?'win':/Linux|CrOS/.test(p+u)?'linux':'mac');
if(q.get('device'))r.dataset.device=q.get('device');else if(os==='ios'||os==='android')r.dataset.device='phone';r.dataset.os=os})()</script>`;
// fills [data-for-os] text and hrefs from the detected os
const fill = `<script>(function(){var d=document,os=d.documentElement.dataset.os;
var M={mac:['macOS','Download for Mac','${DL}/wisp-mac-arm64.dmg','Apple silicon · .dmg · Intel Mac below'],win:['Windows','Download for Windows','${DL}/wisp-windows-x64-setup.exe','x64 installer · Arm below'],linux:['Linux','Download for Linux','${DL}/wisp-linux-x64.AppImage','AppImage x64 · .deb and Arm below'],android:['Android','Get Android early access','#phone','Free on Google Play · the link by email'],ios:['iPhone','Join the iPhone waitlist','#phone','One email when it’s out']}[os];
d.querySelectorAll('[data-os-name]').forEach(function(e){e.textContent=M[0]});d.querySelectorAll('[data-os-cta]').forEach(function(e){e.textContent=M[1]});
d.querySelectorAll('[data-os-href]').forEach(function(e){e.href=M[2]});d.querySelectorAll('[data-os-meta]').forEach(function(e){e.textContent=M[3]});
d.querySelectorAll('[data-pick]').forEach(function(b){b.addEventListener('click',function(){d.documentElement.dataset.os=b.dataset.pick;d.querySelectorAll('[data-pick]').forEach(function(x){x.setAttribute('aria-pressed',x===b)})});b.setAttribute('aria-pressed',b.dataset.pick===os)});
d.querySelectorAll('form[data-mock] input[value='+(os==='ios'?'ios':'android')+']').forEach(function(i){i.checked=true});})()</script>`;

const form = (id, label) => `<form class="wl mini" data-mock onsubmit="return false">
  <div class="wl-row"><input type="email" placeholder="you@example.com" aria-label="Your email" /><button class="btn primary" type="submit">${I.iphone}<span>${label}</span></button></div>
  <fieldset><legend>For</legend><label><input type="radio" name="p${id}" value="android" /> Android</label><label><input type="radio" name="p${id}" value="ios" /> iPhone</label><label><input type="radio" name="p${id}" value="both" /> Both</label></fieldset>
  <p class="small muted" style="margin:0">Android: early access on Google Play, the link by email, usually within the hour. iPhone: one email when it’s out.</p>
</form>`;
const allDl = `<details class="alldl"><summary>Every download: Mac, Windows, Linux, Homebrew, checksums</summary><div class="scroll-x"><table class="table">
<tr><th>macOS</th><td><a href="${DL}/wisp-mac-arm64.dmg">Apple silicon (.dmg)</a> · <a href="${DL}/wisp-mac-x64.dmg">Intel (.dmg)</a> · <code>brew install --cask wispagents/tap/wisp</code></td></tr>
<tr><th>Windows</th><td><a href="${DL}/wisp-windows-x64-setup.exe">x64 installer</a> · <a href="${DL}/wisp-windows-arm64-setup.exe">Arm installer</a></td></tr>
<tr><th>Linux</th><td><a href="${DL}/wisp-linux-x64.deb">.deb x64</a> · <a href="${DL}/wisp-linux-arm64.deb">.deb Arm</a> · <a href="${DL}/wisp-linux-x64.AppImage">AppImage x64</a> · <a href="${DL}/wisp-linux-arm64.AppImage">AppImage Arm</a></td></tr>
</table></div><p class="small muted">Not signed yet: macOS → System Settings → Privacy &amp; Security → <b>Open Anyway</b>; Windows → SmartScreen → <b>More info</b> → <b>Run anyway</b>. Checksums: <code>SHA256SUMS.txt</code> on the latest release.</p></details>`;
const termCard = `<div class="tcard"><span class="ico">${I.term}</span><div><b>Terminal</b><p class="small muted">Everything the app does, plus <code>wisp tui</code>.</p></div><div class="install"><span class="dollar">$</span><code>npx wisp-agents</code><button class="copy" type="button" data-copy="npx wisp-agents" aria-label="Copy command">⧉</button></div></div>`;

const base = `.bigbtn{padding:16px 28px;font-size:1.12rem}.bigbtn svg{width:22px;height:22px}.alldl{margin:28px 0 0;border:1px solid var(--line);border-radius:var(--r);background:var(--card);padding:6px 18px}.alldl summary{cursor:pointer;font-weight:600;padding:10px 0}.wl.mini{max-width:520px}.tcard{display:flex;flex-wrap:wrap;gap:14px;align-items:center;background:var(--card);border:1px solid var(--line);border-radius:var(--r);padding:16px 18px}.tcard p{margin:0}.tcard .install{margin-left:auto}.ico{display:inline-grid;place-items:center;width:44px;height:44px;border-radius:12px;background:var(--bg2);flex:none}.ico svg{width:24px;height:24px}.mocktag{position:fixed;right:12px;bottom:12px;z-index:9;background:#111;color:#fff;font:600 12px var(--sans);padding:6px 10px;border-radius:8px;opacity:.85}`;

const mocks = {
// ---------- A: one smart button ----------
a: { name: 'A · One button', css: `.ha{text-align:center;padding-top:clamp(32px,6vw,72px)}.ha h1{margin:0 auto 14px}.ha .lede{margin:0 auto 26px}.ha .meta{margin:12px 0 0}.ha-shot{margin:clamp(28px,5vw,48px) auto 0;max-width:980px;position:relative}.ha-shot .phone{position:absolute;right:-1%;bottom:-24px;width:22%}.ha .wl.mini{margin:0 auto;text-align:left}
.also{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,300px),1fr));gap:16px;margin-top:clamp(48px,7vw,80px)}.alsoc{display:flex;gap:14px;align-items:flex-start;background:var(--card);border:1px solid var(--line);border-radius:var(--r);padding:18px}.alsoc h3{margin:0 0 4px}.alsoc p{margin:0 0 10px}
.ha .for-phone{display:none}[data-device=phone] .ha .for-desk{display:none}[data-device=phone] .ha .for-phone{display:block}[data-device=phone] .ha-shot{max-width:260px}[data-device=phone] .ha-shot .window{display:none}[data-device=phone] .ha-shot .phone{position:static;width:100%}
[data-device=phone] .also .c-phone{display:none}html:not([data-device=phone]) .also .c-desk{display:none}`,
body: `<div class="wrap ha" data-where="hero">
  <p class="eyebrow">Get the app</p>
  <h1>Wisp Agents for <span data-os-name>Mac</span></h1>
  <p class="lede">Every agent task, its diff and its report, in a native window. Notifications when an agent needs you.</p>
  <div class="for-desk"><a class="btn primary bigbtn" data-os-href href="#">${I.down}<span data-os-cta>Download for Mac</span></a><p class="small muted meta"><span data-os-meta></span> · v1.0.0-alpha.28 · <a href="#all">Other platforms</a></p></div>
  <div class="for-phone">${form('a', 'Get it')}</div>
  <div class="ha-shot">${win('desktop-task', 'The desktop app')}${phone('android-task', 'The Android app')}</div>
</div>
<div class="wrap">
  <div class="also">
    <div class="alsoc c-phone"><span class="ico">${I.android}</span><div><h3>On your phone too</h3><p class="small muted">Android early access on Google Play, or the iPhone waitlist. Follow and answer your agents anywhere.</p><a class="btn ghost" href="#phone">Get the phone app</a></div></div>
    <div class="alsoc c-desk"><span class="ico">${I.apple}</span><div><h3>On your computer</h3><p class="small muted">The desktop app runs the agents. Send yourself the link and open it there.</p><button class="btn ghost" type="button" data-send>${I.send}Send to my computer</button></div></div>
    ${termCard}
  </div>
  <div id="all">${allDl}</div>
</div>` },

// ---------- B: the dock ----------
b: { name: 'B · The dock', css: `.hb{text-align:center;padding-top:clamp(32px,6vw,64px)}.hb h1{margin:0 auto 12px}.hb .lede{margin:0 auto 30px}
.dock{display:inline-flex;gap:6px;padding:8px;border-radius:22px;background:color-mix(in srgb,var(--card) 70%,transparent);border:1px solid var(--line);box-shadow:var(--shadow);backdrop-filter:blur(14px);max-width:100%;overflow-x:auto}
.dock button{all:unset;cursor:pointer;display:grid;justify-items:center;gap:4px;padding:10px 12px 6px;border-radius:14px;min-width:64px;color:var(--muted);font-size:.78rem;font-weight:600;position:relative;transition:transform .18s cubic-bezier(.3,1.6,.5,1),background .15s}
.dock button svg{width:30px;height:30px;color:var(--fg)}.dock button:hover{transform:translateY(-6px) scale(1.12)}.dock button[aria-pressed=true]{background:var(--bg2);color:var(--fg);transform:translateY(-4px)}.dock button[aria-pressed=true]::after{content:'';position:absolute;bottom:-1px;width:5px;height:5px;border-radius:50%;background:var(--accent)}
.dock .sep{width:1px;background:var(--line);margin:8px 2px}.dock .ph{order:-1}html:not([data-device=phone]) .dock .ph{order:1}html:not([data-device=phone]) .dock .sep{order:1}html:not([data-device=phone]) .dock .ph~.ph{order:1}.dock .tm{order:2}
.you{display:block;font-size:.66rem;color:var(--accent);height:1em}
.stageb{display:grid;grid-template-columns:minmax(0,5fr) minmax(0,7fr);gap:clamp(24px,4vw,56px);align-items:center;text-align:left;margin-top:clamp(32px,5vw,56px)}@media (max-width:880px){.stageb{grid-template-columns:1fr}}
.pane{display:none}.pane h2{margin:0 0 8px}.pane .cta{justify-content:flex-start;margin:18px 0 10px}
html[data-os=mac] .p-mac,html[data-os=win] .p-win,html[data-os=linux] .p-linux,html[data-os=android] .p-phone,html[data-os=ios] .p-phone,html[data-os=term] .p-term{display:contents}
.pshot .phone{width:min(60%,260px);margin:0 auto}`,
body: (() => { const deskPane = (k, os, big, more) => `<div class="pane p-${k}"><div><p class="eyebrow">Desktop app · ${os}</p><h2>Runs your agents, right on your machine</h2><p class="muted">A native window, not Electron. Every task, its diff, notifications when an agent needs you, self-updating.</p><div class="cta">${big}</div><p class="small muted">${more}</p></div><div class="pshot">${win('desktop-task', 'The desktop app')}</div></div>`;
return `<div class="wrap hb" data-where="hero">
  <p class="eyebrow">Get the app</p>
  <h1>Pick your screen</h1>
  <p class="lede">One Wisp Agents, everywhere you work. We picked the one you’re on.</p>
  <div class="dock" role="group" aria-label="Platform">
    <button data-pick="mac">${I.apple}macOS</button><button data-pick="win">${I.win}Windows</button><button data-pick="linux">${I.linux}Linux</button>
    <span class="sep"></span>
    <button class="ph" data-pick="android">${I.android}Android</button><button class="ph" data-pick="ios">${I.iphone}iPhone</button>
    <button class="tm" data-pick="term">${I.term}Terminal</button>
  </div>
  <div class="stageb">
    ${deskPane('mac', 'macOS', `<a class="btn primary bigbtn" href="${DL}/wisp-mac-arm64.dmg">${I.down}Download for Apple silicon</a><a class="btn ghost" href="${DL}/wisp-mac-x64.dmg">Intel</a>`, 'Or <code>brew install --cask wispagents/tap/wisp</code>. First open: System Settings → Privacy &amp; Security → <b>Open Anyway</b>.')}
    ${deskPane('win', 'Windows', `<a class="btn primary bigbtn" href="${DL}/wisp-windows-x64-setup.exe">${I.down}Download for Windows</a><a class="btn ghost" href="${DL}/wisp-windows-arm64-setup.exe">Arm</a>`, 'SmartScreen → <b>More info</b> → <b>Run anyway</b> (not signed yet).')}
    ${deskPane('linux', 'Linux', `<a class="btn primary bigbtn" href="${DL}/wisp-linux-x64.AppImage">${I.down}AppImage x64</a><a class="btn ghost" href="${DL}/wisp-linux-x64.deb">.deb</a><a class="btn ghost" href="${DL}/wisp-linux-arm64.AppImage">Arm</a>`, 'Checksums in <code>SHA256SUMS.txt</code> on the latest release.')}
    <div class="pane p-phone"><div><p class="eyebrow">Phone app · Android early access</p><h2>Your agents, in your pocket</h2><p class="muted">Tasks and crew, answers and diffs, a reply box and notifications. Material on Android, Apple’s look on iPhone.</p>${form('b', 'Get it')}</div><div class="pshot">${phone('android-task', 'The Android app')}</div></div>
    <div class="pane p-term"><div><p class="eyebrow">Terminal</p><h2>No window needed</h2><p class="muted">The <code>wisp</code> command runs everything the app does; <code>wisp tui</code> is a full terminal UI. Node 18+.</p><div class="cta"><div class="install"><span class="dollar">$</span><code>npm install -g wisp-agents</code><button class="copy" type="button" data-copy="npm install -g wisp-agents" aria-label="Copy command">⧉</button></div></div><p class="small muted">Or <code>brew install wispagents/tap/wisp-agents</code> · <code>curl -fsSL https://trywisp.dev/install.sh | bash</code></p></div><div class="pshot"><pre class="term"><span class="c">$</span> wisp "fix the flaky login test"\n<span class="s">●</span> claude · running in ~/app\n<span class="k">→</span> found the race in auth.test.ts\n<span class="s">✓</span> done · 1 file · tests pass</pre></div></div>
  </div>
  ${allDl}
</div>`; })() },

// ---------- C: handoff ----------
c: { name: 'C · Handoff', css: `.hc{padding-top:clamp(32px,6vw,64px);text-align:center}.hc h1{max-width:16ch;margin:0 auto 12px}.hc .lede{margin:0 auto 8px}
.duo{display:grid;grid-template-columns:minmax(0,7fr) minmax(0,4fr);gap:20px;margin-top:clamp(28px,5vw,48px);text-align:left;align-items:stretch}@media (max-width:880px){.duo{grid-template-columns:1fr}}
[data-device=phone] .duo .dev-desk{order:2}
.dev{position:relative;border-radius:24px;padding:clamp(20px,3vw,30px);border:1px solid var(--line);background:var(--card);overflow:hidden;display:flex;flex-direction:column;gap:12px}
.dev.here{border-color:color-mix(in srgb,var(--accent) 55%,var(--line));background:radial-gradient(120% 80% at 100% 0%,color-mix(in srgb,var(--accent) 14%,var(--card)),var(--card) 60%);box-shadow:var(--shadow)}
.here-badge{display:none;align-self:flex-start;font-size:.72rem;font-weight:700;letter-spacing:.06em;text-transform:uppercase;color:var(--accent);border:1px solid var(--accent);border-radius:999px;padding:1px 9px}.dev.here .here-badge{display:inline-block}
.dev h2{margin:0;font-size:1.6rem}.dev p{margin:0}.dev .cta{justify-content:flex-start}
.dev .shot{margin-top:auto}.dev-phone .shot{display:flex;justify-content:center}.dev-phone .phone{width:min(70%,210px)}
.hand{display:flex;gap:14px;align-items:center;border:1px dashed var(--line);border-radius:16px;padding:12px 14px}.qr{width:92px;height:92px;flex:none;background:#fff;color:#111;border-radius:8px;padding:4px}
.only-desk{}[data-device=phone] .only-desk{display:none}.only-ph{display:none}[data-device=phone] .only-ph{display:flex}
.ribbon{display:flex;justify-content:center;align-items:center;gap:10px;color:var(--muted);font-size:.9rem;margin-top:14px}.ribbon i{width:44px;height:1px;background:linear-gradient(90deg,transparent,var(--accent),transparent)}`,
body: `<div class="wrap hc" data-where="hero">
  <p class="eyebrow">Get the app</p>
  <h1>Start it at your desk. Answer it from your pocket.</h1>
  <p class="lede">The desktop app runs your agents. The phone app follows them and answers their questions. Same tasks, both screens.</p>
  <p class="ribbon"><span>${I.apple.replace('<svg', '<svg width="16" height="16"')}</span><i></i>synced live<i></i><span>${I.android.replace('<svg', '<svg width="16" height="16"')}</span></p>
  <div class="duo">
    <div class="dev dev-desk" id="desktop"><span class="here-badge">You’re on a computer</span>
      <h2>Desktop app</h2><p class="muted">macOS, Windows and Linux. Native, not Electron. Updates itself.</p>
      <div class="cta only-desk"><a class="btn primary bigbtn" data-os-href href="#">${I.down}<span data-os-cta>Download for Mac</span></a><a class="small" href="#all">Other platforms</a></div>
      <div class="hand only-ph"><span class="ico">${I.send}</span><div><b>On your phone now?</b><p class="small muted">Send yourself the link and open it on your computer.</p></div><button class="btn ghost" type="button" data-send>Send</button></div>
      <div class="shot">${win('desktop-task', 'The desktop app')}</div>
    </div>
    <div class="dev dev-phone" id="phone"><span class="here-badge">You’re on a phone</span>
      <h2>Phone app <span class="tag">Android early access</span></h2><p class="muted">Follow and answer your agents anywhere. iPhone is next.</p>
      <div class="hand only-desk">${qr}<div><b>Scan with your phone</b><p class="small muted">Opens this page on your phone, ready to sign up.</p></div></div>
      <div class="only-ph" style="display:block">${form('c', 'Get it')}</div>
      <details class="only-desk"><summary class="small">Or use your email</summary>${form('c2', 'Get it')}</details>
      <div class="shot">${phone('android-task', 'The Android app')}</div>
    </div>
  </div>
  <div style="text-align:left;margin-top:16px">${termCard}</div>
  <div id="all" style="text-align:left">${allDl}</div>
</div>` },
};

for (const [k, m] of Object.entries(mocks)) {
  // C on a phone: the phone card is "here"; on a computer the desk card is
  const hereJs = `<script>(function(){var ph=document.documentElement.dataset.device==='phone';var d=document.querySelector(ph?'.dev-phone':'.dev-desk');d&&d.classList.add('here')})()</script>`;
  const fixC = k === 'c' ? `<style>[data-device=phone] .only-ph[style]{display:block!important}html:not([data-device=phone]) .only-ph[style]{display:none!important}</style>` : '';
  const html = `${head}<style>${base}${m.css}</style>${fixC}${detect}</head>\n${nav}<main id="main">${m.body}</main>${tail.replace('</body>', `<span class="mocktag">Mock ${m.name}</span>${fill}${hereJs}</body>`)}`;
  fs.writeFileSync(new URL(`mock-${k}.html`, here), html);
}
console.log('ok');
