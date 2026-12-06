// The app: v1's frame (the kit's Stage: crew rail, the sidebar's head and list, the main pane), the
// overlay stack, the toasts and the task switcher. Layout comes from navigation only (nav.layout,
// from the width). On a phone (stack) one page shows: the list, or the main pane when a task, a
// view or New task is open (New task from the list opens Home's prompt box as its own page).

import { createMemo, createSignal, createEffect, lazy, on, onCleanup, onMount, Show, type JSX } from 'solid-js';
import { homeSetting, type Readable } from '@wisp/client';
import { Sheet, Stage, Toasts, afterFirstScreen, useSignal, type StagePage } from '@wisp/ui';
import { useShell } from '../context.tsx';
import { Area, ClientsProvider, type Clients } from '../slot.tsx';
import { MainPane, SidePane, TaskView, homeLoaded, loadHome } from './Panes.tsx';
import { TASK_PAGE_INPUTS, taskPagePreloads } from './warm-task.ts';
import { Overlays } from './Overlays.tsx';
import { Head, ListLoading, PickStripView, Rail, SidebarList, SidebarTop } from './Sidebar.tsx';
import { crewTint, type TintMember } from './crew-tint.ts';
import { pickHolds } from './crew-pick.ts';
import { SESSION, type SessionRow } from '../rows.ts';
import { flatRow } from './rows-view.ts';
import { escLeavesLauncher, stackView } from './stack-page.ts';
import { besideTask, foldBeside, listDrag, listShown, listWidth, panelWidth } from './pane-widths.ts';
import { PANEL_W, SIDE_W } from '../settings-decls.ts';

const Switcher = lazy(() => import('../switcher/Switcher.tsx'));
// the phone apps' destinations: their own chunk, so the browser's first download never carries the navigation bar
const PhoneNav = lazy(() => import('./PhoneNav.tsx'));
// the phone apps' Tasks head (ADR-0065 step 13): the TopAppBar with the computer filter and the project selector, and the FAB
const PhoneHead = lazy(() => import('./PhoneHead.tsx'));
const PhoneListTop = lazy(() => import('./PhoneHead.tsx').then((m) => ({ default: m.PhoneListTop })));

export function App(props: { readonly clients: Clients; readonly recent: Readable<readonly string[]> }): JSX.Element {
  const shell = useShell();
  const nav = useSignal(shell.nav);
  // stack only: Home's prompt box as its own page (v1 body.stack-page), opened from New task
  // opened with a share link from the Grid (docs/ux/2026-11-18-grid.md #8): New task shows at once, holding it as text
  const [launcher, setLauncher] = createSignal(shell.client.nav.hasShare?.() ?? false);
  // the top bar's project chips; the list (shell-list, or the fallback) follows it
  const picked = useSignal(shell.projectFilter?.value ?? (() => 'all'));
  const filter = (): string => picked() || 'all';
  const setFilter = (id: string): void => shell.projectFilter?.set(id);
  createEffect(
    on(
      () => nav().main.kind,
      (k) => k !== 'home' && setLauncher(false),
    ),
  );
  // the phone list's selection mode ends when the list leaves the screen (a task, New task, another destination)
  createEffect(
    on(
      () => `${nav().main.kind}:${nav().layout}`,
      () => shell.listSelect?.exit(),
      { defer: true },
    ),
  );
  const view = createMemo(() => stackView(nav(), launcher()));
  const page = (): StagePage => view().page;
  const switcher = shell.platform.kind === 'desktop';
  // the phone apps (Android, iPhone): their own head, New task and destinations; a phone's browser keeps v1's
  const phone = shell.platform.phone;
  // Home's chunk (Panes.tsx): the desktop draws Home first, so the frame waits for it and comes up whole, never a blank
  // main pane that fills a moment later; a phone draws the list first and fetches Home once that's up, or at the first
  // touch, whichever is sooner, so New task almost always finds it there (else its skeleton, Panes.tsx HomePage)
  const [homeIn, setHomeIn] = createSignal(phone || homeLoaded());
  if (phone) {
    const warm = (): void => void loadHome().catch(() => undefined);
    afterFirstScreen(warm);
    onMount(() => {
      document.addEventListener('pointerdown', warm, { once: true, capture: true, passive: true });
      onCleanup(() => document.removeEventListener('pointerdown', warm, { capture: true }));
    });
  } else if (!homeIn()) void loadHome().then(() => setHomeIn(true), () => setHomeIn(true));
  // the desktop app on a Mac: the page is the title bar (Stage's titlebar, the platform's drag regions)
  const titlebar = shell.platform.titlebar === 'mac' ? 'mac' : undefined;
  onMount(() => onCleanup(shell.platform.dragRegions(document.body)));
  // a phone's New task page: Esc goes back to the list (unless a menu or dialog took the key: defaultPrevented, overlays)
  onMount(() => {
    const onKey = (e: KeyboardEvent): void => {
      const typing = e.target instanceof Element && e.target.closest('input, textarea, select, [contenteditable="true"]') !== null;
      if (escLeavesLauncher(shell.nav(), launcher(), { key: e.key, defaultPrevented: e.defaultPrevented, typing })) setLauncher(false);
    };
    document.addEventListener('keydown', onKey);
    onCleanup(() => document.removeEventListener('keydown', onKey));
  });
  // …and so does Back (the phone's edge swipe, Android's Back button): a stack's New task page goes back to the list,
  // as its × does, instead of leaving the app (New task is this signal over Home, not a navigation of its own)
  createEffect(() => {
    if (!launcher() || nav().layout !== 'stack') return;
    const hold = shell.client.nav.holdBack;
    if (hold) onCleanup(hold(() => nav().overlays.length === 0 && (setLauncher(false), true)));
  });
  // F-phone-8: the task page's code loads while the list sits idle, so the first tap on a slow phone doesn't wait
  // on the network with nothing on screen
  onMount(() => {
    const warm = (): void => {
      const comps = [TaskView, ...TASK_PAGE_INPUTS.flatMap((i) => shell.extensions(i)().map((e) => e.def.component))];
      for (const run of taskPagePreloads(comps)) void run();
    };
    // after the first screen (ADR-0105): it never competes with what the list and Home draw first
    let gone = false;
    onCleanup(() => (gone = true));
    const idle = window.requestIdleCallback?.bind(window);
    const go = (): void => void (!gone && (idle ? idle(() => !gone && warm(), { timeout: 4000 }) : warm()));
    // the phone apps: at the first touch, not at start (R1-06). The chunks are in the app (no network to wait on) and
    // their ~70 files, read and compiled at start, competed with the first screen's own work; a task is at least one
    // tap away (Computers, then the list), so they're in by the time it's opened
    if (phone) {
      document.addEventListener('pointerdown', go, { once: true, capture: true, passive: true });
      onCleanup(() => document.removeEventListener('pointerdown', go, { capture: true }));
    } else if (shell.afterFirstScreen) shell.afterFirstScreen(go);
    else go();
  });
  // a crew member picked on the rail tints the list beside it (v1 #768); Settings → General → Crew tint turns it off
  const crew = useSignal(shell.client.entities.list<TintMember>('crew_member'));
  // this wisp's own setting, not whichever computer's row came first (doc25c)
  const tintSetting = useSignal(homeSetting(shell.client, 'crew.tint'));
  const tint = createMemo(() => {
    // the pick, not the page: it stays while one of their tasks is open
    const pick = nav().pick;
    const picked =
      pick !== undefined
        ? crew()
            .map((r) => flatRow<TintMember>(r))
            // the page is keyed `<peer>:<id>`, a member's row by its bare id (the tint never matched)
            .find((m) => m.id === pick || m.id === String(pick).slice(String(pick).indexOf(':') + 1))
        : undefined;
    return crewTint(picked, tintSetting());
  });
  // a task that isn't the picked member's (a toast, ⌘K, a link): the pick goes, the task stays open (v1 crew.js reveal)
  const sessionRows = useSignal(shell.client.entities.list<SessionRow>(SESSION));
  createEffect(() => {
    const n = nav();
    if (n.pick === undefined || n.main.kind !== 'task') return;
    if (!pickHolds(String(n.pick), String(n.main.id), sessionRows())) shell.navigate({ t: 'unpick' });
  });
  // the list and the side panel: shown or hidden, and as wide as you dragged them (v1 wisp.sideHidden, wisp.sideW,
  // the panel's pref.w), kept on this device. A drag shows at once and is saved as it's let go.
  const [win, setWin] = createSignal(window.innerWidth);
  // the phone apps on a foldable: where its hinge is (the Viewport Segments API, read through the platform module) and
  // where the list's column starts past the rail, measured as the window or the fold changes, never per frame
  const [fold, setFold] = createSignal<{ list: number; gap: number }>();
  const measureFold = (): void => {
    if (!phone) return;
    const hinge = shell.platform.windowLayout().hinge;
    const pane = hinge ? document.querySelector('[data-kit="frame-pane"][data-pane="list"]') : null;
    const next = pane ? foldBeside({ hinge, left: pane.getBoundingClientRect().left, win: window.innerWidth }) : undefined;
    const was = fold();
    if (next?.list !== was?.list || next?.gap !== was?.gap) setFold(next);
  };
  onMount(() => {
    const onResize = (): void => {
      setWin(window.innerWidth);
      measureFold();
    };
    window.addEventListener('resize', onResize);
    onCleanup(() => window.removeEventListener('resize', onResize));
    // folding or unfolding to a posture changes the segments without always resizing the window
    const postures = phone && typeof window.matchMedia === 'function' ? window.matchMedia('(horizontal-viewport-segments: 2)') : undefined;
    postures?.addEventListener('change', onResize);
    onCleanup(() => postures?.removeEventListener('change', onResize));
    requestAnimationFrame(measureFold);
  });
  // the list as you left it, unless the side panel has its place (a window under 1180, v1 panelSqueeze)
  const hasSide = (): boolean => nav().main.kind !== 'home' && nav().side.kind !== 'none';
  const listSet = useSignal(() => shell.sidebar.open() !== false);
  const listOpen = (): boolean => listShown(listSet(), nav().layout === 'split' && hasSide(), win());
  const savedList = useSignal(() => shell.sidebar.width());
  const savedPanel = useSignal(() => shell.client.settings.get('shell.panel.width')());
  const [dragList, setDragList] = createSignal<number>();
  const [dragPanel, setDragPanel] = createSignal<number>();
  const railPx = (): number => (shell.platform.phone ? 0 : 64);
  const sideOpen = (): boolean => nav().layout === 'split' && hasSide();
  const wantList = (): number => dragList() ?? (typeof savedList() === 'number' ? (savedList() as number) : SIDE_W);
  const wantPanel = (): number => {
    const saved = savedPanel();
    return dragPanel() ?? (typeof saved === 'number' ? saved : PANEL_W);
  };
  // both beside the task: the task keeps its 480 and the panel at least its minimum (QA round 3 #2: dragging the list to
  // 720 left the transcript 136 px); the list hidden, the panel may take what it left
  const widths = (list: number, panel: number): { list: number; panel: number } =>
    listOpen() ? besideTask({ win: win(), rail: railPx(), list, panel, sideOpen: sideOpen() }) : { list: listWidth(list, win(), railPx()), panel: panelWidth(panel, win(), 0) };
  const listPx = createMemo(() => widths(wantList(), wantPanel()).list);
  const panelPx = createMemo(() => widths(wantList(), wantPanel()).panel);
  const onListResize = (px: number, done: boolean): void => {
    // the panel open: the list stops where the panel (as it is) and the task's 480 begin
    const w = listOpen() && sideOpen() ? listDrag({ win: win(), rail: railPx(), want: px, panel: panelPx() }) : widths(px, wantPanel()).list;
    if (!done) return void setDragList(w);
    shell.sidebar.setWidth(w);
    setDragList(undefined);
  };
  const onPanelResize = (px: number, done: boolean): void => {
    const w = widths(wantList(), px).panel;
    if (!done) return void setDragPanel(w);
    void shell.client.settings.set('shell.panel.width', w).catch(() => undefined);
    setDragPanel(undefined);
  };
  const homeOn = (): boolean => view().homeOn;
  const onNew = (): void => {
    setLauncher(true);
    shell.navigate({ t: 'home' });
    shell.focusTargets.focus('launcher');
  };
  return (
    <ClientsProvider value={props.clients}>
      <Show when={homeIn()}>
      <Stage
        layout={nav().layout}
        page={page()}
        rail={<Rail />}
        // the phone apps draw the platform's bar and the FAB in place of v1's head and New task row (step 13)
        head={phone ? <PhoneHead filter={filter} /> : <Head filter={filter} setFilter={setFilter} />}
        list={
          <>
            {phone ? <PhoneListTop onNew={onNew} /> : <SidebarTop onNew={onNew} homeOn={homeOn()} />}
            <PickStripView filter={filter} setFilter={setFilter} />
            <Area input="shell.sidebar:list" loading={<ListLoading />} fallback={<SidebarList onNew={onNew} homeOn={homeOn()} filter={filter} />} />
          </>
        }
        main={<MainPane onBack={() => setLauncher(false)} launcher={launcher()} />}
        // a plain prop, not a spread: a reactive spread rebuilds every prop (the task page too) when the side opens
        // the phone apps' stack: the side pane is a sheet over the task (UX 2026-11-18 phone #3), not a page of its own
        side={hasSide() && !(phone && nav().layout === 'stack') ? <SidePane /> : undefined}
        gripLabel={shell.t('shell.side.grip')}
        panelGripLabel={shell.t('shell.panel.grip')}
        listWidth={listPx()}
        listHidden={!listOpen()}
        // a foldable held open (design/mobile.md §A.3): the list on one screen, the task on the other
        fold={phone && nav().layout === 'split' && listOpen() ? fold() : undefined}
        onListResize={onListResize}
        onGripReset={() => shell.sidebar.setWidth(SIDE_W)}
        panelWidth={panelPx()}
        onPanelResize={onPanelResize}
        onPanelReset={() => void shell.client.settings.set('shell.panel.width', PANEL_W).catch(() => undefined)}
        listBehind={view().listBehind}
        // a tablet's New task dialog: a tap outside it closes it, the draft kept (as its ×)
        onBehindDismiss={() => setLauncher(false)}
        // the phone apps: a task, a crew member's page and the side pane are pushed pages, the destinations give way
        // (UX 2026-11-18 phone #2; a member's page kept the bar under its job box: UI score round 3 #3)
        pushed={phone && (nav().main.kind === 'task' || nav().main.kind === 'crew' || hasSide())}
        tint={tint()}
        // the phone apps (ADR-0065 step 8): Tasks · Crew · Stuff · Computers; the browser passes none
        nav={phone ? <PhoneNav onNew={onNew} /> : undefined}
        mainLabel={shell.t('shell.main')}
        sideLabel={shell.t('shell.side')}
        {...(titlebar && { titlebar })}
      />
      <Show when={phone && nav().layout === 'stack' && hasSide()}>
        <Sheet
          title={shell.t('shell.side.sheet')}
          open
          bare
          detents={['medium', 'large']}
          onOpenChange={(open) => !open && shell.navigate({ t: 'closeSide' })}
          part="phone.side.sheet"
          t={(k) => shell.t(`kit.${k}`)}
        >
          <SidePane />
        </Sheet>
      </Show>
      <Overlays />
      </Show>
      <Toasts toaster={shell.toast} />
      {switcher ? <Switcher recent={props.recent} /> : null}
    </ClientsProvider>
  );
}
