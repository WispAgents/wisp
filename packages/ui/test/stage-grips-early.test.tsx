// ADR-0216: the grips' drag is loaded after the first screen. A press that comes before it drags from where it was
// pressed once it lands; one let go before that starts nothing (no stage stuck resizing).
import { beforeEach, describe, expect, test, vi } from 'vitest';

const press = (el: EventTarget, type: string, x: number): void =>
  void el.dispatchEvent(new PointerEvent(type, { bubbles: true, cancelable: true, clientX: x, button: 0, pointerId: 1, isPrimary: true }));

// a fresh module graph each test: the drag not loaded yet, as on the first screen
async function stage(list: (px: number, done: boolean) => void) {
  const { Stage } = await import('../src/index.ts');
  const { mount } = await import('./helpers.tsx');
  const { gripDrag } = await import('../src/app/grip-drag-load.ts');
  const host = mount(() => <Stage layout="split" page="main" head={<span />} list={<span />} main={<span />} gripLabel="Resize the task list" listWidth={400} onListResize={list} />);
  const grip = host.querySelector('[data-kit="split-grip"]');
  if (!grip) throw new Error('no grip');
  return { host, grip, gripDrag };
}

describe('a grip pressed before its drag is loaded', () => {
  beforeEach(() => vi.resetModules());

  test('drags_from_where_it_was_pressed_once_it_lands', async () => {
    const got: [number, boolean][] = [];
    const { host, grip, gripDrag } = await stage((px, done) => void got.push([px, done]));
    expect(gripDrag.ready()).toBeUndefined();
    press(grip, 'pointerdown', 404);
    await gripDrag.load();
    await Promise.resolve();
    expect(host.querySelector('[data-kit="stage"]')?.hasAttribute('data-resizing')).toBe(true);
    press(window, 'pointermove', 424);
    press(window, 'pointerup', 434);
    expect(got).toEqual([
      [420, false],
      [430, true],
    ]);
  });

  test('let_go_before_it_lands_starts_nothing', async () => {
    const got: [number, boolean][] = [];
    const { host, grip, gripDrag } = await stage((px, done) => void got.push([px, done]));
    press(grip, 'pointerdown', 404);
    press(window, 'pointerup', 404);
    await gripDrag.load();
    await Promise.resolve();
    expect(host.querySelector('[data-kit="stage"]')?.hasAttribute('data-resizing')).toBe(false);
    press(window, 'pointerup', 500);
    expect(got).toEqual([]);
  });
});
