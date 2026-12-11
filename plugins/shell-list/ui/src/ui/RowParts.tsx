// The cells of a task row, each from the row model (model/row.ts): the agent's mark in the project's
// colour, the line under the title (live, held, scheduled or the report), the run line (harness,
// model, where it runs, project, branch), the pills, the RAM and the time, and the hover actions.
// Every cell keeps its place whatever the task says, so a row never shifts (design/layout.md §4).

import { routeOf, routeTip, type HarnessUiDef, type RouteSeen } from '@wisp/shell';
import { For, Match, Show, Switch, type JSX } from 'solid-js';
import { Dot, Face, ForKeyed, Gap, GoalPill, Icon, OverlapPill, Pill, ProjectBadge, RowButton, RowLogo, RowPill, RowRun, SubsPill, Text, Time, futureLabel, timeTitle, useSignal } from '@wisp/ui';
import type { EntityKey } from '@wisp/client';
import { colorToken, type SessionRow } from '../types.ts';
import { rowMark, type PillView, type RowView, type RunView, type SubView } from '../model/row.ts';
import { crewFaceOf, type CrewFace } from '../model/crew-face.ts';
import { say } from './say.ts';
import { useEnv } from './env.ts';
import '../i18n/lazy.ts';

export function Mark(props: { readonly s: SessionRow; readonly view: RowView; readonly name: string; /** a subagent under its lead: its harness's logo */ readonly sub?: boolean }): JSX.Element {
  const env = useEnv();
  const m = (): RowView['mark'] => props.view.mark;
  const member = (): CrewFace | undefined => (props.s.crew && m().kind === 'agent' ? crewFaceOf(env.crewMembers(), props.s) : undefined);
  // the project as two letters in its colour (owner 2026-12-11: in place of the dot); a task in no project keeps the dot
  const project = (): string | undefined => props.s.projectName || props.s.project || undefined;
  // fast path (~99% of rows): normal agent mark rendered directly without mounting a 4-branch <Switch>
  return (
    <Show
      when={m().kind === 'agent' && !member() && !props.sub}
      fallback={
        <Switch>
          <Match when={props.sub && !member()}>
            <HarnessMark s={props.s} />
          </Match>
          <Match when={member()}>
            {(f) => (
              <Face
                avatar={f().avatar}
                name={f().name}
                {...(f().color !== undefined && { color: f().color as string })}
                size="xs"
                mood={f().mood}
                label={f().name}
                part={'list.row.mark crew.dot' as `${string}.${string}`}
              />
            )}
          </Match>
          <Match when={m().kind === 'bell'}>
            <Icon name="bell" size="md" tone="muted" label={env.shell.t('shell-list.mark.reminder')} part="list.row.mark" />
          </Match>
          <Match when={m().kind === 'origin' ? (m() as Extract<RowView['mark'], { kind: 'origin' }>) : undefined}>
            {(o) => <Icon name={o().icon} size="md" tone="muted" label={say(env.shell.t, o().title, env.now)} part="list.row.mark" />}
          </Match>
        </Switch>
      }
    >
      <Show
        when={project()}
        fallback={
          <Dot
            size="md"
            color={props.s.state === 'waiting' ? undefined : colorToken(undefined)}
            tone={props.s.state === 'waiting' ? 'warn' : undefined}
            live={props.s.state === 'waiting' || (m().kind === 'agent' && (m() as { readonly live: boolean }).live)}
            part={'list.row.mark card.dot' as `${string}.${string}`}
          />
        }
      >
        {(name) => (
          <ProjectBadge
            name={name()}
            color={colorToken(props.s.color)}
            also={props.s.places?.slice(1).map((p) => ({ name: p.name, color: colorToken(p.color) }))}
            part={'list.row.mark card.dot' as `${string}.${string}`}
          />
        )}
      </Show>
    </Show>
  );
}

/** The line under the title as v1 has it (#feed .it-sub): its words alone (an icon before them for a held or scheduled
 *  task); its tone and tooltip go on the row's sub (`subOf`). */
export function SubLine(props: { readonly sub: SubView | undefined }): JSX.Element {
  const env = useEnv();
  return (
    <Show when={props.sub}>
      {(sub) => (
        <>
          <Show when={sub().icon}>{(ic) => <Icon name={ic()} size="xs" tone={sub().held ? 'warn' : 'muted'} />}</Show>
          {say(env.shell.t, sub().text, env.now)}
        </>
      )}
    </Show>
  );
}

/** The sub's tone (running in accent ink, waiting in warn) and its tooltip. */
export function subOf(sub: SubView | undefined, t: (k: string) => string, now: number | (() => number)): { tone: 'accent-ink' | 'warn' | 'muted'; title: string | undefined } {
  const tone = sub?.live === 'running' ? 'accent-ink' : sub?.live === 'waiting' ? 'warn' : 'muted';
  return { tone, title: sub?.title ? say(t as never, sub.title ?? sub.text, now) : undefined };
}

/** Harness · model · where: the row's third line (v1 feed.js runLine(): nothing else; the project and the branch are
 *  the task page's details, split.css hides .q-proj in the sidebar). */
/** The harness's logo as the row shows it (v1 runBadge: Auto's accent dot on its corner when it picked the run). */
export function HarnessMark(props: { readonly s: SessionRow }): JSX.Element {
  const env = useEnv();
  const route = (): RouteSeen | undefined => routeOf({ ext: (props.s as { ext?: unknown }).ext });
  const mark = () => rowMark(props.s, (a) => env.harnessesById().get(a)?.logo);
  return (
    <Switch
      fallback={
        <Show when={route()}>
          <Dot tone="accent" />
        </Show>
      }
    >
      <Match when={((m) => (m && 'factory' in m ? m : undefined))(mark())}>
        <Icon name="queue" size="xs" tone="muted" part="list.row.factory" />
      </Match>
      <Match when={((m) => (m && 'logo' in m ? m.logo : undefined))(mark())}>{(src) => <RowLogo src={src()} routed={!!route()} />}</Match>
    </Switch>
  );
}

export function RunLine(props: { readonly run: RunView; readonly s: SessionRow; /** this computer goes unsaid (a desktop's two-line row) */ readonly noWhere?: boolean }): JSX.Element {
  const env = useEnv();
  const route = (): RouteSeen | undefined => routeOf({ ext: (props.s as { ext?: unknown }).ext });
  /** the harness as its plugin registered it: v1's name ("Claude Code") and logo */
  const harness = (): HarnessUiDef | undefined => env.harnessesById().get(props.s.agent);
  // a factory run's line is the factory's words (no harness, no mark: it runs no agent of its own)
  const factory = (): boolean => props.run.agent === 'factory';
  const name = (): string => (factory() ? env.shell.t('shell-list.run.factory', { name: props.run.agentName }) : (harness()?.name ?? props.run.agentName));
  return (
    <RowRun
      part="list.row.run card.run"
      logo={factory() ? undefined : <HarnessMark s={props.s} />}
      name={name()}
      // a trial's runs share a harness: the run's one change leads, so a long model name never cuts it (v1 runVariant)
      model={[...(props.run.variant ?? []).map((v) => say(env.shell.t, v, env.now)), props.run.model].filter(Boolean).join(' · ') || undefined}
      // the tip names the harness as its plugin registered it, as the line does
      title={route() ? routeTip(route() as RouteSeen, env.shell.t) : say(env.shell.t, { ...props.run.title, vars: { ...props.run.title.vars, agent: name() } }, env.now)}
      where={{ icon: props.run.sandbox ? 'box' : props.run.remote ? 'server' : 'laptop', text: props.run.where }}
      local={!props.run.sandbox && !props.run.remote}
      noWhere={props.noWhere === true && !props.run.sandbox && !props.run.remote}
    />
  );
}

/** The state as v1's sidebar draws it (split.css #feed .it-side .pill: 19px, no fill, its dot). */
const ROW_TONE: Readonly<Record<string, 'info' | 'warn' | 'bad' | 'neutral' | undefined>> = { good: undefined, accent: 'info', info: 'info', warn: 'warn', bad: 'bad', neutral: 'neutral' };

function OnePill(props: { readonly p: PillView }): JSX.Element {
  const env = useEnv();
  const label = (): string => say(env.shell.t, props.p.label, env.now);
  const title = (): string | undefined => (props.p.title ? say(env.shell.t, props.p.title, env.now) : undefined);
  if (props.p.id === 'status' && !props.p.icon)
    return (
      <RowPill
        tone={ROW_TONE[props.p.tone] ?? 'neutral'}
        label={label()}
        part={'list.pill.status card.status' as `${string}.${string}`}
        {...(title() !== undefined ? { title: title() as string } : {})}
      />
    );
  return (
    <Pill
      tone={props.p.tone}
      variant={props.p.variant ?? 'plain'}
      size="sm"
      part={(V1_PILL[props.p.id] ? `list.pill.${props.p.id} ${V1_PILL[props.p.id]}` : `list.pill.${props.p.id}`) as `${string}.${string}`}
      {...(props.p.dot ? { dot: true } : {})}
      {...(props.p.live ? { live: true } : {})}
      {...(props.p.icon ? { icon: props.p.icon } : {})}
      {...(title() !== undefined ? { title: title() as string } : {})}
    >
      {label()}
    </Pill>
  );
}

/** What makes a pill another element: its id, and whether the status draws as v1's dot (OnePill's branch). */
const pillKey = (p: PillView): string => `${p.id}${p.id === 'status' && !p.icon ? '' : ':pill'}`;

/** The pills by key, each made once: the row's view is made again on every change (opening a task, the clock, the
 *  selection), and a list of new objects took every pill down and put it back (B32). Its words update in place. */
function PillsBy(props: { readonly pills: () => readonly PillView[] }): JSX.Element {
  return <ForKeyed each={props.pills()} by={pillKey}>{(p) => <OnePill p={p()} />}</ForKeyed>;
}

const NO_PILLS: readonly PillView[] = [];

export function Pills(props: { readonly view: RowView }): JSX.Element {
  const env = useEnv();
  const phone = env.shell.platform.phone;
  const statusPills = (): readonly PillView[] => (props.view.pills.length === 0 ? NO_PILLS : props.view.pills.filter((p) => p.id === 'status' && !(phone && p.plain)));
  const otherPills = (): readonly PillView[] => (props.view.pills.length === 0 ? NO_PILLS : props.view.pills.filter((p) => p.id !== 'status'));
  return (
    <>
      {/* a phone's row drops the plain Finished: its section (Needs you) and the unread dot already say it, and on 390 px
          it took the line the reply's words need; skip mounting <ForKeyed> when empty (~90% of rows) */}
      <Show when={statusPills().length > 0}>
        <PillsBy pills={statusPills} />
      </Show>
      <Show when={props.view.goal}>
        {(g) => <GoalPill n={g().n} progress={g().progress} paused={g().paused} title={say(env.shell.t, g().title, env.now)} part={'list.pill.goal card.goal' as `${string}.${string}`} />}
      </Show>
      <Show when={props.view.overlap}>{(o) => <OverlapPill n={o().n} title={say(env.shell.t, o().title, env.now)} part={'list.pill.overlap card.overlap' as `${string}.${string}`} />}</Show>
      <Show when={otherPills().length > 0}>
        <PillsBy pills={otherPills} />
      </Show>
      <Show when={props.view.ram}>
        {(ram) => (
          <Text size="xs" tone="muted" numeric nowrap title={env.shell.t('shell-list.row.ram-tip', { size: ram() })} part="list.row.ram">
            {ram()}
          </Text>
        )}
      </Show>
    </>
  );
}

export function AgoTime(props: { readonly view: RowView }): JSX.Element {
  const env = useEnv();
  return <Time at={props.view.time.at} now={env.now()} t={env.timeT} part={'list.row.time card.time' as `${string}.${string}`} />;
}

export function AheadTime(props: { readonly view: RowView }): JSX.Element {
  const env = useEnv();
  const tip = (): string | undefined => (props.view.time.title ? say(env.shell.t, props.view.time.title, env.now) : undefined);
  return (
    <Text size="xs" tone="faint" numeric nowrap title={tip() ?? timeTitle(props.view.time.at, env.now(), env.timeT)} part={'list.row.time card.time' as `${string}.${string}`}>
      {futureLabel(props.view.time.at, env.now())}
    </Text>
  );
}

export function TimeCell(props: { readonly view: RowView }): JSX.Element {
  return <Show when={props.view.time.kind === 'ahead'} fallback={<AgoTime view={props.view} />}><AheadTime view={props.view} /></Show>;
}

/** Save for later and Mark done, each in a fixed slot: a row without one keeps its space. More is the row's
 *  context menu (right-click, long-press), as v1 had it: two quick buttons, about 40px held (owner, 2026-11-10). */
/** v1's PARTS for a row's pills (#feed .it-side .pill.st-*, .pill.pr), so qa/parity.mjs measures them. */
const V1_PILL: Readonly<Record<string, string>> = { status: 'card.status', pr: 'card.pr' };

export function Actions(props: { readonly k: EntityKey; readonly view: RowView; readonly hover?: JSX.Element }): JSX.Element {
  const env = useEnv();
  const t = env.shell.t;
  // a desktop's row (docs/ux/2026-11-18-desktop.md #2): Later · Done (Reopen) · ⋯ in the time's slot; the phone apps
  // keep their swipes and long-press
  if (!env.swipes) return <SlotActions k={props.k} view={props.view} hover={props.hover} />;
  return (
    <>
      {props.hover}
      <Show when={props.view.quickLater !== 'gap'} fallback={<Gap size="sm" />}>
        <RowButton
          icon="bookmark"
          part={'list.row.later card.quickLater' as `${string}.${string}`}
          pressed={props.view.quickLater === 'unsave'}
          label={t(props.view.quickLater === 'unsave' ? 'shell-list.quick.unsave' : 'shell-list.quick.save')}
          onClick={() => env.act((m) => m.toggleForLater(env.actions, props.k))}
        />
      </Show>
      <Show when={props.view.quickDone !== 'none'}>
        <Show when={props.view.quickDone === 'show'} fallback={<Gap size="sm" />}>
          <RowButton icon="done" tone="good" part={'list.row.done card.quickDone' as `${string}.${string}`} label={t('shell-list.quick.done')} onClick={() => env.act((m) => m.toggleDone(env.actions, props.k))} />
        </Show>
      </Show>
    </>
  );
}

/** Later, Done (Reopen when done) and ⋯, each in its place in the time's slot (ListRow `slots`): a row without Later
 *  leaves its place empty, so Done and ⋯ never move. ⋯ opens the row's menu under it (right-click's twin). */
function SlotActions(props: { readonly k: EntityKey; readonly view: RowView; readonly hover?: JSX.Element }): JSX.Element {
  const env = useEnv();
  const t = env.shell.t;
  return (
    <>
      {props.hover}
      <Show when={props.view.quickLater !== 'gap'}>
        <RowButton
          slot={1}
          icon="bookmark"
          part={'list.row.later card.quickLater' as `${string}.${string}`}
          pressed={props.view.quickLater === 'unsave'}
          label={t(props.view.quickLater === 'unsave' ? 'shell-list.quick.unsave' : 'shell-list.quick.save')}
          onClick={() => env.act((m) => m.toggleForLater(env.actions, props.k))}
        />
      </Show>
      <Show when={props.view.quickDone === 'show'}>
        <RowButton slot={2} icon="done" tone="good" part={'list.row.done card.quickDone' as `${string}.${string}`} label={t('shell-list.quick.done')} onClick={() => env.act((m) => m.toggleDone(env.actions, props.k))} />
      </Show>
      <Show when={props.view.quickDone === 'reopen'}>
        <RowButton slot={2} icon="replay" part={'list.row.reopen' as `${string}.${string}`} label={t('shell-list.quick.reopen')} onClick={() => env.act((m) => m.toggleDone(env.actions, props.k))} />
      </Show>
      <RowButton slot={3} icon="dots" part={'list.row.more' as `${string}.${string}`} label={t('shell-list.quick.more')} onClick={(el) => env.menuAt(props.k, el)} />
    </>
  );
}

/** A lead's subagents on its row: fork · how many · chevron; a click folds them beneath it (owner 2026-12-11). */
export function SubsToggle(props: { readonly k: EntityKey; readonly n: number }): JSX.Element {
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
