// The Android app's system bars follow wisp's theme (R1-17): wisp's light / dark setting can differ from the phone's,
// and the window shows behind the bars where the WebView doesn't draw (before WebView 140, the cutout side in
// landscape). The page's background and whether it reads dark go to the native side (WispSshPlugin.systemBars) at
// start and whenever the theme changes: the setting (`data-theme` on <html>) or the phone's dark mode.

/** `rgb(r, g, b)` / `rgba(…)` / `#rrggbb` → [r, g, b]; undefined for anything else (transparent, a keyword). */
export function rgbOf(css: string): readonly [number, number, number] | undefined {
  const s = css.trim();
  const hex = /^#([0-9a-f]{6})$/i.exec(s);
  if (hex?.[1]) {
    const n = Number.parseInt(hex[1], 16);
    return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
  }
  const m = /^rgba?\(\s*(\d+)[\s,]+(\d+)[\s,]+(\d+)(?:[\s,/]+([\d.]+%?))?\s*\)$/.exec(s);
  if (!m) return undefined;
  if (m[4] !== undefined && Number.parseFloat(m[4]) === 0) return undefined; // transparent
  return [Number(m[1]), Number(m[2]), Number(m[3])];
}

/** Dark enough for light icons over it (WCAG relative luminance under the middle grey). */
export function darkColour(rgb: readonly [number, number, number]): boolean {
  const lin = (c: number): number => {
    const v = c / 255;
    return v <= 0.03928 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4;
  };
  const [r, g, b] = rgb;
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b) < 0.18;
}

/** What the bars get for a page whose body (else <html>) paints these backgrounds; undefined when neither paints. */
export function barsFor(body: string, html: string): { readonly color: string; readonly dark: boolean } | undefined {
  const rgb = rgbOf(body) ?? rgbOf(html);
  if (!rgb) return undefined;
  return { color: `rgb(${rgb[0]}, ${rgb[1]}, ${rgb[2]})`, dark: darkColour(rgb) };
}

/** `rgba(r, g, b, a)`'s alpha (1 for an opaque colour, 0 for anything unread). */
export function alphaOf(css: string): number {
  const m = /^rgba?\(\s*\d+[\s,]+\d+[\s,]+\d+(?:[\s,/]+([\d.]+)(%?))?\s*\)$/.exec(css.trim());
  if (!m) return /^#[0-9a-f]{6}$/i.test(css.trim()) ? 1 : 0;
  if (m[1] === undefined) return 1;
  const a = Number.parseFloat(m[1]);
  return m[2] === '%' ? a / 100 : a;
}

/** The page's colour seen through a scrim (`rgba(…)`): what the bars show while a sheet or dialog is up (R2-19). */
export function underScrim(rgb: readonly [number, number, number], scrim: string): readonly [number, number, number] {
  const s = rgbOf(scrim);
  const a = Math.min(1, Math.max(0, alphaOf(scrim)));
  if (!s || a === 0) return rgb;
  return [0, 1, 2].map((i) => Math.round((rgb[i] ?? 0) * (1 - a) + (s[i] ?? 0) * a)) as unknown as readonly [number, number, number];
}

/** What the bars get: the page's colours, dimmed by the scrim when one is up; `keep` false then, so the next start
 *  doesn't paint a dimmed bar (Bars.java keeps the last colours it was sent). */
export function barsWith(page: { readonly color: string; readonly dark: boolean }, scrim: string | undefined): { readonly color: string; readonly dark: boolean; readonly keep?: false } {
  const rgb = rgbOf(page.color);
  if (scrim === undefined || !rgb) return page;
  const d = underScrim(rgb, scrim);
  return { color: `rgb(${d[0]}, ${d[1]}, ${d[2]})`, dark: darkColour(d), keep: false };
}

/** M3's scrim (black at 32 %), when the look's --scrim can't be read */
const SCRIM = 'rgba(0, 0, 0, 0.32)';

interface BarsWindow {
  readonly document: Document;
  getComputedStyle(el: Element): { readonly backgroundColor: string; getPropertyValue?(name: string): string };
  matchMedia?(q: string): { addEventListener(t: 'change', fn: () => void): void; removeEventListener(t: 'change', fn: () => void): void };
  requestAnimationFrame(fn: () => void): number;
}

/** Sends the page's colours now and on every theme change, each once; returns the stop. */
export function followBars(w: BarsWindow, send: (bars: { readonly color: string; readonly dark: boolean; readonly keep?: false }) => void): () => void {
  let last = '';
  const check = (): void => {
    // after the frame: the new theme's custom properties have been applied
    w.requestAnimationFrame(() => {
      const d = w.document;
      const page = barsFor(d.body ? w.getComputedStyle(d.body).backgroundColor : '', w.getComputedStyle(d.documentElement).backgroundColor);
      if (!page) return;
      // R2-19: a sheet's or dialog's scrim (body[data-scrim], the kit's phone surfaces) dims the bars with the page
      // the look's scrim colour (--scrim), not the backdrop's: the mark comes as the surface opens, before its backdrop
      // is in the page (read from it, the first open of a sheet left the status bar undimmed)
      const scrim = d.body?.hasAttribute('data-scrim') ? w.getComputedStyle(d.documentElement).getPropertyValue?.('--scrim').trim() || SCRIM : undefined;
      const b = barsWith(page, scrim);
      const key = `${b.color}|${b.dark}`;
      if (key === last) return;
      last = key;
      send(b);
    });
  };
  check();
  const seen = new MutationObserver(check);
  seen.observe(w.document.documentElement, { attributes: true, attributeFilter: ['data-theme', 'data-platform', 'class'] });
  if (w.document.body) seen.observe(w.document.body, { attributes: true, attributeFilter: ['data-scrim'] });
  // the phone's mode flipped: always say it again, even unchanged (wisp set to Dark on a phone gone light): the native
  // side may have put the phone's own colours up meanwhile (Bars.restore)
  const flipped = (): void => {
    last = '';
    check();
  };
  const mq = w.matchMedia?.('(prefers-color-scheme: dark)');
  mq?.addEventListener('change', flipped);
  return () => {
    seen.disconnect();
    mq?.removeEventListener('change', flipped);
  };
}
