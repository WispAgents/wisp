// The service worker on a fake Chrome and a fake wisp: screenshots, what the prompt box offers, and pairing.
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { PairView, ToWorker } from '../src/wire.ts';

const fake = vi.hoisted(() => {
  type Changed = (c: Record<string, { newValue?: unknown; oldValue?: unknown }>, area: string) => void;
  const changed: Changed[] = [];
  const area = (name: string, kept: Map<string, unknown>) => ({
    get: async (keys: string | string[]) => Object.fromEntries([keys].flat().flatMap((k) => (kept.has(k) ? [[k, kept.get(k)]] : []))),
    set: async (items: Record<string, unknown>) => {
      for (const [k, v] of Object.entries(items)) {
        const was = kept.get(k);
        kept.set(k, v);
        for (const f of changed) f({ [k]: { oldValue: was, newValue: v } }, name);
      }
    },
    remove: async (keys: string | string[]) => [keys].flat().forEach((k) => void kept.delete(k)),
  });
  const local = new Map<string, unknown>();
  const session = new Map<string, unknown>();
  const heard: ((m: unknown, sender: unknown, respond: (a: unknown) => void) => unknown)[] = [];
  const none = { addListener: () => undefined };
  Object.assign(globalThis, {
    chrome: {
      runtime: { onMessage: { addListener: (f: (typeof heard)[number]) => heard.push(f) }, onInstalled: none, onStartup: none },
      storage: { local: area('local', local), session: area('session', session), onChanged: { addListener: (f: Changed) => changed.push(f) } },
      contextMenus: { onClicked: none },
      commands: { onCommand: none },
    },
  });
  return { local, session, heard, chrome: (globalThis as unknown as { chrome: { storage: { local: { set: (v: unknown) => Promise<void> } } } }).chrome, say: (m: ToWorker) => heard.forEach((f) => f(m, {}, () => undefined)) };
});
import '../src/background.ts';

const ask = <T,>(m: ToWorker): Promise<T> => new Promise((done) => fake.heard.forEach((f) => f(m, { tab: { id: 1, windowId: 1 } }, done as (a: unknown) => void)));
const pair = (): PairView | undefined => fake.local.get('pair') as PairView | undefined;

describe('screenshots', () => {
  it('takes the page once, however many things were picked', async () => {
    const took = vi.fn(async () => 'data:image/png;base64,AA==');
    Object.assign((globalThis as unknown as { chrome: object }).chrome, { tabs: { captureVisibleTab: took } });
    vi.stubGlobal('createImageBitmap', async () => ({ width: 200, height: 100 }));
    const drawn: number[][] = [];
    vi.stubGlobal(
      'OffscreenCanvas',
      class {
        getContext = () => ({ drawImage: (_: unknown, ...at: number[]) => drawn.push(at.slice(0, 4)) });
        convertToBlob = async () => new Blob(['x']);
      },
    );
    const rects = [[0, 0, 10, 10], [20, 0, 10, 10], [40, 0, 10, 10]] as const;
    const pick = { id: 'a', kind: 'element', tag: 'b', text: '', selector: '', html: '', styles: '', shot: 'pick-1.png' };
    const k = await ask<string>({ t: 'compose', draft: { url: 'http://x/', title: '', picks: [pick] } });
    // the box asks before there's anything to give
    const images = ask<string[]>({ t: 'images', k });
    expect(await ask({ t: 'capture', k })).toBe(true);
    await ask({ t: 'crop', k, rects, dpr: 2 });
    expect(await images).toHaveLength(3);
    expect(took).toHaveBeenCalledTimes(1);
    expect(drawn).toEqual([[0, 0, 20, 20], [40, 0, 20, 20], [80, 0, 20, 20]]);
  });

  it('gives the box none when Chrome never takes the picture', async () => {
    vi.useFakeTimers();
    try {
      const pick = { id: 'a', kind: 'element', tag: 'b', text: '', selector: '', html: '', styles: '', shot: 'pick-1.png' };
      const k = await ask<string>({ t: 'compose', draft: { url: 'http://x/', title: '', picks: [pick] } });
      const images = ask<string[]>({ t: 'images', k });
      await vi.advanceTimersByTimeAsync(5000);
      expect(await images).toEqual([]);
    } finally {
      vi.useRealTimers();
    }
  });
});

describe('what the prompt box offers', () => {
  it('is asked for once, before the box opens, and again for another page or after a failure', async () => {
    fake.local.clear();
    fake.session.clear();
    await fake.chrome.storage.local.set({ key: 'K' });
    const asked: string[] = [];
    let down = false;
    vi.stubGlobal('fetch', async (_: string, init: RequestInit) => {
      asked.push((JSON.parse(String(init.body)) as { args: { url: string } }).args.url);
      if (down) throw new TypeError('Failed to fetch');
      return Response.json({ ok: true, result: { projects: [] } });
    });
    const [a, b] = await Promise.all([ask({ t: 'warm', url: 'http://a/' }), ask({ t: 'warm', url: 'http://a/' })]);
    expect([a, b, await ask({ t: 'warm', url: 'http://a/' })]).toEqual([{ projects: [] }, { projects: [] }, { projects: [] }]);
    expect(asked).toEqual(['http://a/']);
    down = true;
    expect(await ask({ t: 'warm', url: 'http://b/' })).toHaveProperty('error');
    down = false;
    expect(await ask({ t: 'warm', url: 'http://b/' })).toEqual({ projects: [] });
    expect(asked).toEqual(['http://a/', 'http://b/', 'http://b/']);
  });
});

describe('pairing', () => {
  let asked = 0;
  let allow: ((key: string) => void) | undefined;
  beforeEach(() => {
    asked = 0;
    fake.local.clear();
    fake.session.clear();
    vi.stubGlobal('fetch', (url: string, init: RequestInit) => {
      if (url.endsWith('/api/browser/pair')) {
        asked += 1;
        return Promise.resolve(Response.json({ id: `p${asked}`, code: `000${asked}`, secret: 's' }));
      }
      // it waits for the person at wisp, until it's told to stop
      return new Promise((done, fail) => {
        allow = (key) => done(Response.json({ state: 'paired', key }));
        init.signal?.addEventListener('abort', () => fail(new Error('aborted')));
      });
    });
  });

  it('asks again after Cancel, and says nothing of the wait it left', async () => {
    fake.say({ t: 'pair' });
    await vi.waitFor(() => expect(pair()).toMatchObject({ state: 'asking', code: '0001' }));
    await fake.chrome.storage.local.set({ pair: { state: 'none' } });
    await vi.waitFor(() => expect(fake.session.has('asking')).toBe(false));
    expect(pair()).toEqual({ state: 'none' });
    fake.say({ t: 'pair' });
    await vi.waitFor(() => expect(pair()).toMatchObject({ state: 'asking', code: '0002' }));
    // the popup opened again goes on with the same request
    fake.say({ t: 'pair', resume: true });
    await vi.waitFor(() => expect(allow).toBeDefined());
    allow?.('K');
    await vi.waitFor(() => expect(pair()).toEqual({ state: 'paired', id: 'p2' }));
    expect([asked, fake.local.get('key')]).toEqual([2, 'K']);
  });

  it('a refusal is news each time, so the popup’s button comes back', async () => {
    vi.stubGlobal('fetch', () => Promise.reject(new TypeError('Failed to fetch')));
    fake.say({ t: 'pair' });
    await vi.waitFor(() => expect(pair()).toMatchObject({ state: 'refused', why: 'wisp isn’t running on this computer. Open the app, then try again.' }));
    expect(pair()).toHaveProperty('at');
  });
});
