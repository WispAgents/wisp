// The PR pane's review section (TRY-36): what another harness's review of the PR's head found, the bugs first, then
// what nobody asked for in its own group, who reviewed, and Ask to fix (the findings in the reply box, not sent).
// Hidden while there's no finished review of this PR's current head; the PR strip's review chip says the rest.
import { For, Show, createMemo, type JSX } from 'solid-js';
import { Button, Inline, PaneHead, Stack, Text, useSignal } from '@wisp/ui';
import { useShell } from '../shell.ts';
import { useTask } from '../task-context.tsx';
import { at, findingsText, reviewSection, type FindingSeverity, type ReviewFinding } from './review.ts';
import '../i18n/lazy.ts';

const SEV_TONE: Readonly<Record<FindingSeverity, 'bad' | 'warn' | 'muted'>> = { high: 'bad', medium: 'warn', low: 'muted' };

export function PrReview(props: { readonly url: string; readonly number: number; readonly canAsk: boolean }): JSX.Element {
  const shell = useShell();
  const task = useTask();
  const t = shell.t;
  const agents = useSignal(task.client.entities.list<{ id: string; name: string }>('agent'));
  const sec = createMemo(() => reviewSection(task.task(), props.url));
  const by = (): string => {
    const id = sec()?.review.by?.agent ?? '';
    return agents().find((a) => a.id === id)?.name ?? (id || t('shell-task.pr.rv.another'));
  };
  const ask = (): void => {
    const s = sec();
    if (!s) return;
    // a phone's panel covers the reply box: it closes, so the text is in view (as Ask to fix on a check)
    if (shell.nav().layout === 'stack') shell.navigate({ t: 'closeSide' });
    const box = shell.prompts?.get('reply');
    box?.set(findingsText(by(), props.number, s));
    box?.focus();
  };
  const row = (f: ReviewFinding): JSX.Element => (
    <Stack gap="0" as="li" part="side.pr.review.finding">
      <Inline gap="2">
        <Text size="xs" weight="medium" tone={SEV_TONE[f.severity]}>
          {t(`shell-task.pr.rv.${f.severity}`)}
        </Text>
        <Show when={at(f)}>
          {(w) => (
            <Text size="xs" tone="muted" truncate>
              {w()}
            </Text>
          )}
        </Show>
      </Inline>
      <Text size="sm">{f.text}</Text>
      <Show when={f.rule}>
        {(r) => (
          <Text size="xs" tone="muted">
            {t('shell-task.pr.rv.breaks', { rule: r() })}
          </Text>
        )}
      </Show>
    </Stack>
  );
  return (
    <Show when={sec()}>
      {(s) => (
        <Stack gap="1" part="side.pr.review">
          <PaneHead title={t('shell-task.pr.rv.title')} {...(s().review.findings.length > 0 && { meta: String(s().review.findings.length) })} />
          <Show when={s().review.summary}>
            {(line) => (
              <Text as="p" size="sm" tone="muted">
                {line()}
              </Text>
            )}
          </Show>
          <Show when={s().bugs.length > 0}>
            <Stack gap="2" as="ul" part="side.pr.review.bugs">
              <For each={s().bugs}>{row}</For>
            </Stack>
          </Show>
          <Show when={s().unasked.length > 0}>
            <Stack gap="1" part="side.pr.review.unasked">
              <PaneHead title={t('shell-task.pr.rv.unasked')} meta={String(s().unasked.length)} />
              <Stack gap="2" as="ul">
                <For each={s().unasked}>{row}</For>
              </Stack>
            </Stack>
          </Show>
          <Inline gap="2" justify="between">
            <Text size="xs" tone="muted" part="side.pr.review.by">
              {t('shell-task.pr.rv.by', { name: by() })}
            </Text>
            <Show when={props.canAsk && s().review.findings.length > 0}>
              <Button size="xs" variant="ghost" icon="wizard" part="side.pr.review.ask" title={t('shell-task.pr.rv.askTitle')} onClick={ask}>
                {t('shell-task.pr.askFix')}
              </Button>
            </Show>
          </Inline>
        </Stack>
      )}
    </Show>
  );
}
