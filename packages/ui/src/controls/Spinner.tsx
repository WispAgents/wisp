// What a control says while it's busy (a Button's loading, a control's pending act): its label is in the tooltip and read
// aloud, and when it has gone on a while it says so instead ("Still waiting: …"), so a command waiting on a computer
// that's away is never silent (TRY-12). In a sign's place it draws the kit's still mark; over a button it draws nothing,
// the button's own words are dimmed (ADR-0236).
import { createSignal, type JSX } from 'solid-js';
import { useT } from '../core/i18n.tsx';
import { useTimeout } from '../blocks/rich-scope.ts';
import { AtWork } from '../content/AtWork.tsx';

/** how long before the tooltip says it's still waiting */
export const SLOW_MS = 15_000;

export function Spinner(props: { readonly label?: string; readonly in?: string }): JSX.Element {
  const t = useT();
  const [slow, setSlow] = createSignal(false);
  // the component's own timeout (rich-scope.ts): cleared when the spinner goes
  useTimeout().start(SLOW_MS, () => setSlow(true));
  const text = (): string => (slow() ? t('loading.slow') : (props.label ?? t('loading')));
  return (
    <span data-kit="spinner" data-in={props.in} data-slow={slow() ? '' : undefined} role="status" aria-label={text()} title={text()}>
      <AtWork />
    </span>
  );
}
