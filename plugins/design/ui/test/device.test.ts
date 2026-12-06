import { describe, expect, test } from 'vitest';
import type { AxNode } from '../src/commands.ts';
import { axAt, axInside, axName, axScreen, deviceNote } from '../src/device.ts';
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
