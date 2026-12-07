// Design mode's notes (ADR-0182), DOM-free: a note the page's script sent (design.js) checked and cut into a pin, the
// words that say where it is, the follow-up they go out in, and what state each is in. The page is the app's, so
// everything it sends is read defensively and cut: one note stays a few KB of text whatever the page says.
//
//   <design-notes app="localhost:5173">
//   1. On h4 "Simple pricing" at /pricing (selector: main > h4), page 390×844, screenshot design-1.png:
//   Title too plain, try 32px semibold
//   HTML: <h4 class="title">Simple pricing</h4>
//   Styles: font-size: 24px; font-weight: 400
//   </design-notes>
//
//   Also make the CTA pink.

export type PinKind = 'element' | 'area' | 'draw' | 'shot';
export type PinState = 'draft' | 'sent' | 'done';

export interface Rect {
  readonly x: number;
  readonly y: number;
  readonly w: number;
  readonly h: number;
}

/** One note on the page, as kept until it's cleared. `turns`: the task's turn count when it was sent. */
export interface Pin {
  readonly id: string;
  readonly n: number;
  readonly kind: PinKind;
  /** the page it was made on (`/pricing?x=1`) */
  readonly page: string;
  readonly rect: Rect;
  readonly note: string;
  readonly state: 'draft' | 'sent';
  readonly turns?: number;
  readonly tag?: string;
  readonly text?: string;
  readonly selector?: string;
  readonly html?: string;
  readonly styles?: string;
  /** an area's elements, a drawing's nearest */
  readonly inside?: readonly string[];
  readonly near?: string;
  /** the app's address it was made on (`localhost:5173`) */
  readonly app?: string;
  /** the page's viewport when it was made */
  readonly viewport?: { readonly width: number; readonly height: number };
  /** a device's turn when it was made (0, 90, -90 or 180): its mark is drawn only when the device is held that way */
  readonly turn?: number;
  /** how far the screen as seen was turned from the accessibility tree `rect` is in (iPhone's home screen) */
  readonly screenTurn?: number;
  /** a PNG data URL, when the page could be drawn */
  readonly shot?: string;
  readonly at: number;
}

const cut = (v: unknown, n: number): string => {
  const s = String(v ?? '')
    .replace(/\s+/g, ' ')
    .trim();
  return s.length > n ? `${s.slice(0, n - 1)}…` : s;
};
const num = (v: unknown): number => (typeof v === 'number' && Number.isFinite(v) ? Math.round(v) : 0);
const KINDS: ReadonlySet<string> = new Set(['element', 'area', 'draw', 'shot']);
/** A screenshot bigger than this is left out (a huge page): the note goes without it. */
export const SHOT_MAX = 3_000_000;
/** Notes kept per task. */
export const PINS_MAX = 40;

/** A screenshot the page sent: a PNG data URL no bigger than SHOT_MAX, else nothing. */
export const shotOf = (v: unknown): string | undefined =>
  typeof v === 'string' && v.startsWith('data:image/png;base64,') && v.length <= SHOT_MAX ? v : undefined;

/** A note message from the page → a draft pin numbered `n`, or nothing when it isn't one. */
export function pinOf(d: unknown, n: number, id: string, at: number): Pin | undefined {
  const m = d as Record<string, unknown> | null | undefined;
  if (!m || m['type'] !== 'note' || typeof m['kind'] !== 'string' || !KINDS.has(m['kind'])) return undefined;
  const r = (m['rect'] ?? {}) as Record<string, unknown>;
  const vp = (m['viewport'] ?? {}) as Record<string, unknown>;
  const shot = shotOf(m['shot']);
  const opt = (k: string, max: number): Record<string, string> => {
    const v = cut(m[k], max);
    return v ? { [k]: v } : {};
  };
  const inside = Array.isArray(m['inside']) ? m['inside'].slice(0, 6).map((x) => cut(x, 160)).filter(Boolean) : [];
  const pin: Pin = {
    id,
    n,
    kind: m['kind'] as PinKind,
    page: cut(m['page'], 300) || '/',
    rect: { x: num(r['x']), y: num(r['y']), w: Math.max(0, num(r['w'])), h: Math.max(0, num(r['h'])) },
    note: '',
    state: 'draft',
    at,
    ...opt('tag', 120),
    ...opt('text', 120),
    ...opt('selector', 300),
    ...opt('html', 1200),
    ...opt('styles', 600),
    ...opt('near', 300),
    ...(inside.length > 0 && { inside }),
    ...(num(vp['width']) > 0 && num(vp['height']) > 0 && { viewport: { width: num(vp['width']), height: num(vp['height']) } }),
    ...([90, -90, 180].includes(num(m['turn'])) && { turn: num(m['turn']) }),
    ...([90, -90, 180].includes(num(m['screenTurn'])) && { screenTurn: num(m['screenTurn']) }),
    ...(shot !== undefined && { shot }),
  };
  return pin;
}

/** The next number on a task's notes (1 when there are none). */
export const nextN = (pins: readonly Pin[]): number => pins.reduce((n, p) => Math.max(n, p.n), 0) + 1;

/** The words `whereOf` puts around a note's place: the user's language on screen, English for the agent. */
export interface WhereWords {
  readonly element: string;
  readonly area: (size: string) => string;
  readonly near: (what: string) => string;
  readonly drawing: string;
  readonly page: (path: string) => string;
}
const ENGLISH: WhereWords = { element: 'element', area: (s) => `area ${s}`, near: (w) => `drawing near ${w}`, drawing: 'drawing', page: (p) => `the page ${p}` };

/** Where it is, in a few words: `h4 "Simple pricing"`, `area 300×110`, `drawing near .cta`, `the page /pricing`. */
export function whereOf(p: Pin, w: WhereWords = ENGLISH): string {
  switch (p.kind) {
    case 'element':
      return p.text ? `${p.tag ?? w.element} "${cut(p.text, 40)}"` : (p.selector ?? p.tag ?? w.element);
    case 'area':
      return w.area(`${p.rect.w}×${p.rect.h}`);
    case 'draw':
      return p.near ? w.near(cut(p.near, 60)) : w.drawing;
    case 'shot':
      return w.page(p.page);
  }
}

/** A sent note is done once the task has answered since: a turn after the one it went with has ended. `turns`
 *  counts the running turn too, so while one runs the turns ended are one fewer (a note done in an earlier round
 *  stays done while the agent works on the next). */
export function stateOf(p: Pin, turns: number, running: boolean): PinState {
  if (p.state === 'draft') return 'draft';
  const ended = running ? turns - 1 : turns;
  return p.turns !== undefined && ended > p.turns ? 'done' : 'sent';
}

/** The screenshot's file name, as the note names it. */
export const shotName = (p: Pin): string => `design-${p.n}.png`;

const where = (p: Pin): string => {
  const at = p.page && p.page !== '/' ? ` at ${p.page}` : '';
  switch (p.kind) {
    case 'element':
      return `On ${p.tag ?? 'an element'}${p.text ? ` "${cut(p.text, 80)}"` : ''}${at}${p.selector ? ` (selector: ${p.selector})` : ''}`;
    case 'area':
      return `On an area ${p.rect.w}×${p.rect.h} at x ${p.rect.x}, y ${p.rect.y} of the page${at}${p.inside?.length ? `, holding ${p.inside.join(', ')}` : ''}`;
    case 'draw':
      return `On a drawing${at}${p.near ? ` over ${p.near}` : ''} (${p.rect.w}×${p.rect.h} at x ${p.rect.x}, y ${p.rect.y})`;
    case 'shot':
      return `On the whole page${at}`;
  }
};

/** One note in the agent's words: where, its screenshot's name, what to change, and the element's markup and look. */
function item(p: Pin, files: ReadonlySet<string>): string {
  const pic = files.has(shotName(p)) ? `, screenshot ${shotName(p)}` : '';
  const vp = p.viewport ? `, page ${p.viewport.width}×${p.viewport.height}` : '';
  return [`${p.n}. ${where(p)}${vp}${pic}:`, p.note.trim() || '(no words: look at what is marked)', p.html ? `HTML: ${p.html}` : '', p.styles ? `Styles: ${p.styles}` : ''].filter(Boolean).join('\n');
}

export interface NotesFor {
  /** the address the preview shows (`localhost:5173`) */
  readonly app?: string | undefined;
  /** a My Stuff app's id and name: the agent saves its change with wisp_save */
  readonly stuff?: { readonly id: string; readonly title: string } | undefined;
}

const attr = (s: string): string => s.replace(/"/g, "'");

/** The notes at the top of the follow-up, then what was typed. `files`: the screenshot names that go with it. */
export function withNotes(pins: readonly Pin[], text: string, o: NotesFor = {}, files: ReadonlySet<string> = new Set()): string {
  if (pins.length === 0) return text;
  const head = `<design-notes${o.app ? ` app="${attr(o.app)}"` : ''}>`;
  const lead = o.stuff
    ? [`These are on the My Stuff app "${o.stuff.title}" (id ${o.stuff.id}): read its files with wisp_stuff id=${o.stuff.id}, change them, save with wisp_save id=${o.stuff.id}, then wisp_preview action=reload.`]
    : [];
  const body = [...lead, ...pins.map((p) => item(p, files))].join('\n\n');
  return `${head}\n${body}\n</design-notes>${text.trim() ? `\n\n${text.trim()}` : ''}`;
}

/** A data URL → its bytes as a File (a screenshot to upload), or nothing when it isn't one. */
export function fileOf(dataUrl: string, name: string): File | undefined {
  const m = /^data:([\w/+.-]+);base64,(.*)$/.exec(dataUrl);
  if (!m?.[1] || m[2] === undefined) return undefined;
  try {
    const bin = atob(m[2]);
    const bytes = new Uint8Array(bin.length);
    for (let i = 0; i < bin.length; i++) bytes[i] = bin.charCodeAt(i);
    return new File([bytes], name, { type: m[1] });
  } catch {
    return undefined;
  }
}

/** The drafts' screenshots, as files. */
export const shotsOf = (pins: readonly Pin[]): File[] => pins.flatMap((p) => (p.shot ? [fileOf(p.shot, shotName(p))].filter((f): f is File => f !== undefined) : []));

/** What the page's script draws over the page: each pin's number, state, place. */
export const marksOf = (pins: readonly Pin[], turns: number, running: boolean): { n: number; state: PinState; kind: PinKind; rect: Rect; selector?: string; page: string }[] =>
  pins.map((p) => ({ n: p.n, state: stateOf(p, turns, running), kind: p.kind, rect: p.rect, page: p.page, ...(p.selector && { selector: p.selector }) }));

/** The address bar's words for a page of the app: `localhost:5173/pricing`. */
export const addressOf = (port: number | undefined, path: string): string => (port ? `localhost:${port}${path || '/'}` : path || '/');

/** What was typed in the address bar: a page of the app, or another server on this computer (its port). */
export function typedAddress(v: string): { path: string; port?: number } | undefined {
  const s = v.trim();
  if (!s) return undefined;
  const m = /^(?:https?:\/\/)?(?:localhost|127\.0\.0\.1|\[::1\]|0\.0\.0\.0)(?::(\d{1,5}))?(\/[^\s]*)?$/i.exec(s);
  if (m) {
    const port = m[1] ? Number(m[1]) : 80;
    if (port < 1 || port > 65535) return undefined;
    return { path: m[2] ?? '/', port };
  }
  if (/^https?:\/\//i.test(s) || /^[\w-]+(\.[\w-]+)+(:\d+)?(\/|$)/.test(s)) return undefined; // another computer
  return { path: s.startsWith('/') ? s : `/${s}` };
}

/** `390x844` → the size, or nothing (each side 200 to 4000, as the agent's sizes). */
export function sizeOf(v: string): { width: number; height: number } | undefined {
  const m = /^\s*(\d{3,4})\s*[x×*]\s*(\d{3,4})\s*$/i.exec(v);
  if (!m) return undefined;
  const width = Number(m[1]);
  const height = Number(m[2]);
  return width >= 200 && width <= 4000 && height >= 200 && height <= 4000 ? { width, height } : undefined;
}

// eslint-disable-next-line no-control-regex
const ANSI = /\x1b\[[0-?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b[@-Z\\-_]/g;
const URL_RE = /\bhttps?:\/\/(?:localhost|127\.0\.0\.1|0\.0\.0\.0|\[::1?\]):(\d{2,5})(\/[^\s'"<>`)]*)?/i;

/** Whether the app's output says where it listens yet (v1 runs.js urlIn): then the page can load. */
export function listening(text: string): boolean {
  const m = text.replace(ANSI, '').match(URL_RE);
  const port = m ? Number(m[1]) : 0;
  return port > 0 && port <= 65535;
}
