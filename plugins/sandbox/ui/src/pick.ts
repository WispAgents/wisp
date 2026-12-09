// New task's Sandbox pick (ADR-0192 §7, mock A): Run on lists where a sandbox can go (the wisp Grid when signed in to
// one that makes them, then the user's destinations, `sandbox.byoc` on) under "Run the sandbox on", and the pill names
// the one it goes to ("Sandbox · aws-work"). This is only the handle the shell calls, with the first screen: the rest
// (pick-load.ts) loads once the first screen is up, and is asked again after a minute or when Settings changed a
// destination. Until it's in, Sandbox isn't offered, as before; with sandbox.byoc off the pill says Sandbox.
import { createSignal } from 'solid-js';
import type { PluginClient } from '@wisp/client';
import type { LaunchChoice } from '@wisp/shell';
import { afterFirstScreen } from '@wisp/ui';
import { t } from './i18n.ts';

type Pick = typeof import('./pick-load.ts');
const [mod, setMod] = createSignal<Pick | undefined>(undefined);
/** when it was last asked: not a signal, so asking from inside a render doesn't run it again */
const asked = { at: -Infinity };

/** Ask again the next time it's drawn (a destination was added, removed or set up in Settings). */
export function forget(): void {
  asked.at = -Infinity;
}

function ask(c: PluginClient): void {
  const now = Date.now();
  if (now - asked.at <= 60_000) return;
  asked.at = now;
  // once the first screen is up (ADR-0105): Sandbox joins Run on when the answer comes, as it always did
  afterFirstScreen(() =>
    void import('./pick-load.ts').then((m) => {
      setMod(() => m);
      m.refresh(c);
    }),
  );
}

export function offered(c: PluginClient): boolean {
  ask(c);
  return mod()?.offered() ?? false;
}
export const pillLabel = (): string => mod()?.pillLabel() ?? t('sandbox.pill');
export function choices(c: PluginClient): readonly LaunchChoice[] {
  ask(c);
  return mod()?.choices() ?? [];
}
export const choose = (id: string): void => mod()?.choose(id);
export const destinationFor = (prompt: string): string | undefined => mod()?.destinationFor(prompt);
