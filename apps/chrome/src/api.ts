// Talking to wisp (ADR-0191 §2–4): pairing through its two open routes, then every call with this browser's own key
// (`x-wisp-key`), which opens only browser.* and stuff.save. Used by the service worker (pairing) and the composer.

import type { Attachment, Compose, StartArgs, Started, TaskCard } from './wire.ts';

export const DEFAULT_WISP = 'http://127.0.0.1:4477';

/** What the extension keeps (storage.local): wisp's address, and the key once paired. */
export interface Kept {
  readonly wisp: string;
  readonly key?: string;
  readonly pairId?: string;
}

/** What a wisp too old for wisp for Chrome answers its pairing: its edge refuses the extension's Origin, or it has no
 * pairing route. Said as what to do. */
export const OUTDATED = 'This wisp doesn’t have wisp for Chrome yet. Update wisp, then try again.';

/** What a wisp that has wisp for Chrome switched off answers, with where the switch is. */
export const OFF = 'wisp for Chrome is off. Turn it on in the app: Settings, Agents, wisp for Chrome.';

/** Whether an address is this computer's own. */
export const isHere = (wisp: string): boolean => /^https?:\/\/(127\.0\.0\.1|localhost|\[::1\])(:\d+)?$/.test(wisp);

/** `ada.grid.trywisp.dev`: an address without its scheme. */
export const hostOf = (wisp: string): string => wisp.replace(/^https?:\/\//, '');

/** Nothing answered: what that means, and what to do. */
export const unreachable = (wisp: string): string => (isHere(wisp) ? 'wisp isn’t running on this computer. Open the app, then try again.' : `Can’t reach ${hostOf(wisp)}. Check the connection, then try again.`);

export class WispError extends Error {
  readonly status: number;
  constructor(message: string, status: number) {
    super(message);
    this.status = status;
  }
}

type Fetch = (url: string, init: RequestInit) => Promise<Response>;

/** `http://host:port` from what was typed (a trailing `/`, a missing scheme); undefined when it's no address. */
export function wispAddress(typed: string): string | undefined {
  const s = typed.trim().replace(/\/+$/, '');
  // Chrome's URL takes a space for part of a name
  if (s === '' || /\s/.test(s)) return undefined;
  const withScheme = /^https?:\/\//i.test(s) ? s : `http://${s}`;
  try {
    const u = new URL(withScheme);
    return u.pathname === '/' && !u.search && !u.hash ? u.origin : undefined;
  } catch {
    return undefined;
  }
}

/** The error message wisp sent, else what went wrong in words. */
async function said(res: Response, what: string): Promise<string> {
  const text = await res.text().catch(() => '');
  try {
    const v = JSON.parse(text) as { error?: string | { message?: string } };
    const e = v.error;
    if (typeof e === 'string') return e;
    if (e && typeof e.message === 'string') return e.message;
  } catch {
    // not JSON
  }
  if (res.status === 403) return 'wisp refused: connect this browser again from the wisp button.';
  return `${what}: HTTP ${res.status}`;
}

export function client(kept: Kept, f: Fetch = (u, i) => globalThis.fetch(u, i)) {
  const base = kept.wisp;
  const keyed = (): Record<string, string> => (kept.key ? { 'x-wisp-key': kept.key } : {});
  const reach = async (url: string, init: RequestInit): Promise<Response> => {
    try {
      return await f(url, init);
    } catch {
      throw new WispError(unreachable(base), 0);
    }
  };

  async function cmd<T>(name: string, args: unknown, signal?: AbortSignal): Promise<T> {
    const res = await reach(`${base}/api/cmd`, {
      method: 'POST',
      headers: { 'content-type': 'application/json', 'idempotency-key': `chrome-${crypto.randomUUID()}`, ...keyed() },
      body: JSON.stringify({ cmd: name, args }),
      ...(signal && { signal }),
    });
    const text = await res.text();
    let v: { ok?: boolean; result?: T; error?: { message?: string } } = {};
    try {
      v = JSON.parse(text) as typeof v;
    } catch {
      // an HTML error page, a proxy's answer
    }
    if (v.ok === true) return v.result as T;
    throw new WispError(v.error?.message ?? (res.status === 403 ? 'wisp refused: connect this browser again from the wisp button.' : `${name}: HTTP ${res.status}`), res.status);
  }

  return {
    base,
    /** whether anything answers there: a refusal is an answer */
    async alive(): Promise<boolean> {
      try {
        await f(`${base}/api/health`, { method: 'GET', signal: AbortSignal.timeout(4000) });
        return true;
      } catch {
        return false;
      }
    },
    /** asks to pair: the request's id, the code wisp shows, and the secret that collects the key */
    async ask(name: string): Promise<{ id: string; code: string; secret: string }> {
      const res = await reach(`${base}/api/browser/pair`, { method: 'POST', headers: { 'content-type': 'application/json' }, body: JSON.stringify({ name }) });
      if (!res.ok) {
        const why = await said(res, 'Pairing');
        throw new WispError(res.status === 404 || why === 'forbidden origin' ? OUTDATED : /is off/.test(why) ? OFF : why, res.status);
      }
      return (await res.json()) as { id: string; code: string; secret: string };
    },
    /** where the request stands; waits up to 25 s for a change */
    async claim(id: string, secret: string, signal?: AbortSignal): Promise<{ state: string; key?: string; code?: string }> {
      const res = await reach(`${base}/api/browser/pair/${encodeURIComponent(id)}?wait=1`, { method: 'GET', headers: { 'x-wisp-pair-secret': secret }, ...(signal && { signal }) });
      if (res.status === 404) return { state: 'gone' };
      if (!res.ok) throw new WispError(await said(res, 'Pairing'), res.status);
      return (await res.json()) as { state: string; key?: string; code?: string };
    },
    /** this browser leaves wisp (Disconnect): its key stops working there at once */
    forget: (id: string): Promise<unknown> => cmd('browser.revoke', { id }),
    compose: (url: string): Promise<Compose> => cmd<Compose>('browser.compose', { url }),
    start: (a: StartArgs): Promise<Started> => cmd<Started>('browser.start', a),
    task: (id: string, after: string | undefined, signal?: AbortSignal): Promise<TaskCard> => cmd<TaskCard>('browser.task', after === undefined ? { id } : { id, after }, signal),
    /** a screenshot, through wisp.stuff's upload (stuff:save) */
    async upload(name: string, blob: Blob): Promise<Attachment> {
      const q = new URLSearchParams({ name, type: blob.type || 'image/png' });
      const res = await reach(`${base}/api/uploads?${q}`, { method: 'POST', headers: { 'content-type': 'application/octet-stream', ...keyed() }, body: blob });
      if (!res.ok) throw new WispError(await said(res, 'Upload'), res.status);
      const a = (await res.json()) as Attachment;
      return { id: a.id, name: a.name, mime: a.mime, size: a.size };
    },
  };
}

export type Client = ReturnType<typeof client>;
