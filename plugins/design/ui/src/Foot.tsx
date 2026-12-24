// `design.foot`, over the task's reply box: the agent's ask to look at the app (its `wisp_preview` open: a card with
// Open Design, dismissed per ask), and the notes waiting for the next message (numbered as on the page, each with ×,
// and Send notes to send them alone). Nothing while Design mode is off.
import { Show, createMemo, type JSX } from 'solid-js';
import type { EntityKey, Json } from '@wisp/client';
import type { ExtensionProps } from '@wisp/shell/contract';
import { useShell } from '@wisp/shell';
import { Button, Callout, CommentTray, useSignal } from '@wisp/ui';
import { whereOf, type Pin } from './model.ts';
import { whereWords } from './where.ts';
import { designOpen, openDesign } from './open.ts';
import { pinsOf, seenOf } from './pins.ts';
import { keyOf, taskView } from './row.ts';
import { previewAnswered } from './commands.ts';
import { sendNotes } from './send.ts';
import { designOn } from './setting.ts';
import { t } from './i18n.ts';
import './i18n/lazy.ts';

export default function Foot(props: ExtensionProps): JSX.Element {
  const shell = useShell();
  const nav = useSignal(shell.nav);
  const on = useSignal(designOn(props.client));
  const key = createMemo(() => {
    const id = props.id ?? props.session?.()?.id;
    return id ? keyOf(props.client, String(id)) : undefined;
  });
  const view = createMemo(() => taskView(props.session?.()));
  // the asks you dismissed, per task (the last seq): a new ask shows again
  const seen = seenOf(props.client);
  const seenNow = useSignal(seen.value);
  const ask = createMemo(() => {
    const s = view()?.preview.suggest;
    const k = key();
    if (!s || !k || shell.platform.phone || shell.platform.mobile) return undefined;
    const dismissed = Number((seenNow() as Record<string, unknown>)[k] ?? 0);
    return s.seq > dismissed && !designOpen(nav(), k) ? s : undefined;
  });
  const dismiss = (k: string, seq: number): void => {
    seen.set((cur) => ({ ...(cur as Record<string, Json>), [k]: seq }));
    // a wisp too old to know the word: this browser remembers all the same
    void shell.client.commands.run(previewAnswered, { key: k as EntityKey, seq }).catch(() => undefined);
  };
  const pins = pinsOf(props.client);
  const all = useSignal(pins.store.value);
  const drafts = createMemo((): readonly Pin[] => {
    const k = key();
    return k ? (((all() as unknown as Record<string, readonly Pin[]>)[k] ?? []) as readonly Pin[]).filter((p) => p.state === 'draft') : [];
  });
  const send = (): void => {
    const k = key();
    if (k) void sendNotes(props.client, k as EntityKey).catch(() => shell.toast.error(t('design.notes.sendFailed')));
  };
  return (
    <Show when={on()}>
      <Show when={ask()}>
        {(s) => (
          <Callout
            part="design.suggest"
            tone="accent"
            icon="design"
            title={t('design.suggest.title')}
            action={
              <Button
                size="sm"
                variant="primary"
                icon="design"
                onClick={() => {
                  const k = key();
                  if (!k) return;
                  dismiss(k, s().seq);
                  openDesign(shell, nav(), k, false);
                }}
              >
                {t('design.suggest.open')}
              </Button>
            }
            onDismiss={() => {
              const k = key();
              if (k) dismiss(k, s().seq);
            }}
          >
            {[s().note, s().path].filter(Boolean).join(' · ')}
          </Callout>
        )}
      </Show>
      <CommentTray
        part="design.tray"
        line={t('design.tray', { count: drafts().length })}
        send={{ label: t('design.tray.send'), onClick: send }}
        removeLabel={t('design.notes.remove')}
        items={drafts().map((p) => ({ key: p.id, n: p.n, say: p.note || t('design.tray.noWords'), where: whereOf(p, whereWords()), onRemove: () => key() && pins.update(key() as string, (cur) => cur.filter((x) => x.id !== p.id)), onOpen: () => key() && openDesign(shell, nav(), key() as string, false) }))}
      />
    </Show>
  );
}
