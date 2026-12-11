// The rows that aren't one task: a compare task's head (one launch on several harnesses, a row per
// run under it), a plan that hasn't started (Scheduled), a draft (Drafts), and a section's heading.

import { createMemo, Show, type JSX } from 'solid-js';
import { Button, Dot, FoldHead, Gap, Icon, IconButton, ListRow, ProjectBadge, ProjectHead, Text, Time, futureLabel, useSignal } from '@wisp/ui';
import type { ProjectColor } from '@wisp/tokens';
import { computed, type EntityKey, type ExtensionId, type Json } from '@wisp/client';
import { orderIdOf } from '../model/order-read.ts';
import type { Entry, SectionId } from '../model/sections.ts';
import { freshForLater } from '../model/sections.ts';
import { colorToken, KIND, type Plan, type Row, type SessionRow } from '../types.ts';
import { follow } from './follow.ts';
import { kitT } from './say.ts';
import { useEnv } from './env.ts';
import { flatSession } from '../model/wire.ts';
import '../i18n/lazy.ts';

type Group = Extract<Entry, { kind: 'group' }>;

/** The compare task as a whole: asking if any run asks, working while any works, done once all are. */
export function GroupRow(props: { readonly entry: Group; readonly section?: SectionId | undefined }): JSX.Element {
  const env = useEnv();
  const t = env.shell.t;
  const orderId = (): string => orderIdOf(props.entry);
  // the runs' own rows, so a run finishing repaints the head's count
  const live = follow(() => {
    const keys = props.entry.runs.map((r) => r.key);
    return computed(() => keys.map((k) => flatSession(env.client.entities.row<SessionRow>(KIND.session, k)())).filter((r): r is SessionRow => r !== undefined));
  });
  const first = (): SessionRow | undefined => live()[0];
  const finished = (): number => live().filter((r) => r.state === 'review' || r.state === 'done').length;
  const state = (): string =>
    live().some((r) => r.state === 'waiting') ? 'waiting' : live().some((r) => r.state === 'running') ? 'running' : live().every((r) => r.state === 'done') ? 'done' : 'review';
  const status = (): string =>
    state() === 'waiting'
      ? t('shell-list.group.asking')
      : state() === 'running'
        ? t('shell-list.group.finished', { n: finished(), of: live().length })
        : state() === 'done'
          ? t('shell-list.group.done')
          : t('shell-list.group.pick');
  const review = (): EntityKey[] => props.entry.runs.filter((r) => live().find((x) => x.id === r.s.id)?.state === 'review').map((r) => r.key);
  const compare = (e: MouseEvent): void => {
    e.stopPropagation();
    const k = props.entry.runs[0]?.key;
    if (k) env.client.navigate({ t: 'openOverlay', overlay: { kind: 'dialog', id: 'shell.compare' as never, params: { id: k } as Json } });
  };
  const markAll = (): void => {
    const ks = review();
    env.act((m) => {
      for (const k of ks) m.toggleDone(env.actions, k);
    });
  };
  return (
    <Show when={first()}>
      {(s) => (
        <ListRow
          // a task row's layout: the title has the first line, vs Compare and the time sit under it (audit C #5: on one
          // line with them the title was cut to a few letters, 55 px of a 360 px phone)
          layout="feed"
          part="list.group"
          title={s().title}
          // its project's two letters in its colour, as a task row's (owner 2026-12-11); no project: the dot
          lead={
            (s().projectName || s().project) ? (
              <ProjectBadge name={(s().projectName || s().project) as string} color={colorToken(s().color)} part={'list.row.mark card.dot' as `${string}.${string}`} />
            ) : (
              <Dot color={colorToken(s().color)} size="md" {...(state() === 'running' ? { live: true } : {})} />
            )
          }
          sub={
            <Text size="sm" tone={state() === 'waiting' ? 'warn' : 'muted'} truncate>
              {status()}
            </Text>
          }
          // v1 task-head .it-side: vs Compare, always there (the shell's Compare runs)
          pills={
            <Button variant="ghost" size="xs" mark="vs" title={t('shell-list.group.compareTitle')} part="list.group.compare" onClick={compare}>
              {t('shell-list.group.compare')}
            </Button>
          }
          time={<Time at={Math.max(...live().map((r) => r.updatedAt))} now={env.now()} t={env.timeT ?? kitT(t)} />}
          actions={
            <>
              <Show when={review().length > 0} fallback={<Gap size="sm" />}>
                <IconButton icon="done" size="sm" tone="good" label={t('shell-list.group.mark-all')} onClick={markAll} />
              </Show>
              {env.reorderMod?.()?.OrderButtons({ section: props.section, orderId: orderId() })}
            </>
          }
          reorder={env.rowReorder?.(props.section, orderId())}
          quiet={state() === 'done'}
        />
      )}
    </Show>
  );
}

const PLAN_ICON = { reminder: 'bell', draft: 'pen', task: 'clock' } as const;

/** A scheduled task or reminder that hasn't started, or a draft: it opens its plan page. */
export function PlanRow(props: { readonly plan: Row<Plan>; readonly section?: SectionId | undefined }): JSX.Element {
  const env = useEnv();
  const t = env.shell.t;
  const orderId = (): string => `p:${props.plan.id}`;
  const open = (): void => env.client.navigate({ t: 'openView', id: 'later.plan' as ExtensionId, params: { id: props.plan.id } as Json });
  return (
    // v1 later.js planRows: a feed row like a task's (its icon in the dot column, so the title lines up with every
    // row's), one line under the title: what it is, then its project (audit D #4: two lines, out of line on phones)
    <ListRow
      layout="feed"
      part={props.plan.kind === 'draft' ? 'list.draft' : 'list.plan'}
      title={props.plan.title}
      lead={<Icon name={PLAN_ICON[props.plan.kind]} size="sm" tone="muted" />}
      sub={[props.plan.after !== undefined ? t('shell-list.plan.after', { title: props.plan.after }) : t(`shell-list.plan.${props.plan.kind}`), props.plan.project]
        .filter(Boolean)
        .join(' · ')}
      time={
        <Show
          when={props.plan.kind === 'draft'}
          fallback={
            <Text size="xs" tone="faint" numeric nowrap>
              {futureLabel(props.plan.at, env.now())}
            </Text>
          }
        >
          <Time at={props.plan.at} now={env.now()} t={env.timeT ?? kitT(t)} />
        </Show>
      }
      actions={env.reorderMod?.()?.OrderButtons({ section: props.section, orderId: orderId() })}
      reorder={env.rowReorder?.(props.section, orderId())}
      onOpen={open}
    />
  );
}

/** A project's line over its rows (several picked): its dot and name, from the list's projects. */
export function ProjectGroupHead(props: { readonly id: string }): JSX.Element {
  const env = useEnv();
  const projects = useSignal(env.model.projects);
  const p = createMemo(() => projects().find((x) => x.id === props.id));
  return <ProjectHead name={p()?.name ?? env.shell.t('shell-list.projects.other')} color={`pc-${p()?.color || 'slate'}` as ProjectColor} {...(p()?.path ? { title: p()?.path as string } : {})} />;
}

/** A section's heading: folds it, with its count, and For later's "2 new" from the crew. */
export function SectionHead(props: { readonly id: SectionId; readonly count: number; readonly open: boolean; readonly entries?: readonly Entry[] }): JSX.Element {
  const env = useEnv();
  const t = env.shell.t;
  const fresh = (): number => (props.id === 'forLater' ? freshForLater(props.entries ?? env.sections()[props.id]) : 0);
  return (
    <FoldHead
      part={`list.section.${props.id} section.heading`}
      title={t(`shell-list.section.${props.id}`)}
      count={props.count}
      open={props.open}
      onToggle={() => env.model.toggleSection(props.id)}
      {...(fresh() ? { badge: t('shell-list.section.new', { n: fresh() }) } : {})}
    />
  );
}
