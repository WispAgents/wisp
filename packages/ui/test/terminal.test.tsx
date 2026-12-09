// <Terminal> in happy-dom: it paints what the screen holds once per frame, repaints only rows that
// changed, sends keys and text as bytes, and hands an ended terminal's keys to onEndedKey.
import { createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import { Screen } from '../src/terminal/screen.ts';
import { Terminal, type TerminalHandle } from '../src/terminal/Terminal.tsx';
import { mount, part } from './helpers.tsx';

const LABELS = { input: 'Terminal input', keys: 'Keys', paste: 'Paste' };
const frame = (): Promise<void> => new Promise((r) => requestAnimationFrame(() => r()));
const liveRows = (): HTMLElement[] => [...document.querySelectorAll<HTMLElement>('[data-kit="term-live"] > [data-kit="term-row"]')];
const input = (): HTMLTextAreaElement => {
  const ta = document.querySelector<HTMLTextAreaElement>('[data-kit="term-input"]');
  if (!ta) throw new Error('no input');
  return ta;
};

describe('<Terminal>', () => {
  it('reads no layout as it mounts: the resize observer\'s first callback fits it (perf r2 #8)', () => {
    const was = { ro: globalThis.ResizeObserver, gcs: globalThis.getComputedStyle };
    const seen: (() => void)[] = [];
    globalThis.ResizeObserver = class {
      readonly cb: ResizeObserverCallback;
      constructor(cb: ResizeObserverCallback) {
        this.cb = cb;
      }
      observe(): void {
        seen.push(() => this.cb([], this as unknown as ResizeObserver));
      }
      unobserve(): void {}
      disconnect(): void {}
    } as unknown as typeof ResizeObserver;
    let reads = 0;
    globalThis.getComputedStyle = ((el: Element) => (reads++, was.gcs(el))) as typeof getComputedStyle;
    try {
      mount(() => <Terminal screen={new Screen(20, 4)} onData={() => {}} labels={LABELS} />);
      expect(reads).toBe(0);
      expect(seen).toHaveLength(1);
      seen[0]?.(); // after the layout: now it measures
      expect(reads).toBeGreaterThan(0);
    } finally {
      globalThis.ResizeObserver = was.ro;
      globalThis.getComputedStyle = was.gcs;
    }
  });

  // owner 2026-12-09: the phone's side sheet grows to full screen and back; the Shell stays on its last line (the prompt)
  it('stays on its last line as its box grows and shrinks: a pulled-down scrollTop is not the reader scrolling up', () => {
    const was = globalThis.ResizeObserver;
    const resized: (() => void)[] = [];
    globalThis.ResizeObserver = class {
      readonly cb: ResizeObserverCallback;
      constructor(cb: ResizeObserverCallback) {
        this.cb = cb;
      }
      observe(): void {
        resized.push(() => this.cb([], this as unknown as ResizeObserver));
      }
      unobserve(): void {}
      disconnect(): void {}
    } as unknown as typeof ResizeObserver;
    try {
      mount(() => <Terminal screen={new Screen(20, 4)} onData={() => {}} labels={LABELS} />);
      const box = document.querySelector<HTMLElement>('[data-kit="term-screen"]');
      if (!box) throw new Error('no box');
      // a browser's scroll box: 2000 px of rows, scrollTop clamped to its end
      let client = 600;
      let top = 0;
      Object.defineProperty(box, 'scrollHeight', { get: () => 2000, configurable: true });
      Object.defineProperty(box, 'clientHeight', { get: () => client, configurable: true });
      Object.defineProperty(box, 'scrollTop', { get: () => top, set: (v: number) => void (top = Math.max(0, Math.min(v, 2000 - client))), configurable: true });
      const scroll = (): boolean => box.dispatchEvent(new Event('scroll'));
      box.scrollTop = 2000;
      scroll();
      expect(top).toBe(1400);
      // it grows: the browser pulls scrollTop down to the new end
      client = 650;
      box.scrollTop = top;
      scroll();
      resized[0]?.();
      expect(top).toBe(1350);
      // it shrinks back: still on the last line, not 50 px above it
      client = 600;
      resized[0]?.();
      expect(top).toBe(1400);
      // the reader scrolls up: it stays where they read, through a resize too
      box.scrollTop = 900;
      scroll();
      client = 650;
      resized[0]?.();
      expect(top).toBe(900);
    } finally {
      globalThis.ResizeObserver = was;
    }
  });

  it('paints the screen, then only the rows a write changed', async () => {
    const s = new Screen(20, 4);
    mount(() => <Terminal screen={s} onData={() => {}} labels={LABELS} />);
    s.write('one\r\ntwo\r\nthree');
    await frame();
    expect(liveRows().map((r) => r.textContent?.trimEnd())).toEqual(['one', 'two', 'three', '']);
    const kept = liveRows()[0]?.firstChild;
    s.write('!');
    await frame();
    expect(liveRows()[2]?.textContent?.startsWith('three!')).toBe(true);
    expect(liveRows()[0]?.firstChild).toBe(kept); // row 0 was not repainted
    expect(part('ui.terminal')).not.toBeNull();
  });

  it('coalesces many writes into one frame and repaints only the row they touched', async () => {
    const s = new Screen(20, 4);
    mount(() => <Terminal screen={s} onData={() => {}} labels={LABELS} />);
    await frame();
    const kept = liveRows().slice(1).map((r) => r.firstChild);
    const raf = globalThis.requestAnimationFrame;
    let frames = 0;
    globalThis.requestAnimationFrame = (f) => (frames++, raf(f));
    for (let i = 0; i < 15; i++) s.write('x');
    globalThis.requestAnimationFrame = raf;
    await frame();
    expect(frames).toBe(1);
    expect(liveRows()[0]?.textContent?.trimEnd()).toBe('x'.repeat(15));
    expect(liveRows().slice(1).map((r) => r.firstChild)).toEqual(kept);
  });

  it('sends keys as bytes and text as typed; the app cursor mode follows the program', async () => {
    const s = new Screen(20, 4);
    const sent: string[] = [];
    mount(() => <Terminal screen={s} onData={(d) => sent.push(d)} labels={LABELS} mac={false} />);
    input().dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowUp', bubbles: true, cancelable: true }));
    s.write('\x1b[?1h');
    input().dispatchEvent(new KeyboardEvent('keydown', { key: 'ArrowUp', bubbles: true, cancelable: true }));
    input().dispatchEvent(new KeyboardEvent('keydown', { key: 'c', ctrlKey: true, bubbles: true, cancelable: true }));
    input().dispatchEvent(new InputEvent('beforeinput', { inputType: 'insertText', data: 'hi', bubbles: true, cancelable: true }));
    expect(sent).toEqual(['\x1b[A', '\x1bOA', '\x03', 'hi']);
  });

  it('keeps the page’s own keys out: a keydown never bubbles past the terminal', () => {
    const s = new Screen(20, 4);
    let heard = 0;
    document.addEventListener('keydown', () => heard++);
    mount(() => <Terminal screen={s} onData={() => {}} labels={LABELS} />);
    input().dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
    expect(heard).toBe(0);
  });

  it('an ended terminal hands keys and clicks to onEndedKey and sends nothing', () => {
    const s = new Screen(20, 4);
    const sent: string[] = [];
    let ended = 0;
    mount(() => <Terminal screen={s} onData={(d) => sent.push(d)} labels={LABELS} ended onEndedKey={() => ended++} />);
    input().dispatchEvent(new KeyboardEvent('keydown', { key: 'a', bubbles: true, cancelable: true }));
    input().dispatchEvent(new InputEvent('beforeinput', { inputType: 'insertText', data: 'a', bubbles: true, cancelable: true }));
    part('ui.terminal.screen')?.dispatchEvent(new MouseEvent('click', { bubbles: true }));
    expect(sent).toEqual([]);
    expect(ended).toBe(3);
  });

  it('the key row: Esc, and Ctrl applying to the next key only', () => {
    const s = new Screen(20, 4);
    const sent: string[] = [];
    mount(() => <Terminal screen={s} onData={(d) => sent.push(d)} labels={LABELS} keyRow />);
    const keys = [...document.querySelectorAll<HTMLButtonElement>('[data-kit="term-key"]')];
    expect(keys.map((k) => k.textContent)).toEqual(['Esc', '^C', 'Tab', '⇧Tab', 'Ctrl', '←', '↑', '↓', '→', 'Paste']);
    keys[0]?.click();
    keys[4]?.click();
    expect(keys[4]?.getAttribute('aria-pressed')).toBe('true');
    input().dispatchEvent(new InputEvent('beforeinput', { inputType: 'insertText', data: 'c', bubbles: true, cancelable: true }));
    input().dispatchEvent(new InputEvent('beforeinput', { inputType: 'insertText', data: 'c', bubbles: true, cancelable: true }));
    expect(sent).toEqual(['\x1b', '\x03', 'c']);
    expect(keys[4]?.getAttribute('aria-pressed')).toBe('false');
  });

  it('a bracketed paste when the program asked for one', () => {
    const s = new Screen(20, 4);
    const sent: string[] = [];
    mount(() => <Terminal screen={s} onData={(d) => sent.push(d)} labels={LABELS} />);
    s.write('\x1b[?2004h');
    const e = new Event('paste', { bubbles: true, cancelable: true }) as Event & { clipboardData: { getData(t: string): string } };
    Object.defineProperty(e, 'clipboardData', { value: { getData: () => 'a\nb' } });
    input().dispatchEvent(e);
    expect(sent).toEqual(['\x1b[200~a\rb\x1b[201~']);
  });

  it('a paste after selecting text on the screen reaches the program; a click or a field elsewhere takes it back', () => {
    const s = new Screen(20, 4);
    const sent: string[] = [];
    mount(() => <Terminal screen={s} onData={(d) => sent.push(d)} labels={LABELS} />);
    const screen = part('ui.terminal.screen');
    if (!screen) throw new Error('no screen');
    const outside = document.createElement('div');
    const field = document.createElement('textarea');
    document.body.append(outside, field);
    const paste = (at: EventTarget, text: string): Event => {
      const e = new Event('paste', { bubbles: true, cancelable: true }) as Event & { clipboardData: unknown };
      Object.defineProperty(e, 'clipboardData', { value: { getData: () => text, files: [] } });
      at.dispatchEvent(e);
      return e;
    };
    // Select text on the screen to copy it: the keys leave the hidden input, then ⌘V lands on the screen.
    screen.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));
    screen.dispatchEvent(new MouseEvent('mouseup', { bubbles: true }));
    expect(paste(screen, 'ls -la').defaultPrevented).toBe(true);
    expect(paste(document.body, '\n').defaultPrevented).toBe(true); // on the page too
    expect(paste(field, 'mine').defaultPrevented).toBe(false); // a text box takes its own paste
    outside.dispatchEvent(new PointerEvent('pointerdown', { bubbles: true }));
    expect(paste(document.body, 'gone').defaultPrevented).toBe(false); // clicked elsewhere since
    expect(sent).toEqual(['ls -la', '\r']);
  });

  it('shows the waiting line until the program draws, and a new screen starts over', async () => {
    const a = new Screen(20, 4);
    const b = new Screen(20, 4);
    const [screen, setScreen] = createSignal(a);
    let handle: TerminalHandle | undefined;
    mount(() => <Terminal screen={screen()} onData={() => {}} labels={LABELS} waiting="Opening…" ref={(h) => (handle = h)} />);
    expect(document.querySelector('[data-kit="term-wait"]')?.textContent).toContain('Opening…');
    a.write('drawn');
    await frame();
    expect(document.querySelector('[data-kit="term-wait"]')).toBeNull();
    setScreen(b);
    expect(document.querySelector('[data-kit="term-wait"]')).not.toBeNull();
    await frame();
    expect(liveRows().every((r) => r.textContent?.trim() === '')).toBe(true);
    expect(handle?.size()).toBeNull(); // happy-dom has no layout: no grid to report
  });

  it('focus reports go out only when the program asked', () => {
    const s = new Screen(20, 4);
    const sent: string[] = [];
    mount(() => <Terminal screen={s} onData={(d) => sent.push(d)} labels={LABELS} />);
    input().dispatchEvent(new FocusEvent('focus'));
    s.write('\x1b[?1004h');
    input().dispatchEvent(new FocusEvent('blur'));
    input().dispatchEvent(new FocusEvent('focus'));
    expect(sent).toEqual(['\x1b[O', '\x1b[I']);
    expect(part('ui.terminal')?.hasAttribute('data-focused')).toBe(true);
  });
});
