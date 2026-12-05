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

interface BarsWindow {
  readonly document: Document;
  getComputedStyle(el: Element): { readonly backgroundColor: string };
  matchMedia?(q: string): { addEventListener(t: 'change', fn: () => void): void; removeEventListener(t: 'change', fn: () => void): void };
  requestAnimationFrame(fn: () => void): number;
}

/** Sends the page's colours now and on every theme change, each once; returns the stop. */
export function followBars(w: BarsWindow, send: (bars: { readonly color: string; readonly dark: boolean }) => void): () => void {
  let last = '';
  const check = (): void => {
    // after the frame: the new theme's custom properties have been applied
    w.requestAnimationFrame(() => {
      const d = w.document;
      const b = barsFor(d.body ? w.getComputedStyle(d.body).backgroundColor : '', w.getComputedStyle(d.documentElement).backgroundColor);
      if (!b) return;
      const key = `${b.color}|${b.dark}`;
      if (key === last) return;
      last = key;
      send(b);
    });
  };
  check();
  const seen = new MutationObserver(check);
  seen.observe(w.document.documentElement, { attributes: true, attributeFilter: ['data-theme', 'data-platform', 'class'] });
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
