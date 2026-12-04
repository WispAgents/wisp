// What a navigation is, for the phone apps' page transitions (ADR-0165, design/mobile-motion.md): deeper, back, the
// next or previous task, another destination, or nothing that moves. Read from what was open and what is open now, so
// a tap, Back, a swipe and a restored URL agree. The kit decides how each moves on its look. Pure.
import type { Nav } from '@wisp/client';
import type { PageMotion } from '@wisp/ui';
import { destinationOf } from './destinations.ts';

/** How deep a phone page is: a destination's root, then a pushed page (a task, a member's page). The side pane is a
 *  sheet over the task on a phone, and overlays animate themselves, so neither counts. */
function depth(n: Nav): number {
  return n.main.kind === 'task' || n.main.kind === 'crew' ? 1 : 0;
}

/** `order`: the list's order as it shows now (shell.listOrder), to tell the next task from the previous one. */
export function navMotion(from: Nav, to: Nav, order: readonly string[] = []): PageMotion {
  // only the phone's one-page-at-a-time stack moves; a tablet's split and a resize swap at once
  if (from.layout !== 'stack' || to.layout !== 'stack') return 'none';
  const a = depth(from);
  const b = depth(to);
  if (b > a) return 'forward';
  if (b < a) return 'back';
  const da = destinationOf(from.main);
  const db = destinationOf(to.main);
  if (b === 0) return da !== db ? 'tab' : 'none';
  if (from.main.kind === 'task' && to.main.kind === 'task' && from.main.id !== to.main.id) {
    const i = order.indexOf(from.main.id);
    const j = order.indexOf(to.main.id);
    return i >= 0 && j >= 0 && j < i ? 'step-prev' : 'step-next';
  }
  // one pushed page for another of another kind (a member's page from their task): a new place, not a step
  if (from.main.kind !== to.main.kind || (from.main.kind === 'crew' && to.main.kind === 'crew' && from.main.id !== to.main.id)) return da !== db ? 'tab' : 'forward';
  return 'none';
}
