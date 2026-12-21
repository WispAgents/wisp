// Navigation mirrored in the URL (plan §4.6.4), so refresh, Back, a shared link and a phone
// notification land in the same state. encode/decode are pure; the History adapter is the only
// thing that touches `history`/`location`, and only `createNavigation` calls it.
//
//   /                         home            ?side=changes:<task> | shell:… | pr:… | view:<ext>
//   /task/<id>                a task          ?o=<kind>:<ext>[:<json params>]   (repeated, bottom first)
//                                             ?crew=<id>                        (the member picked on the rail)
//   /crew/<id>                a crew member   ?p=<json params>                  (a view's params)
//   /view/<ext>               a plugin view

import { NO_SIDE, initialNav, keptSide, navigate, pushes, sameNav, type Intent, type Main, type Nav, type Overlay, type Side } from './nav.ts';
import type { Scope } from './scope.ts';
import { signal, untracked, type Readable } from './signals.ts';
import type { CrewId, ExtensionId, Json, SessionId, Warn } from './types.ts';
import type { ViewRegistry } from './views.ts';

const EXT = /^[A-Za-z0-9][A-Za-z0-9._-]*$/;
const ID = /^\S+$/; // any id; the path segment is URI-encoded

function parseJson(s: string | null): Json | undefined {
  if (s === null) return null;
  try {
    return JSON.parse(s) as Json;
  } catch {
    return undefined;
  }
}

export function encodeNav(nav: Omit<Nav, 'layout'>): string {
  const q = new URLSearchParams();
  let path = '/';
  const m = nav.main;
  if (m.kind === 'task') {
    path = `/task/${encodeURIComponent(m.id)}`;
    if (nav.pick !== undefined) q.set('crew', nav.pick);
  } else if (m.kind === 'crew') path = `/crew/${encodeURIComponent(m.id)}`;
  else if (m.kind === 'view') {
    path = `/view/${m.id}`;
    if (m.params !== null) q.set('p', JSON.stringify(m.params));
  }
  const s = nav.side;
  if (s.kind === 'view') q.set('side', `view:${s.id}`);
  else if (s.kind !== 'none') q.set('side', `${s.kind}:${s.id}`);
  if (s.kind === 'changes' && s.file) q.set('file', s.file);
  for (const o of nav.overlays) q.append('o', o.params === null ? `${o.kind}:${o.id}` : `${o.kind}:${o.id}:${JSON.stringify(o.params)}`);
  const qs = q.toString();
  return qs ? `${path}?${qs}` : path;
}

function decodeMain(path: string, q: URLSearchParams): Main {
  const parts = path.split('/');
  if (parts.length !== 3) return { kind: 'home' };
  const [, kind, raw = ''] = parts;
  const id = safeDecode(raw);
  if (kind === 'task' && ID.test(id)) return { kind: 'task', id: id as SessionId };
  if (kind === 'crew' && ID.test(id)) return { kind: 'crew', id: id as CrewId };
  if (kind === 'view' && EXT.test(id)) {
    const params = parseJson(q.get('p'));
    if (params !== undefined) return { kind: 'view', id: id as ExtensionId, params };
  }
  return { kind: 'home' };
}

/** A file of the task's folder in the Changes side's file view: relative, no way out. */
function withFile(side: Side, file: string | null): Side {
  if (side.kind !== 'changes' || !file || file.startsWith('/') || file.split('/').includes('..')) return side;
  return { ...side, file };
}

function decodeSide(raw: string | null): Side {
  if (raw === null) return { kind: 'none' };
  const i = raw.indexOf(':');
  const kind = raw.slice(0, i);
  const id = raw.slice(i + 1);
  if (i < 0 || !ID.test(id)) return { kind: 'none' };
  if (kind === 'view') return EXT.test(id) ? { kind: 'view', id: id as ExtensionId } : { kind: 'none' };
  if (kind === 'task' || kind === 'changes' || kind === 'shell' || kind === 'pr' || kind === 'preview') return { kind, id: id as SessionId };
  return { kind: 'none' };
}

function decodeOverlay(raw: string): Overlay | undefined {
  const [kind, id, ...rest] = raw.split(':');
  if (kind !== 'viewer' && kind !== 'dialog' && kind !== 'sheet') return undefined;
  if (id === undefined || !EXT.test(id)) return undefined;
  const params = rest.length === 0 ? null : parseJson(rest.join(':'));
  return params === undefined ? undefined : { kind, id: id as ExtensionId, params };
}

function safeDecode(s: string): string {
  try {
    return decodeURIComponent(s);
  } catch {
    return '';
  }
}

/** Never throws: a broken or hostile URL lands on Home. */
export function decodeNav(url: string): Omit<Nav, 'layout'> {
  const qi = url.indexOf('?');
  const path = qi < 0 ? url : url.slice(0, qi);
  const q = new URLSearchParams(qi < 0 ? '' : url.slice(qi + 1));
  const overlays = q
    .getAll('o')
    .map(decodeOverlay)
    .filter((o): o is Overlay => o !== undefined);
  const main = decodeMain(path, q);
  const crew = q.get('crew');
  // a member's page is its own pick (navigate() sets it from main); a task carries the one it was opened under
  const pick = main.kind === 'task' && crew && ID.test(crew) ? (crew as CrewId) : undefined;
  return { main, side: withFile(decodeSide(q.get('side')), q.get('file')), overlays, ...(pick !== undefined && { pick }) };
}

// ---------- the history adapter ----------

export interface HistoryAdapter {
  /** the current location as `path?query` */
  read(): string;
  push(url: string): void;
  replace(url: string): void;
  /** the user moved through history (Back, Forward) */
  listen(fn: (url: string) => void): () => void;
}

/** The structural part of `window` the browser adapter needs; the app passes `window`. */
export interface WindowLike {
  location: { pathname: string; search: string };
  history: { pushState(data: unknown, unused: string, url?: string): void; replaceState(data: unknown, unused: string, url?: string): void };
  addEventListener(type: 'popstate', fn: () => void): void;
  removeEventListener(type: 'popstate', fn: () => void): void;
}

export function browserHistory(w: WindowLike): HistoryAdapter {
  return {
    read: () => w.location.pathname + w.location.search,
    push: (url) => w.history.pushState(null, '', url),
    replace: (url) => w.history.replaceState(null, '', url),
    listen(fn) {
      const on = (): void => fn(w.location.pathname + w.location.search);
      w.addEventListener('popstate', on);
      return () => w.removeEventListener('popstate', on);
    },
  };
}

/** For tests, the desktop shell before it has a URL bar, and server rendering. */
export function memoryHistory(start = '/'): HistoryAdapter & { readonly entries: readonly string[]; back(): void } {
  const entries = [start];
  let at = 0;
  const listeners = new Set<(url: string) => void>();
  return {
    get entries() {
      return entries.slice(0, at + 1);
    },
    read: () => entries[at] ?? '/',
    push(url) {
      entries.splice(at + 1, entries.length, url);
      at = entries.length - 1;
    },
    replace(url) {
      entries[at] = url;
    },
    listen(fn) {
      listeners.add(fn);
      return () => listeners.delete(fn);
    },
    back() {
      if (at === 0) return;
      at -= 1;
      for (const fn of listeners) fn(entries[at] ?? '/');
    },
  };
}

// ---------- the navigation store ----------

export interface Navigation {
  readonly nav: Readable<Nav>;
  navigate(intent: Intent): void;
  /** added 2026-11-18 (additive, docs/ux/2026-11-18-grid.md #8): the share link the page was opened with
   *  (`?share=<grid>/s/<id>`, the Grid's share page), once; undefined after, or when there was none */
  takeShare?(): string | undefined;
  /** added 2026-11-18 (additive, #8): whether a share link waits to be taken (a phone opens New task for it) */
  hasShare?(): boolean;
  /** added 2026-11-26 (additive): the id a share-sheet share was kept under (`?shared=<id>`: the installed web app's
   *  share target, @wisp/shell sw.ts), once; undefined after, or when there was none. Gone from the URL at start. */
  takeShared?(): string | undefined;
  /** added 2026-12-04 (additive, ADR-0165): wraps each write of what's open; the phone apps run it inside a page
   *  transition. Until `apply` runs, `nav()` already answers the new state, so a navigation right after builds on it. */
  setTransition?(fn: NavTransition | undefined): void;
  /** added 2026-12-04 (additive): a page that isn't a navigation of its own takes Back while it's up (a phone's New
   *  task over the list, App's `launcher`): `fn` answers true when it took it. The newest holder is asked first;
   *  the returned function lets go. A `back` intent asks them before it changes the nav. */
  holdBack?(fn: () => boolean): () => void;
  /** added 2026-12-04 (additive): offer Back to the holders (newest first); true when one took it. A phone's Back
   *  (Android's edge swipe, iOS's) calls this first, so it never leaves the app while a held page is up. */
  takeBack?(): boolean;
}

/** Writes `to` by calling `apply` exactly once, now or after the old page is captured (ADR-0165). */
export type NavTransition = (from: Nav, to: Nav, apply: () => void) => void;

// A Grid share link and nothing else: `http(s)://<host>/s/<16 characters>`, no user, path, query or fragment.
const SHARE_LINK = /^https?:\/\/[a-z0-9][a-z0-9.:-]*\/s\/[A-Za-z0-9_-]{16}$/i;

/** The share link a URL carries in `?share=` (docs/ux/2026-11-18-grid.md #8): only a Grid share link, which New task
 *  then holds as text for the person to send; any other value, and any other parameter, fills nothing. */
export function shareLinkOf(url: string): string | undefined {
  const qi = url.indexOf('?');
  if (qi < 0) return undefined;
  const v = (new URLSearchParams(url.slice(qi + 1)).get('share') ?? '').trim().replace(/\/$/, '');
  return SHARE_LINK.test(v) ? v : undefined;
}

/** The id the service worker kept a share-sheet share under (`?shared=<id>`, @wisp/shell sw.ts), as it came: the
 *  page's reader (apps/web shared.ts) checks it. Absent: undefined. */
export function sharedIdOf(url: string): string | undefined {
  const qi = url.indexOf('?');
  return qi < 0 ? undefined : (new URLSearchParams(url.slice(qi + 1)).get('shared') ?? undefined);
}

/** The URL without its `share` and `shared` parameters (taken at start, never kept in history). */
function withoutShare(url: string): string {
  const qi = url.indexOf('?');
  if (qi < 0) return url;
  const q = new URLSearchParams(url.slice(qi + 1));
  if (!q.has('share') && !q.has('shared')) return url;
  q.delete('share');
  q.delete('shared');
  const rest = q.toString();
  return rest ? `${url.slice(0, qi)}?${rest}` : url.slice(0, qi);
}

export interface NavigationOptions {
  scope: Scope;
  width: number;
  /** the width from which the window splits, asked at the start and at each resize (the phone apps: `phoneSplitAt` of the
   *  window's height); v1's 900 when absent. Additive (2026-12-06). */
  splitAt?: () => number;
  history?: HistoryAdapter;
  views?: ViewRegistry;
  warn?: Warn;
  onChange?: (url: string) => void;
  /** the page's own wisp: a task named by a bare id in a URL (`/task/<id>`, a link the CLI printed) is its. A function
   *  when it can change (Client.setHome): read at each URL. */
  home?: string | (() => string);
  /** the entity key of a task named by its bare id, when one is known (any peer's): an intent that opens a task by
   *  the id a list row carries lands on it, not on a blank page (owner, 2026-11-17: search, Home and the list each
   *  did). Else the home peer's, as for a URL. */
  taskKey?: (id: string) => string | undefined;
}

/** A bare session id in a decoded URL becomes the home peer's entity key (`<home>:<id>`), as the app's own
 *  navigation names it; one that names its peer is kept. Without a home, ids stay as they are. */
export function homed(nav: Omit<Nav, 'layout'>, home: string | undefined, taskKey?: (id: string) => string | undefined): Omit<Nav, 'layout'> {
  if (!home && !taskKey) return nav;
  const key = (id: string): SessionId => (id.includes(':') ? id : (taskKey?.(id) ?? (home ? `${home}:${id}` : id))) as SessionId;
  const main = nav.main.kind === 'task' ? { kind: 'task' as const, id: key(nav.main.id) } : nav.main;
  const side = nav.side.kind === 'task' || nav.side.kind === 'changes' || nav.side.kind === 'shell' || nav.side.kind === 'pr' || nav.side.kind === 'preview' ? { ...nav.side, id: key(nav.side.id) } : nav.side;
  return main === nav.main && side === nav.side ? nav : { ...nav, main, side };
}

/** Views a URL or an intent names must be registered: an unknown one lands on Home. */
function knownViews(nav: Omit<Nav, 'layout'>, views: ViewRegistry | undefined): Omit<Nav, 'layout'> {
  if (!views) return nav;
  const main = nav.main.kind === 'view' && !views.accepts('main', nav.main.id, nav.main.params) ? ({ kind: 'home' } as const) : nav.main;
  const side = nav.side.kind === 'view' && !views.accepts('side', nav.side.id, null) ? ({ kind: 'none' } as const) : nav.side;
  const overlays = nav.overlays.filter((o) => views.accepts('overlay', o.id, o.params));
  return { ...nav, main, side, overlays };
}

export function createNavigation(o: NavigationOptions): Navigation {
  const warn = o.warn ?? (() => {});
  const url0 = o.history?.read() ?? '/';
  const home = (): string | undefined => (typeof o.home === 'function' ? o.home() : o.home);
  const raw0 = decodeNav(url0);
  const decoded = knownViews(homed(raw0, home()), o.views);
  const side0 = keptSide(decoded.main, decoded.side);
  const start = side0 !== decoded.side ? { ...decoded, side: side0 } : decoded;
  const state = signal<Nav>({ ...initialNav(o.width, o.splitAt?.()), ...start, ...(start.main.kind === 'crew' && { pick: start.main.id }) });
  // a share link to carry into New task: taken once, and gone from the URL (a reload or a Back doesn't bring it again)
  let share = shareLinkOf(url0);
  let shared = sharedIdOf(url0);
  const clean0 = keptSide(raw0.main, raw0.side) !== raw0.side ? encodeNav(start) : withoutShare(url0);
  if (o.history && clean0 !== url0) o.history.replace(clean0);

  // a write waiting for its page transition to capture the old page (ADR-0165): what's open already, for whoever asks
  let pending: Nav | undefined;
  let latest: Nav = untracked(state);
  let applying = false;
  let transition: NavTransition | undefined;
  const current = (): Nav => pending ?? untracked(state);
  const commit = (next: Nav, push: boolean): void => {
    const cur = current();
    if (next === cur || sameNav(next, cur)) return;
    // the URL first: setting the state runs effects that may navigate again (the shell drops a pick the open task
    // isn't under), and their URL must land after this one, not under it
    const url = encodeNav(next);
    if (o.history && url !== o.history.read()) push ? o.history.push(url) : o.history.replace(url);
    o.onChange?.(url);
    latest = next;
    // no transition, or a navigation made while one writes (an effect following the write): straight in, so it lands
    // in the same new page
    if (!transition || applying) {
      pending = undefined;
      return void state(next);
    }
    // one waits to capture the old page: this joins it (the shell's follow-ups to a tap: a pick, Home's fix-ups)
    if (pending !== undefined) return void (pending = next);
    pending = next;
    transition(cur, next, () => {
      applying = true;
      try {
        pending = undefined;
        if (latest !== untracked(state)) state(latest);
      } finally {
        applying = false;
      }
    });
  };

  if (o.history) {
    const h = o.history;
    o.scope.add(h.listen((url) => commit(navigate(current(), { t: 'restore', to: knownViews(homed(decodeNav(url), home()), o.views) }), false)));
  }

  // pages that take Back while they're up (holdBack): asked newest first
  const holders: (() => boolean)[] = [];
  const takeBack = (): boolean => [...holders].reverse().some((fn) => fn());

  return {
    nav: () => {
      const s = state();
      return pending ?? s;
    },
    holdBack(fn) {
      holders.push(fn);
      return () => {
        const i = holders.lastIndexOf(fn);
        if (i >= 0) holders.splice(i, 1);
      };
    },
    takeBack,
    hasShare: () => share !== undefined,
    takeShare() {
      const link = share;
      share = undefined;
      return link;
    },
    takeShared() {
      const id = shared;
      shared = undefined;
      return id;
    },
    setTransition(fn) {
      transition = fn;
    },
    navigate(intent) {
      if (intent.t === 'back' && takeBack()) return;
      const cur = current();
      const next = homed(navigate(cur, intent.t === 'resize' && o.splitAt ? { ...intent, splitAt: o.splitAt() } : intent), home(), o.taskKey) as Nav;
      const checked = { ...next, ...knownViews(next, o.views) };
      if (!sameNav(checked, next)) warn(`navigation to an unregistered view`, intent);
      commit(sameNav(checked, cur) ? cur : checked, pushes(intent));
    },
  };
}
