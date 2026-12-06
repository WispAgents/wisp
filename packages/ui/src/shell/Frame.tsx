// Frame: the app's body-level layout (plan §4.6.4): a top bar over the list, the main pane and the
// side pane. `layout` comes from navigation only (split ≥ 900 px, stack under it); features never
// set it. Split: the list, main and (when open) side sit side by side; the list folds away with
// `list="closed"`. Stack: one page at a time (`page`), the others stay mounted and hidden, so going
// back to the list keeps its scroll and nothing re-renders. The list's width is a measured value
// (`--sb-w`), dragged on its grip and reported once the drag ends.
//
// The phone apps (ADR-0065, design/mobile.md §A.1, §A.3): the top bar is the platform's top app bar /
// navigation bar, edge to edge inside the safe areas, and `nav` (a NavigationBar) sits under the panes,
// beside them as a rail from 600 dp on Android. The frame is the ComposeHost: on iOS a Fab's action is
// drawn as the compose button at the top bar's end unless a root TopAppBar draws it. The browser draws
// none of it, `nav` included: its DOM is the same as before (test/goldens/platform-browser.json).
import { children, createComputed, createEffect, createSignal, on, onCleanup, onMount, Show, type JSX } from 'solid-js';
import { leave } from '../motion/leave.ts';
import { flag, styleOf, type KitProps, type WithVars } from '../core/props.ts';
import { useT, type Translate } from '../core/i18n.tsx';
import { usePlatform } from '../platform/PlatformLook.tsx';
import { ComposeButton, ComposeHost, ComposeScope, useComposeHost } from '../nav/compose.tsx';
import { foldBeside, hingeOf, type Rect } from './fold.ts';

export type FramePage = 'list' | 'main' | 'side';

export interface FrameProps extends KitProps, WithVars {
  readonly layout: 'split' | 'stack';
  /** stack only: the page on screen */
  readonly page: FramePage;
  readonly top: JSX.Element;
  readonly list: JSX.Element;
  readonly main: JSX.Element;
  readonly side?: JSX.Element;
  /** split only: the list beside the task, or folded away */
  readonly listOpen?: boolean;
  readonly sideOpen?: boolean;
  /** the list's width in px while dragging, and once at the end */
  readonly onListResize?: (px: number, done: boolean) => void;
  readonly listLabel?: string | undefined;
  readonly mainLabel?: string | undefined;
  readonly sideLabel?: string | undefined;
  readonly t?: Translate;
  /** inside a box of its own (the gallery), not over the whole viewport */
  readonly contained?: boolean;
  /** The phone apps' destinations (a NavigationBar). Never drawn in the browser. */
  readonly nav?: JSX.Element;
  /** stack only: the main page is New task, over the list (Android's full-screen dialog, iOS's sheet: the list stays
   *  behind it, and the destinations give way) */
  readonly behind?: boolean;
  /** stack only: the main or side page is a pushed detail (a task and its sheets), not a destination's root: the phone
   *  looks hide the destinations under it (HIG hidesBottomBarWhenPushed, an M3 detail screen) and its own bottom bar
   *  sits on the safe area. Additive (2026-11-18, docs/ux/2026-11-18-phone.md #2). */
  readonly pushed?: boolean;
  /** stack, `behind`: the scrim round New task was tapped (a tablet draws it as a dialog over the list): close it, its
   *  draft kept, as its × does. Additive (2026-12-06). */
  readonly onBehindDismiss?: (() => void) | undefined;
}

/** The compose button at the top bar's end, on iOS, while no root TopAppBar draws it and the pane it came from is on
 *  screen (a hidden list's New task is not My Stuff's). */
function TopCompose(props: { readonly shown: (pane: string | undefined) => boolean }): JSX.Element {
  const look = usePlatform();
  const host = useComposeHost();
  return <ComposeButton when={look() === 'ios' && (host?.bars() ?? 0) === 0} accept={props.shown} />;
}

function Grip(props: { readonly onResize: (px: number, done: boolean) => void; readonly label: string }): JSX.Element {
  let from = 0;
  let start = 0;
  const move = (e: PointerEvent): void => props.onResize(Math.round(start + e.clientX - from), false);
  const up = (e: PointerEvent): void => {
    const el = e.currentTarget as HTMLElement;
    el.removeEventListener('pointermove', move);
    el.removeEventListener('pointerup', up);
    props.onResize(Math.round(start + e.clientX - from), true);
  };
  const down = (e: PointerEvent): void => {
    const el = e.currentTarget as HTMLElement;
    const pane = el.parentElement;
    if (!pane) return;
    e.preventDefault();
    from = e.clientX;
    start = pane.getBoundingClientRect().width;
    el.setPointerCapture(e.pointerId);
    el.addEventListener('pointermove', move);
    el.addEventListener('pointerup', up);
  };
  return <div data-kit="frame-grip" role="separator" aria-orientation="vertical" aria-label={props.label} onPointerDown={down} />;
}

export function Frame(props: FrameProps): JSX.Element {
  return (
    <ComposeHost>
      <FrameBody {...props} />
    </ComposeHost>
  );
}

function FrameBody(props: FrameProps): JSX.Element {
  const t = useT(() => props.t);
  const look = usePlatform();
  const active = (p: FramePage): '' | undefined => flag(props.layout === 'split' || props.page === p);
  // resolved once (a getter builds the bar on every read), and only under a phone look
  const nav = children(() => (look() !== 'web' ? props.nav : undefined));
  // New task over the list (ADR-0165): opening, the list as it was stays under it while it grows (the stack shows one
  // page; the look's sheet holds the copy for as long as the page takes, if it draws one). Closing back to the list
  // (its ×, Back), it leaves as it came: into the FAB on Android, down on the iPhone. Not when a task opens from it
  // (Send): that's the task's own page transition
  let frame: HTMLDivElement | undefined;
  let main: HTMLElement | undefined;
  createComputed(
    on(
      () => [props.behind === true && props.page === 'main', props.page] as const,
      ([over, page], was) => {
        if (was?.[0] === false && over && was[1] === 'list') leave(frame, 'under');
        else if (was?.[0] === true && !over && page === 'list') leave(main, 'new-task', frame);
      },
      { defer: true },
    ),
  );
  // a foldable held open (design/mobile.md §A.3): the list's column ends at a vertical hinge, the task starts past it.
  // Measured as the window or the posture changes and when the panes go side by side, never per frame
  const [fold, setFold] = createSignal<{ list: number; gap: number }>();
  const measureFold = (): void => {
    const segments = (globalThis as { viewport?: { segments?: readonly Rect[] | null } }).viewport?.segments;
    const hinge = props.layout === 'split' && props.listOpen !== false ? hingeOf(segments) : undefined;
    const pane = hinge ? frame?.querySelector('[data-kit="frame-pane"][data-pane="list"]') : null;
    const next = hinge && pane ? foldBeside({ hinge, left: pane.getBoundingClientRect().left, win: globalThis.innerWidth }) : undefined;
    const was = fold();
    if (next?.list !== was?.list || next?.gap !== was?.gap) setFold(next);
  };
  onMount(() => {
    if (typeof globalThis.addEventListener !== 'function') return;
    globalThis.addEventListener('resize', measureFold);
    // folding or unfolding to a posture changes the segments without always resizing the window
    const postures = typeof globalThis.matchMedia === 'function' ? globalThis.matchMedia('(horizontal-viewport-segments: 2)') : undefined;
    postures?.addEventListener('change', measureFold);
    onCleanup(() => {
      globalThis.removeEventListener('resize', measureFold);
      postures?.removeEventListener('change', measureFold);
    });
  });
  createEffect(on(() => [props.layout, props.listOpen] as const, () => void requestAnimationFrame(measureFold)));
  const folded = (): { list: number; gap: number } | undefined => (props.layout === 'split' && props.listOpen !== false ? fold() : undefined);
  return (
    <div
      ref={frame}
      id={props.id}
      data-kit="frame"
      data-part={props.part ?? 'shell.app'}
      data-layout={props.layout}
      data-page={props.page}
      data-list={props.listOpen === false ? 'closed' : 'open'}
      data-side={flag(props.sideOpen)}
      data-behind={flag(props.behind)}
      data-pushed={flag(props.layout === 'stack' && props.pushed === true && props.page !== 'list')}
      data-contained={flag(props.contained)}
      data-fold={flag(folded() !== undefined)}
      // a tablet's New task is a dialog over the list: a tap on its scrim (the frame's own ::before) closes it
      onClick={(e) => {
        if (e.target === frame && props.behind === true && props.page === 'main') props.onBehindDismiss?.();
      }}
      style={styleOf({}, folded() ? { ...props.vars, '--sb-w': `${folded()?.list ?? 0}px`, '--fold-gap': `${folded()?.gap ?? 0}px` } : props.vars)}
    >
      <header data-kit="frame-top" data-part="shell.topbar">
        {/* the top is the list's head (the phone's Tasks bar): its pane's compose, not a pushed page's */}
        <ComposeScope id="list">{props.top}</ComposeScope>
        <TopCompose shown={(p) => p === undefined || active(p as FramePage) === ''} />
      </header>
      <div data-kit="frame-body">
        <section data-kit="frame-pane" data-pane="list" data-part="shell.sidebar" data-active={active('list')} aria-label={props.listLabel}>
          <ComposeScope id="list">{props.list}</ComposeScope>
          <Show when={props.layout === 'split' && props.onListResize}>
            {(fn) => <Grip onResize={fn()} label={t('resize')} />}
          </Show>
        </section>
        <main ref={main} data-kit="frame-pane" data-pane="main" data-part="shell.main" data-active={active('main')} aria-label={props.mainLabel}>
          <ComposeScope id="main">{props.main}</ComposeScope>
        </main>
        <Show when={props.sideOpen}>
          <aside data-kit="frame-pane" data-pane="side" data-part="shell.side" data-active={active('side')} aria-label={props.sideLabel}>
            <ComposeScope id="side">{props.side}</ComposeScope>
          </aside>
        </Show>
      </div>
      <Show when={nav()}>
        <div data-kit="frame-nav">{nav()}</div>
      </Show>
    </div>
  );
}
