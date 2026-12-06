//! The guest's page (ADR-0181, mock B's guest page): the task's column, read-only, live, with a message box whose
//! messages wait for the owner. Not the app: one document with one script under a nonce, no API but its own three
//! doors. Colours, type and radii are the kit's (`@wisp/tokens`), light and dark by the browser's preference.

/// HTML-escaped.
pub(crate) fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            c => o.push(c),
        }
    }
    o
}

const STYLE: &str = r#"
*{box-sizing:border-box;margin:0;padding:0}
:root{--app:#fff;--bg:#fff;--line:#e8e8e8;--line2:#dcdcdc;--tx:#171717;--mu:#666;--fa:#8f8f8f;--chip:#f4f4f4;--acc:#5b6cff;--acct:#3d4fe0;--accbg:#5b6cff14;--ok:#1a7f37;--okbg:#1a7f3714;--warn:#b25e09;--warnbg:#f5a6231f;--bad:#d1242f;--btn:#171717;--btnt:#fff;--bub:#f4f4f4;color-scheme:light}
@media (prefers-color-scheme:dark){:root{--app:#111;--bg:#171717;--line:#262626;--line2:#333;--tx:#ededed;--mu:#a3a3a3;--fa:#737373;--chip:#1f1f1f;--acc:#8b98ff;--acct:#aab4ff;--accbg:#8b98ff18;--ok:#4ac26b;--okbg:#4ac26b1a;--warn:#f0a240;--warnbg:#f0a2401f;--bad:#ff6b6b;--btn:#ededed;--btnt:#111;--bub:#222;color-scheme:dark}}
html,body{height:100%}
body{font:14px/1.55 -apple-system,BlinkMacSystemFont,"SF Pro Text",Inter,"Segoe UI",sans-serif;background:var(--app);color:var(--tx);-webkit-font-smoothing:antialiased;display:flex;flex-direction:column}
header{flex:none;height:48px;border-bottom:1px solid var(--line);display:flex;align-items:center;gap:10px;padding:0 20px;padding-top:env(safe-area-inset-top)}
.brand{font-weight:700;letter-spacing:-.2px}
.sep{color:var(--fa)}
.title{flex:1;min-width:0;font-weight:600;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.by{color:var(--fa);font-size:12px;white-space:nowrap}
.pill{display:inline-flex;align-items:center;gap:5px;height:20px;padding:0 8px;border-radius:999px;font-size:11.5px;white-space:nowrap;background:var(--chip);color:var(--mu)}
.pill::before{content:"";width:6px;height:6px;border-radius:50%;background:currentColor}
.pill.run{background:var(--accbg);color:var(--acct)}.pill.warn{background:var(--warnbg);color:var(--warn)}.pill.ok{background:var(--okbg);color:var(--ok)}
main{flex:1;overflow-y:auto;overscroll-behavior:contain}
.col{max-width:680px;margin:0 auto;padding:22px 16px 28px}
.turn{margin-bottom:18px}
.ub{margin:0 0 10px auto;width:max-content;max-width:80%;background:var(--bub);border-radius:10px;padding:8px 12px;white-space:pre-wrap;overflow-wrap:anywhere}
.ub small,.mine small{display:block;color:var(--fa);font-size:11px;margin-top:2px}
.step{color:var(--mu);font-size:12.5px;margin:3px 0;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.step::before{content:"✓ ";color:var(--fa)}
.step.live::before{content:"● ";color:var(--acc)}
.more{color:var(--fa);font-size:12px;margin:3px 0}
.ans{margin:10px 0 0;white-space:pre-wrap;overflow-wrap:anywhere}
.ans code{font:12.5px "SF Mono",Menlo,monospace;background:var(--chip);border-radius:4px;padding:0 4px}
.ans pre{font:12.5px/1.5 "SF Mono",Menlo,monospace;background:var(--chip);border-radius:8px;padding:10px 12px;overflow-x:auto;margin:8px 0;white-space:pre}
.mine{margin:6px 0 14px auto;width:max-content;max-width:80%;border:1px dashed var(--line2);border-radius:10px;padding:8px 12px;white-space:pre-wrap;overflow-wrap:anywhere}
.mine.sent{border-style:solid}.mine.dismissed{opacity:.6}
.banner{border-radius:8px;padding:10px 12px;margin-bottom:16px;background:var(--warnbg);color:var(--tx)}
.empty{color:var(--fa);text-align:center;padding:60px 0}
.center{flex:1;display:flex;flex-direction:column;align-items:center;justify-content:center;text-align:center;padding:24px;gap:6px}
.center h1{font-size:22px;font-weight:600}
.center p{color:var(--mu)}
footer{flex:none;padding:0 16px 16px;padding-bottom:max(16px,env(safe-area-inset-bottom))}
form{max-width:680px;margin:0 auto;border:1px solid var(--line2);border-radius:10px;background:var(--bg);padding:10px 12px}
.row{display:flex;gap:8px;align-items:flex-end}
textarea{flex:1;min-width:0;border:0;outline:0;resize:none;background:transparent;color:var(--tx);font:inherit;max-height:160px;min-height:22px}
textarea::placeholder{color:var(--fa)}
button{height:28px;padding:0 12px;border-radius:7px;border:1px solid var(--btn);background:var(--btn);color:var(--btnt);font:inherit;font-size:12.5px;white-space:nowrap;cursor:pointer}
button:disabled{opacity:.45;cursor:default}
.note{font-size:11.5px;color:var(--fa);margin-top:6px}
.note.bad{color:var(--bad)}
@media (max-width:560px){header{padding:0 14px}.by{display:none}.col{padding:16px 14px 24px}}
"#;

/// The script: reads the stream with fetch (so it knows 404 from 503), draws the view with textContent only, and sends.
const SCRIPT: &str = r"
const base = location.pathname.replace(/\/+$/, '');
const $ = (s) => document.querySelector(s);
const el = (t, c, text) => { const e = document.createElement(t); if (c) e.className = c; if (text != null) e.textContent = text; return e; };
const owner = document.body.dataset.owner;
let gotView = false, ended = false, wait = 0;
const waits = [1000, 2000, 5000, 15000, 30000];
function status(cls, text) { const p = $('#state'); p.className = 'pill ' + cls; p.textContent = text; }
function stop(title, text) {
  ended = true;
  document.body.replaceChildren();
  const h = el('header'); h.append(el('span', 'brand', 'wisp')); document.body.append(h);
  const c = el('div', 'center'); c.append(el('h1', null, title), el('p', null, text)); document.body.append(c);
}
function answer(text) {
  const box = el('div', 'ans');
  const parts = String(text || '').split('```');
  parts.forEach((p, i) => {
    if (i % 2) { const pre = el('pre'); pre.textContent = p.replace(/^[a-z0-9-]*\n/i, ''); box.append(pre); return; }
    p.split('`').forEach((q, j) => { if (j % 2) box.append(el('code', null, q)); else box.append(document.createTextNode(q)); });
  });
  return box;
}
const said = { waiting: () => 'You · waiting for ' + owner, sent: () => 'You · sent to the agent by ' + owner, dismissed: () => 'You · dismissed by ' + owner };
function mine(r) { const m = el('div', 'mine ' + r.state, r.text); m.append(el('small', null, (said[r.state] || said.waiting)())); return m; }
function render(v) {
  gotView = true;
  document.title = v.title + ' · live on wisp';
  $('#title').textContent = v.title;
  status(v.running ? 'run' : '', v.running ? 'Working' : 'Idle');
  const main = $('main'); const stick = main.scrollHeight - main.scrollTop - main.clientHeight < 80;
  const col = el('div', 'col');
  if (!v.turns.length) col.append(el('div', 'empty', 'Nothing here yet.'));
  const last = v.turns.length - 1;
  v.turns.forEach((t, i) => {
    const d = el('div', 'turn');
    const ub = el('div', 'ub', t.prompt); ub.append(el('small', null, t.from === 'guest' ? 'Guest, sent by ' + owner : owner)); d.append(ub);
    if (t.more) d.append(el('div', 'more', '… ' + t.more + ' earlier steps'));
    t.steps.forEach((s, k) => d.append(el('div', 'step' + (i === last && t.status === 'running' && k === t.steps.length - 1 ? ' live' : ''), s)));
    if (t.text) d.append(answer(t.text));
    else if (t.status === 'running') d.append(el('div', 'more', 'Working…'));
    col.append(d);
  });
  v.requests.filter((r) => r.state !== 'sent').forEach((r) => col.append(mine(r)));
  main.replaceChildren(col);
  if (stick) main.scrollTop = main.scrollHeight;
}
async function connect() {
  if (ended) return;
  try {
    const r = await fetch(base + '/events', { headers: { accept: 'text/event-stream' }, cache: 'no-store' });
    if (r.status === 404) return stop('This link has ended', 'Ask whoever shared it for a new one.');
    if (r.status === 403) { const j = await r.json().catch(() => ({})); return stop('This link is open in another browser', j.error || 'A guest link works in one browser.'); }
    if (r.status === 503) { const j = await r.json().catch(() => ({})); if (j.offline) $('#banner').hidden = false; throw 0; }
    if (!r.ok || !r.body) throw 0;
    $('#banner').hidden = true; wait = 0;
    const rd = r.body.getReader(); const dec = new TextDecoder(); let buf = '';
    for (;;) {
      const { value, done } = await rd.read(); if (done) break;
      buf += dec.decode(value, { stream: true });
      let i;
      while ((i = buf.indexOf('\n\n')) >= 0) {
        const frame = buf.slice(0, i); buf = buf.slice(i + 2);
        let ev = 'message', data = '';
        for (const line of frame.split('\n')) { if (line.startsWith('event: ')) ev = line.slice(7); else if (line.startsWith('data: ')) data += (data ? '\n' : '') + line.slice(6); }
        if (ev === 'view') render(JSON.parse(data));
        if (ev === 'ended') return stop('This link has ended', 'Ask whoever shared it for a new one.');
      }
    }
  } catch (e) {}
  if (ended) return;
  status('warn', 'Reconnecting…');
  setTimeout(connect, waits[Math.min(wait++, waits.length - 1)]);
}
const ta = $('textarea'), btn = $('#send'), note = $('#note');
const fit = () => { ta.style.height = 'auto'; ta.style.height = Math.min(ta.scrollHeight, 160) + 'px'; btn.disabled = !ta.value.trim(); };
ta.addEventListener('input', fit);
ta.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) { e.preventDefault(); $('form').requestSubmit(); } });
$('form').addEventListener('submit', async (e) => {
  e.preventDefault();
  const text = ta.value.trim(); if (!text || btn.disabled) return;
  btn.disabled = true; note.className = 'note'; note.textContent = 'Sending…';
  try {
    const r = await fetch(base + '/send', { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ text }) });
    const j = await r.json().catch(() => ({}));
    if (r.status === 404) return stop('This link has ended', 'Ask whoever shared it for a new one.');
    if (!r.ok) { note.className = 'note bad'; note.textContent = j.error || 'That didn’t send. Try again.'; btn.disabled = false; return; }
    ta.value = ''; fit();
    note.textContent = owner + ' sees it as a request and chooses whether to send it to the agent.';
    if (!gotView) return;
    $('main .col').append(mine(j.request));
    $('main').scrollTop = $('main').scrollHeight;
  } catch (err) { note.className = 'note bad'; note.textContent = 'That didn’t send: the connection dropped. Try again.'; btn.disabled = false; }
});
fit();
connect();
";

/// The guest's page: `title` scrubbed already; the view fills in from the stream.
pub(crate) fn page(title: &str, owner: &str, nonce: &str) -> String {
    let (t, o) = (esc(title), esc(owner));
    format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1,viewport-fit=cover"><meta name="robots" content="noindex"><meta name="referrer" content="no-referrer"><title>{t} · live on wisp</title><style nonce="{nonce}">{STYLE}</style></head>
<body data-owner="{o}"><header><span class="brand">wisp</span><span class="sep">/</span><span class="title" id="title">{t}</span><span class="pill" id="state">Connecting…</span><span class="by">shared by {o} · live</span></header>
<main><div class="col"><div class="banner" id="banner" hidden>{o}’s computer is offline. This page comes back by itself when it’s on again.</div><div class="empty">Loading…</div></div></main>
<footer><form><div class="row"><textarea rows="1" maxlength="4000" placeholder="Message {o}…" aria-label="Message {o}"></textarea><button id="send" type="submit" disabled>Send</button></div><div class="note" id="note">{o} sees it as a request and chooses whether to send it to the agent.</div></form></footer>
<script nonce="{nonce}">{SCRIPT}</script></body></html>"#
    )
}

/// A page with only something to say (the link ended).
pub(crate) fn message(title: &str, text: &str, nonce: &str) -> String {
    format!(
        r#"<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><meta name="robots" content="noindex"><title>{t} · wisp</title><style nonce="{nonce}">{STYLE}</style></head><body><header><span class="brand">wisp</span></header><div class="center"><h1>{t}</h1><p>{x}</p></div></body></html>"#,
        t = esc(title),
        x = esc(text)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_page_escapes_what_it_shows_and_runs_only_its_own_script() {
        let p = page("Fix </script><img src=x onerror=alert(1)>", "ada\"><b>", "N0nce");
        assert!(!p.contains("</script><img"), "{p}");
        assert!(p.contains("&lt;/script&gt;&lt;img src=x onerror=alert(1)&gt;"));
        assert!(p.contains(r#"data-owner="ada&quot;&gt;&lt;b&gt;""#));
        assert_eq!(p.matches("<script").count(), 1);
        assert!(p.contains(r#"<script nonce="N0nce">"#) && p.contains(r#"<style nonce="N0nce">"#));
        // the view is drawn with textContent, never innerHTML
        assert!(!SCRIPT.contains("innerHTML"));
    }
}
