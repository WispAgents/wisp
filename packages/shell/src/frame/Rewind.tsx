// Edit from here… (ADR-0256): what leaves the conversation and what the agent knows after, and whether the files go back
// too: kept unless you pick otherwise, with what would be lost named first. Nothing is sent before its button.
import { For, Show, createResource, createSignal, type JSX } from 'solid-js';
import { type EntityKey } from '@wisp/client';
import { Button, Inline, RadioGroup, Stack, Text } from '@wisp/ui';
import { useShell } from '../context.tsx';
import { rewind, rewindPreview, setWentBack, type RewindPreview } from './rewind.ts';
import '../i18n/lazy.ts';

/** The files named before the rest are counted. */
const NAMED = 5;

export default function Rewind(props: { readonly params: { readonly id: string; readonly turn: string } }): JSX.Element {
  const shell = useShell();
  const t = shell.t;
  const key = props.params.id as EntityKey;
  const [files, setFiles] = createSignal(false);
  const [going, setGoing] = createSignal(false);
  const close = (): void => shell.navigate({ t: 'closeOverlay', id: 'shell.rewind' as never });
  const refused = (e: unknown): void => {
    shell.toast.error(e instanceof Error ? e.message : String(e));
    close();
  };
  const [look] = createResource(() =>
    shell.client.commands.run(rewindPreview, { id: key, turn: props.params.turn }).catch((e: unknown): undefined => void refused(e)),
  );
  const leaves = (p: RewindPreview): string => {
    const n = p.messages;
    const what = t(n <= 1 ? 'shell.rewind.one' : n === 2 ? 'shell.rewind.two' : 'shell.rewind.many', { n: n - 1 });
    const after = p.how === 'told' ? 'shell.rewind.told' : n <= 1 ? 'shell.rewind.forgets.one' : n === 2 ? 'shell.rewind.forgets.two' : 'shell.rewind.forgets.many';
    return `${what} ${t(after, { name: p.agent })}`;
  };
  const besides = (p: RewindPreview): string =>
    [
      p.running && t('shell.rewind.running'),
      p.helpers.length > 0 && t('shell.rewind.helpers', { names: p.helpers.join(', ') }),
      p.queued > 0 && t('shell.rewind.queued'),
    ]
      .filter(Boolean)
      .join(' ');
  const lost = (f: { files: readonly string[]; commits: number }): string => {
    const n = f.files.length;
    const fs = n > 0 && t(n === 1 ? 'shell.rewind.lost.file' : 'shell.rewind.lost.files', { n });
    const cs = f.commits > 0 && t(f.commits === 1 ? 'shell.rewind.lost.commit' : 'shell.rewind.lost.commits', { n: f.commits });
    return t('shell.rewind.lost', { what: [fs, cs].filter(Boolean).join(', ') });
  };
  const go = (p: RewindPreview): void => {
    setGoing(true);
    void shell.client.commands.run(rewind, { id: key, turn: props.params.turn, files: files(), stop: p.running }).then((r) => {
      setWentBack({ key, text: r.text, attachments: r.attachments });
      close();
    }, refused);
  };
  return (
    <Stack gap="6" part="rewind.body">
      <Show when={look()} fallback={<Text tone="muted">{t('shell.rewind.looking')}</Text>}>
        {(p) => (
          <>
            <Text as="p" tone="muted">
              {leaves(p())}
            </Text>
            <Show when={besides(p())}>{(x) => <Text as="p">{x()}</Text>}</Show>
            <Show when={p().files} fallback={<Text as="p" tone="muted">{t('shell.rewind.stay', { why: p().noFiles ?? '' })}</Text>}>
              {(f) => (
                <Show when={f().files.length > 0 || f().commits > 0} fallback={<Text as="p" tone="muted">{t('shell.rewind.same')}</Text>}>
                  <RadioGroup
                    label={t('shell.rewind.files')}
                    hideLabel
                    value={files() ? 'back' : 'keep'}
                    onChange={(v) => setFiles(v === 'back')}
                    options={[
                      { value: 'keep', label: t('shell.rewind.keep'), hint: t('shell.rewind.keep.hint') },
                      { value: 'back', label: t('shell.rewind.back'), hint: t('shell.rewind.back.hint') },
                    ]}
                  />
                  <Show when={files()}>
                    <Stack gap="2" part="rewind.lost">
                      <Text tone="bad" weight="medium">
                        {lost(f())}
                      </Text>
                      <For each={f().files.slice(0, NAMED)}>
                        {(x) => (
                          <Text size="sm" mono truncate title={x}>
                            {x}
                          </Text>
                        )}
                      </For>
                      <Show when={f().files.length > NAMED}>
                        <Text size="sm" tone="muted">
                          {t('shell.rewind.more', { n: f().files.length - NAMED })}
                        </Text>
                      </Show>
                    </Stack>
                  </Show>
                </Show>
              )}
            </Show>
            <Inline gap="4" justify="end">
              <Button variant="ghost" onClick={close} part="rewind.cancel">
                {t('shell.stop.cancel')}
              </Button>
              <Button variant={files() ? 'danger' : 'primary'} loading={going()} onClick={() => go(p())} part="rewind.go">
                {t(files() ? 'shell.rewind.go.files' : 'shell.rewind.go')}
              </Button>
            </Inline>
          </>
        )}
      </Show>
    </Stack>
  );
}
