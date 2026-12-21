// The open task's head (TaskView.tsx): in the browser and on a computer, v1's .split-head with its title, its slot
// and its one bar (TaskHead); on a phone's page, the platform's app bar with the task's menu, its status chips, the
// details sheet and the swipe to the next or previous task (ADR-0065 step 13).
import '../i18n/lazy.ts';
import '../i18n/home.ts';
import { Show, lazy, on, type JSX } from 'solid-js';
import { TaskHead, useDerived, type HeadCrumb } from '@wisp/ui';
import type { EntityKey } from '@wisp/client';
import { TaskHeadSlot } from './slots.tsx';
import { phoneTaskMenu } from './phone-menu.ts';
import { rename } from './commands.ts';
import type { TaskPage } from './task-page.ts';
import type { SessionRow } from '../rows.ts';
import { TaskSide } from './TaskSide.tsx';
import { SESSION } from '../rows.ts';
import { lineageOf } from './lineage.ts';
import { taskProject } from './rows-view.ts';

// the phone apps' task head (ADR-0065 step 13): the platform's app bar with the task's menu, in the phone heads' chunk
// (the list's head loaded it already)
const PhoneTaskBar = lazy(() => import('./PhoneHead.tsx').then((m) => ({ default: m.PhoneTaskBar })));

/** The head; `screen` says a terminal task's CLI has the body (the head then spans the page). */
export function TaskTop(props: { readonly p: TaskPage; readonly s: () => SessionRow; readonly screen: () => boolean }): JSX.Element {
  const {
    shell, t, key, beside, run, chat, detailsOpen, setDetailsOpen, phoneBar, leave, nav, side, sideNewest, steps,
    stepTo, diff, more, onMore, headBar,
  } = props.p;
  const { menu, when } = props.p.r;
  const s = props.s;
  // its project as its head shows it: its two letters in its colour (owner 2026-12-11; the row has no colour of its own)
  const place = (): { readonly name: string; readonly color: string } => taskProject(s(), props.p.projects());
  const color = (): string => place().color;
  // a subtask's lineage (root › … › lead): each ancestor read by its key, so only those rows are tracked (ADR-0011)
  const read = (k: string): SessionRow | undefined => (k === key ? s() : shell.client.entities.row<SessionRow>(SESSION, k as EntityKey)());
  const lineage = useDerived(() => lineageOf(key, read));
  const trail = (): readonly HeadCrumb[] =>
    lineage().map((a) => {
      const label = a.title || t('shell.task.untitled');
      return { id: a.key, label, title: t('shell.task.openLead', { title: label }), part: 'task.crumb', onClick: () => shell.navigate({ t: 'openTask', id: a.key as never }) };
    });
  return (
    <Show
      when={phoneBar() && leave}
      fallback={
    <>
    <TaskHead
      // beside the open task: what plugins put here opens beside that one, so it stays on the task's own page
      actions={beside ? undefined : <TaskHeadSlot id={key} session={() => s() as never} form="full" />}
      title={s().title}
      color={color()}
      project={place().name || undefined}
      chatWidth={props.screen() ? 'full' : chat.chatWidth()}
      renameLabel={t('shell.task.rename')}
      panelLabel={t('shell.task.panel')}
      closeLabel={t('shell.task.close')}
      {...(leave && { onBack: leave, backLabel: t('shell.home.back') })}
      // a task's own window (ADR-0211): ✕ closes the window, the main window still has the task
      onClose={() => (beside ? shell.navigate({ t: 'closeSide' }) : shell.taskWindow ? window.close() : shell.navigate({ t: 'home' }))}
      trail={beside ? [] : trail()} // its main task is the page beside it
      trailLabel={t('shell.task.lineage')}
      onRename={(title) => void run(rename, { id: key, title }).catch(() => undefined)}
      {...(beside && { onExpand: () => shell.navigate({ t: 'openTask', id: key as never }), expandLabel: t('shell.task.expand') })}
      onPanel={sideNewest}
      panelOn={nav().side.kind !== 'none'}
      bar={headBar(s())}
    />
    </>
      }
    >
      {(back) => (
        <PhoneTaskBar
          title={s().title}
          onBack={back()}
          head={() => <TaskHeadSlot id={key} session={() => s() as never} form="icon" />}
          // UX 2026-11-18 phone #6: the same entries in three groups, the rest in This task ›
          menu={() => phoneTaskMenu(more(), t)}
          onSelect={onMore}
          // UX 2026-11-18 phone #3: what the task holds, each a tap to its pane (a sheet over the task): its changes
          status={() => [
            ...(diff().files > 0
              ? [{ id: 'changes', icon: 'file' as const, label: t('shell.phone.files', { count: diff().files, n: diff().files, plus: `+${diff().plus}`, minus: `−${diff().minus}` }), on: nav().side.kind === 'changes', onSelect: () => side('changes') }]
              : []),
            // the PR has its own line on the reply box (wisp.ship.dock, owner's pick A 2026-12-03), in reach at the end of a
            // long task: no second pill for it here
          ]}
          details={() => <TaskSide p={props.p} s={s} />}
          detailsOpen={detailsOpen()}
          onDetails={setDetailsOpen}
          swipe={{
            get onNext() {
              const to = steps().next;
              return to === undefined ? undefined : () => stepTo(to);
            },
            get onPrevious() {
              const to = steps().previous;
              return to === undefined ? undefined : () => stepTo(to);
            },
          }}
        />
      )}
    </Show>
  );
}
