// The open task's head as v1 draws it (web/css/split.css .split-head): the title, its state and the head's actions,
// which fold to their icon and then into More as the pane narrows (design/layout.md).
import { Show, Suspense, createMemo, createSignal, lazy, on, onCleanup, onMount, type JSX } from 'solid-js';
import { ForKeyed } from '../core/keyed.tsx';
import { flag } from '../core/props.ts';
import { ActIcon, WithAct } from './act.tsx';
import { Icon } from '../content/Icon.tsx';
import { ProjectBadge } from '../shell-list/ProjectBadge.tsx';
import type { TaskAction } from './TaskDetails.tsx';
import type { MenuEntry, MenuGroup, MenuItem, MenuSeparator } from '../controls/menu-entries.ts';
import type { HeadCrumb } from './HeadCrumbs.tsx';
import { HeadPressed } from './head-pressed.ts';

export type { HeadCrumb } from './HeadCrumbs.tsx';

// the crumbs and their CSS come with the first page that has any (a subtask, a workflow's board), never on a first screen
const HeadCrumbs = lazy(() => import('./HeadCrumbs.tsx').then((m) => ({ default: m.HeadCrumbs })));

export interface TaskHeadProps {
  readonly title: string;
  readonly color: string;
  /** its project's name: its two letters in the dot's place (owner 2026-12-11); none, the dot */
  readonly project?: string | undefined;
  readonly renameLabel: string;
  readonly panelLabel: string;
  readonly closeLabel: string;
  /** stack only: back to the list */
  readonly backLabel?: string;
  readonly onBack?: () => void;
  readonly onPanel?: () => void;
  readonly onClose?: () => void;
  /** in the side panel, beside another task: opens this one as the page; in the panel button's place. Additive (2026-12-21). */
  readonly onExpand?: () => void;
  readonly expandLabel?: string;
  /** the side panel is open */
  readonly panelOn?: boolean;
  /** what plugins put in the head (v1 SLOTS split.head), before its own buttons */
  readonly actions?: JSX.Element;
  /** rename in place (v1 split.js): a click on the title edits it; Enter keeps, Escape or an empty title cancels */
  readonly onRename?: (title: string) => void;
  /** the task's actions, one bar in the head with and without the side panel (docs/ux/2026-11-18-desktop.md #4):
   *  Changes +n −n, Ship ▾, Done, ⋯; after what plugins put there, before the panel toggle. A narrow pane keeps their
   *  icons (the words in the tooltip). Additive (2026-11-18). */
  readonly bar?: readonly HeadAction[];
  /** a page under a task (a workflow's board): the task it belongs to, a crumb before the title (Task › Board) that
   *  goes back to it. The head is the only place the crumb shows. Additive. */
  readonly parent?: HeadCrumb;
  /** a subtask: the tasks above it, its root first (Lead › Subagent › title), each a crumb that opens it. Shown before
   *  `parent`; a long trail shrinks each crumb, the title keeping its room. Additive. */
  readonly trail?: readonly HeadCrumb[];
  /** the trail's accessible name (a `nav` landmark) */
  readonly trailLabel?: string;
  /** Settings → Chat → Chat width: aligns the head's horizontal inset with the body. Additive. */
  readonly chatWidth?: 'comfortable' | 'wide' | 'full';
}

/** One of the head's actions: a TaskAction, with a diff's figures after its words (Changes) or a ▾ (a menu). */
export interface HeadAction extends TaskAction {
  readonly figures?: { readonly plus: string; readonly minus: string };
  /** its words show only in its tooltip (⋯) */
  readonly bare?: boolean;
}

/** Below this the head's row has no room for its actions beside the title (Design mode's chat, beside the stage and
 *  under the Mac titlebar's buttons: the owner's report, 2026-12-08): they fold into ⋯. */
const FOLD_PX = 360;
const FOLD = 'fold:';

type Flat = MenuItem | MenuSeparator | MenuGroup;
/** an action's own menu (Ship ▾) as a submenu of ⋯: its values prefixed with the action's, so ⋯ knows whose they are */
const prefixed = (id: string, items: readonly MenuEntry[]): Flat[] =>
  items.flatMap((e): Flat[] => {
    if (e.kind === 'separator') return [e];
    if (e.kind === 'group') return [{ ...e, items: e.items.map((i) => ({ ...i, value: `${FOLD}${id}:${i.value}` })) }];
    if (e.kind === 'submenu') return [];
    return [{ ...e, value: `${FOLD}${id}:${e.value}` }];
  });

/** The head's actions with the room they have: all of them, or, folded, ⋯ alone holding the others first (their words,
 *  their keys, Ship's choices as a submenu), so nothing they do is lost. One without ⋯ to fold into stays as it is. */
export function foldHead(items: readonly HeadAction[], fold: boolean): readonly HeadAction[] {
  const more = fold ? items.find((a) => a.bare && a.act?.menu) : undefined;
  const menu = more?.act?.menu;
  if (!more || !menu) return items;
  const folds = items.filter((a) => a !== more && !a.act?.panel && (a.act?.onClick || a.act?.menu));
  if (folds.length === 0) return items;
  const entries = folds.map((a): MenuEntry => {
    const own = a.act?.menu;
    return own
      ? { kind: 'submenu', value: `${FOLD}${a.id}`, label: a.label, icon: a.icon, items: prefixed(a.id, own.items) }
      : { value: `${FOLD}${a.id}`, label: a.label, icon: a.icon, ...(a.key !== undefined && { keys: a.key }) };
  });
  const onSelect = (v: string): void => {
    if (!v.startsWith(FOLD)) return menu.onSelect(v);
    const rest = v.slice(FOLD.length);
    const cut = rest.indexOf(':');
    const a = folds.find((x) => x.id === (cut < 0 ? rest : rest.slice(0, cut)));
    if (!a) return;
    if (cut < 0) a.act?.onClick?.();
    else a.act?.menu?.onSelect(rest.slice(cut + 1));
  };
  const merged: HeadAction = { ...more, act: { ...more.act, menu: { ...menu, items: [...entries, { kind: 'separator' }, ...menu.items], onSelect } } };
  return [...items.filter((a) => a !== more && !folds.includes(a)), merged];
}

/** The head's actions (TaskHead `bar`): made once each, by id, as the details' were (B31). */
function HeadBar(props: { readonly items: readonly HeadAction[]; readonly fold: boolean }): JSX.Element {
  const items = createMemo(() => foldHead(props.items, props.fold));
  return (
    <ForKeyed each={items()}>
      {(a) => (
        <WithAct
          act={a().act}
          render={(trigger) => (
            <button
              type="button"
              {...trigger()}
              data-kit="head-act"
              data-a={a().id}
              data-part={a().part}
              data-tone={a().tone}
              data-key={a().key}
              data-bare={flag(a().bare)}
              data-on={flag(a().on)}
              aria-pressed={a().on === undefined ? undefined : a().on}
              aria-label={a().label}
              title={a().title}
            >
              <ActIcon act={a().act}>
                <Icon name={a().icon} />
              </ActIcon>
              <Show when={!a().bare}>
                <span data-text="control">{a().label}</span>
              </Show>
              <Show when={a().figures}>
                {(f) => (
                  <span data-kit="ha-figs">
                    <span data-kit="plus">{f().plus}</span> <span data-kit="minus">{f().minus}</span>
                  </span>
                )}
              </Show>
              <Show when={a().act?.menu && !a().bare}>
                <span data-kit="ha-caret">
                  <Icon name="chevron" size="xs" />
                </span>
              </Show>
            </button>
          )}
        />
      )}
    </ForKeyed>
  );
}

/** v1 #splitHead: the dot, the title, the side panel and close buttons (back on a phone). */
export function TaskHead(props: TaskHeadProps): JSX.Element {
  const [editing, setEditing] = createSignal(false);
  // the row's own width (what the head has beside the Mac titlebar's buttons too): narrow, the actions fold into ⋯
  const [fold, setFold] = createSignal(false);
  // the plugins' buttons pressed in it (Design while its stage is open): folded, the panel toggle steps aside for them
  const [pressed, setPressed] = createSignal(0);
  const press = (): (() => void) => {
    setPressed((n) => n + 1);
    let done = false;
    return () => {
      if (!done) setPressed((n) => n - 1);
      done = true;
    };
  };
  let row: HTMLDivElement | undefined;
  onMount(() => {
    if (!row || typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(([e]) => e && setFold(e.contentRect.width > 0 && e.contentRect.width < FOLD_PX));
    ro.observe(row);
    onCleanup(() => ro.disconnect());
  });
  const crumbs = (): readonly HeadCrumb[] => [...(props.trail ?? []), ...(props.parent ? [props.parent] : [])];
  return (
    <header data-kit="split-head" data-part="split.head" data-color={props.color} data-width={props.chatWidth} data-drag="" data-fold={flag(fold())} data-ext-on={flag(pressed() > 0)}>
      <div data-kit="sh-row" ref={(el) => (row = el)}>
        <Show
          when={props.onBack}
          fallback={
            <Show when={props.project} fallback={<span data-kit="q-dot" />}>
              {(name) => <ProjectBadge name={name()} part="split.head.project" />}
            </Show>
          }
        >
          <button type="button" data-kit="sh-back" data-part="split.back" aria-label={props.backLabel} title={props.backLabel} onClick={() => props.onBack?.()}>
            <Icon name="back" />
          </button>
        </Show>
        <Show when={crumbs().length > 0}>
          {/* its own boundary: the crumbs' first load never suspends the task page */}
          <Suspense>
            <HeadCrumbs crumbs={crumbs()} label={props.trailLabel} />
          </Suspense>
        </Show>
        <h2
          data-kit="sh-title"
          data-part="split.title"
          title={props.renameLabel}
          // the Mac app: a press that moves drags the window, a click renames (audit A #18)
          data-drag-click=""
          contentEditable={editing() ? 'plaintext-only' : undefined}
          aria-label={editing() ? props.renameLabel : undefined}
          onClick={(e) => {
            if (!props.onRename || editing()) return;
            setEditing(true);
            const el = e.currentTarget;
            queueMicrotask(() => {
              el.focus();
              const r = document.createRange();
              r.selectNodeContents(el);
              const sel = window.getSelection();
              sel?.removeAllRanges();
              sel?.addRange(r);
            });
          }}
          onKeyDown={(e) => {
            if (!editing()) return;
            if (e.key === 'Enter') {
              e.preventDefault();
              e.currentTarget.blur();
            } else if (e.key === 'Escape') {
              e.currentTarget.textContent = props.title;
              setEditing(false);
              e.currentTarget.blur();
            }
          }}
          onBlur={(e) => {
            if (!editing()) return;
            setEditing(false);
            const next = (e.currentTarget.textContent ?? '').replace(/\s+/g, ' ').trim();
            if (next && next !== props.title) props.onRename?.(next);
            else e.currentTarget.textContent = props.title;
          }}
        >
          {props.title}
        </h2>
        <span data-kit="sh-acts">
          <HeadPressed.Provider value={press}>{props.actions}</HeadPressed.Provider>
          <Show when={props.bar}>{(b) => <HeadBar items={b()} fold={fold()} />}</Show>
          <Show when={!props.onBack}>
            <Show
              when={props.onExpand}
              fallback={
                <button type="button" data-kit="head-btn" data-side-toggle="" aria-label={props.panelLabel} title={props.panelLabel} aria-pressed={props.panelOn === true} onClick={() => props.onPanel?.()}>
                  <Icon name="panel" />
                </button>
              }
            >
              <button type="button" data-kit="head-btn" data-part="split.expand" aria-label={props.expandLabel} title={props.expandLabel} onClick={() => props.onExpand?.()}>
                <Icon name="expand" />
              </button>
            </Show>
            <button type="button" data-kit="head-btn" aria-label={props.closeLabel} title={props.closeLabel} onClick={() => props.onClose?.()}>
              <Icon name="x" />
            </button>
          </Show>
        </span>
      </div>
    </header>
  );
}

