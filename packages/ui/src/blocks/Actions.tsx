// The `actions` block: what to do next, as buttons; the first is the one to press. A step with a command runs in the
// task's folder (BlockContext.run; `confirm` asks first, in place) and shows its exit code and output under the row;
// a step with a reply sends it to the agent (and says Sent). Without a host for either, the step is plain text.
import { For, Show, createSignal, type JSX } from 'solid-js';
import { Button } from '../controls/Button.tsx';
import { InlineMd } from './content-parts.tsx';
import { useBlockT, useBlocks } from './context.tsx';
import { bool, items, opt, str } from './read.ts';
import { RunOut, RunRefused, useRun } from './run-result.tsx';
import type { BlockProps } from './types.ts';

interface Step {
  readonly label: string;
  readonly command: string | undefined;
  readonly reply: string | undefined;
  readonly detail: string | undefined;
  readonly confirm: boolean;
}

function Row(props: { readonly step: Step; readonly index: number }): JSX.Element {
  const ctx = useBlocks();
  const t = useBlockT();
  const s = props.step;
  const runner = s.command ? useRun(() => s.command ?? '', () => s.label) : undefined;
  const [asking, setAsking] = createSignal(false);
  const [sent, setSent] = createSignal(false);
  const can = (): boolean => (s.command ? !!runner : !!ctx.reply);
  const go = (): void => {
    if (s.command) {
      if (s.confirm && !asking()) return void setAsking(true);
      setAsking(false);
      runner?.go();
    } else {
      const out = ctx.reply?.(s.reply ?? s.label);
      setSent(true);
      if (out && typeof (out as PromiseLike<unknown>).then === 'function') {
        void Promise.resolve(out).then(
          (ok) => ok === false && setSent(false),
          () => setSent(false),
        );
      }
    }
  };
  const words = (): JSX.Element => (
    <>
      {s.label}
      <Show when={s.command && s.command !== s.label}>
        {' '}
        <code data-kit="rb-act-cmd">{s.command}</code>
      </Show>
    </>
  );
  // what a press does or did, for the pointer and a screen reader: the words on the button stay as they are
  const tip = (): string | undefined => {
    if (!s.command) return sent() ? t('block.actions.sent') : undefined;
    return runner?.busy() ? t('block.run.running') : runner?.result() ? t('block.actions.again') : s.command;
  };
  return (
    <li data-kit="rb-act" data-part="block.actions.item" style={{ '--k': String(props.index) }}>
      <Show when={can()} fallback={<span data-kit="rb-act-plain">{words()}</span>}>
        <Button
          part="block.actions.go"
          variant={props.index === 0 ? 'primary' : 'secondary'}
          icon={s.command ? (runner?.result() ? 'rerun' : 'play') : sent() ? 'check' : undefined}
          loading={runner?.busy()}
          disabled={sent()}
          title={tip()}
          aria-label={sent() ? `${s.label}: ${t('block.actions.sent')}` : undefined}
          onClick={go}
        >
          {words()}
        </Button>
      </Show>
      <Show when={s.detail || asking() || runner?.result() || runner?.error()}>
        <div data-kit="rb-act-under">
          <Show when={s.detail}>
            {(d) => (
              <span data-kit="rb-act-detail">
                <InlineMd source={d()} part="block.actions.detail" />
              </span>
            )}
          </Show>
          <Show when={asking()}>
            <div data-kit="rb-act-ask" data-layout="wrap" role="group" aria-label={t('block.actions.confirm')}>
              <span>{t('block.actions.confirm')}</span>
              <Button size="sm" part="block.actions.confirm" onClick={go}>
                {t('block.actions.confirmRun')}
              </Button>
              <Button size="sm" variant="ghost" part="block.actions.cancel" onClick={() => setAsking(false)}>
                {t('block.actions.cancel')}
              </Button>
            </div>
          </Show>
          <Show when={runner?.result()}>{(r) => <RunOut result={r()} command={s.command ?? ''} />}</Show>
          <Show when={runner?.error()}>{(e) => <RunRefused reason={e()} />}</Show>
        </div>
      </Show>
    </li>
  );
}

export function ActionsBlock(props: BlockProps): JSX.Element {
  const t = useBlockT();
  const steps = (): Step[] =>
    items<Step>(
      props.block['items'],
      (o) => ({ label: str(o['label']) || opt(o['command']) || opt(o['reply']) || t('block.actions.name'), command: opt(o['command']), reply: opt(o['reply']), detail: opt(o['detail']) ?? opt(o['note']), confirm: bool(o['confirm']) }),
      (s) => ({ label: s, command: s, reply: undefined, detail: undefined, confirm: false }),
    );
  return (
    <ul data-kit="rb-actions" data-layout="wrap" data-part="block.actions" aria-label={str(props.block['title']) || undefined}>
      <For each={steps()}>{(s, i) => <Row step={s} index={i()} />}</For>
    </ul>
  );
}
