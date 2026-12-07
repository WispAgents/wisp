// A device's screen in the Design stage (ADR-0188): places reported as fractions of the screen as seen, touches as
// press/drag/release, Pin and Area as marks instead of touches, keys and text from the keyboard.
import { describe, expect, it } from 'vitest';
import { DeviceScreen, seenSize, type DeviceMark, type DevicePhase } from '../src/app/DeviceScreen.tsx';
import { mount } from './helpers.tsx';

const rect = { left: 100, top: 50, width: 200, height: 400, right: 300, bottom: 450, x: 100, y: 50, toJSON: () => ({}) } as DOMRect;
const ptr = (type: string, x: number, y: number): PointerEvent => {
  const e = new MouseEvent(type, { clientX: x, clientY: y, button: 0, bubbles: true, cancelable: true }) as unknown as PointerEvent;
  Object.defineProperty(e, 'pointerId', { value: 1 });
  return e;
};

function screen(tool?: 'pin' | 'area') {
  const touches: [DevicePhase, number, number][] = [];
  const marks: DeviceMark[] = [];
  const keys: string[] = [];
  const texts: string[] = [];
  const host = mount(() => (
    <DeviceScreen
      src="/api/devices/ios:A/stream"
      width={1206}
      height={2622}
      turn={0}
      tool={tool}
      label="iPhone screen"
      onTouch={(p, x, y) => touches.push([p, x, y])}
      onScroll={() => {}}
      onKey={(k) => keys.push(k)}
      onText={(t) => texts.push(t)}
      onMark={(m) => marks.push(m)}
    />
  ));
  const el = host.querySelector<HTMLElement>('[data-kit="dv-screen"]')!;
  el.getBoundingClientRect = () => rect;
  el.setPointerCapture = () => {};
  return { el, touches, marks, keys, texts };
}

describe('DeviceScreen', () => {
  it('a turned frame shows its sides swapped', () => {
    expect(seenSize(1206, 2622, 90)).toEqual({ w: 2622, h: 1206 });
    expect(seenSize(1206, 2622, 180)).toEqual({ w: 1206, h: 2622 });
  });

  it('a press, a drag and a release are touches at fractions of the screen', () => {
    const s = screen();
    s.el.dispatchEvent(ptr('pointerdown', 200, 250));
    s.el.dispatchEvent(ptr('pointerup', 300, 450));
    expect(s.touches[0]).toEqual(['begin', 0.5, 0.5]);
    expect(s.touches.at(-1)).toEqual(['end', 1, 1]);
    expect(s.marks).toEqual([]);
  });

  it('with Pin a click is a mark, not a touch; with Area a drag is a box', () => {
    const p = screen('pin');
    p.el.dispatchEvent(ptr('pointerdown', 150, 150));
    p.el.dispatchEvent(ptr('pointerup', 150, 150));
    expect(p.touches).toEqual([]);
    expect(p.marks).toEqual([{ kind: 'pin', x: 0.25, y: 0.25, w: 0, h: 0 }]);
    const a = screen('area');
    a.el.dispatchEvent(ptr('pointerdown', 300, 450));
    a.el.dispatchEvent(ptr('pointermove', 200, 250));
    a.el.dispatchEvent(ptr('pointerup', 100, 50));
    expect(a.marks).toEqual([{ kind: 'area', x: 0, y: 0, w: 1, h: 1 }]);
  });

  it('named keys go as keys, characters as text, shortcuts stay the browser\'s', () => {
    const s = screen();
    for (const key of ['a', 'Enter', 'Backspace']) s.el.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true }));
    s.el.dispatchEvent(new KeyboardEvent('keydown', { key: 'c', metaKey: true, bubbles: true }));
    expect(s.texts).toEqual(['a']);
    expect(s.keys).toEqual(['Enter', 'Backspace']);
  });

  it("draws the notes made on it over the screen, each with its box and number", () => {
    const host = mount(() => (
      <DeviceScreen
        src="/api/devices/ios:A/stream"
        width={1206}
        height={2622}
        turn={0}
        label="iPhone screen"
        marks={[
          { n: 1, state: 'draft', box: 'element', x: 0.1, y: 0.2, w: 0.5, h: 0.05 },
          { n: 2, state: 'done', box: undefined, x: 0, y: 0, w: 1, h: 1 },
        ]}
        onTouch={() => {}}
        onScroll={() => {}}
        onKey={() => {}}
        onText={() => {}}
        onMark={() => {}}
      />
    ));
    const boxes = host.querySelectorAll<HTMLElement>('[data-kit="dv-mark"]');
    const nums = [...host.querySelectorAll<HTMLElement>('[data-kit="dv-mark-n"]')];
    expect(boxes.length).toBe(1);
    expect(boxes[0]!.dataset['kind']).toBe('element');
    expect(boxes[0]!.style.getPropertyValue('--dv-l')).toBe('10.00%');
    expect(boxes[0]!.style.getPropertyValue('--dv-aw')).toBe('50.00%');
    expect(nums.map((n) => [n.textContent, n.dataset['state']])).toEqual([['1', 'draft'], ['✓', 'done']]);
    // its number sits at the box's top right
    expect(nums[0]!.style.getPropertyValue('--dv-l')).toBe('60.00%');
  });
});
