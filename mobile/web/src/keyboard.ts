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
