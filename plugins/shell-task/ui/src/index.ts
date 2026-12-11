// @wisp-plugin/shell-task-ui: the open task (v1 split view's task page and side panel). The task
// view and the side panel load on first show (lazy), so the shell pays nothing until a task opens.
import { lazy } from 'solid-js';

const TaskSide = lazy(() => import('./TaskSide.tsx'));
import { defineExtension, definePluginUi, defineView } from './define.ts';
import { TAB_VIEW, TERM_VIEW, WATCH_VIEW, isTui } from './open-task.ts';
import { CATALOGUE } from './i18n/index.ts';
import { CONTINUE_VIEW, viewParams } from './continue/view.ts';
import { mayShow } from './vendor-down/gate.ts';

export { CATALOGUE };
export type * from './types.ts';

export default definePluginUi({
  id: 'wisp.shell-task',
  catalogue: CATALOGUE as Record<string, string>,
  // The frame's task view is the chassis (its head renames in place, its transcript folds); this plugin fills
  // its slots: the side panel (Changes, PR, Shell), the cards under each turn, and what waits over the reply box.
  // the panel's head (its tabs) shows on every side area, so switching panes keeps it
  extensions: [
    ...(['changes', 'pr', 'shell', 'preview'] as const).map((p) => defineExtension({ id: `shell-task.side.${p}`, attachTo: { id: `shell.side:${p}` }, component: TaskSide })),
    // under each turn: why it stopped, what holds it, what moved in the CLI, its receipt
    defineExtension({ id: 'shell-task.turn', attachTo: { id: 'shell.turn:foot' }, component: lazy(() => import('./cards/TurnFoot.tsx')) }),
    // in each turn's feed, where the lead handed work off ("Delegated to …"): its subagents, live, one click from each.
    // The shell stamps a time only on wisp's own hand-off (chat-steps.ts: an agent step of no call), so `t` is the gate
    // (read before the step's code loads); a harness's own subagent calls (Claude Code's Agent tool) stay the shell's.
    defineExtension({ id: 'shell-task.handoff-step', attachTo: { id: 'shell.turn:step' }, if: (p) => p.step?.().t !== undefined, component: lazy(() => import('./cards/HandoffStep.tsx')) }),
    // in each turn's trail, after its token count: the receipt's cache and plan share (ADR-0095)
    defineExtension({ id: 'shell-task.receipt', attachTo: { id: 'shell.turn:trail' }, component: lazy(() => import('./cards/TrailReceipt.tsx')) }),
    // under the last turn, in the feed: the agent's question (or a tool's approval); a long one scrolls with the turns
    defineExtension({ id: 'shell-task.ask', attachTo: { id: 'shell.turn:foot' }, component: lazy(() => import('./cards/TurnAsk.tsx')), order: 50 }),
    // over the reply box: the question only while the task has no turn yet
    defineExtension({ id: 'shell-task.foot', attachTo: { id: 'shell.task:foot' }, component: lazy(() => import('./foot/TaskFoot.tsx')) }),
    // over the reply box: the comments on lines waiting for the next follow-up (v1 comments.js tray)
    defineExtension({ id: 'shell-task.comments', attachTo: { id: 'shell.task:foot' }, component: lazy(() => import('./foot/CommentTray.tsx')) }),
    // the agent opened a watch while you look at its task: the Watch tab opens beside it (v1 panel.js)
    defineExtension({ id: 'shell-task.watch-open', attachTo: { id: 'shell.task:foot' }, component: lazy(() => import('./foot/WatchOpen.tsx')) }),
    // a terminal task's CLI is its body, edge to edge under its head (v1 .tui-term)
    // a vendor not answering (ADR-0168): the card at the head of Home's Needs you, and on a phone at the top of Tasks
    defineExtension({ id: 'shell-task.vendor-down', attachTo: { id: 'shell.home:needs' }, if: (p) => mayShow(p.client), component: lazy(() => import('./vendor-down/VendorDown.tsx')) }),
    defineExtension({ id: 'shell-task.vendor-down-list', attachTo: { id: 'shell.list:top' }, if: (p) => mayShow(p.client), component: lazy(() => import('./vendor-down/ListVendorDown.tsx')) }),
    defineExtension({ id: 'shell-task.term-screen', attachTo: { id: 'shell.task:screen' }, if: (p) => isTui(p.session?.()), component: lazy(() => import('./foot/TermScreen.tsx')) }),
  ],
  // Run app and Watch in a task's row menu, the comments' prompt source and Open file…: loaded as the first screen
  // draws (ADR-0067)
  later: () => import('./later.ts'),
  views: [
    // Continue on…: the runner picker, what carries over, one follow-up on that harness (ADR-0125)
    defineView({ kind: CONTINUE_VIEW, slot: 'overlay', overlay: 'dialog', parse: viewParams, title: () => CATALOGUE['shell-task.continue.title'] ?? '', component: lazy(() => import('./continue/ContinueOn.tsx')) as never }),
    defineView({ kind: WATCH_VIEW, slot: 'side', parse: () => null, title: () => CATALOGUE['shell-task.side.watch'] ?? '', component: TaskSide as never }),
    defineView({ kind: TERM_VIEW, slot: 'side', parse: () => null, title: () => CATALOGUE['shell-task.side.term'] ?? '', component: TaskSide as never }),
    defineView({ kind: TAB_VIEW, slot: 'side', parse: () => null, title: () => CATALOGUE['shell-task.side.label'] ?? '', component: TaskSide as never }),
  ],
});
