// "The open task's conversation scrolls randomly": what the reader did by hand (opened a fold, pressed a control) moves
// the view only as they asked, while output streams.
import { afterEach, expect, test, vi } from 'vitest';
import { holdMedia } from '../src/app/hold-view.ts';

const frames: FrameRequestCallback[] = [];
const flush = (): void => {
  for (const f of frames.splice(0)) f(0);
};
let roCb: ResizeObserverCallback | undefined;
afterEach(() => {
  vi.unstubAllGlobals();
  document.body.innerHTML = '';
  frames.length = 0;
  roCb = undefined;
});

/** A task page without scroll anchoring, a fake ResizeObserver the test drives, a scroll box with real clamps. */
function page(o: { scrollHeight: number; clientHeight: number; scrollTop: number }) {
  vi.stubGlobal('requestAnimationFrame', (f: FrameRequestCallback) => frames.push(f));
  vi.stubGlobal('cancelAnimationFrame', () => {});
  vi.stubGlobal('CSS', { supports: () => false, escape: (s: string) => s }); // WebKit: no overflow-anchor
  vi.stubGlobal(
    'ResizeObserver',
    class {
      constructor(cb: ResizeObserverCallback) {
        roCb = cb;
      }
      observe(): void {}
      unobserve(): void {}
      disconnect(): void {}
    },
  );
  const body = document.createElement('div');
  body.setAttribute('data-chat', '');
  const turns = document.createElement('div');
  turns.setAttribute('data-kit', 'turns');
  const dock = document.createElement('div');
  body.append(turns, dock);
  document.body.append(body);
  const m = { scrollHeight: o.scrollHeight, clientHeight: o.clientHeight, scrollTop: o.scrollTop };
  Object.defineProperty(body, 'scrollHeight', { get: () => m.scrollHeight });
  Object.defineProperty(body, 'clientHeight', { get: () => m.clientHeight });
  Object.defineProperty(body, 'clientWidth', { get: () => 790 });
  Object.defineProperty(body, 'scrollTop', {
    get: () => m.scrollTop,
    set: (v: number) => {
      m.scrollTop = Math.max(0, Math.min(Math.max(0, m.scrollHeight - m.clientHeight), v));
    },
  });
  body.getBoundingClientRect = () => ({ left: 0, right: 800, top: 0, bottom: m.clientHeight, width: 800, height: m.clientHeight }) as DOMRect;
  /** a turn whose box (relative to the view's top) the test moves by hand */
  const add = (id: string, top: number, bottom: number) => {
    const t = document.createElement('article');
    t.dataset['turn'] = id;
    const r = { top, bottom };
    t.getBoundingClientRect = () => ({ top: r.top, bottom: r.bottom }) as DOMRect;
    turns.append(t);
    return { el: t, r };
  };
  const resize = (target: Element, blockSize: number): void => {
    roCb?.([{ target, borderBoxSize: [{ blockSize }] } as unknown as ResizeObserverEntry], {} as ResizeObserver);
  };
  return { body, turns, dock, m, add, resize };
}

test('show_all_whose_output_comes_from_the_server_later_never_yanks_the_view_past_it_to_the_end', async () => {
  // following at the end; the reader presses "Show all N lines" on a step: the button goes busy, the whole output
  // arrives from the server ~100 ms later (runtime.fullOutput), long after byHand's two frames
  const p = page({ scrollHeight: 1500, clientHeight: 500, scrollTop: 1000 });
  const t1 = p.add('t1', -1000, 400);
  const btn = document.createElement('button');
  t1.el.append(btn);
  const held = holdMedia(p.body, p.dock);
  p.resize(p.turns, 1400);
  p.resize(p.body, 500);
  p.resize(p.dock, 100);
  flush();
  expect(held.following()).toBe(true);
  btn.dispatchEvent(new MouseEvent('click', { bubbles: true }));
  btn.setAttribute('aria-busy', 'true'); // Show all fetches (kit Button loading)
  await Promise.resolve();
  flush();
  flush(); // the click's two frames are over; the fetch is still out
  btn.removeAttribute('aria-busy'); // it came: busy ends as the output renders
  p.m.scrollHeight = 2100; // the whole output (600 px) lands under the button
  await Promise.resolve();
  p.resize(p.turns, 2000);
  // what the reader asked for is under the button: the view must not jump 600 px past it to the end
  expect(p.m.scrollTop).toBe(1000);
  held.stop();
});

test('clicking_copy_while_output_streams_keeps_following', () => {
  // following a streaming Chat turn (Tool calls: Show all, so one step's output lands as a 300 px chunk); the reader
  // clicks Copy on a code block in the answer above: not a fold, nothing of theirs grows
  const p = page({ scrollHeight: 1500, clientHeight: 500, scrollTop: 1000 });
  const t1 = p.add('t1', -1000, 400);
  t1.el.setAttribute('data-live', '');
  const copy = document.createElement('button');
  t1.el.append(copy);
  const held = holdMedia(p.body, p.dock);
  p.resize(p.turns, 1400);
  p.resize(p.body, 500);
  p.resize(p.dock, 100);
  flush();
  expect(held.following()).toBe(true);
  copy.dispatchEvent(new MouseEvent('click', { bubbles: true }));
  p.m.scrollHeight = 1800; // the agent's next tool output, in the same frame
  p.resize(p.turns, 1700);
  expect(held.following()).toBe(true);
  expect(p.m.scrollTop).toBe(1300);
  held.stop();
});
