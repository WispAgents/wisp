// Design mode's script (ADR-0182), in the app's pages through Preview's proxy only, beside the picker (pick.js). It
// talks to the frame's parent only ({ wisp: 'design' }) and reports the page's console to the proxy (/__wisp/log) so
// the task's agent can read it. What it does, each only when the parent asks:
//   tool   pin (an element), area (a box dragged), draw (strokes), or none: a capture becomes a `note` for the parent
//   shot   the page as it shows now, as a note
//   pins   the notes' numbered marks, drawn over the page where they were made, coloured by state
//   show   one note's mark, scrolled to and flashed
//   back, forward, reload   the page's own history
// Always: the console (log, info, warn, error), uncaught errors, failed requests and each page shown (SPA too),
// batched to the parent and to the proxy. A screenshot is best effort (the page redrawn from its DOM and same-origin
// stylesheets in an SVG): one that can't be made is left out, the note goes without it. Never reads a password field.
(() => {
  if (window.parent === window || window.__wispDesign) return;
  window.__wispDesign = true;
  // only wisp's page talks to it: a parent on this computer (the browser's localhost, the desktop app's window). The
  // proxy lets any page frame the app, so another site could frame it too: it gets nothing (no console, no notes),
  // and its messages are ignored. Until wisp's page says hello, the console's lines wait for it (the proxy has them).
  // Through a grid (ADR-0243) this page is at p<port>--<computer>, and wisp's own page at <computer>, same scheme and port.
  const onGrid = /^p\d+--(.+)$/.exec(location.host);
  const wispParent = (o) => /^(https?:\/\/(localhost|127\.\d+\.\d+\.\d+|\[::1\])(:\d+)?|tauri:\/\/localhost)$/.test(o) || (!!onGrid && o === location.protocol + '//' + onGrid[1]);
  let parentAt = '';
  const early = [];
  const say = (m) => {
    if (parentAt) window.parent.postMessage({ wisp: 'design', ...m }, parentAt);
    else if (m.type === 'console') early.push(...m.lines.slice(0, 300 - early.length));
  };
  const Z = 2147483646;
  let tool = null;
  let color = '#2f5bea';
  const css = (el, o) => Object.assign(el.style, o);
  const cut = (s, n) => {
    s = String(s == null ? '' : s).replace(/\s+/g, ' ').trim();
    return s.length > n ? s.slice(0, n - 1) + '…' : s;
  };
  const here = () => location.pathname + location.search + location.hash;

  // ---- the console, errors, failed requests and pages, batched ----
  const queue = [];
  let timer = 0;
  const flush = () => {
    timer = 0;
    if (!queue.length) return;
    const lines = queue.splice(0, queue.length);
    say({ type: 'console', lines });
    try {
      _fetch('/__wisp/log', { method: 'POST', body: JSON.stringify(lines), headers: { 'content-type': 'application/json' }, keepalive: true }).catch(() => {});
    } catch (e) {}
  };
  const log = (level, text) => {
    if (queue.length > 300) return; // a flood: the rest of this batch goes
    queue.push({ level, text: cut(text, 2000), page: here(), at: Date.now() });
    if (!timer) timer = setTimeout(flush, 400);
  };
  const show = (v) => {
    if (v instanceof Error) {
      // Safari's stack is the places only: what went wrong comes first there
      const what = v.name + ': ' + v.message;
      return v.stack ? (v.stack.includes(v.message) ? v.stack : what + '\n' + v.stack) : what;
    }
    if (typeof v === 'string') return v;
    try { return JSON.stringify(v); } catch (e) { return String(v); }
  };
  for (const level of ['log', 'info', 'warn', 'error']) {
    const was = console[level];
    console[level] = function (...a) {
      try { log(level, a.map(show).join(' ')); } catch (e) {}
      return was.apply(this, a);
    };
  }
  addEventListener('error', (e) => {
    if (e.target && e.target !== window && e.target.tagName) {
      const src = e.target.src || e.target.href || '';
      if (src) log('net', 'Failed to load ' + e.target.tagName.toLowerCase() + ' ' + src);
      return;
    }
    log('error', e.error ? show(e.error) : e.message + (e.filename ? ' (' + e.filename + ':' + e.lineno + ')' : ''));
  }, true);
  addEventListener('unhandledrejection', (e) => log('error', 'Unhandled rejection: ' + show(e.reason)));
  const _fetch = window.fetch.bind(window);
  window.fetch = function (input, init) {
    const url = typeof input === 'string' ? input : (input && input.url) || '';
    const method = ((init && init.method) || (input && input.method) || 'GET').toUpperCase();
    return _fetch(input, init).then((r) => {
      if (r.status >= 400) log('net', method + ' ' + url + ' → ' + r.status);
      return r;
    }, (err) => {
      log('net', method + ' ' + url + ' failed: ' + (err && err.message ? err.message : String(err)));
      throw err;
    });
  };
  const open = XMLHttpRequest.prototype.open;
  // one listener per request object, however often it's opened again; it reports the last open's method and address
  const asked = new WeakMap();
  XMLHttpRequest.prototype.open = function (m, u, ...rest) {
    if (!asked.has(this)) {
      this.addEventListener('loadend', () => {
        const a = asked.get(this);
        if (this.status === 0 || this.status >= 400) log('net', a.m + ' ' + a.u + (this.status ? ' → ' + this.status : ' failed'));
      });
    }
    asked.set(this, { m: String(m).toUpperCase(), u });
    return open.call(this, m, u, ...rest);
  };
  // a page loaded anew: the console the proxy keeps for the agent starts again here (old errors fixed since are gone)
  log('load', 'Loaded ' + here());
  // each page shown, a single-page app's moves too
  let lastPage = '';
  const page = () => {
    const p = here();
    if (p === lastPage) return;
    lastPage = p;
    say({ type: 'page', path: p, title: document.title });
    log('page', 'Showing ' + p);
    paintPins();
  };
  for (const k of ['pushState', 'replaceState']) {
    const was = history[k];
    history[k] = function (...a) { const r = was.apply(this, a); setTimeout(page); return r; };
  }
  addEventListener('popstate', page);
  addEventListener('hashchange', page);

  // ---- what's pinned ----
  const selector = (el) => {
    if (el.id && /^[A-Za-z][\w-]*$/.test(el.id)) return '#' + el.id;
    const parts = [];
    for (let e = el; e && e.nodeType === 1 && e !== document.documentElement && parts.length < 5; e = e.parentElement) {
      let s = e.tagName.toLowerCase();
      if (e.id && /^[A-Za-z][\w-]*$/.test(e.id)) { parts.unshift('#' + e.id); break; }
      const cls = [...e.classList].filter((c) => /^[A-Za-z][\w-]*$/.test(c) && c.length < 30).slice(0, 2);
      if (cls.length) s += '.' + cls.join('.');
      const p = e.parentElement;
      if (p) {
        const same = [...p.children].filter((c) => c.tagName === e.tagName);
        if (same.length > 1) s += ':nth-of-type(' + (same.indexOf(e) + 1) + ')';
      }
      parts.unshift(s);
    }
    return parts.join(' > ');
  };
  const tagOf = (el) => {
    const a = [];
    if (el.id) a.push('id="' + cut(el.id, 40) + '"');
    const c = el.getAttribute('class');
    if (c && c.trim()) a.push('class="' + cut(c, 60) + '"');
    return '<' + el.tagName.toLowerCase() + (a.length ? ' ' + a.join(' ') : '') + '>';
  };
  const textOf = (el) => (el.matches && el.matches('input[type=password], input[type=hidden]') ? '' : cut(el.innerText || el.value || el.getAttribute('aria-label') || el.alt || '', 120));
  const NOISE = /^(bis_|__processed_|data-gr-|data-new-gr-|data-lt-|data-gramm|cz-shortcut-listen$|data-dashlane|data-lastpass|data-1p-)/;
  const htmlOf = (el) => {
    const c = el.cloneNode(true);
    if (c.querySelectorAll) for (const p of c.querySelectorAll('input[type=password], input[type=hidden]')) p.removeAttribute('value');
    // what the user's browser extensions wrote into the page (Bitdefender's bis_*, Grammarly, LanguageTool…) isn't the app's
    for (const n of [c, ...(c.querySelectorAll ? c.querySelectorAll('*') : [])]) {
      for (const a of [...(n.attributes || [])]) if (NOISE.test(a.name)) n.removeAttribute(a.name);
    }
    return cut(c.outerHTML, 1200);
  };
  const stylesOf = (el) => {
    const s = getComputedStyle(el);
    const v = (k) => s.getPropertyValue(k);
    const r = el.getBoundingClientRect();
    const out = [
      ['size', Math.round(r.width) + '×' + Math.round(r.height)],
      ['display', v('display')],
      ['color', v('color')],
      ['background', v('background-color') !== 'rgba(0, 0, 0, 0)' ? v('background-color') : ''],
      ['font', v('font-weight') + ' ' + v('font-size') + '/' + v('line-height') + ' ' + cut(v('font-family'), 40)],
      ['padding', v('padding')],
      ['margin', v('margin')],
      ['gap', v('gap') !== 'normal' ? v('gap') : ''],
      ['border', parseFloat(v('border-top-width')) ? v('border-top-width') + ' ' + v('border-top-style') + ' ' + v('border-top-color') : ''],
      ['radius', v('border-radius') !== '0px' ? v('border-radius') : ''],
      ['shadow', v('box-shadow') !== 'none' ? cut(v('box-shadow'), 80) : ''],
    ];
    return out.filter((x) => x[1]).map((x) => x[0] + ': ' + x[1]).join('; ');
  };
  const about = (el) => ({ tag: tagOf(el), text: textOf(el), selector: selector(el), html: htmlOf(el), styles: stylesOf(el) });
  const docRect = (r) => ({ x: Math.round(r.left + scrollX), y: Math.round(r.top + scrollY), w: Math.round(r.width), h: Math.round(r.height) });

  // ---- the overlay: hover box, drag box, ink, pins ----
  const layer = document.createElement('div');
  css(layer, { position: 'absolute', left: '0', top: '0', width: '0', height: '0', zIndex: Z, pointerEvents: 'none' });
  const hover = document.createElement('div');
  css(hover, { position: 'fixed', pointerEvents: 'none', zIndex: Z, borderRadius: '3px', display: 'none', boxSizing: 'border-box' });
  const label = document.createElement('div');
  css(label, { position: 'fixed', pointerEvents: 'none', zIndex: Z, font: '11px/1.5 ui-monospace,SFMono-Regular,Menlo,monospace', padding: '1px 6px', borderRadius: '4px', color: '#fff', whiteSpace: 'nowrap', display: 'none' });
  const ink = document.createElement('canvas');
  css(ink, { position: 'fixed', left: '0', top: '0', zIndex: Z, display: 'none', cursor: 'crosshair', touchAction: 'none' });
  const mount = () => { if (!layer.isConnected) document.documentElement.append(layer, hover, label, ink); };
  const aim = new CSSStyleSheet();
  aim.replaceSync('*{cursor:crosshair!important}');
  const aiming = (yes) => { document.adoptedStyleSheets = [...document.adoptedStyleSheets].filter((s) => s !== aim).concat(yes ? [aim] : []); };

  const outline = (r, text) => {
    css(hover, { display: 'block', left: r.left + 'px', top: r.top + 'px', width: r.width + 'px', height: r.height + 'px', outline: '2px solid ' + color, background: color + '14' });
    if (text) {
      label.textContent = text;
      css(label, { display: 'block', background: color, left: Math.max(2, r.left) + 'px', top: (r.top > 22 ? r.top - 20 : r.bottom + 4) + 'px' });
    } else label.style.display = 'none';
  };
  const unhover = () => { hover.style.display = 'none'; label.style.display = 'none'; };
  const ours = (el) => el === layer || el === hover || el === label || el === ink || layer.contains(el);

  // ---- pins: the parent's notes, drawn where they were made ----
  let pins = [];
  const tone = { draft: '#e5484d', sent: null, done: '#18794e' };
  // reads every mark's place first, then writes once, and only when a place, a state or the colour changed: the page
  // changing under the marks (a clock, a stream) costs a few reads a frame, not a layout per mark
  let painted = '';
  function paintPins() {
    mount();
    const at = here().split('#')[0];
    const shown = [];
    for (const p of pins) {
      if (p.page && p.page.split('#')[0] !== at) continue;
      let r = p.rect;
      if (p.selector) {
        try {
          const el = document.querySelector(p.selector);
          if (el) r = docRect(el.getBoundingClientRect());
        } catch (e) {}
      }
      if (r) shown.push([p, r]);
    }
    const sig = color + JSON.stringify(shown.map(([p, r]) => [p.n, p.state, p.kind, r.x, r.y, r.w, r.h]));
    if (sig === painted && layer.isConnected) return;
    painted = sig;
    const out = document.createDocumentFragment();
    for (const [p, r] of shown) {
      const c = tone[p.state] || color;
      if (p.kind !== 'shot' && r.w && r.h) {
        const box = document.createElement('div');
        css(box, { position: 'absolute', left: r.x + 'px', top: r.y + 'px', width: r.w + 'px', height: r.h + 'px', boxSizing: 'border-box', border: '1.5px ' + (p.kind === 'element' ? 'solid' : 'dashed') + ' ' + c, borderRadius: '4px', background: p.state === 'draft' ? c + '10' : 'transparent' });
        out.append(box);
      }
      const m = document.createElement('div');
      m.textContent = p.state === 'done' ? '✓' : String(p.n);
      css(m, { position: 'absolute', left: (r.x + (r.w || 0) - 10) + 'px', top: (r.y - 12) + 'px', minWidth: '22px', height: '22px', padding: '0 4px', boxSizing: 'border-box', borderRadius: '11px 11px 11px 3px', background: c, color: '#fff', font: '600 12px/22px -apple-system,system-ui,sans-serif', textAlign: 'center', boxShadow: '0 2px 6px rgba(0,0,0,.25)', border: '2px solid #fff' });
      out.append(m);
    }
    layer.replaceChildren(out);
  }
  let raf = 0;
  const repaint = () => { if (!raf) raf = requestAnimationFrame(() => { raf = 0; paintPins(); }); };
  addEventListener('resize', repaint);
  // the page changed (not our own marks, or repainting them would repaint them again every frame)
  new MutationObserver((list) => pins.length && list.some((m) => !ours(m.target)) && repaint()).observe(document.documentElement, { childList: true, subtree: true });
  // a note's row was clicked beside the page: its mark, scrolled into view and flashed
  function showPin(n) {
    const p = pins.find((x) => x.n === n);
    if (!p || !p.rect) return;
    let r = p.rect;
    try {
      const el = p.selector && document.querySelector(p.selector);
      if (el) r = docRect(el.getBoundingClientRect());
    } catch (e) {}
    scrollTo({ top: Math.max(0, r.y - innerHeight / 3), left: Math.max(0, r.x - 40), behavior: 'smooth' });
    const f = document.createElement('div');
    css(f, { position: 'absolute', left: r.x - 4 + 'px', top: r.y - 4 + 'px', width: (r.w || 0) + 8 + 'px', height: (r.h || 0) + 8 + 'px', border: '3px solid ' + color, borderRadius: '6px', transition: 'opacity .9s ease .5s', opacity: '1' });
    layer.append(f);
    requestAnimationFrame(() => requestAnimationFrame(() => (f.style.opacity = '0')));
    setTimeout(() => f.remove(), 1500);
  }

  // ---- a screenshot: the page redrawn from its DOM in an SVG, cropped to `r` (viewport px) ----
  const sheetsText = () => {
    let out = '';
    for (const s of document.styleSheets) {
      try { for (const rule of s.cssRules) out += rule.cssText + '\n'; } catch (e) {} // another origin's sheet: not readable
    }
    for (const s of document.adoptedStyleSheets) {
      if (s === aim) continue;
      try { for (const rule of s.cssRules) out += rule.cssText + '\n'; } catch (e) {}
    }
    return out;
  };
  const asData = (url) => _fetch(url).then((r) => (r.ok ? r.blob() : null)).then((b) => (b ? new Promise((ok) => { const f = new FileReader(); f.onload = () => ok(f.result); f.onerror = () => ok(null); f.readAsDataURL(b); }) : null)).catch(() => null);
  async function snap(r, strokes) {
    try {
      const W = innerWidth, H = innerHeight;
      if (document.querySelectorAll('*').length > 6000) return null; // too big to redraw quickly
      const clone = document.documentElement.cloneNode(true);
      // our own marks out, matched by place before anything else is taken out (removing shifts the places)
      const kids = [...clone.children];
      [...document.documentElement.children].forEach((n, i) => { if (ours(n) && kids[i]) kids[i].remove(); });
      for (const n of clone.querySelectorAll('script, noscript, iframe, video, audio')) n.remove();
      // the live values and pictures the clone doesn't carry
      const live = document.documentElement.querySelectorAll('input, textarea, select, canvas, img');
      const copy = clone.querySelectorAll('input, textarea, select, canvas, img');
      const waits = [];
      live.forEach((el, i) => {
        const c = copy[i];
        if (!c || c.tagName !== el.tagName) return;
        if (el.tagName === 'INPUT' && el.type !== 'password' && el.type !== 'hidden') c.setAttribute('value', el.value);
        if (el.tagName === 'TEXTAREA') c.textContent = el.value;
        if (el.tagName === 'CANVAS') {
          try { const img = document.createElement('img'); img.src = el.toDataURL(); img.width = el.width; img.height = el.height; img.style.cssText = el.style.cssText; c.replaceWith(img); } catch (e) {}
        }
        if (el.tagName === 'IMG' && el.currentSrc) waits.push(asData(el.currentSrc).then((d) => { if (d) { c.src = d; c.removeAttribute('srcset'); } else c.removeAttribute('src'); }));
      });
      await Promise.all(waits);
      const style = document.createElement('style');
      style.textContent = sheetsText();
      clone.querySelector('head') ? clone.querySelector('head').append(style) : clone.prepend(style);
      css(clone, { width: document.documentElement.scrollWidth + 'px', height: document.documentElement.scrollHeight + 'px' });
      const xml = new XMLSerializer().serializeToString(clone);
      // the SVG at the page's own size: its media queries read the SVG's width, so a bigger one lays the page out wider
      const svg = '<svg xmlns="http://www.w3.org/2000/svg" width="' + W + '" height="' + H + '"><foreignObject x="' + -scrollX + '" y="' + -scrollY + '" width="' + document.documentElement.scrollWidth + '" height="' + document.documentElement.scrollHeight + '">' + xml + '</foreignObject></svg>';
      const img = new Image();
      await new Promise((ok, no) => { img.onload = ok; img.onerror = no; img.src = 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg); });
      // then drawn whole at the screen's density, and cut from that (a crop straight off an SVG image isn't reliable)
      const dpr = Math.min(2, devicePixelRatio || 1);
      const full = document.createElement('canvas');
      full.width = Math.round(W * dpr); full.height = Math.round(H * dpr);
      full.getContext('2d').drawImage(img, 0, 0, full.width, full.height);
      const x = Math.max(0, r.left), y = Math.max(0, r.top), w = Math.min(W - x, r.width), h = Math.min(H - y, r.height);
      if (w < 2 || h < 2) return null;
      const out = document.createElement('canvas');
      out.width = Math.round(w * dpr); out.height = Math.round(h * dpr);
      const g = out.getContext('2d');
      g.fillStyle = getComputedStyle(document.body || document.documentElement).backgroundColor || '#fff';
      g.fillRect(0, 0, out.width, out.height);
      g.drawImage(full, x * dpr, y * dpr, w * dpr, h * dpr, 0, 0, out.width, out.height);
      // the strokes canvas is at its own density (the device's, uncapped)
      const k = strokes ? strokes.width / W : 1;
      if (strokes) g.drawImage(strokes, x * k, y * k, w * k, h * k, 0, 0, out.width, out.height);
      return out.toDataURL('image/png');
    } catch (e) {
      return null; // a tainted canvas, a page the SVG can't draw: the note goes without it
    }
  }
  const pad = (r, n) => ({ left: r.left - n, top: r.top - n, width: r.width + 2 * n, height: r.height + 2 * n });
  const contentOf = (el, r) => {
    try {
      const range = document.createRange();
      range.selectNodeContents(el);
      const c = range.getBoundingClientRect();
      if (c.width < 4 || c.height < 4) return r;
      const left = Math.max(r.left, c.left), top = Math.max(r.top, c.top);
      const right = Math.min(r.right, c.right), bottom = Math.min(r.bottom, c.bottom);
      return right - left < 4 || bottom - top < 4 ? r : { left, top, width: right - left, height: bottom - top };
    } catch (e) {
      return r;
    }
  };
  // the note at once (wisp opens its field, so what the user types next lands there), its screenshot once drawn: snap
  // clones the page before its first await, so the pin wisp paints for this note isn't in it
  let refs = 0;
  const note = async (n, r, strokes) => {
    const ref = ++refs;
    say({ type: 'note', ref, page: here(), title: document.title, viewport: { width: innerWidth, height: innerHeight }, ...n });
    const shot = await snap(r, strokes);
    say({ type: 'snapped', ref, shot });
  };

  // ---- the tools ----
  let cur = null;
  let drag = null;
  let strokes = [];
  let inkTimer = 0;
  const block = (e) => { e.preventDefault(); e.stopPropagation(); e.stopImmediatePropagation(); };
  const setTool = (t) => {
    tool = t;
    cur = null;
    drag = null;
    unhover();
    aiming(t === 'pin' || t === 'area');
    mount();
    if (t === 'draw') {
      ink.width = innerWidth * (devicePixelRatio || 1); ink.height = innerHeight * (devicePixelRatio || 1);
      css(ink, { display: 'block', width: innerWidth + 'px', height: innerHeight + 'px' });
    } else {
      ink.style.display = 'none';
      strokes = [];
    }
  };
  addEventListener('pointermove', (e) => {
    if (tool === 'pin') {
      const el = document.elementFromPoint(e.clientX, e.clientY);
      if (el && !ours(el) && el !== cur) {
        cur = el;
        const r = el.getBoundingClientRect();
        outline(r, el.tagName.toLowerCase() + (el.classList[0] ? '.' + el.classList[0] : '') + ' · ' + Math.round(r.width) + '×' + Math.round(r.height));
      }
    } else if (tool === 'area' && drag) {
      const r = { left: Math.min(drag.x, e.clientX), top: Math.min(drag.y, e.clientY), width: Math.abs(e.clientX - drag.x), height: Math.abs(e.clientY - drag.y) };
      outline(r, Math.round(r.width) + '×' + Math.round(r.height));
      hover.style.outlineStyle = 'dashed';
    } else if (tool === 'draw' && drag) {
      const g = ink.getContext('2d');
      const d = devicePixelRatio || 1;
      g.strokeStyle = '#e5484d'; g.lineWidth = 3 * d; g.lineCap = 'round'; g.lineJoin = 'round';
      g.beginPath(); g.moveTo(drag.x * d, drag.y * d); g.lineTo(e.clientX * d, e.clientY * d); g.stroke();
      drag = { x: e.clientX, y: e.clientY };
      strokes[strokes.length - 1].push([e.clientX, e.clientY]);
    }
  }, true);
  addEventListener('pointerdown', (e) => {
    if (!tool) return;
    if (tool === 'area' || tool === 'draw') {
      block(e);
      drag = { x: e.clientX, y: e.clientY };
      if (tool === 'draw') { clearTimeout(inkTimer); strokes.push([[e.clientX, e.clientY]]); }
      return;
    }
    block(e);
  }, true);
  addEventListener('pointerup', (e) => {
    if (!tool) return;
    block(e);
    if (tool === 'area' && drag) {
      const r = { left: Math.min(drag.x, e.clientX), top: Math.min(drag.y, e.clientY), width: Math.abs(e.clientX - drag.x), height: Math.abs(e.clientY - drag.y) };
      drag = null;
      unhover();
      if (r.width < 8 || r.height < 8) return;
      // the outermost elements wholly in the box, in page order: one walk down the tree, into an element only when
      // it overlaps the box (a big page isn't measured element by element, nor each against all the others)
      const inside = [];
      const walk = (el) => {
        for (const k of el.children) {
          if (inside.length >= 6) return;
          if (ours(k)) continue;
          const b = k.getBoundingClientRect();
          const within = b.width > 0 && b.left >= r.left && b.top >= r.top && b.right <= r.left + r.width && b.bottom <= r.top + r.height;
          if (within) inside.push(k);
          else if ((b.right > r.left && b.left < r.left + r.width && b.bottom > r.top && b.top < r.top + r.height) || b.width === 0) walk(k); // display: contents has no box of its own
        }
      };
      walk(document.body);
      void note({ kind: 'area', rect: docRect(r), inside: inside.map((el) => selector(el) + (textOf(el) ? ' "' + cut(textOf(el), 40) + '"' : '')) }, pad(r, 12));
    } else if (tool === 'draw' && drag) {
      drag = null;
      // more strokes may come: the drawing is a note once the pen rests
      clearTimeout(inkTimer);
      inkTimer = setTimeout(() => {
        const pts = strokes.flat();
        if (!pts.length) return;
        const xs = pts.map((p) => p[0]), ys = pts.map((p) => p[1]);
        const r = { left: Math.min(...xs), top: Math.min(...ys), width: Math.max(...xs) - Math.min(...xs), height: Math.max(...ys) - Math.min(...ys) };
        const under = document.elementsFromPoint(r.left + r.width / 2, r.top + r.height / 2).find((el) => !ours(el));
        const snapInk = ink;
        void note({ kind: 'draw', rect: docRect(r), ...(under ? { near: selector(under) } : {}) }, pad(r, 40), snapInk).then(() => {
          ink.getContext('2d').clearRect(0, 0, ink.width, ink.height);
          strokes = [];
        });
      }, 900);
    }
  }, true);
  for (const t of ['mousedown', 'mouseup', 'touchstart', 'touchend', 'submit', 'dblclick', 'contextmenu']) addEventListener(t, (e) => { if (tool) block(e); }, true);
  addEventListener('click', (e) => {
    if (!tool) return;
    block(e);
    if (tool !== 'pin') return;
    const el = document.elementFromPoint(e.clientX, e.clientY) || cur;
    if (!el || ours(el) || el === document.documentElement) return;
    unhover();
    const r = el.getBoundingClientRect();
    // the picture is of what's in it: a block as wide as the page with its words at the left would be a strip of
    // white once shown small. Its contents' box (words, children), inside its own; none (an empty box, an image): it
    void note({ kind: 'element', rect: docRect(r), ...about(el) }, pad(contentOf(el, r), 16));
  }, true);
  addEventListener('keydown', (e) => {
    if (tool && e.key === 'Escape') { block(e); setTool(null); say({ type: 'tool', tool: null }); }
  }, true);
  addEventListener('scroll', () => { if (tool === 'pin' && cur) outline(cur.getBoundingClientRect()); }, true);

  addEventListener('message', (e) => {
    const d = e.data;
    if (e.source !== window.parent || !d || d.wisp !== 'design' || !wispParent(e.origin)) return;
    if (!parentAt) {
      parentAt = e.origin;
      if (early.length) say({ type: 'console', lines: early.splice(0, early.length) });
    }
    if (/^#[0-9a-f]{6}$/i.test(d.color || '')) color = d.color;
    // the stage (again, as it may greet twice): where the page is, told without logging it again
    if (d.type === 'hello') { say({ type: 'ready', path: here(), title: document.title }); if (lastPage) say({ type: 'page', path: lastPage, title: document.title }); else page(); paintPins(); flush(); }
    if (d.type === 'tool') setTool(['pin', 'area', 'draw'].includes(d.tool) ? d.tool : null);
    if (d.type === 'shot') void note({ kind: 'shot', rect: { x: Math.round(scrollX), y: Math.round(scrollY), w: innerWidth, h: innerHeight } }, { left: 0, top: 0, width: innerWidth, height: innerHeight });
    if (d.type === 'pins' && Array.isArray(d.pins)) { pins = d.pins.slice(0, 50); paintPins(); }
    if (d.type === 'show' && typeof d.n === 'number') showPin(d.n);
    if (d.type === 'back') history.back();
    if (d.type === 'forward') history.forward();
    if (d.type === 'reload') location.reload();
  });
  const start = () => { mount(); page(); say({ type: 'ready', path: here(), title: document.title }); };
  if (document.readyState === 'loading') addEventListener('DOMContentLoaded', start, { once: true });
  else start();
})();
