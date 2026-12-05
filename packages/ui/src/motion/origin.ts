// Where a container transform starts (ADR-0165, design/mobile-motion.md): the box that was tapped (Android's FAB), kept
// on <body> as `data-grow-from` and its insets from the screen's edges (`--k-from-t/r/b/l`). The look's motion sheet
// grows New task out of it and shrinks it back in. With motion off, or in the browser, nothing is kept (and a box kept
// earlier is forgotten), so New task opens the plain way.
import { documentLook } from '../platform/look.ts';
import { motionOn } from './page-motion.ts';

export const GROW_FROM = 'data-grow-from';
const SIDES = ['t', 'r', 'b', 'l'] as const;

export function rememberOrigin(el: Element | null | undefined): void {
  const doc = el?.ownerDocument;
  const w = doc?.defaultView;
  if (!el || !doc || !w) return;
  const root = doc.body;
  if (!root) return;
  if (!motionOn() || documentLook(doc) === 'web') {
    root.removeAttribute(GROW_FROM);
    for (const s of SIDES) root.style.removeProperty(`--k-from-${s}`);
    return;
  }
  const r = el.getBoundingClientRect();
  const at = { t: r.top, r: w.innerWidth - r.right, b: w.innerHeight - r.bottom, l: r.left };
  for (const s of SIDES) root.style.setProperty(`--k-from-${s}`, `${Math.max(0, Math.round(at[s]))}px`);
  root.setAttribute(GROW_FROM, '');
}
