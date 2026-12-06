// Design mode's shell parts (ADR-0182): every prompt source's notes in one follow-up, a side pane in a window of its
// own (Undock), and the room a focus view takes beside the task.
import { describe, expect, test, vi } from 'vitest';
import { decodeNav } from '@wisp/client';
import { mergePending } from '../src/frame/pending.ts';
import { popOut, soloUrl } from '../src/frame/pop-out.ts';
import { soloWindow } from '../src/frame/solo.ts';
import { FOCUS_TASK, focusPanel } from '../src/frame/pane-widths.ts';
import type { PendingPrompt } from '../src/contract.ts';

const file = (name: string): File => new File(['x'], name, { type: 'image/png' });

describe('what goes with the next follow-up', () => {
  test('each source gets the text as the one before left it; their files go together; each hears how it went', () => {
    const taken: string[] = [];
    const back: string[] = [];
    const src = (tag: string, files?: File[]) => (text: string): PendingPrompt => ({ text: `<${tag}/>\n${text}`, ...(files && { files }), taken: () => taken.push(tag), back: () => back.push(tag) });
    const m = mergePending([src('comments'), () => undefined, src('design-notes', [file('design-1.png')])], 'hi');
    expect(m?.text).toBe('<design-notes/>\n<comments/>\nhi');
    expect(m?.files?.map((f) => f.name)).toEqual(['design-1.png']);
    m?.taken();
    m?.back();
    expect(taken).toEqual(['comments', 'design-notes']);
    expect(back).toEqual(['comments', 'design-notes']);
  });
  test('nothing waiting: nothing to merge, and no files key', () => {
    expect(mergePending([() => undefined], 'hi')).toBeUndefined();
    expect(mergePending([(t) => ({ text: t, taken: () => {}, back: () => {} })], 'hi')).not.toHaveProperty('files');
  });
});

describe('a side pane in its own window', () => {
  test('its address is the task with the pane beside it, marked as a window of its own', () => {
    const url = soloUrl({ main: { kind: 'task', id: 'p1:abc' as never } }, { kind: 'view', id: 'design.stage' as never });
    expect(url).toBeDefined();
    const q = url?.slice(url.indexOf('?')) ?? '';
    expect(soloWindow(q)).toBe(true);
    expect(soloWindow('?window=other')).toBe(false);
    const back = decodeNav(url ?? '');
    expect(back?.main).toEqual({ kind: 'task', id: 'p1:abc' });
    expect(back?.side).toEqual({ kind: 'view', id: 'design.stage' });
  });
  test('a view needs a task open beside it', () => {
    expect(soloUrl({ main: { kind: 'home' } }, { kind: 'view', id: 'design.stage' as never })).toBeUndefined();
  });
  test('never on a phone; one named window per pane and task, so Undock again brings it forward', () => {
    const open = vi.fn(() => ({}) as Window);
    vi.stubGlobal('open', open);
    const nav = { main: { kind: 'task', id: 'p1:abc' } } as never;
    expect(popOut({ platform: { phone: true, mobile: true, kind: 'web' } as never, nav: () => nav }, { kind: 'view', id: 'design.stage' as never })).toBe(false);
    expect(open).not.toHaveBeenCalled();
    expect(popOut({ platform: { phone: false, mobile: false, kind: 'web' } as never, nav: () => nav }, { kind: 'view', id: 'design.stage' as never })).toBe(true);
    expect(popOut({ platform: { phone: false, mobile: false, kind: 'web' } as never, nav: () => nav }, { kind: 'view', id: 'design.stage' as never })).toBe(true);
    const names = open.mock.calls.map((c) => (c as unknown[])[1]);
    expect(names[0]).toBe(names[1]);
    vi.unstubAllGlobals();
  });
});

describe('the room beside the task in focus', () => {
  test('the chat keeps its column, the panel takes the rest', () => {
    expect(focusPanel(1440, 0)).toBe(1440 - FOCUS_TASK);
    expect(focusPanel(1440, 64, 520)).toBe(1440 - 64 - 520);
  });
  test('the chat never under 320 however it is dragged', () => {
    expect(focusPanel(1440, 0, 100)).toBe(1440 - 320);
  });
});
