// The picker, on the page (ADR-0191 §1): injected on demand into the tab you pointed from (activeTab), drawn in a closed
// shadow root so the page's CSS can't reach it and its CSS can't reach the page. Point (Shift adds more), Area, Page;
// Esc leaves. Then the composer opens beside the picks: wisp's own New task box, in a frame of the extension's own
// (compose.html), which becomes the corner card once the task starts.
//
// Its look is look.ts's, as the popup's and the prompt box's is (ADR-0235), with the few rules below for what only stands on a
// page: they have to be read on any ground, light or dark, so an outline is ink between two light lines, and words stand on a
// surface of their own.

import { ext } from './chrome.ts';
import { around, coversAny, dragBox, sizeLabel, type Rect } from './geometry.ts';
import { onPage } from './i18n.ts';
import { icon, type IconName } from './icons.ts';
import { CONTROLS, wear } from './look.ts';
import { htmlOf, selectorOf, shortName, stylesOf, wordsOf } from './pick.ts';
import type { Draft, FrameMsg, PagePick, PickMode, ToPage, ToWorker } from './wire.ts';

interface Picker {
  start(mode: PickMode): void;
  open(k: string): void;
  frame(m: FrameMsg): void;
}

declare global {
  // one picker per page, however many times the worker injects this file
  var __wispPicker: Picker | undefined;
}

// The host stands in the browser's top layer, where a page's z-index and transforms don't reach; a page's own `!important`
// loses to one said in here.
const PAGE = `
:host { all: initial !important; display: block !important; position: fixed !important; inset: 0 auto auto 0 !important; width: 0 !important; height: 0 !important; overflow: visible !important; }
[data-ui="layer"] { position: fixed; inset: 0; pointer-events: none; color: var(--ink); }
[data-ui="catch"] { position: absolute; inset: 0; pointer-events: auto; cursor: crosshair; }
[data-ui="outline"] { position: absolute; border-radius: 4px; outline: 2px solid #1b1b1b; box-shadow: 0 0 0 3px rgba(255, 255, 255, .85), inset 0 0 0 1px rgba(255, 255, 255, .85); transition: left 60ms ease-out, top 60ms ease-out, width 60ms ease-out, height 60ms ease-out; }
[data-ui="outline"][data-over] { background: rgba(127, 127, 127, .14); }
[data-ui="outline"][data-drag] { transition: none; background: rgba(127, 127, 127, .14); }
[data-ui="outline"] b { position: absolute; top: -9px; left: -9px; min-width: 20px; height: 20px; padding: 0 6px; border-radius: 10px; background: #1b1b1b; box-shadow: 0 0 0 1px rgba(255, 255, 255, .85); color: #fff; font: 560 12px/20px system-ui, -apple-system, "Segoe UI", sans-serif; text-align: center; }
[data-ui="tag"] { position: absolute; max-width: min(360px, calc(100vw - 8px)); padding: 3px 8px; border-radius: 6px; background: #1b1b1b; box-shadow: 0 0 0 1px rgba(255, 255, 255, .25); color: #fff; font-size: 12px; line-height: 18px; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
[data-ui="tag"] span { margin-inline-start: 8px; opacity: .7; }
[data-ui="bar"] { position: absolute; top: 12px; left: 50%; transform: translateX(-50%); display: flex; align-items: center; gap: 2px; padding: 6px; border: 1px solid var(--line); border-radius: 12px; background: var(--bg); box-shadow: 0 12px 36px var(--shade), 0 1px 3px var(--shade); pointer-events: auto; }
[data-ui="bar"] > [data-ui="small"] { padding: 0 12px 0 8px; white-space: nowrap; }
[data-ui="bar"] > [data-ui="btn"] { margin-inline-end: 4px; }
@media (max-width: 480px) { [data-ui="bar"] > [data-ui="small"] { display: none; } }
/* Chrome paints a frame opaque when its page's color scheme differs from its element's (a white sheet over the whole site
   in dark mode). compose.html says light dark; the element says the same, whatever the site declares. */
[data-ui="frame"] { position: fixed; inset: 0; width: 100%; height: 100%; border: 0; background: transparent; color-scheme: light dark; }
[data-ui="frame"][data-unseen] { opacity: 0; }
[data-ui="frame"][data-card] { inset: auto 16px 16px auto; width: min(380px, calc(100% - 32px)); height: 142px; border: 1px solid var(--line); border-radius: 16px; box-shadow: 0 12px 36px var(--shade), 0 1px 3px var(--shade); }
`;

const MODES: readonly { mode: PickMode; icon: IconName }[] = [
  { mode: 'point', icon: 'pointer' },
  { mode: 'area', icon: 'area' },
  { mode: 'page', icon: 'app' },
];

const chrome = ext();
const send = <T>(m: ToWorker): Promise<T> => chrome.runtime.sendMessage<T>(m);
const after = (ms: number): Promise<void> => new Promise((r) => setTimeout(r, ms));
/** The picker is off the screen. A page Chrome isn't drawing has no frames to wait for. */
const nextFrame = (): Promise<void> => Promise.race([new Promise<void>((r) => requestAnimationFrame(() => requestAnimationFrame(() => r()))), after(200)]);

function make<K extends keyof HTMLElementTagNameMap>(tag: K, ui: string, parent?: Node): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag);
  if (ui) el.dataset['ui'] = ui;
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

/** Enough of it on screen to be worth a screenshot. */
const big = (r: Rect): boolean => r[2] >= 2 && r[3] >= 2;

const rectOf = (el: Element): Rect => {
  const r = el.getBoundingClientRect();
  return [r.left, r.top, r.width, r.height];
};

function makePicker(): Picker {
  const host = document.createElement('wisp-for-chrome');
  const root = host.attachShadow({ mode: 'closed' });
  wear(root, CONTROLS, PAGE);

  let layer: HTMLDivElement | undefined;
  let frame: HTMLIFrameElement | undefined;
  /** what was picked, outlined under the composer while you write (mock A), gone when it closes or becomes the card */
  let marks: HTMLDivElement | undefined;
  let unfollow: (() => void) | undefined;
  let mode: PickMode = 'point';
  let hover: Element | undefined;
  let kept: { el?: Element; rect: Rect; kind: 'element' | 'area' | 'page' }[] = [];
  const off: (() => void)[] = [];

  /** On the page, above everything on it. While the page has a dialog open everything outside that can't be pressed, so it
   *  goes inside. */
  const mount = (): void => {
    const dialogs = document.querySelectorAll('dialog:modal');
    const to = dialogs[dialogs.length - 1] ?? document.documentElement;
    if (host.parentNode !== to) to.appendChild(host);
    try {
      host.popover = 'manual';
      if (host.matches(':popover-open')) host.hidePopover();
      host.showPopover();
    } catch {
      // a document with no top layer (a bare SVG or XML): it stands last on the page instead
    }
  };

  /** One outline, numbered when there are several. */
  function outline(r: Rect, n?: number, on: Node | undefined = layer): HTMLDivElement {
    const el = make('div', 'outline', on);
    place(el, r);
    if (n !== undefined) make('b', '', el).textContent = String(n);
    return el;
  }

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
    for (const x of [...layer.querySelectorAll('[data-ui="outline"]:not([data-drag]), [data-ui="tag"]')]) x.remove();
    const before = layer.firstChild;
    const below = (el: HTMLElement): void => void layer?.insertBefore(el, before);
    kept.forEach((k, i) => below(outline(k.el ? rectOf(k.el) : k.rect, i + 1)));
    if (hover && mode === 'point') {
      const r = rectOf(hover);
      const el = outline(r);
      el.dataset['over'] = '';
      below(el);
      const tag = make('div', 'tag', layer);
      tag.textContent = shortName(hover);
      make('span', '', tag).textContent = sizeLabel(r[2], r[3]);
      const [w, h] = [tag.offsetWidth, tag.offsetHeight];
      // over it, or under it when there's no room; inside the window either way
      const over = r[1] - h - 6;
      tag.style.left = `${Math.max(4, Math.min(r[0], innerWidth - w - 4))}px`;
      tag.style.top = `${over >= 4 ? over : Math.max(4, Math.min(r[1] + r[3] + 6, innerHeight - h - 4))}px`;
      below(tag);
    }
  }

  function bar(): void {
    if (!layer) return;
    layer.querySelector('[data-ui="bar"]')?.remove();
    const b = make('div', 'bar', layer);
    b.setAttribute('role', 'toolbar');
    const button = (name: IconName, label: string, press: () => void): HTMLButtonElement => {
      const btn = make('button', 'icon', b);
      btn.type = 'button';
      btn.append(icon(name));
      btn.title = label;
      btn.setAttribute('aria-label', label);
      btn.addEventListener('click', press);
      return btn;
    };
    for (const m of MODES) {
      const btn = button(m.icon, onPage(m.mode), () => start(m.mode));
      btn.setAttribute('aria-pressed', String(m.mode === mode));
    }
    make('span', 'small', b).textContent = onPage(mode === 'area' ? 'hint.area' : 'hint.point');
    if (kept.length) {
      const go = make('button', 'btn', b);
      go.type = 'button';
      go.dataset['main'] = '';
      go.textContent = onPage('ask', { n: kept.length });
      go.addEventListener('click', () => void finish(kept));
    }
    button('x', onPage('stop'), stop);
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
      const box = make('div', 'outline', layer);
      box.dataset['drag'] = '';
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
    }
    listen('scroll', () => draw());
    listen('resize', () => draw());
    listen('keydown', (e) => {
      // on the toolbar Enter presses the button it's on
      if (ours(e) && e.key !== 'Escape') return;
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

  /** Each pick described, then the composer beside them. A failure says so in the page's console, never silently leaves you
   *  with nothing. */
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
    const seen = chosen.map((p) => visible(p.rect));
    const shown = seen.filter(big);
    const out = chosen.map((p, i): PagePick => {
      const el = p.el;
      return {
        id: crypto.randomUUID(),
        kind: p.kind,
        tag: el ? shortName(el) : p.kind === 'page' ? document.title.slice(0, 80) : sizeLabel(p.rect[2], p.rect[3]),
        text: el ? wordsOf(el) : '',
        selector: el ? selectorOf(el) : '',
        html: el ? htmlOf(el) : '',
        styles: el ? stylesOf(getComputedStyle(el)) : '',
        rect: [Math.round(p.rect[0] + scrollX), Math.round(p.rect[1] + scrollY), Math.round(p.rect[2]), Math.round(p.rect[3])],
        shot: big(seen[i] ?? [0, 0, 0, 0]) ? `pick-${i + 1}.png` : '',
      };
    });
    const near = chosen[0]?.kind === 'page' ? undefined : around(seen);
    const draft: Draft = { url: location.href, title: document.title, picks: out, ...(near && { near }) };
    const k = await send<string | { error: string }>({ t: 'compose', draft });
    if (typeof k !== 'string') throw new Error(k.error);
    open(k);
    const mine = frame;
    if (!mine) return;
    const outlined = chosen.filter((p) => p.kind !== 'page');
    if (!shown.length) return mark(outlined);
    // Chrome can take seconds over a screenshot, so the box doesn't wait for one it stays out of. It loads unseen meanwhile.
    mine.dataset['unseen'] = '';
    const from = [scrollX, scrollY];
    const covers = !near || coversAny(near, shown, innerWidth, innerHeight);
    const taken = nextFrame()
      .then(() => send<boolean | { error: string }>({ t: 'capture', k }))
      .then((ok) => ok === true, () => false);
    const inTime = await Promise.race([taken, after(covers ? 1500 : 250).then(() => undefined)]);
    delete mine.dataset['unseen'];
    const ok = await taken;
    const usable = ok && (inTime !== undefined || !covers) && scrollX === from[0] && scrollY === from[1];
    void send({ t: 'crop', k, rects: usable ? shown : [], dpr: devicePixelRatio });
    // outlined only now: they'd be in the screenshot
    if (frame === mine && mine.dataset['card'] === undefined) mark(outlined);
  }

  function unmark(): void {
    unfollow?.();
    unfollow = undefined;
    marks?.remove();
    marks = undefined;
  }

  function closeFrame(): void {
    frame?.remove();
    frame = undefined;
    unmark();
  }

  /** The picks outlined under the composer. */
  function mark(picked: readonly { el?: Element; rect: Rect }[]): void {
    if (!picked.length) return;
    const on = make('div', 'layer');
    root.insertBefore(on, frame ?? null);
    marks = on;
    // the page can still scroll under the composer: an element's outline goes with it
    const now = (p: { el?: Element; rect: Rect }): Rect => visible(p.el ? rectOf(p.el) : p.rect);
    const all = picked.map((p, i) => outline(now(p), picked.length > 1 ? i + 1 : undefined, on));
    const follow = (): void => picked.forEach((p, i) => p.el && all[i] && place(all[i], now(p)));
    window.addEventListener('scroll', follow, true);
    unfollow = () => window.removeEventListener('scroll', follow, true);
  }

  function open(k: string): void {
    stop();
    closeFrame();
    mount();
    frame = document.createElement('iframe');
    frame.dataset['ui'] = 'frame';
    frame.title = 'wisp';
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
        frame.dataset['card'] = '';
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
