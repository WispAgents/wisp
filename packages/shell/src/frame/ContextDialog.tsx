// What went into a task's first request (ADR-0208): the dialog the chip under the first message opens. It reads the
// turn as it syncs, so it fills in while the run starts: wisp's view first, then the CLI's lists, the probe's tokens and
// the first answer's total.
import { Show, type JSX } from 'solid-js';
import type { EntityKey } from '@wisp/client';
import { Button, ContextPanel, useSignal } from '@wisp/ui';
import { useShell } from '../context.tsx';
import { SESSION, type SessionRow } from '../rows.ts';
import type { TurnRow } from './task-rows.ts';
import { contextOf, panelOf, textOf } from './context-view.ts';
import '../i18n/lazy.ts';

/** The overlay's id: `{ task, turn, harness }`, the task's and the turn's keys and the harness's name. */
export const CONTEXT = 'shell.context';

export default function ContextDialog(props: { readonly params: { readonly task?: unknown; readonly turn?: unknown; readonly harness?: unknown } }): JSX.Element {
  const shell = useShell();
  const t = shell.t;
  const turn = useSignal(shell.client.entities.row<TurnRow>('turn', String(props.params.turn ?? '') as EntityKey));
  const task = useSignal(shell.client.entities.row<SessionRow>(SESSION, String(props.params.task ?? '') as EntityKey));
  const cwd = (): string => String((task() as { body?: { cwd?: string } } | undefined)?.body?.cwd ?? (task() as { summary?: Record<string, unknown> } | undefined)?.summary?.['cwd'] ?? '');
  const panel = () => {
    const c = contextOf(turn()?.body);
    return c ? panelOf(c, t, { cwd: cwd(), home: '', harness: String(props.params.harness ?? '') }) : undefined;
  };
  const copy = (): void => {
    const p = panel();
    if (!p) return;
    void shell.platform.copy(textOf(p, t('shell.context.title'))).then((ok) => (ok ? shell.toast.success(t('shell.context.copied')) : shell.toast.show(t('shell.task.copyFailed'), { tone: 'error' })));
  };
  return (
    <Show when={panel()} fallback={<ContextPanel part="task.context" parts={[]} sections={[]} empty={t('shell.context.empty')} />}>
      {(p) => (
        <ContextPanel
          part="task.context"
          {...p()}
          actions={
            <Button size="sm" variant="secondary" onClick={copy}>
              {t('shell.context.copy')}
            </Button>
          }
        />
      )}
    </Show>
  );
}
