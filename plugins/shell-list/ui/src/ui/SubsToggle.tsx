// A lead's subagents toggle (owner 2026-12-11), its own chunk: TaskRow loads it only for a row with subagents, so the
// list's first screen doesn't carry it or its pill's CSS (ADR-0011's budgets).
import type { JSX } from 'solid-js';
import { SubsPill, useSignal } from '@wisp/ui';
import type { EntityKey } from '@wisp/client';
import { useEnv } from './env.ts';
import '../i18n/lazy.ts';

/** A lead's subagents on its row: fork · how many · chevron; a click folds them beneath it (owner 2026-12-11). */
export default function SubsToggle(props: { readonly k: EntityKey; readonly n: number }): JSX.Element {
  const env = useEnv();
  const expanded = useSignal(env.model.expanded);
  const open = (): boolean => expanded().has(props.k);
  return (
    <SubsPill
      n={props.n}
      open={open()}
      title={env.shell.t(open() ? 'shell-list.subs.hide' : 'shell-list.subs.show', { n: props.n })}
      onToggle={() => env.model.toggleSubs(props.k)}
      part={'list.row.subs card.subs' as `${string}.${string}`}
    />
  );
}
