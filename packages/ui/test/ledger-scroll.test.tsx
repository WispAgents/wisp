// Clicking or stepping to a turn in the ledger scrubber scrolls it into view and pauses hold-view following,
// including folded earlier days, already-open turns, stub growth after click, and virtualized (>200 turn) ledgers.
import { afterEach, describe, expect, test, vi } from 'vitest';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import { Ledger, type LedgerString } from '../src/app/Ledger.tsx';
import { holdMedia, type Held } from '../src/app/hold-view.ts';
import type { LedgerTurn } from '../src/app/ledger-model.ts';
import { VirtualList, type VirtualListScroll } from '../src/layout/VirtualList.tsx';

const DAY = 86_400_000;
const NOW = new Date(2026, 11, 8, 18, 0, 0).getTime();

const t = (k: LedgerString, vars?: Readonly<Record<string, string | number>>): string => (vars ? `${k}:${Object.values(vars).join(',')}` : k);

let dispose: (() => void) | undefined;
let held: Held | undefined;

afterEach(() => {
  held?.stop();
  held = undefined;
  dispose?.();
  dispose = undefined;
  vi.unstubAllGlobals();
  document.body.innerHTML = '';
});

function makeTurns(count: number, daysBack = 0): LedgerTurn[] {
  return Array.from({ length: count }, (_, i) => {
    const dayShift = daysBack > 0 && i < 10 ? daysBack * DAY : i < count / 2 ? DAY : 0;
    return {
      id: `t${i + 1}`,
      n: i + 1,
      at: NOW - dayShift - (count - i) * 60_000,
      hero: `Turn ${i + 1} done`,
      prompt: `Do step ${i + 1}`,
      outcome: 'done',
      files: [`src/f${i + 1}.ts`],
      shipped: false,
    };
  });
}

function mountLedgerInTaskBody(o: { count: number; daysBack?: number; initialOpen?: string; wireOnReveal?: boolean }) {
  let roCb: ResizeObserverCallback | undefined;
  class FakeRO {
    constructor(cb: ResizeObserverCallback) {
      roCb = cb;
    }
    observe(): void {}
    unobserve(): void {}
    disconnect(): void {}
  }
  vi.stubGlobal('ResizeObserver', FakeRO);
  vi.stubGlobal('CSS', { supports: () => true, escape: (s: string) => s });

  const body = document.createElement('div');
  body.setAttribute('data-kit', 'it-body');
  body.style.overflowY = 'auto';
  const turnsEl = document.createElement('div');
  turnsEl.setAttribute('data-kit', 'turns');
  const dock = document.createElement('div');
  dock.setAttribute('data-kit', 'it-dock');
  body.append(turnsEl, dock);
  document.body.append(body);

  const m = { scrollHeight: 4000, clientHeight: 600, scrollTop: 3400 };
  Object.defineProperty(body, 'scrollHeight', { get: () => m.scrollHeight });
  Object.defineProperty(body, 'clientHeight', { get: () => m.clientHeight });
  Object.defineProperty(body, 'scrollTop', {
    get: () => m.scrollTop,
    set: (v: number) => {
      m.scrollTop = Math.max(0, Math.min(Math.max(0, m.scrollHeight - m.clientHeight), v));
    },
  });
  body.getBoundingClientRect = () => ({ left: 0, right: 800, top: 0, bottom: m.clientHeight, width: 800, height: m.clientHeight }) as DOMRect;

  held = holdMedia(body, dock);
  held.toEnd();
  expect(held.following()).toBe(true);

  const turns = makeTurns(o.count, o.daysBack ?? 0);
  const [open, setOpen] = createSignal<string | undefined>(o.initialOpen);
  const scrolledTo: Array<{ id: string; opts: ScrollIntoViewOptions | boolean | undefined }> = [];

  // Simulate scrollIntoView moving the body scrollTop to the turn's position (above the current bottom view)
  const origScrollIntoView = Element.prototype.scrollIntoView;
  Element.prototype.scrollIntoView = function (this: Element, opts?: boolean | ScrollIntoViewOptions) {
    const id = this.getAttribute('data-ledger-turn') ?? '';
    scrolledTo.push({ id, opts });
    const num = Number(id.replace(/^t/, '')) || 1;
    // Place earlier turns proportionally higher up the 4000px container
    m.scrollTop = Math.max(0, Math.min(m.scrollHeight - m.clientHeight, (num - 1) * 40));
  };

  dispose = render(
    () => (
      <Ledger
        turns={turns}
        total={turns.length + 1}
        now={NOW}
        open={open()}
        onOpen={setOpen}
        {...(o.wireOnReveal !== false && { onReveal: () => held?.place(body.scrollTop, false) })}
        body={(id) => <article data-kit="turn" data-turn={id}>{`Body ${id}`}</article>}
        tail={
          <article data-kit="turn" data-turn="tail">
            Latest turn
          </article>
        }
        t={t}
        dayName={(d) => `Day ${d}`}
        clock={() => '12:00'}
        tools
      />
    ),
    turnsEl,
  );

  const scrub = turnsEl.querySelector<HTMLElement>('[data-kit="ledger-scrub"]')!;
  const track = turnsEl.querySelector<HTMLElement>('[data-kit="ledger-ticks"]')!;
  track.getBoundingClientRect = () => ({ left: 740, right: 800, top: 0, bottom: 600, width: 60, height: 600 }) as DOMRect;

  const clickTick = (index0: number): void => {
    const y = ((index0 + 0.5) / turns.length) * 600;
    scrub.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true, button: 0, clientY: y, pointerId: 1 }));
    scrub.dispatchEvent(new PointerEvent('pointerup', { bubbles: true, button: 0, clientY: y, pointerId: 1 }));
  };

  const emitResize = (target: Element, blockSize: number): void => {
    roCb?.([{ target, borderBoxSize: [{ blockSize }] } as unknown as ResizeObserverEntry], {} as ResizeObserver);
  };

  const cleanupProto = (): void => {
    Element.prototype.scrollIntoView = origScrollIntoView;
  };

  return { body, turnsEl, scrub, m, open, scrolledTo, clickTick, emitResize, cleanupProto };
}

describe('Ledger scrubber scroll + hold-view coordination', () => {
  test('clicking a turn on the scrubber while following at the bottom scrolls to it and stays put on scroll and stub growth', async () => {
    const ctx = mountLedgerInTaskBody({ count: 40 });
    try {
      // User is at the bottom (scrollTop = 3400, following = true) and clicks turn 5 (not in view)
      ctx.clickTick(4);
      await Promise.resolve();

      expect(ctx.open()).toBe('t5');
      expect(ctx.scrolledTo).toEqual([{ id: 't5', opts: { block: 'start', behavior: 'instant' } }]);
      expect(ctx.m.scrollTop).toBe(148);
      expect(held?.following()).toBe(false);

      // The async scroll event for the jump must NOT yank scrollTop back to the bottom
      ctx.body.dispatchEvent(new Event('scroll'));
      expect(ctx.m.scrollTop).toBe(148);
      expect(held?.following()).toBe(false);

      // Stub arrives from server later and grows turnsEl: must stay on t5, never yank to bottom
      ctx.m.scrollHeight = 5200;
      ctx.emitResize(ctx.turnsEl, 5100);
      expect(ctx.m.scrollTop).toBe(148);
      expect(held?.following()).toBe(false);
    } finally {
      ctx.cleanupProto();
    }
  });

  test('clicking an already-open turn on the scrubber when scrolled out of view still scrolls to it', async () => {
    const ctx = mountLedgerInTaskBody({ count: 40, initialOpen: 't10' });
    try {
      // Turn 10 is already open (pink tick), user is at bottom (scrollTop = 3400, following = true)
      ctx.clickTick(9);
      await Promise.resolve();

      expect(ctx.open()).toBe('t10');
      expect(ctx.scrolledTo).toEqual([{ id: 't10', opts: { block: 'start', behavior: 'instant' } }]);
      expect(ctx.m.scrollTop).toBe(348);
      expect(held?.following()).toBe(false);

      ctx.body.dispatchEvent(new Event('scroll'));
      expect(ctx.m.scrollTop).toBe(348);
    } finally {
      ctx.cleanupProto();
    }
  });

  test('clicking a turn in a folded earlier day expands that day and scrolls to the turn', async () => {
    const ctx = mountLedgerInTaskBody({ count: 40, daysBack: 4 });
    try {
      // Turn 2 is 4 days ago, initially folded into a day card (row not in DOM yet)
      expect(ctx.turnsEl.querySelector('[data-ledger-turn="t2"]')).toBeNull();

      ctx.clickTick(1);
      await Promise.resolve();

      expect(ctx.open()).toBe('t2');
      expect(ctx.turnsEl.querySelector('[data-ledger-turn="t2"]')).not.toBeNull();
      expect(ctx.scrolledTo).toEqual([{ id: 't2', opts: { block: 'start', behavior: 'instant' } }]);
      expect(ctx.m.scrollTop).toBe(28);
      expect(held?.following()).toBe(false);
    } finally {
      ctx.cleanupProto();
    }
  });

  test('scrubber click in a virtualized (>200 turn) ledger mounts an off-window turn and scrolls to it immediately', async () => {
    const ctx = mountLedgerInTaskBody({ count: 240 });
    try {
      // Turn 180 is far outside the initial VirtualList window at scrollTop=0
      expect(ctx.turnsEl.querySelector('[data-ledger-turn="t180"]')).toBeNull();

      ctx.clickTick(179);
      await Promise.resolve();

      expect(ctx.open()).toBe('t180');
      expect(ctx.turnsEl.querySelector('[data-ledger-turn="t180"]')).not.toBeNull();
      expect(ctx.scrolledTo).toEqual([{ id: 't180', opts: { block: 'start', behavior: 'instant' } }]);
      expect(held?.following()).toBe(false);

      ctx.body.dispatchEvent(new Event('scroll'));
      expect(held?.following()).toBe(false);
    } finally {
      ctx.cleanupProto();
    }
  });
  test('ArrowUp on scrubber and j/k keys in ledger scroll to the target turn and pause following', async () => {
    const ctx = mountLedgerInTaskBody({ count: 40 });
    try {
      ctx.scrub.dispatchEvent(new KeyboardEvent('keydown', { bubbles: true, cancelable: true, key: 'ArrowUp' }));
      await Promise.resolve();
      expect(ctx.open()).toBe('t40');
      expect(ctx.scrolledTo.at(-1)).toEqual({ id: 't40', opts: { block: 'start', behavior: 'instant' } });
      expect(held?.following()).toBe(false);

      // Re-engage following, then step with k in the ledger
      held?.toEnd();
      expect(held?.following()).toBe(true);
      const row40 = ctx.turnsEl.querySelector<HTMLElement>('[data-ledger-turn="t40"]')!;
      row40.dispatchEvent(new KeyboardEvent('keydown', { bubbles: true, cancelable: true, key: 'k' }));
      await Promise.resolve();
      expect(ctx.open()).toBe('t39');
      expect(ctx.scrolledTo.at(-1)).toEqual({ id: 't39', opts: { block: 'nearest', behavior: 'instant' } });
      expect(held?.following()).toBe(false);
    } finally {
      ctx.cleanupProto();
    }
  });
});

describe('VirtualList.scrollToIndex', () => {
  test('scrolls to an off-window index using OffsetIndex and mounts the row synchronously even with a tall measured row above', () => {
    let roCb: ResizeObserverCallback | undefined;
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
    const host = document.createElement('div');
    document.body.append(host);
    const items = Array.from({ length: 500 }, (_, i) => ({ id: `r${i}`, label: `Row ${i}` }));
    let ctrl: VirtualListScroll | undefined;
    dispose = render(
      () => (
        <VirtualList items={items} key={(r) => r.id} estimate={40} viewport={400} overscan={2} scrollRef={(c) => (ctrl = c)}>
          {(r) => <div data-row={r().id}>{r().label}</div>}
        </VirtualList>
      ),
      host,
    );
    // Simulate row 2 being a huge 2000px expanded turn (the old linear estimate would miss nearby rows completely)
    const row2 = host.querySelector('[data-row="r2"]')?.parentElement;
    expect(row2).not.toBeNull();
    roCb?.([{ target: row2!, borderBoxSize: [{ blockSize: 2000 }] } as unknown as ResizeObserverEntry], {} as ResizeObserver);

    expect(host.querySelector('[data-row="r300"]')).toBeNull();
    ctrl?.scrollToIndex(300);
    expect(host.querySelector('[data-row="r300"]')).not.toBeNull();
  });
});
