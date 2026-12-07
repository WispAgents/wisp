import { describe, expect, test } from 'vitest';
import { addressOf, listening, marksOf, nextN, pinOf, shotName, shotOf, shotsOf, sizeOf, stateOf, typedAddress, whereOf, withNotes, type Pin } from '../src/model.ts';

const PNG = 'data:image/png;base64,iVBORw0KGgo=';
const note = (extra: Record<string, unknown> = {}): Record<string, unknown> => ({
  wisp: 'design',
  type: 'note',
  kind: 'element',
  page: '/pricing',
  rect: { x: 10, y: 20, w: 300, h: 40 },
  tag: 'h4',
  text: 'Simple pricing',
  selector: 'main > h4',
  html: '<h4 class="title">Simple pricing</h4>',
  styles: 'font-size: 24px',
  viewport: { width: 390, height: 844 },
  shot: PNG,
  ...extra,
});

describe('a note from the page', () => {
  test('becomes a numbered draft pin, cut to size, whatever the page sends', () => {
    const p = pinOf(note({ text: 'x'.repeat(500), html: '<b>'.repeat(2000) }), 3, 'id1', 5);
    expect(p).toMatchObject({ id: 'id1', n: 3, kind: 'element', page: '/pricing', state: 'draft', note: '', tag: 'h4', selector: 'main > h4', viewport: { width: 390, height: 844 }, shot: PNG, at: 5 });
    expect(p?.text?.length).toBeLessThanOrEqual(120);
    expect(p?.html?.length).toBeLessThanOrEqual(1200);
  });
  test('anything else is no pin, and a bad screenshot is left out', () => {
    expect(pinOf({ type: 'picked' }, 1, 'a', 0)).toBeUndefined();
    expect(pinOf(note({ kind: 'paint' }), 1, 'a', 0)).toBeUndefined();
    expect(pinOf(null, 1, 'a', 0)).toBeUndefined();
    expect(pinOf(note({ shot: 'data:text/html;base64,PGI+' }), 1, 'a', 0)?.shot).toBeUndefined();
    expect(pinOf(note({ shot: 'x'.repeat(10) }), 1, 'a', 0)?.shot).toBeUndefined();
    expect(pinOf(note({ rect: { x: 'a', w: -5 } }), 1, 'a', 0)?.rect).toEqual({ x: 0, y: 0, w: 0, h: 0 });
  });
  test('comes before its screenshot: a pin without one, and the screenshot checked when it follows', () => {
    expect(pinOf(note({ ref: 1, shot: undefined }), 1, 'a', 0)).not.toHaveProperty('shot');
    expect(shotOf(PNG)).toBe(PNG);
    expect(shotOf(null)).toBeUndefined();
    expect(shotOf('data:image/svg+xml;base64,PHN2Zz4=')).toBeUndefined();
  });
});

const pin = (over: Partial<Pin> = {}): Pin => ({ id: 'p1', n: 1, kind: 'element', page: '/pricing', rect: { x: 0, y: 0, w: 300, h: 110 }, note: 'Bigger', state: 'draft', at: 0, tag: 'h4', text: 'Simple pricing', selector: 'main > h4', ...over });

test('notes number on from the highest, from 1 when there are none', () => {
  expect(nextN([])).toBe(1);
  expect(nextN([pin({ n: 2 }), pin({ n: 7 })])).toBe(8);
});

test('where a note is, in a few words', () => {
  expect(whereOf(pin())).toBe('h4 "Simple pricing"');
  expect(whereOf(pin({ text: undefined } as never))).toBe('main > h4');
  expect(whereOf(pin({ kind: 'area' }))).toBe('area 300×110');
  expect(whereOf(pin({ kind: 'draw', near: '.cta' }))).toBe('drawing near .cta');
  expect(whereOf(pin({ kind: 'shot' }))).toBe('the page /pricing');
});

describe('a sent note turns done once the agent has answered', () => {
  test('a draft stays a draft', () => expect(stateOf(pin(), 9, false)).toBe('draft'));
  test('sent: done after a later turn ended, not while it runs', () => {
    const p = pin({ state: 'sent', turns: 4 });
    expect(stateOf(p, 4, false)).toBe('sent');
    expect(stateOf(p, 5, true)).toBe('sent');
    expect(stateOf(p, 5, false)).toBe('done');
    // the next round runs (its notes went at 5): this one, answered in turn 5, stays done
    expect(stateOf(p, 6, true)).toBe('done');
  });
  test("the page's marks carry that state", () => {
    expect(marksOf([pin({ state: 'sent', turns: 1 })], 2, false)).toEqual([{ n: 1, state: 'done', kind: 'element', rect: { x: 0, y: 0, w: 300, h: 110 }, page: '/pricing', selector: 'main > h4' }]);
  });
});

describe('the follow-up the notes go in', () => {
  test('numbered at the top, each with where, its screenshot, what to change and how it looks; then what was typed', () => {
    const text = withNotes([pin({ html: '<h4>Simple pricing</h4>', styles: 'font-size: 24px', viewport: { width: 390, height: 844 } }), pin({ id: 'p2', n: 2, kind: 'area', note: '', inside: ['.row "Unlimited"'] })], 'Also the CTA.', { app: 'localhost:5173' }, new Set([shotName(pin())]));
    expect(text).toBe(
      [
        '<design-notes app="localhost:5173">',
        '1. On h4 "Simple pricing" at /pricing (selector: main > h4), page 390×844, screenshot design-1.png:',
        'Bigger',
        'HTML: <h4>Simple pricing</h4>',
        'Styles: font-size: 24px',
        '',
        '2. On an area 300×110 at x 0, y 0 of the page at /pricing, holding .row "Unlimited":',
        '(no words: look at what is marked)',
        '</design-notes>',
        '',
        'Also the CTA.',
      ].join('\n'),
    );
  });
  test('a My Stuff app: the agent is told to save it with wisp_save', () => {
    const text = withNotes([pin()], '', { stuff: { id: 'standup', title: 'Standup board' } });
    expect(text).toContain('wisp_save id=standup');
    expect(text).toContain('wisp_preview action=reload');
    expect(text.endsWith('</design-notes>')).toBe(true);
  });
  test('no notes: the text as typed', () => expect(withNotes([], 'hi')).toBe('hi'));
  test('screenshots become files named as the notes name them', () => {
    const files = shotsOf([pin({ shot: PNG }), pin({ id: 'p2', n: 2 })]);
    expect(files.map((f) => [f.name, f.type])).toEqual([['design-1.png', 'image/png']]);
  });
});

describe('the address bar', () => {
  test('shows the app at its own port', () => {
    expect(addressOf(5173, '/pricing')).toBe('localhost:5173/pricing');
    expect(addressOf(undefined, '')).toBe('/');
  });
  test('takes a path of the app, or another server on this computer, never another computer', () => {
    expect(typedAddress('pricing')).toEqual({ path: '/pricing' });
    expect(typedAddress('/a?b=1')).toEqual({ path: '/a?b=1' });
    expect(typedAddress('localhost:3000/x')).toEqual({ path: '/x', port: 3000 });
    expect(typedAddress('http://127.0.0.1:8080')).toEqual({ path: '/', port: 8080 });
    expect(typedAddress('https://example.com/x')).toBeUndefined();
    expect(typedAddress('example.com')).toBeUndefined();
    expect(typedAddress('localhost:99999')).toBeUndefined();
    expect(typedAddress('  ')).toBeUndefined();
  });
});

test('a custom size is width × height, each 200 to 4000', () => {
  expect(sizeOf('390x844')).toEqual({ width: 390, height: 844 });
  expect(sizeOf(' 1280 × 800 ')).toEqual({ width: 1280, height: 800 });
  expect(sizeOf('100x100')).toBeUndefined();
  expect(sizeOf('big')).toBeUndefined();
});

test("the app's output says where it listens", () => {
  expect(listening('\x1b[32m  ➜  Local:   http://localhost:5173/\x1b[0m')).toBe(true);
  expect(listening('compiling…')).toBe(false);
});
