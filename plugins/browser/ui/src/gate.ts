// Whether a browser is asking (the list's slot asks before it loads Ask.tsx): the pairs topic is watched once the first
// screen is up, so a list with no browser asking loads nothing of wisp for Chrome (ADR-0011 budgets, as sandbox's).
import { createSignal } from 'solid-js';
import { effect, type PluginClient } from '@wisp/client';
import { afterFirstScreen } from '@wisp/ui';
import { KIND, TOPIC, type PairRow } from './types.ts';

const [count, setCount] = createSignal(0);
const watched = new WeakSet<PluginClient>();

export function anyAsking(c: PluginClient): boolean {
  if (!watched.has(c)) {
    watched.add(c);
    afterFirstScreen(() => {
      c.watch(c.home, TOPIC, c.scope, { passive: true });
      const list = c.entities.list<PairRow>(KIND);
      const stop = effect(() => {
        // its 10 minutes are Ask's to judge: a stale one shows nothing there
        setCount((list() as readonly PairRow[]).filter((r) => r.state === 'pending').length);
      });
      c.scope.add(stop);
    });
  }
  return count() > 0;
}
