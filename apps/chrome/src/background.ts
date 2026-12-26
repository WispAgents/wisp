// The service worker: the ways in (toolbar popup, ⌥⇧W, right-click), the picker's screenshots, the composer's draft,
// and pairing, which outlives the popup (its long poll runs here; storage.local `pair` is what the popup shows).

import { DEFAULT_WISP, WispError, client, type Kept } from './api.ts';
import { ext, type Tab } from './chrome.ts';
import { cropBox } from './geometry.ts';
import type { Compose, Draft, PairView, PickMode, ToPage, ToWorker } from './wire.ts';

const chrome = ext();
const PAIR_FOR_MS = 10 * 60_000;
const WARM_FOR_MS = 60_000;
const IMAGES_WITHIN_MS = 5000;

export async function kept(): Promise<Kept> {
  const v = await chrome.storage.local.get(['wisp', 'key', 'pairId']);
  const wisp = typeof v['wisp'] === 'string' && v['wisp'] !== '' ? v['wisp'] : DEFAULT_WISP;
  return { wisp, ...(typeof v['key'] === 'string' && { key: v['key'] }), ...(typeof v['pairId'] === 'string' && { pairId: v['pairId'] }) };
}

const show = (pair: PairView): Promise<void> => chrome.storage.local.set({ pair });

/** The picker in this tab: injected on demand (activeTab: the press that brought us here granted it). */
async function point(tab: Tab | undefined, mode: PickMode): Promise<void> {
  if (tab?.id === undefined || !/^https?:|^file:/.test(tab.url ?? 'http:')) return;
  if (tab.url) void warm(tab.url).catch(() => undefined);
  await chrome.scripting.executeScript({ target: { tabId: tab.id }, files: ['content.js'] });
  const msg: ToPage = { t: 'pick', mode };
  await chrome.tabs.sendMessage(tab.id, msg, { frameId: 0 });
}

/** A right-clicked selection goes straight to the composer, as a text pick. */
async function askAboutText(tab: Tab | undefined, text: string): Promise<void> {
  if (tab?.id === undefined) return;
  if (tab.url) void warm(tab.url).catch(() => undefined);
  await chrome.scripting.executeScript({ target: { tabId: tab.id }, files: ['content.js'] });
  const draft: Draft = {
    url: tab.url ?? '',
    title: tab.title ?? '',
    picks: [{ id: crypto.randomUUID(), kind: 'text', tag: '', text: text.slice(0, 2000), selector: '', html: '', styles: '', shot: '' }],
  };
  const k = await keep(draft);
  const msg: ToPage = { t: 'open', k };
  await chrome.tabs.sendMessage(tab.id, msg, { frameId: 0 });
}

interface Warm {
  readonly of: string;
  readonly at: number;
  readonly got: Compose;
}
let warming: { readonly of: string; readonly got: Promise<Compose> } | undefined;

/** The projects and agents for a page, asked for when the popup opens or the picker starts, so the prompt box has them when
 *  it opens. Kept a minute, in storage.session: Chrome stops an idle worker sooner than that. */
async function warm(url: string): Promise<Compose> {
  const k = await kept();
  if (!k.key) throw new WispError('This browser isn’t connected to wisp.', 403);
  const of = `${k.wisp} ${k.key} ${url}`;
  if (warming?.of === of) return warming.got;
  const ask = async (): Promise<Compose> => {
    const had = (await chrome.storage.session.get('warm'))['warm'] as Warm | undefined;
    if (had?.of === of && Date.now() - had.at < WARM_FOR_MS) return had.got;
    const got = await client(k).compose(url);
    await chrome.storage.session.set({ warm: { of, at: Date.now(), got } satisfies Warm });
    return got;
  };
  const mine = {
    of,
    got: ask().finally(() => {
      if (warming === mine) warming = undefined;
    }),
  };
  warming = mine;
  return mine.got;
}

/** The screenshots of a draft whose prompt box is already open: it asks for them, and gets none if they take too long. */
interface Shots {
  page?: string;
  readonly images: Promise<string[]>;
  readonly give: (images: string[]) => void;
}
const shots = new Map<string, Shots>();

function expectShots(k: string): void {
  let give!: (images: string[]) => void;
  const images = new Promise<string[]>((r) => (give = r));
  shots.set(k, { images, give });
  setTimeout(() => give([]), IMAGES_WITHIN_MS);
}

/** The visible tab, taken once however many things were picked: Chrome allows two a second. */
async function capture(tab: Tab, k: string): Promise<boolean> {
  const page = await chrome.tabs.captureVisibleTab(tab.windowId, { format: 'png' });
  const s = shots.get(k);
  if (s) s.page = page;
  return s !== undefined;
}

/** Cuts each of `rects` (CSS px) from the capture, at the screen's scale. */
async function cut(k: string, rects: readonly (readonly [number, number, number, number])[], dpr: number): Promise<void> {
  const s = shots.get(k);
  s?.give(s.page && rects.length ? await crops(s.page, rects, dpr).catch(() => []) : []);
}

async function crops(url: string, rects: readonly (readonly [number, number, number, number])[], dpr: number): Promise<string[]> {
  const img = await createImageBitmap(await (await fetch(url)).blob());
  return Promise.all(rects.map((rect) => crop(url, img, rect, dpr)));
}

async function crop(url: string, img: ImageBitmap, rect: readonly [number, number, number, number], dpr: number): Promise<string> {
  const [x, y, w, h] = cropBox(rect, dpr, img.width, img.height);
  const canvas = new OffscreenCanvas(w, h);
  const g = canvas.getContext('2d');
  if (!g) return url;
  g.drawImage(img, x, y, w, h, 0, 0, w, h);
  const blob = await canvas.convertToBlob({ type: 'image/png' });
  const bytes = new Uint8Array(await blob.arrayBuffer());
  let bin = '';
  for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  return `data:image/png;base64,${btoa(bin)}`;
}

/** The draft, by a one-time name the composer's frame asks for (storage.session: gone with the browser). */
async function keep(draft: Draft): Promise<string> {
  const k = crypto.randomUUID();
  if (draft.picks.some((p) => p.shot)) expectShots(k);
  await chrome.storage.session.set({ [`draft:${k}`]: draft });
  return k;
}

let pairing: { readonly done: Promise<void>; readonly stop: AbortController } | undefined;

interface Asking {
  readonly id: string;
  readonly code: string;
  readonly secret: string;
  readonly until: number;
}

/** Asks wisp to pair (or, `resume`, goes on waiting on the request a stopped worker left), then waits for the person
 *  at wisp to allow it, 10 minutes at most. The request's secret sits in storage.session, never on disk. Asking again, or
 *  Cancel in the popup, ends the wait there was: what's shown is then somebody else's to say. */
function pair(resume = false): Promise<void> {
  if (resume && pairing) return pairing.done;
  pairing?.stop.abort();
  const stop = new AbortController();
  const done = wait(resume, stop).finally(() => {
    if (pairing?.stop === stop) pairing = undefined;
  });
  pairing = { done, stop };
  return done;
}

async function wait(resume: boolean, stop: AbortController): Promise<void> {
  const says = async (v: PairView): Promise<void> => {
    if (!stop.signal.aborted) await show(v);
  };
  try {
    const c = client(await kept());
    let a = (await chrome.storage.session.get('asking'))['asking'] as Asking | undefined;
    if (!resume || !a) {
      const asked = await c.ask(`Chrome on ${navigator.platform || 'this computer'}`);
      if (stop.signal.aborted) return;
      a = { ...asked, until: Date.now() + PAIR_FOR_MS };
      await chrome.storage.session.set({ asking: a });
      await show({ state: 'asking', id: a.id, code: a.code });
    }
    while (Date.now() < a.until) {
      const r = await c.claim(a.id, a.secret, stop.signal);
      if (stop.signal.aborted) return;
      if (r.state === 'paired' && r.key) {
        await chrome.storage.local.set({ key: r.key, pairId: a.id });
        return await show({ state: 'paired', id: a.id });
      }
      if (r.state === 'denied') return await show({ state: 'refused', why: 'wisp said no.', at: Date.now() });
      if (r.state === 'expired' || r.state === 'gone') break;
    }
    await says({ state: 'refused', why: 'The request ran out. Ask again.', at: Date.now() });
  } catch (e) {
    await says({ state: 'refused', why: e instanceof WispError ? e.message : String(e), at: Date.now() });
  } finally {
    if (!stop.signal.aborted) await chrome.storage.session.remove('asking');
  }
}

// Cancel in the popup puts `none` where `asking` was
chrome.storage.onChanged.addListener((changes) => {
  const [was, now] = [changes['pair']?.oldValue, changes['pair']?.newValue] as (PairView | undefined)[];
  if (was?.state !== 'asking' || now?.state !== 'none') return;
  pairing?.stop.abort();
  void chrome.storage.session.remove('asking');
});

/** Disconnect: wisp forgets this browser first (best effort: wisp may be down; Settings → Chrome still lists it then),
 *  then the key goes from Chrome. */
async function unpair(): Promise<void> {
  const k = await kept();
  if (k.key && k.pairId) await client(k).forget(k.pairId).catch(() => undefined);
  await chrome.storage.local.remove(['key', 'pairId']);
  await show({ state: 'none' });
}

chrome.runtime.onInstalled.addListener(() => {
  void chrome.contextMenus.removeAll().then(() => {
    chrome.contextMenus.create({ id: 'point', title: 'Point at something for wisp', contexts: ['page', 'image', 'link', 'video'] });
    chrome.contextMenus.create({ id: 'text', title: 'Ask wisp about “%s”', contexts: ['selection'] });
  });
});

chrome.contextMenus.onClicked.addListener((info, tab) => {
  if (info.menuItemId === 'text' && info.selectionText) void askAboutText(tab, info.selectionText);
  else void point(tab, 'point');
});

chrome.commands.onCommand.addListener((command, tab) => {
  if (command === 'point') void point(tab, 'point');
});

chrome.runtime.onMessage.addListener((raw, sender, respond) => {
  const msg = raw as ToWorker;
  const answer = (p: Promise<unknown>): true => {
    p.then(respond, (e: unknown) => respond({ error: e instanceof Error ? e.message : String(e) }));
    return true;
  };
  switch (msg.t) {
    case 'point':
      return answer(chrome.tabs.query({ active: true, currentWindow: true }).then(([tab]) => point(tab, msg.mode)));
    case 'capture':
      return sender.tab ? answer(capture(sender.tab, msg.k)) : undefined;
    case 'crop':
      return answer(cut(msg.k, msg.rects, msg.dpr));
    case 'images':
      return answer(Promise.resolve(shots.get(msg.k)?.images ?? []).finally(() => shots.delete(msg.k)));
    case 'warm':
      return answer(warm(msg.url));
    case 'compose':
      return answer(keep(msg.draft));
    case 'draft':
      return answer(
        chrome.storage.session.get(`draft:${msg.k}`).then(async (v) => {
          await chrome.storage.session.remove(`draft:${msg.k}`);
          return v[`draft:${msg.k}`] ?? null;
        }),
      );
    case 'frame': {
      // the composer's frame speaks to the page it sits on through here: never window.postMessage
      const id = sender.tab?.id;
      if (id === undefined) return undefined;
      const out: ToPage = { t: 'frame', frame: msg.frame };
      return answer(chrome.tabs.sendMessage(id, out, { frameId: 0 }));
    }
    case 'pair':
      void pair(msg.resume === true);
      return answer(Promise.resolve(true));
    case 'unpair':
      return answer(unpair());
    default:
      return undefined;
  }
});

// a pairing in flight when Chrome closed can't be collected (its secret was in storage.session)
chrome.runtime.onStartup.addListener(() => {
  void chrome.storage.local.get('pair').then((v) => {
    const p = v['pair'] as PairView | undefined;
    if (p?.state === 'asking') void show({ state: 'refused', why: 'Chrome restarted. Ask again.' });
  });
});
