// The kept place restore (task-place.ts) after a hard reload, when the places store loads after the page's first frame:
// a scroll hold-view writes itself (pinning the end while the turns lay out) never cancels it; the reader's own wheel does.
import { afterEach, expect, test, vi } from 'vitest';
import { createRoot, createSignal } from 'solid-js';
import { useTaskPlace } from '../src/frame/task-place.ts';

const frames: FrameRequestCallback[] = [];
afterEach(() => {
  vi.unstubAllGlobals();
  document.body.innerHTML = '';
  frames.length = 0;
});

test('a_scroll_hold_view_wrote_itself_before_the_places_store_loaded_never_cancels_the_kept_place', async () => {
  vi.stubGlobal('requestAnimationFrame', (f: FrameRequestCallback) => frames.push(f));
  vi.stubGlobal('cancelAnimationFrame', () => {});
  let loaded!: () => void;
  const ready = new Promise<void>((r) => (loaded = r));
  // the kept place: reading t2, 40 px into it (Cards mode, so not the Chat default of the end)
  const [value, setValue] = createSignal<Record<string, unknown>>({});
  const store = { id: 'shell.places', value, set: () => {}, reset: () => {}, ready };
  const client = { plugin: () => ({ defineStore: () => store }) };
  const el = document.createElement('div');
  for (const id of ['t1', 't2', 't3']) {
    const t = document.createElement('article');
    t.dataset['turn'] = id;
    el.append(t);
  }
  document.body.append(el);
  const placed: number[] = [];
  const ctrl = { toEnd: vi.fn(), place: (top: number) => void placed.push(top), following: () => false };
  const api = createRoot(() =>
    useTaskPlace({
      shell: { client } as never,
      key: 'task-1' as never,
      onBack: undefined,
      chat: { chatMode: () => false } as never,
      built: () => true,
      turns: () => [{ id: 't1' }, { id: 't2' }, { id: 't3' }] as never,
      bodyEl: () => el,
      scrollCtrl: () => ctrl as never,
    }),
  );
  // the page's first frames: hold-view starts at the end of an empty page (following) and pins the end as the turns
  // lay out; that write fires a scroll event, the task page's onBodyScroll hears it
  el.dispatchEvent(new Event('scroll'));
  api.onBodyScroll({ currentTarget: el } as unknown as Event);
  // the persisted places finish loading, with this task's kept place
  setValue({ 'task-1': { end: false, turn: 't2', dy: 40, top: 640 } });
  loaded();
  await ready;
  await Promise.resolve();
  for (const f of frames.splice(0)) f(0);
  // the reader never touched the page: their kept place is put back
  expect(placed.length).toBe(1);
});

test('with_no_scroll_before_the_store_loads_the_kept_place_is_put_back', async () => {
  vi.stubGlobal('requestAnimationFrame', (f: FrameRequestCallback) => frames.push(f));
  vi.stubGlobal('cancelAnimationFrame', () => {});
  let loaded!: () => void;
  const ready = new Promise<void>((r) => (loaded = r));
  // the kept place: reading t2, 40 px into it (Cards mode, so not the Chat default of the end)
  const [value, setValue] = createSignal<Record<string, unknown>>({});
  const store = { id: 'shell.places', value, set: () => {}, reset: () => {}, ready };
  const client = { plugin: () => ({ defineStore: () => store }) };
  const el = document.createElement('div');
  for (const id of ['t1', 't2', 't3']) {
    const t = document.createElement('article');
    t.dataset['turn'] = id;
    el.append(t);
  }
  document.body.append(el);
  const placed: number[] = [];
  const ctrl = { toEnd: vi.fn(), place: (top: number) => void placed.push(top), following: () => false };
  const api = createRoot(() =>
    useTaskPlace({
      shell: { client } as never,
      key: 'task-1' as never,
      onBack: undefined,
      chat: { chatMode: () => false } as never,
      built: () => true,
      turns: () => [{ id: 't1' }, { id: 't2' }, { id: 't3' }] as never,
      bodyEl: () => el,
      scrollCtrl: () => ctrl as never,
    }),
  );
  // control: no scroll event before the store loads
  void api;
  // the persisted places finish loading, with this task's kept place
  setValue({ 'task-1': { end: false, turn: 't2', dy: 40, top: 640 } });
  loaded();
  await ready;
  await Promise.resolve();
  for (const f of frames.splice(0)) f(0);
  // the reader never touched the page: their kept place is put back
  expect(placed.length).toBe(1);
});

test('the_readers_own_wheel_before_the_places_store_loaded_keeps_them_where_they_went', async () => {
  vi.stubGlobal('requestAnimationFrame', (f: FrameRequestCallback) => frames.push(f));
  vi.stubGlobal('cancelAnimationFrame', () => {});
  let loaded!: () => void;
  const ready = new Promise<void>((r) => (loaded = r));
  // the kept place: reading t2, 40 px into it (Cards mode, so not the Chat default of the end)
  const [value, setValue] = createSignal<Record<string, unknown>>({});
  const store = { id: 'shell.places', value, set: () => {}, reset: () => {}, ready };
  const client = { plugin: () => ({ defineStore: () => store }) };
  const el = document.createElement('div');
  for (const id of ['t1', 't2', 't3']) {
    const t = document.createElement('article');
    t.dataset['turn'] = id;
    el.append(t);
  }
  document.body.append(el);
  const placed: number[] = [];
  const ctrl = { toEnd: vi.fn(), place: (top: number) => void placed.push(top), following: () => false };
  const api = createRoot(() =>
    useTaskPlace({
      shell: { client } as never,
      key: 'task-1' as never,
      onBack: undefined,
      chat: { chatMode: () => false } as never,
      built: () => true,
      turns: () => [{ id: 't1' }, { id: 't2' }, { id: 't3' }] as never,
      bodyEl: () => el,
      scrollCtrl: () => ctrl as never,
    }),
  );
  // the page's first frames: hold-view starts at the end of an empty page (following) and pins the end as the turns
  // lay out; that write fires a scroll event, the task page's onBodyScroll hears it
  el.dispatchEvent(new Event('wheel'));
  el.dispatchEvent(new Event('scroll'));
  api.onBodyScroll({ currentTarget: el } as unknown as Event);
  // the persisted places finish loading, with this task's kept place
  setValue({ 'task-1': { end: false, turn: 't2', dy: 40, top: 640 } });
  loaded();
  await ready;
  await Promise.resolve();
  for (const f of frames.splice(0)) f(0);
  // the reader moved the page first: it stays where they took it
  expect(placed.length).toBe(0);
});
