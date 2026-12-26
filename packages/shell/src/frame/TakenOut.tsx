// Where Edit from here took messages out (ADR-0253): how many, and bringing them back, until the next one is sent.
import { createSignal, type JSX } from 'solid-js';
import { Button, Divider, Inline, Text } from '@wisp/ui';
import type { EntityKey } from '@wisp/client';
import { useShell } from '../context.tsx';
import { rewindUndo, setWentBack } from './rewind.ts';
import '../i18n/lazy.ts';

export function TakenOut(props: { readonly id: EntityKey; readonly n: number }): JSX.Element {
  const shell = useShell();
  const t = shell.t;
  const [going, setGoing] = createSignal(false);
  const back = (): void => {
    setGoing(true);
    void shell.client.commands
      .run(rewindUndo, { id: props.id })
      .then(
        (r) => {
          setWentBack({ key: props.id, undone: true, text: '', attachments: [] });
          if (r.kept) shell.toast.show(t('shell.rewind.keptFiles'));
        },
        () => undefined,
      )
      .finally(() => setGoing(false));
  };
  return (
    <Inline gap="4" align="center" part="task.takenOut">
      <span data-kit="grow">
        <Divider />
      </span>
      <Text size="sm" tone="muted" nowrap>
        {t(props.n === 1 ? 'shell.rewind.out.one' : 'shell.rewind.out.many', { n: props.n })}
      </Text>
      <Button variant="link" size="sm" loading={going()} onClick={back} part="task.takenOut.back">
        {t(props.n === 1 ? 'shell.rewind.undo.one' : 'shell.rewind.undo.many')}
      </Button>
      <span data-kit="grow">
        <Divider />
      </span>
    </Inline>
  );
}
