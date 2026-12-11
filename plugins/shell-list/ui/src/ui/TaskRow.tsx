// One task's row, by key: it reads its own row signal, so a token streaming into this task repaints
// this row and nothing else (plan §4.6.9). Opening, selecting or hovering it moves nothing in it
// (fixed columns, gaps for the actions it lacks). On the phone app it swipes (design/mobile.md).

import { createMemo, lazy, Show, type JSX } from 'solid-js';
import { FeedItem, LazySwipe, ListRow, useSignal, type SwipeDir, type SwipeSide } from '@wisp/ui';
import type { EntityKey } from '@wisp/client';
import { agentName, RAW, rowLines, rowView, secondLine } from '../model/row.ts';
import { actionFor, type SwipeKind } from '../model/swipe.ts';
import type { SectionId } from '../model/sections.ts';
import type { SessionRow } from '../types.ts';
import { useEnv } from './env.ts';
import { Actions, AheadTime, AgoTime, HarnessMark, Mark, Pills, RunLine, SubLine, subOf } from './RowParts.tsx';
import { Slot } from './Slot.tsx';
import '../i18n/lazy.ts';

// only a lead that delegated subagents shows it: off the list's first screen
const SubsToggle = lazy(() => import('./SubsToggle.tsx'));

export interface SwipeConfig {
  readonly left: SwipeKind;
  readonly right: SwipeKind;
}

export interface TaskRowProps {
  readonly k: EntityKey;
  /** section this row sits in (Needs you, Working, Scheduled, For later support drag & hover reorder; Done ignores it) */
  readonly section?: SectionId | undefined;
  /** a run of a compare task, or a subagent under its lead: no swipe; a subagent has no quick actions */
  readonly nested?: 'run' | 'sub';
  /** the swipe's actions (a plugin may pick archive or delete) */
  readonly swipe?: SwipeConfig;
  /** how many subagents this task delegated: its fork pill folds them beneath */
  readonly subs?: number;
}

const DEFAULT_SWIPE: SwipeConfig = { left: 'later', right: 'done' };

export function TaskRow(props: TaskRowProps): JSX.Element {
  const env = useEnv();
  const row = useSignal(env.model.row(props.k));
  return <Show when={row()}>{(s) => <Body k={props.k} s={s()} section={props.section} nested={props.nested} swipe={props.swipe ?? DEFAULT_SWIPE} subs={props.subs ?? 0} />}</Show>;
}

/** v1's PARTS for the task row's pieces (web/js/spell-schema.js: card, card.dot, card.title, …). */
const V1_ROW = { title: 'card.title', sub: 'card.sub', pills: 'card.side' } as const;

/** How many quick actions the row shows (Save for later, Mark done): its title makes room for them. */
const quickCount = (v: { readonly quickLater: string; readonly quickDone: string }): 0 | 1 | 2 => ((v.quickLater !== 'gap' ? 1 : 0) + (v.quickDone === 'show' ? 1 : 0)) as 0 | 1 | 2;

function Body(props: { readonly k: EntityKey; readonly s: SessionRow; readonly section: SectionId | undefined; readonly nested: 'run' | 'sub' | undefined; readonly swipe: SwipeConfig; readonly subs: number }): JSX.Element {
  const env = useEnv();
  const t = env.shell.t;
  const open = (): boolean => env.isOpen(props.k);
  const selected = (): boolean => env.isSelected(props.k) && !open();
  // the phone list's selection mode (ADR-0065 step 13): a tap picks the row, the row shows its check, no swipe
  const picking = env.picking;
  const picked = (): boolean | undefined => env.isPicked(props.k);
  const view = createMemo(() => rowView(props.s, env.rowCtx(props.k)));
  // extension slots only where something fills them: v1's row has no such elements (qa/parity.mjs compares the tree)
  const bottom = env.rowExt.bottom;
  const head = env.rowExt.head;
  const hover = env.rowExt.hover;
  const subLook = createMemo(() => subOf(view().sub, env.shell.t, env.now));
  // two lines on every look (desktop #2; phones too, docs/ux/2026-11-18-phone.md #10): a run's own nested row keeps three
  const two = props.nested !== 'run';
  const layout = createMemo(() => {
    const v = view();
    const l = secondLine(v);
    const ls = rowLines(two, v, env.swipes === true);
    return { where: l.where, sub: ls.sub, runFoot: ls.runFoot };
  });
  const runInSub = (): boolean => !layout().runFoot;
  // known from data when sub is present or no `shell.row:head` slot exists (skips MutationObserver + secondLineEmpty on ~99.8% of rows)
  const knownOneLine = (): boolean | undefined => {
    if (env.swipes) return false;
    const v = view();
    if (
      (layout().sub === 'run' && v.run) ||
      (v.sub && (v.sub.icon || v.sub.text.key !== RAW || String(v.sub.text.vars?.['text'] ?? '').trim())) ||
      v.pills.length ||
      props.subs > 0 ||
      v.goal ||
      v.overlap ||
      v.ram
    )
      return false;
    return head() ? undefined : true;
  };
  const name = (): string => agentName(props.s.agent, env.agents(), env.named);
  const session = (): { id: string; agent: string } => ({ ...props.s, id: props.k, agent: props.s.agent });
  const side = (kind: SwipeKind): SwipeSide | undefined => {
    const a = actionFor(kind, props.s);
    return a ? { label: t(a.label), icon: a.icon, tone: a.tone } : undefined;
  };
  // the side's action, as the menu runs it; Delete task asks first (swipe-run.ts)
  const swiped = (dir: SwipeDir): void => env.swipeAct((m) => m.runSwipe(dir === 'left' ? props.swipe.left : props.swipe.right, env, props.k));
  const list = (): JSX.Element => (
    <ListRow
      layout="feed"
      // v1's own name for a task row's head (v1-parts.json: card.head ↔ #feed .it-head): restyles and qa/parity.mjs find it
      part={props.nested ? `list.row.${props.nested}` : 'card.head'}
      // v1's names too, so qa/parity.mjs measures the row against #feed .item (a nested run is v1's own row)
      also={props.nested ? undefined : V1_ROW}
      title={props.s.title || t('shell-list.row.untitled')}
      lead={<Mark s={props.s} view={view()} name={name()} sub={props.nested === 'sub'} />}
      // a row is two lines (docs/ux/2026-11-18-desktop.md #2, phone #10): the harness's logo and the answer's last line
      // (the machine first when it isn't this computer); with no answer, harness · model as that line.
      sub={
        layout().sub === 'answer' ? (
          <>
            <HarnessMark s={props.s} />
            <Show when={layout().where && view().run}>{(r) => `${r().where} · `}</Show>
            <SubLine sub={view().sub} />
          </>
        ) : layout().sub === 'run' && view().run ? (
          // nothing said yet: harness · model is the second line itself, not a third under an empty one (phones, and
          // desktop too: audit G tasks #10)
          <RunLine run={view().run as NonNullable<ReturnType<typeof view>['run']>} s={props.s} noWhere />
        ) : (
          <SubLine sub={view().sub} />
        )
      }
      subTone={subLook().tone}
      subTitle={subLook().title}
      // the third line only when it says something (v1: no run line on wisp's own Welcome task)
      foot={
        (view().run && !runInSub()) || bottom() ? (
          <>
            <Show when={!runInSub() && view().run}>{(r) => <RunLine run={r()} s={props.s} noWhere={two} />}</Show>
            <Show when={bottom()}>
              <Slot input="shell.row:bottom" session={session} />
            </Show>
          </>
        ) : undefined
      }
      pills={
        <>
          <Pills view={view()} />
          <Show when={props.subs > 0}>
            <SubsToggle k={props.k} n={props.subs} />
          </Show>
          <Show when={head()}>
            <Slot input="shell.row:head" session={session} layout="contents" />
          </Show>
        </>
      }
      time={view().time.kind === 'ahead' ? <AheadTime view={view()} /> : <AgoTime view={view()} />}
      actions={
        props.nested === 'sub' ? undefined : (
          <>
            <Actions k={props.k} view={view()} hover={hover() ? <Slot input="shell.row:hover" session={session} layout="contents" /> : undefined} />
            {props.nested ? undefined : env.reorderMod?.()?.OrderButtons({ section: props.section, orderId: props.s.id })}
          </>
        )
      }
      // dragged out of the window, the task opens in a window of its own (ADR-0211); a sub-row's too
      reorder={props.nested ? env.rowReorder?.(undefined, props.s.id, props.k) : env.rowReorder?.(props.section, props.s.id, props.k)}
      quick={props.nested === 'sub' ? 0 : quickCount(view())}
      slots={!env.swipes && props.nested !== 'sub'}
      oneLine={knownOneLine()}
      current={open()}
      selected={selected()}
      quiet={view().quiet}
      strong={view().unread || props.s.state === 'waiting'}
      picked={picked()}
      onOpen={() => (picking() ? env.shell.listSelect?.toggle(props.k) : env.openTask(props.k))}
      onContextMenu={() => {
        if (props.nested !== 'sub' && !picking()) env.setMenuFor(props.k);
      }}
    />
  );
  if (!env.swipes || props.nested) {
    return props.nested ? (
      list()
    ) : (
      <FeedItem part={'card' as `${string}.${string}`} id={props.k} current={open()} selected={selected()}>
        {list()}
      </FeedItem>
    );
  }
  return (
    <LazySwipe
      left={side(props.swipe.left)}
      right={side(props.swipe.right)}
      onSwipe={swiped}
      disabled={picking()}
      onArm={(on) => env.shell.platform.haptic(on ? 'select' : 'tap')}
      // the phone apps: a long-press opens this row's menu (the list's ContextMenu: Android's sheet with Select
      // first, iOS's context menu with the row as its preview); its twins are the bar's Select and the task's menu
      onLongPress={(row) => (picking() ? env.shell.listSelect?.toggle(props.k) : env.menuAt(props.k, row))}
      part="list.swipe"
    >
      <FeedItem part={'card' as `${string}.${string}`} id={props.k} current={open()} selected={selected()}>
        {list()}
      </FeedItem>
    </LazySwipe>
  );
}
