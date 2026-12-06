// The keyboard for a field the page focused itself (R1-15): Android's WebView brings it up only for a tap, so New
// task's prompt had the caret and no keyboard. A field that takes the focus inside New task or a sheet or dialog asks
// the app for it (MainActivity's wispAndroid.keyboard()); elsewhere (a task's reply box) a focus stays quiet.

/** Where a focused field means "write here now". */
export const WRITE_HERE = "[data-kit='launcher'], [data-kit='sheet'], [data-kit='dialog']";

/** A field the keyboard types into, inside a place that opened to be written in. */
export function wantsKeyboard(el: { readonly tagName?: string; readonly type?: string; readonly isContentEditable?: boolean; readonly readOnly?: boolean; readonly disabled?: boolean; closest?(sel: string): unknown } | null | undefined): boolean {
  if (!el?.closest?.(WRITE_HERE) || el.readOnly || el.disabled) return false;
  const tag = (el.tagName ?? '').toLowerCase();
  if (tag === 'textarea' || el.isContentEditable) return true;
  return tag === 'input' && !['checkbox', 'radio', 'button', 'submit', 'range', 'color', 'file', 'hidden'].includes((el.type ?? 'text').toLowerCase());
}

/** Asks for the keyboard on each such focus; returns the stop. */
export function followFocus(doc: Pick<Document, 'addEventListener' | 'removeEventListener'>, show: () => void): () => void {
  const on = (e: Event): void => {
    if (wantsKeyboard(e.target as Parameters<typeof wantsKeyboard>[0])) show();
  };
  doc.addEventListener('focusin', on);
  return () => doc.removeEventListener('focusin', on);
}

/** How much of the page's height the keyboard takes before it counts as up (Android's is ~40 %; a bar coming and going
 *  is far less). */
const KEYBOARD_SHARE = 0.2;

interface KeyboardWindow {
  readonly innerWidth: number;
  readonly innerHeight: number;
  addEventListener(t: 'resize', fn: () => void): void;
  removeEventListener(t: 'resize', fn: () => void): void;
}

/**
 * Marks the body `data-keyboard` while the keyboard is up (android.css hides the navigation bar under a dialog only then:
 * the leftover of R2-12, which hid it under every dialog and left an empty strip under the scrim). Android's WebView
 * shrinks with the keyboard: up is the page well under the tallest it has been at this width (a turn starts again).
 * Returns the stop.
 */
export function followKeyboard(w: KeyboardWindow, mark: (up: boolean) => void): () => void {
  let width = w.innerWidth;
  let tallest = w.innerHeight;
  let was = false;
  const check = (): void => {
    if (w.innerWidth !== width) {
      width = w.innerWidth;
      tallest = w.innerHeight;
    }
    tallest = Math.max(tallest, w.innerHeight);
    const up = w.innerHeight < tallest * (1 - KEYBOARD_SHARE);
    if (up !== was) mark((was = up));
  };
  w.addEventListener('resize', check);
  return () => w.removeEventListener('resize', check);
}
