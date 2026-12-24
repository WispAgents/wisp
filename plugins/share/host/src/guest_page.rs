//! The guest's page (ADR-0181): the task's column, read-only, live, with a message box whose
//! messages wait for the owner. Not the app: one document with one script under a nonce, no API but its own three
//! doors. Colours, type and radii are the app's calm ones
//! (apps/native/src/theme.rs), as a shared task's page has them (apps/grid/src/pages/share), light and dark by the system.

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
:root{--bg:#fff;--up:#f3f3f2;--hov:#ececea;--line:#e6e6e4;--tx:#1b1b1b;--mu:#666;--run:#2f5bea;--bad:#bd3a2c;color-scheme:light}
@media (prefers-color-scheme:dark){:root{--bg:#111;--up:#1b1b1b;--hov:#1e1e1e;--line:#262626;--tx:#ededed;--mu:#a0a0a0;--run:#7d9bff;--bad:#f08a80;color-scheme:dark}}
html,body{height:100%}
body{font:.9375rem/1.5333 -apple-system,BlinkMacSystemFont,"SF Pro Text",Inter,"Segoe UI",sans-serif;background:var(--bg);color:var(--tx);-webkit-font-smoothing:antialiased;display:flex;flex-direction:column}
:focus-visible{outline:2px solid var(--run);outline-offset:2px;border-radius:6px}
header{flex:none;min-height:3.25rem;display:flex;align-items:center;gap:.75rem;padding:.5rem 1rem;padding-top:max(.5rem,env(safe-area-inset-top))}
.brand{font-weight:600}
.names{flex:1;min-width:0}
.title{display:block;font-weight:600;line-height:1.375rem;white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.by{display:block;color:var(--mu);font-size:.8125rem;line-height:1.125rem}
main{flex:1;overflow-y:auto;overscroll-behavior:contain}
.col{max-width:46.5rem;margin:0 auto;padding:1.5rem}
.turn{margin-bottom:2rem}
.ask{display:flex;flex-direction:column;align-items:flex-end;gap:.25rem;margin-bottom:1rem}
.ub{max-width:min(84%,36.5rem);background:var(--up);border-radius:1rem;padding:.5rem 1rem;white-space:pre-wrap;overflow-wrap:anywhere}
.ask small{color:var(--mu);font-size:.8125rem;line-height:1.125rem;padding:0 .375rem}
details,.more{color:var(--mu);font-size:.875rem;line-height:1.25rem}
summary{display:flex;align-items:center;gap:.5rem;min-height:1.75rem;width:fit-content;cursor:pointer;list-style:none}summary::-webkit-details-marker{display:none}summary:hover{color:var(--tx)}
summary::after{content:"";width:.375rem;height:.375rem;border:solid;border-width:0 1.5px 1.5px 0;transform:rotate(-45deg)}details[open]>summary::after{transform:rotate(45deg)}
.step,.more{padding:.25rem 0;overflow-wrap:anywhere}
.ans{margin-top:.75rem;white-space:pre-wrap;overflow-wrap:anywhere}
.ans code{font:.8125rem/1.25rem ui-monospace,"SF Mono",Menlo,monospace;background:var(--up);border-radius:.25rem;padding:.0625rem .25rem}
.ans pre{font:.8125rem/1.25rem ui-monospace,"SF Mono",Menlo,monospace;background:var(--up);border-radius:.75rem;padding:.75rem 1rem;overflow-x:auto;margin:.75rem 0;white-space:pre}
.mine.dismissed .ub{opacity:.6}
.banner{margin-bottom:1.5rem;color:var(--mu)}
.empty{color:var(--mu)}
.center{flex:1;display:flex;flex-direction:column;align-items:center;justify-content:center;text-align:center;padding:24px;gap:4px}
.center h1{font-size:1.25rem;line-height:1.6875rem;font-weight:600}
.center p{color:var(--mu)}
footer{flex:none;padding:0 1.5rem 1rem;padding-bottom:max(1rem,env(safe-area-inset-bottom))}
form{max-width:43.5rem;margin:0 auto}
.row{display:flex;gap:.5rem;align-items:flex-end;border:1px solid var(--line);border-radius:1rem;padding:.5rem .5rem .5rem 1rem}.row:focus-within{border-color:var(--mu)}
textarea{flex:1;min-width:0;border:0;outline:0;resize:none;background:transparent;color:var(--tx);font:inherit;font-size:max(1rem,16px);max-height:160px;min-height:2rem;padding:.25rem 0}
textarea::placeholder{color:var(--mu)}
button{min-height:2rem;padding:0 .75rem;border-radius:.5rem;border:0;background:var(--tx);color:var(--bg);font:inherit;font-size:.875rem;font-weight:500;white-space:nowrap;cursor:pointer}
button:disabled{opacity:.45;cursor:default}
.note{font-size:.8125rem;line-height:1.125rem;color:var(--mu);margin-top:.5rem;padding:0 1rem}
.note.bad{color:var(--bad)}
@media (max-width:40em){.col{padding:.75rem 1rem 1.5rem}.ub{max-width:90%}footer{padding-inline:.75rem}}
@media (pointer:coarse){summary,button{min-height:2.75rem}}
"#;

/// The script: reads the stream with fetch (so it knows 404 from 503), draws the view with textContent only, and sends.
const SCRIPT: &str = r"
const base = location.pathname.replace(/\/+$/, '');
const $ = (s) => document.querySelector(s);
const el = (t, c, text) => { const e = document.createElement(t); if (c) e.className = c; if (text != null) e.textContent = text; return e; };
const owner = document.body.dataset.owner;
let gotView = false, ended = false, wait = 0;
const waits = [1000, 2000, 5000, 15000, 30000];
function status(text) { $('#state').textContent = text; }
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
    // a code block has its own space around it
    if (i) p = p.replace(/^\n+/, '');
    if (i < parts.length - 1) p = p.replace(/\n+$/, '');
    p.split('`').forEach((q, j) => { if (j % 2) box.append(el('code', null, q)); else box.append(document.createTextNode(q)); });
  });
  return box;
}
const said = { waiting: () => 'You, waiting for ' + owner, sent: () => 'You, sent to the agent by ' + owner, dismissed: () => 'You, dismissed by ' + owner };
function ask(cls, text, by) { const m = el('div', cls); m.append(el('div', 'ub', text), el('small', null, by)); return m; }
function mine(r) { return ask('ask mine ' + r.state, r.text, (said[r.state] || said.waiting)()); }
// the steps' line stays as it was left when the view is drawn again
const folded = new Map();
function render(v) {
  gotView = true;
  document.title = v.title + ' · live on wisp';
  $('#title').textContent = v.title;
  status(v.running ? 'Working' : 'Idle');
  const main = $('main'); const stick = main.scrollHeight - main.scrollTop - main.clientHeight < 80;
  const col = el('div', 'col');
  if (!v.turns.length) col.append(el('div', 'empty', 'Nothing here yet.'));
  const last = v.turns.length - 1;
  v.turns.forEach((t, i) => {
    const d = el('div', 'turn');
    d.append(ask('ask', t.prompt, t.from === 'guest' ? 'Guest, sent by ' + owner : owner));
    const n = t.steps.length + (t.more || 0);
    if (n) {
      const live = i === last && t.status === 'running';
      const f = el('details'); f.open = folded.has(t.id) ? folded.get(t.id) : live;
      const s = el('summary', null, n + (n === 1 ? ' step' : ' steps')); s.dataset.turn = t.id; f.append(s);
      s.addEventListener('click', () => folded.set(t.id, !f.open));
      if (t.more) f.append(el('div', 'more', t.more + ' earlier steps'));
      t.steps.forEach((s) => f.append(el('div', 'step', s)));
      d.append(f);
    }
    if (t.text) d.append(answer(t.text));
    else if (t.status === 'running') d.append(el('div', 'more', 'Working…'));
    col.append(d);
  });
  v.requests.filter((r) => r.state !== 'sent').forEach((r) => col.append(mine(r)));
  const held = document.activeElement?.dataset.turn;
  main.replaceChildren(col);
  if (held) [...main.querySelectorAll('summary')].find((s) => s.dataset.turn === held)?.focus({ preventScroll: true });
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
  status('Reconnecting…');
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
<body data-owner="{o}"><header><span class="brand">wisp</span><span class="names"><span class="title" id="title">{t}</span><span class="by">Shared live by {o}. <span id="state" role="status">Connecting…</span></span></span></header>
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
