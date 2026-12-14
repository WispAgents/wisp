// The picker, on the page (ADR-0191 §1): injected on demand into the tab you pointed from (activeTab), drawn in a closed
// shadow root so the page's CSS can't reach it and its CSS can't reach the page. Point (Shift adds more), Area, Page;
// Esc leaves. Then the composer opens beside the picks: wisp's own New task box, in a frame of the extension's own
// (compose.html), which becomes the corner card once the task starts.
//
// This is the one place wisp for Chrome draws without the kit: it draws over someone else's page, so its few rules
// live here, in its own shadow root, with the kit's values (tokens' --accent, the toolbar's radius and shadow).

import { ext } from './chrome.ts';
import { around, dragBox, sizeLabel, type Rect } from './geometry.ts';
import { htmlOf, selectorOf, shortName, stylesOf, wordsOf } from './pick.ts';
import type { Draft, FrameMsg, PagePick, PickMode, ToPage, ToWorker } from './wire.ts';

interface Picker {
  start(mode: PickMode): void;
  open(k: string, picked?: readonly Rect[]): void;
  frame(m: FrameMsg): void;
}

declare global {
  // one picker per page, however many times the worker injects this file
  var __wispPicker: Picker | undefined;
}

const SHEET = `
:host { all: initial; }
* { box-sizing: border-box; }
.layer { position: fixed; inset: 0; pointer-events: none; z-index: 2147483646; font: 500 12px/1.3 ui-sans-serif, -apple-system, BlinkMacSystemFont, "Inter", "Segoe UI", sans-serif; --accent: #2f5bea; --soft: rgba(47, 91, 234, .10); --surface: #fff; --ink: #24242a; --muted: #6b6b76; --line: rgba(0, 0, 0, .12); }
@media (prefers-color-scheme: dark) { .layer { --accent: #6d8dff; --soft: rgba(109, 141, 255, .14); --surface: #1c1c21; --ink: #ececf1; --muted: #9a9aa6; --line: rgba(255, 255, 255, .12); } }
.catch { position: absolute; inset: 0; pointer-events: auto; cursor: crosshair; }
.box { position: absolute; border: 2px solid var(--accent); background: var(--soft); border-radius: 4px; transition: all 60ms ease-out; }
.box.drag { transition: none; }
.box.kept { border-style: solid; background: transparent; box-shadow: 0 0 0 2px var(--surface) inset; }
.tag { position: absolute; background: var(--accent); color: #fff; font: 600 11px/1 ui-monospace, "SF Mono", Menlo, monospace; padding: 4px 6px; border-radius: 4px; white-space: nowrap; }
.bar { position: absolute; top: 14px; left: 50%; transform: translateX(-50%); display: flex; align-items: center; gap: 2px; padding: 4px; background: var(--surface); color: var(--ink); border: 1px solid var(--line); border-radius: 12px; box-shadow: 0 8px 28px rgba(0, 0, 0, .18); pointer-events: auto; }
.bar button { all: unset; width: 32px; height: 32px; border-radius: 8px; display: grid; place-items: center; cursor: pointer; color: inherit; }
.bar button:hover { background: var(--line); }
.bar button[aria-pressed="true"] { background: var(--accent); color: #fff; }
.bar button.go { width: auto; padding: 0 10px; background: var(--accent); color: #fff; font-weight: 600; }
.bar .sep { width: 1px; height: 20px; background: var(--line); margin: 0 4px; }
.bar .hint { color: var(--muted); padding: 0 8px; white-space: nowrap; }
svg { width: 16px; height: 16px; fill: none; stroke: currentColor; stroke-width: 1.8; stroke-linecap: round; stroke-linejoin: round; }
/* Chrome paints a frame opaque when its page's color scheme differs from its element's (a white sheet over the whole site
   in dark mode). compose.html says light dark; the element says the same, whatever the site declares. */
.frame { position: fixed; border: 0; z-index: 2147483647; background: transparent; color-scheme: light dark; }
.frame.full { inset: 0; width: 100vw; height: 100vh; }
.frame.card { right: 16px; bottom: 16px; width: 380px; height: 176px; }
`;

const ICON = {
  point: '<svg viewBox="0 0 16 16"><path d="M3 2.5l9.5 4.2-4.1 1.4-1.6 4.4z"/></svg>',
  area: '<svg viewBox="0 0 16 16"><path d="M2.5 5V2.5H5M11 2.5h2.5V5M13.5 11v2.5H11M5 13.5H2.5V11"/></svg>',
  page: '<svg viewBox="0 0 16 16"><rect x="3" y="2" width="10" height="12" rx="1.5"/><path d="M5.5 5.5h5M5.5 8h5M5.5 10.5h3"/></svg>',
};
const HINT: Record<PickMode, string> = {
  point: 'Click to pick · Shift adds more · Esc',
  area: 'Drag over what to pick · Esc',
  page: 'The whole page',
};

const chrome = ext();
const send = <T>(m: ToWorker): Promise<T> => chrome.runtime.sendMessage<T>(m);
const nextFrame = (): Promise<void> => new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r())));

function make<K extends keyof HTMLElementTagNameMap>(tag: K, cls: string, parent?: Node): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag);
  el.className = cls;
  parent?.appendChild(el);
  return el;
}

function place(el: HTMLElement, [x, y, w, h]: Rect): void {
  el.style.left = `${x}px`;
  el.style.top = `${y}px`;
  el.style.width = `${w}px`;
  el.style.height = `${h}px`;
}

/** The part of a box inside the viewport (a screenshot can only show that much). */
function visible([x, y, w, h]: Rect): Rect {
  const x0 = Math.max(0, x);
  const y0 = Math.max(0, y);
  const x1 = Math.min(innerWidth, x + w);
  const y1 = Math.min(innerHeight, y + h);
  return [x0, y0, Math.max(0, x1 - x0), Math.max(0, y1 - y0)];
}

const rectOf = (el: Element): Rect => {
  const r = el.getBoundingClientRect();
  return [r.left, r.top, r.width, r.height];
};

function makePicker(): Picker {
  const host = document.createElement('wisp-for-chrome');
  const root = host.attachShadow({ mode: 'closed' });
  const sheet = new CSSStyleSheet();
  sheet.replaceSync(SHEET);
  root.adoptedStyleSheets = [sheet];

  let layer: HTMLDivElement | undefined;
  let frame: HTMLIFrameElement | undefined;
  /** what was picked, outlined under the composer while you write (mock A), gone when it closes or becomes the card */
  let marks: HTMLDivElement | undefined;
  let mode: PickMode = 'point';
  let hover: Element | undefined;
  let kept: { el?: Element; rect: Rect; kind: 'element' | 'area' | 'page' }[] = [];
  const off: (() => void)[] = [];

  const mount = (): void => {
    if (!host.isConnected) document.documentElement.appendChild(host);
  };

  const listen = <K extends keyof WindowEventMap>(type: K, f: (e: WindowEventMap[K]) => void): void => {
    const g = f as EventListener;
    window.addEventListener(type, g, true);
    off.push(() => window.removeEventListener(type, g, true));
  };

  const stop = (): void => {
    for (const f of off.splice(0)) f();
    layer?.remove();
    layer = undefined;
    hover = undefined;
    kept = [];
  };

  const ours = (e: Event): boolean => e.composedPath().includes(host);

  function draw(): void {
    if (!layer) return;
    for (const x of [...layer.querySelectorAll('.box:not(.drag), .tag')]) x.remove();
    for (const k of kept) place(make('div', 'box kept', layer), k.el ? rectOf(k.el) : k.rect);
    if (hover && mode === 'point') {
      const r = rectOf(hover);
      place(make('div', 'box', layer), r);
      const tag = make('div', 'tag', layer);
      tag.textContent = `${shortName(hover)} · ${sizeLabel(r[2], r[3])}`;
      tag.style.left = `${Math.max(4, r[0])}px`;
      tag.style.top = `${r[1] > 26 ? r[1] - 24 : r[1] + r[3] + 4}px`;
    }
  }

  function bar(): void {
    if (!layer) return;
    layer.querySelector('.bar')?.remove();
    const b = make('div', 'bar', layer);
    for (const m of ['point', 'area', 'page'] as const) {
      const btn = make('button', '', b);
      btn.innerHTML = ICON[m];
      btn.title = m === 'point' ? 'Point (an element)' : m === 'area' ? 'Area (drag a box)' : 'Page (all of it)';
      btn.setAttribute('aria-pressed', String(m === mode));
      btn.addEventListener('click', () => (m === 'page' ? void finish([{ rect: [0, 0, innerWidth, innerHeight], kind: 'page' }]) : start(m)));
    }
    make('span', 'sep', b);
    make('span', 'hint', b).textContent = HINT[mode];
    if (kept.length) {
      const go = make('button', 'go', b);
      go.textContent = `Ask about ${kept.length} ⏎`;
      go.addEventListener('click', () => void finish(kept));
    }
  }

  function start(m: PickMode): void {
    stop();
    closeFrame();
    mount();
    mode = m;
    if (m === 'page') {
      void finish([{ rect: [0, 0, innerWidth, innerHeight], kind: 'page' }]);
      return;
    }
    layer = make('div', 'layer', root);
    if (m === 'area') {
      const c = make('div', 'catch', layer);
      let from: [number, number] | undefined;
      const box = make('div', 'box drag', layer);
      box.hidden = true;
      c.addEventListener('pointerdown', (e) => {
        from = [e.clientX, e.clientY];
        c.setPointerCapture(e.pointerId);
      });
      c.addEventListener('pointermove', (e) => {
        if (!from) return;
        box.hidden = false;
        place(box, dragBox(from[0], from[1], e.clientX, e.clientY));
      });
      c.addEventListener('pointerup', (e) => {
        if (!from) return;
        const r = dragBox(from[0], from[1], e.clientX, e.clientY);
        from = undefined;
        if (r[2] < 8 || r[3] < 8) return void (box.hidden = true);
        void finish([...kept, { rect: r, kind: 'area' }]);
      });
    } else {
      listen('mousemove', (e) => {
        if (ours(e)) return;
        const el = document.elementFromPoint(e.clientX, e.clientY);
        if (el && el !== hover && el !== host) {
          hover = el;
          draw();
        }
      });
      // the page never sees the press that picks
      for (const t of ['mousedown', 'mouseup', 'pointerdown', 'pointerup', 'dblclick'] as const) {
        listen(t, (e) => {
          if (ours(e)) return;
          e.preventDefault();
          e.stopImmediatePropagation();
        });
      }
      listen('click', (e) => {
        if (ours(e)) return;
        e.preventDefault();
        e.stopImmediatePropagation();
        if (!hover) return;
        const el = hover;
        const i = kept.findIndex((k) => k.el === el);
        if (i >= 0) kept.splice(i, 1);
        else kept.push({ el, rect: rectOf(el), kind: 'element' });
        if (e.shiftKey) {
          draw();
          bar();
        } else void finish(kept);
      });
      listen('scroll', () => draw());
    }
    listen('keydown', (e) => {
      if (e.key === 'Escape') {
        e.preventDefault();
        e.stopImmediatePropagation();
        stop();
      } else if (e.key === 'Enter' && kept.length) {
        e.preventDefault();
        void finish(kept);
      }
    });
    bar();
    draw();
  }

  /** Each pick described, its screenshot taken with the picker hidden, then the composer beside them. */
  /** a failure says so in the page's console, never silently leaves you with nothing */
  async function finish(picks: { el?: Element; rect: Rect; kind: 'element' | 'area' | 'page' }[]): Promise<void> {
    try {
      await compose(picks);
    } catch (e) {
      console.error('[wisp for Chrome] could not open the composer:', e);
    }
  }

  async function compose(picks: { el?: Element; rect: Rect; kind: 'element' | 'area' | 'page' }[]): Promise<void> {
    if (!picks.length) return;
    const chosen = picks.map((p) => ({ ...p, rect: p.el ? rectOf(p.el) : p.rect }));
    stop();
    await nextFrame();
    const out: PagePick[] = [];
    let n = 0;
    for (const p of chosen) {
      n += 1;
      const box = visible(p.rect);
      const image = box[2] >= 2 && box[3] >= 2 ? await send<string | { error: string }>({ t: 'shot', rect: box, dpr: devicePixelRatio }).catch(() => undefined) : undefined;
      const shot = typeof image === 'string' ? `pick-${n}.png` : '';
      const el = p.el;
      out.push({
        id: crypto.randomUUID(),
        kind: p.kind,
        tag: el ? shortName(el) : p.kind === 'page' ? document.title.slice(0, 80) : sizeLabel(p.rect[2], p.rect[3]),
        text: el ? wordsOf(el) : '',
        selector: el ? selectorOf(el) : '',
        html: el ? htmlOf(el) : '',
        styles: el ? stylesOf(getComputedStyle(el)) : '',
        rect: [Math.round(p.rect[0] + scrollX), Math.round(p.rect[1] + scrollY), Math.round(p.rect[2]), Math.round(p.rect[3])],
        shot,
        ...(typeof image === 'string' && { image }),
      });
    }
    const near = chosen[0]?.kind === 'page' ? undefined : around(chosen.map((p) => visible(p.rect)));
    const draft: Draft = { url: location.href, title: document.title, picks: out, ...(near && { near }) };
    const k = await send<string>({ t: 'compose', draft });
    open(k, chosen.filter((p) => p.kind !== 'page').map((p) => visible(p.rect)));
  }

  function unmark(): void {
    marks?.remove();
    marks = undefined;
  }

  function closeFrame(): void {
    frame?.remove();
    frame = undefined;
    unmark();
  }

  function open(k: string, picked: readonly Rect[] = []): void {
    stop();
    closeFrame();
    mount();
    if (picked.length) {
      marks = make('div', 'layer', root);
      for (const r of picked) place(make('div', 'box kept', marks), r);
    }
    frame = document.createElement('iframe');
    frame.className = 'frame full';
    frame.setAttribute('allowtransparency', 'true');
    frame.src = `${chrome.runtime.getURL('compose.html')}#${encodeURIComponent(k)}`;
    root.appendChild(frame);
  }

  return {
    start,
    open,
    frame(m) {
      if (m.t === 'close') closeFrame();
      else if (m.t === 'card' && frame) {
        frame.className = 'frame card';
        unmark();
      }
      else if (m.t === 'reload') location.reload();
    },
  };
}

if (!globalThis.__wispPicker) {
  const picker = makePicker();
  globalThis.__wispPicker = picker;
  chrome.runtime.onMessage.addListener((raw, _sender, respond) => {
    const m = raw as ToPage;
    if (m.t === 'pick') picker.start(m.mode);
    else if (m.t === 'open') picker.open(m.k);
    else if (m.t === 'frame') picker.frame(m.frame);
    respond(true);
    return undefined;
  });
}
