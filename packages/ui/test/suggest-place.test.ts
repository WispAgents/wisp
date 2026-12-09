// The @ and / menu at the caret's line (v1 slash.js: under the caret in New task, over it in a reply), kept on screen:
// on a phone the keyboard leaves little room, so the menu flips to the side with room and is never taller than it.
import { describe, expect, it } from 'vitest';
import { clip, placeSuggest, ROOM_MIN } from '../src/composer/suggest-place.ts';

const view = { left: 0, top: 0, right: 1280, bottom: 860 };

describe('placeSuggest', () => {
  it('New task: right under the caret line, at the caret, from the box parent', () => {
    const p = placeSuggest({ caret: { x: 700, top: 240, bottom: 262 }, parent: { left: 683, top: 237 }, view, width: 360, want: 'below' });
    expect(p).toEqual({ x: 17, y: 31, dir: 'down', max: 860 - 262 - 6 - 8 });
  });
  it('a reply: over the caret line; never past the screen right edge', () => {
    const p = placeSuggest({ caret: { x: 1200, top: 800, bottom: 822 }, parent: { left: 300, top: 790 }, view, width: 360, want: 'above' });
    expect(p).toEqual({ x: 1280 - 8 - 360 - 300, y: 4, dir: 'up', max: 800 - 6 - 8 });
  });
  it('phone with the keyboard up: as tall as the room over the caret, never off the top', () => {
    const phone = { left: 0, top: 57, right: 390, bottom: 340 };
    const p = placeSuggest({ caret: { x: 20, top: 250, bottom: 270 }, parent: { left: 12, top: 245 }, view: phone, width: 360, want: 'above' });
    expect(p.dir).toBe('up');
    expect(p.max).toBe(250 - 6 - 8 - 57);
    expect(250 - 6 - p.max).toBeGreaterThanOrEqual(phone.top);
    expect(p.x + 12).toBe(20); // at the caret: 20 + 360 still ends 10 px inside the 390 px screen
  });
  it('flips to the side with room when its own side is short', () => {
    const below = placeSuggest({ caret: { x: 10, top: 700, bottom: 720 }, parent: { left: 0, top: 0 }, view, width: 360, want: 'below' });
    expect(below.dir).toBe('up');
    const above = placeSuggest({ caret: { x: 10, top: 60, bottom: 80 }, parent: { left: 0, top: 0 }, view, width: 360, want: 'above' });
    expect(above.dir).toBe('down');
    // enough room on its own side keeps it there even when the other is bigger
    const kept = placeSuggest({ caret: { x: 10, top: 300, bottom: 320 }, parent: { left: 0, top: 0 }, view: { ...view, bottom: 320 + 14 + ROOM_MIN }, width: 360, want: 'below' });
    expect(kept.dir).toBe('down');
  });
});

describe('clip', () => {
  it('the overlap of the screen and a scrolling body; nothing in common is empty, not negative', () => {
    expect(clip(view, { left: 0, top: 57, right: 390, bottom: 2000 })).toEqual({ left: 0, top: 57, right: 390, bottom: 860 });
    const none = clip(view, { left: 2000, top: 0, right: 2100, bottom: 10 });
    expect(none.right - none.left).toBe(0);
  });
});
