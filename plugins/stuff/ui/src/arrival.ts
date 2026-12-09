// What My Stuff's page opens as it arrives (a `stuff` card in an answer: Launch on an app, Open on the rest), DOM-free.
import { createEffect } from 'solid-js';
/** What the page opens on arrival: a `stuff` card's Launch or Open in an answer (`{ open: <entity key>, at }`). */
export interface OpenOnArrival {
  readonly open: string;
  readonly at: number;
}

/** How long a card's press still opens its thing: a reload or Back to the page later shows My Stuff, not the app again. */
export const OPEN_FRESH_MS = 15_000;

/** The page's view params: what to open on arrival, if anything (anything else: the page as it was). */
export function parsePageParams(p: unknown): OpenOnArrival | null {
  if (!p || typeof p !== 'object') return null;
  const { open, at } = p as { open?: unknown; at?: unknown };
  return typeof open === 'string' && open !== '' && typeof at === 'number' ? { open, at } : null;
}

/** The thing to open now: asked for within OPEN_FRESH_MS (a press just now, not a reload of that address). */
export function openNow(p: OpenOnArrival | null, now: number): string | undefined {
  return p && now - p.at >= 0 && now - p.at < OPEN_FRESH_MS ? p.open : undefined;
}

/** Open the asked-for thing once its row is here (the list may arrive after the page): once, and only while fresh. */
export function useOpenOnArrival<E extends { readonly key: string }>(params: OpenOnArrival | null | undefined, entries: () => readonly E[], open: (e: E) => void): void {
  const want = openNow(params ?? null, Date.now());
  if (!want) return;
  let done = false;
  createEffect(() => {
    if (done) return;
    const e = entries().find((x) => x.key === want);
    if (!e) return;
    done = true;
    open(e);
  });
}
