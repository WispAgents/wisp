// A ticking "now" for relative times, owned by the component that shows them: one interval per
// component scope, cleared when it unmounts (no bare timers, plan §4.6.8).

import { createEffect, onCleanup, createSignal, type Accessor } from 'solid-js';
import type { Client } from '@wisp/client';

export function useNow(client: Client, everyMs = 30_000, active?: () => boolean): Accessor<number> {
  const scope = client.scope.child('now');
  const [now, setNow] = createSignal(scope.timers.now());
  if (!active) {
    scope.interval(everyMs, () => setNow(scope.timers.now()));
  } else {
    createEffect(() => {
      if (!active()) return;
      setNow(scope.timers.now());
      const sub = scope.child('tick');
      sub.interval(everyMs, () => setNow(scope.timers.now()));
      onCleanup(() => sub.dispose());
    });
  }
  onCleanup(() => scope.dispose());
  return now;
}
