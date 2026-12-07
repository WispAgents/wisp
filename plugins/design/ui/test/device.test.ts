import { describe, expect, test } from 'vitest';
import type { AxNode } from '../src/commands.ts';
import { axAt, axInside, axName, axScreen, deviceMarks, deviceNote, screenTurnOf, type DeviceNoteSeen } from '../src/device.ts';
import { pinOf, whereOf } from '../src/model.ts';

// a slice of a real `devices.ui` answer (Safari, landscape: points as seen)
const TREE: readonly AxNode[] = [
  {
    type: 'Application',
    AXLabel: 'Safari',
    frame: { x: 0, y: 0, width: 874, height: 402 },
    children: [
      { type: 'Button', AXLabel: 'Back', AXUniqueId: 'BackButton', frame: { x: 72, y: 10, width: 44, height: 44 } },
      { type: 'Button', AXLabel: 'Address', AXValue: 'example.com', frame: { x: 278, y: 10, width: 317, height: 44 } },
      { type: 'Button', AXLabel: 'Reload Page', AXUniqueId: 'ReloadButton', frame: { x: 557, y: 10, width: 30, height: 44 } },
      { type: 'StaticText', AXLabel: 'This domain is for use in documentation examples.', frame: { x: 237, y: 229, width: 400, height: 72 } },
    ],
  },
];
const IPHONE = { name: 'iPhone 17', os: 'iOS 27.2' };

describe('a device screen as its accessibility tree', () => {
  test('the screen is the application frame, in points as seen', () => {
    expect(axScreen(TREE)).toEqual({ width: 874, height: 402 });
    expect(axScreen([])).toBeUndefined();
  });
  test('the element under a point is the smallest that holds it, never the app', () => {
    expect(axAt(TREE, 570, 30)?.AXLabel).toBe('Reload Page');
    expect(axAt(TREE, 300, 30)?.AXLabel).toBe('Address');
    expect(axAt(TREE, 10, 380)).toBeUndefined();
  });
  test('an element is named by its type and label, or value', () => {
    expect(axName({ type: 'Button', AXLabel: 'Back' })).toBe('Button "Back"');
    expect(axName({ type: 'TextField', AXValue: '  hi\n there ' })).toBe('TextField "hi there"');
    expect(axName({ type: 'Image' })).toBe('Image');
    // Android's Compose: the clickable node has no words, its child does
    expect(axName({ type: 'View', children: [{ type: 'TextView', AXLabel: 'Add files' }] })).toBe('View "Add files"');
  });
  test('an area holds the labelled elements wholly inside it', () => {
    expect(axInside(TREE, { x: 50, y: 0, w: 600, h: 60 })).toEqual(['Button "Reload Page"', 'Button "Back"', 'Button "Address"']);
  });
});

describe('a note made on a device', () => {
  const screen = { width: 874, height: 402 };
  test('a pin becomes an element note the stage reads like a page note', () => {
    const msg = deviceNote('pin', { x: 570 / 874, y: 30 / 402, w: 0, h: 0 }, screen, TREE, IPHONE);
    const p = pinOf(msg, 1, 'a', 0);
    expect(p).toMatchObject({ kind: 'element', tag: 'Button', text: 'Reload Page', selector: 'ReloadButton', page: 'iPhone 17 · iOS 27.2', viewport: { width: 874, height: 402 }, rect: { x: 557, y: 10, w: 30, h: 44 } });
    expect(p && whereOf(p)).toBe('Button "Reload Page"');
  });
  test('a pin on nothing keeps the point', () => {
    const p = pinOf(deviceNote('pin', { x: 0.01, y: 0.95, w: 0, h: 0 }, screen, TREE, IPHONE), 1, 'a', 0);
    expect(p).toMatchObject({ kind: 'element', rect: { x: 9, y: 382, w: 0, h: 0 } });
    expect(p?.tag).toBeUndefined();
  });
  test('an area keeps its box in points and what it holds; a shot is the whole screen with its picture', () => {
    const a = pinOf(deviceNote('area', { x: 50 / 874, y: 0, w: 600 / 874, h: 60 / 402 }, screen, TREE, IPHONE), 2, 'b', 0);
    expect(a).toMatchObject({ kind: 'area', rect: { x: 50, y: 0, w: 600, h: 60 }, inside: ['Button "Reload Page"', 'Button "Back"', 'Button "Address"'] });
    const png = 'data:image/png;base64,iVBORw0KGgo=';
    const s = pinOf(deviceNote('shot', { x: 0, y: 0, w: 1, h: 1 }, screen, undefined, IPHONE, png), 3, 'c', 0);
    expect(s).toMatchObject({ kind: 'shot', rect: { x: 0, y: 0, w: 874, h: 402 }, shot: png });
  });
});

// The open gap after ADR-0188 shipped: a note made on a device showed in the list beside the chat but not on the
// screen. These are the marks the stage draws back over it.
describe('deviceMarks', () => {
  const where = 'iPhone 17 · iOS 27.2';
  const upright = { width: 402, height: 874 };
  const sideways = { width: 874, height: 402 };
  const note = (p: Partial<DeviceNoteSeen>): DeviceNoteSeen => ({ n: 1, state: 'draft', kind: 'element', page: where, rect: { x: 0, y: 0, w: 0, h: 0 }, viewport: upright, ...p });

  test('a note on this device is drawn where it was made, as fractions of the screen', () => {
    const [m] = deviceMarks([note({ rect: { x: 40.2, y: 87.4, w: 201, h: 43.7 } })], where, 0, upright);
    expect(m).toMatchObject({ n: 1, state: 'draft', box: 'element' });
    expect(m!.x).toBeCloseTo(0.1);
    expect(m!.y).toBeCloseTo(0.1);
    expect(m!.w).toBeCloseTo(0.5);
    expect(m!.h).toBeCloseTo(0.05);
  });

  test("another device's notes, the page's notes and old notes with no screen size aren't drawn", () => {
    const notes = [note({ n: 1, page: 'Pixel 9 · Android 16' }), note({ n: 2, page: '/pricing' }), note({ n: 3, viewport: undefined }), note({ n: 4 })];
    expect(deviceMarks(notes, where, 0, upright).map((m) => m.n)).toEqual([4]);
  });

  test('a note is drawn only with the device turned as it was when the note was made (upside down is not upright)', () => {
    // seen in the real app: two Rotates turned the device upside down, and the upright notes were drawn where the
    // upright screen had them, over other icons
    const notes = [note({ n: 1 }), note({ n: 2, viewport: sideways, turn: 90 }), note({ n: 3, viewport: sideways, turn: -90 })];
    expect(deviceMarks(notes, where, 0, upright).map((m) => m.n)).toEqual([1]);
    expect(deviceMarks(notes, where, 180, upright).map((m) => m.n)).toEqual([]);
    expect(deviceMarks(notes, where, 90, sideways).map((m) => m.n)).toEqual([2]);
    expect(deviceMarks(notes, where, 270, sideways).map((m) => m.n)).toEqual([3]);
    expect(deviceMarks(notes, where, -360, upright).map((m) => m.n)).toEqual([1]);
    // a sideways note with no turn kept (made before notes had one) isn't squeezed onto the upright screen
    expect(deviceMarks([note({ n: 4, viewport: sideways })], where, 0, upright)).toEqual([]);
  });

  test('a note made on a turned device keeps its turn through the stored pin', () => {
    const msg = deviceNote('pin', { x: 0.5, y: 0.5, w: 0, h: 0 }, sideways, undefined, { name: 'iPhone 17', os: 'iOS 27.2' }, undefined, 270);
    expect(msg['turn']).toBe(-90);
    expect(pinOf(msg, 1, 'id', 0)?.turn).toBe(-90);
    expect(pinOf(deviceNote('pin', { x: 0.5, y: 0.5, w: 0, h: 0 }, upright, undefined, { name: 'iPhone 17', os: 'iOS 27.2' }), 1, 'id', 0)?.turn).toBeUndefined();
  });

  test("an area keeps its box, a shot has only its number, and each note's state comes through", () => {
    const got = deviceMarks([note({ n: 1, kind: 'area', state: 'sent', rect: { x: 0, y: 0, w: 201, h: 437 } }), note({ n: 2, kind: 'shot', state: 'done', rect: { x: 0, y: 0, w: 402, h: 874 } })], where, 0, upright);
    expect(got.map((m) => [m.n, m.box, m.state])).toEqual([[1, 'area', 'sent'], [2, undefined, 'done']]);
  });
});

describe('a note on a turned iPhone whose screen stays upright (the home screen)', () => {
  // the tree stays 402×874, Safari at the bottom left, while the screen is seen turned a quarter (874×402)
  const HOME: AxNode[] = [
    {
      type: 'Application',
      frame: { x: 0, y: 0, width: 402, height: 874 },
      children: [
        { type: 'Button', AXLabel: 'Safari', frame: { x: 89, y: 737, width: 68, height: 68 } },
        { type: 'Button', AXLabel: 'Driver-Runner', frame: { x: 0, y: 0, width: 120, height: 120 } },
      ],
    },
  ];
  const IOS = { platform: 'ios' as const, name: 'iPhone 17', os: 'iOS 27.2' };

  test('how far the screen is turned from its tree: sideways by shape, upside down on iPhones only, never on Android', () => {
    const up = { width: 402, height: 874 };
    const side = { width: 874, height: 402 };
    expect(screenTurnOf(IOS, 90, up, side)).toBe(90);
    expect(screenTurnOf(IOS, -90, up, side)).toBe(-90);
    expect(screenTurnOf(IOS, 90, side, side)).toBe(0); // an app that turns with the device
    expect(screenTurnOf(IOS, 180, up, up)).toBe(180);
    expect(screenTurnOf({ ...IOS, name: 'iPad Air' }, 180, up, up)).toBe(0);
    expect(screenTurnOf({ ...IOS, platform: 'android' }, 90, up, side)).toBe(0);
    expect(screenTurnOf(IOS, 90, undefined, side)).toBe(0);
    expect(screenTurnOf(IOS, 0, up, up)).toBe(0);
  });

  test('a pin where Safari is seen names Safari, and is drawn back where it was seen', () => {
    const at = { x: 1 - 771 / 874, y: 123 / 402, w: 0, h: 0 }; // Safari's centre, seen turned a quarter clockwise
    const p = pinOf(deviceNote('pin', at, { width: 402, height: 874 }, HOME, IOS, undefined, 90, 90), 1, 'a', 0);
    expect(p?.text).toBe('Safari');
    expect(p?.screenTurn).toBe(90);
    const [m] = deviceMarks([{ ...p!, state: 'draft' }], 'iPhone 17 · iOS 27.2', 90, { width: 874, height: 402 });
    expect(m?.x).toBeCloseTo(1 - 805 / 874);
    expect(m?.y).toBeCloseTo(89 / 402);
    expect(m?.w).toBeCloseTo(68 / 874);
    expect(m?.h).toBeCloseTo(68 / 402);
    // not drawn upright, where the tree's place would be somewhere else on the screen
    expect(deviceMarks([{ ...p!, state: 'draft' }], 'iPhone 17 · iOS 27.2', 0, { width: 402, height: 874 })).toEqual([]);
  });

  test('turned the other way and upside down, the mark goes to the same element', () => {
    const left = { x: 771 / 874, y: 1 - 123 / 402, w: 0, h: 0 };
    expect(pinOf(deviceNote('pin', left, { width: 402, height: 874 }, HOME, IOS, undefined, -90, -90), 1, 'a', 0)?.text).toBe('Safari');
    const down = { x: 1 - 123 / 402, y: 1 - 771 / 874, w: 0, h: 0 };
    const p = pinOf(deviceNote('pin', down, { width: 402, height: 874 }, HOME, IOS, undefined, 180, 180), 1, 'a', 0);
    expect(p?.text).toBe('Safari');
    const [m] = deviceMarks([{ ...p!, state: 'draft' }], 'iPhone 17 · iOS 27.2', 180, { width: 402, height: 874 });
    expect(m?.x).toBeCloseTo(1 - 157 / 402);
    expect(m?.y).toBeCloseTo(1 - 805 / 874);
  });

  test('an area seen sideways keeps what it holds and comes back the same box', () => {
    const box = { x: 1 - 810 / 874, y: 80 / 402, w: 80 / 874, h: 85 / 402 };
    const p = pinOf(deviceNote('area', box, { width: 402, height: 874 }, HOME, IOS, undefined, 90, 90), 1, 'a', 0);
    expect(p?.inside).toEqual(['Button "Safari"']);
    const [m] = deviceMarks([{ ...p!, state: 'sent' }], 'iPhone 17 · iOS 27.2', 90, { width: 874, height: 402 });
    expect(m?.box).toBe('area');
    expect(m?.x).toBeCloseTo(box.x);
    expect(m?.y).toBeCloseTo(box.y);
    expect(m?.w).toBeCloseTo(box.w);
    expect(m?.h).toBeCloseTo(box.h);
  });
});
