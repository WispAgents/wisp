// TopAppBar: a screen's bar (design/mobile.md §A.1, §A.7). `kind` says where the screen sits, the kit
// picks the platform's bar:
//   root (a destination's list)   Android: M3 small top app bar, one-line title.
//                                 iOS: navigation bar with a large title that collapses to the inline title.
//   page (a pushed task, setting) Android: M3 small top app bar, the one-line title beside Back (never the
//                                 medium bar's title under it: owner 2026-11-21).
//                                 iOS: the inline, centred title; Back carries the previous title.
//   compose (New task)            Android: the M3 full-screen dialog's bar: Close (×), the title, the confirm
//                                 action as a text button at the end. iOS: a sheet's bar: Cancel, the centred
//                                 title, the confirm action in bold.
// `selection` is iOS's edit mode on a root bar (Mail, Files): the bar stays where it is, its large title (or the folded
// title, scrolled) says how many are picked, Select All leads and Done ends; the screen's actions, title menu and
// search step aside, so the list under it never moves (AGENTS.md "Nothing jumps"). On Android and in the browser the
// bar gives way while `selection` is set: the screen's SelectionBar (M3's contextual bar, at the same height) takes its
// place. So a screen renders both and the kit picks, features never ask the platform.
// `menu` is the page's ⋮ (Android) / ⋯ (iOS) menu at the end; `search` is the screen's search: an icon among the
// actions on Android (the M3 search view opens from it), the search field under the large title on iOS (an icon
// in the bar once the large title has folded away).
// Actions are a Toolbar (label → icon → More by priority; More is ⋮ on Android, ⋯ on iOS). On iOS a root
// bar also draws the compose button a Fab handed over (compose.tsx). In the browser it is a plain one-line
// bar from the browser kit (Back, title, actions), so it needs no CSS of its own there.
//
// In the apps the screen's bar is the Frame's `top`. The collapse follows the scroll of the frame around
// it, or of the box it sits in (a capturing passive listener, like Fab): the
// large title's height is read once on mount, then one scrollTop read per event and one attribute write
// when the state flips (scroll-math.ts barCollapsed).
import { createSignal, onCleanup, onMount, Show, type JSX } from 'solid-js';
import { Dynamic } from 'solid-js/web';
import { flag, sub, type KitProps, type PartName } from '../core/props.ts';
import { useT, type Translate } from '../core/i18n.tsx';
import { Button, IconButton } from '../controls/Button.tsx';
import { Icon } from '../content/Icon.tsx';
import { Text } from '../content/Text.tsx';
import { Inline } from '../layout/Stack.tsx';
import { Box } from '../layout/Box.tsx';
import { Toolbar, type ToolbarItem } from '../composites/Toolbar.tsx';
import { markRoot } from '../platform/root-mark.ts';
import { Menu, MenuOn, type MenuEntry } from '../controls/Menu.tsx';
import { phoneOverlays } from '../controls/phone-part.ts';
import { usePlatform } from '../platform/PlatformLook.tsx';
import { ComposeButton, claimCompose, useComposeHost } from './compose.tsx';
import { barCollapsed } from './scroll-math.ts';
import { useTaskSwipe, type TaskSwipe } from '../gestures/use.ts';
import { selectionWords } from './selection-words.ts';

export interface TopAppBarBack {
  /** What Back returns to (iOS shows it, shortened to the kit's "Back" when long; Android names the button). */
  readonly label: string;
  readonly onBack: () => void;
  /** A compose bar's way out, with iOS's word for it (Cancel): Android draws × named `label`, iOS this word. Default:
   *  Back. */
  readonly close?: string;
}

/** A compose bar's confirm action (Send): Android's text button at the end, iOS's bold bar button. */
export interface TopAppBarConfirm {
  readonly label: string;
  readonly onSelect: () => void;
  readonly disabled?: boolean;
}

/** The page's menu (⋮ on Android, ⋯ on iOS), after its actions. */
export interface TopAppBarMenu {
  readonly label: string;
  readonly items: readonly MenuEntry[];
  readonly onSelect: (value: string) => void;
  /** Android: the page's actions as an M3 modal bottom sheet (titled `sheet`) rather than a dropdown; iOS keeps its
   *  pull-down (UX 2026-11-18 phone #6, QA r6 #13). Additive. */
  readonly sheet?: string | undefined;
}

/** The screen's search: what opens it and its words (the iOS field's placeholder, the icon's name). */
export interface TopAppBarSearch {
  readonly label: string;
  readonly onOpen: () => void;
}

/** iOS's edit mode on a root bar (ADR-0065 step 13): what's picked and the bar's two buttons. */
export interface TopAppBarSelection {
  /** how many rows are picked */
  readonly count: number;
  /** every row the list shows is picked: Select All turns into Deselect All */
  readonly allPicked: boolean;
  readonly onAll: () => void;
  /** Done */
  readonly onExit: () => void;
  /** its parts' base (default: the bar's part + `.select`): `.all`, `.title`, `.exit` */
  readonly part?: PartName;
}

export interface TopAppBarProps extends KitProps {
  readonly title: string;
  readonly kind?: 'root' | 'page' | 'compose';
  readonly back?: TopAppBarBack;
  readonly confirm?: TopAppBarConfirm;
  readonly menu?: TopAppBarMenu;
  readonly search?: TopAppBarSearch;
  /** The title as a button with a chevron (the computer filter on the list). */
  readonly onTitle?: () => void;
  /** Under the title, one line in the secondary colour, and a logo before it (New task's agent, with *project ·
   *  computer* under it: design/mobile.md §New task, owner 2026-12-03). Drawn with `onTitle`'s button. Additive. */
  readonly subtitle?: string | undefined;
  readonly titleLogo?: string | undefined;
  /** iOS: the title's button opens this pull-down menu (a UIMenu from the title, its choices with checkmarks) in place
   *  of `onTitle`, which Android and the browser keep. Additive (ADR-0065 step 13, 2026-11-15). */
  readonly titleMenu?: TopAppBarMenu;
  /** The screen's one selector (the Tasks list's project pick): on Android (M3) the top app bar's title menu, its
   *  `title` with the menu arrow, opening `onOpen`, and the action `action` leaves the actions; iOS and the browser keep
   *  `title` and the action as given. Ignored while `onTitle` is set. Additive (QA round 3 A10, 2026-11-18). */
  readonly titleSelect?: { readonly title: string; readonly onOpen: () => void; readonly action: string };
  /** A row under the bar, the page's own filter (the Tasks list's project chip, M3's top app bar with chips under it);
   *  on iOS under the search field. Additive (owner, 2026-12-03). */
  readonly below?: JSX.Element;
  readonly actions?: readonly ToolbarItem[];
  /** An inset grouped screen (Computers): on iOS the status bar's strip above the bar takes the grouped background
   *  too (`body[data-grouped]`; IOS-10: it was a white strip over the grey page). Additive. */
  readonly grouped?: boolean;
  /** The actions toolbar's name (default: the title). */
  readonly actionsLabel?: string;
  readonly t?: Translate;
  /** A task page (the phone apps): swiping the head left / right opens the next / previous task in the list's order
   *  (design/mobile.md §A.4); the twins are Next task / Previous task in `actions`' menu. The browser binds nothing. */
  readonly swipe?: TaskSwipe;
  /** The list under this bar picks rows. iOS: the bar in edit mode (any kind; a list's root bar in practice) (Select All, the count, Done), keeping its
   *  place and height. Android and the browser: the bar draws nothing, the screen's SelectionBar (the contextual bar)
   *  stands in its place. Additive (2026-11-15). */
  readonly selection?: TopAppBarSelection;
}

/** iOS shortens the back title the way UINavigationBar does when it doesn't fit: past this many characters, "Back". */
export const BACK_TITLE_MAX = 12;

export function backTitle(label: string, t: Translate): string {
  return [...label].length > BACK_TITLE_MAX ? t('back') : label;
}

function Title(props: {
  readonly title: string;
  readonly onTitle: (() => void) | undefined;
  readonly menu?: TopAppBarMenu | undefined;
  readonly part: PartName;
  readonly subtitle?: string | undefined;
  readonly logo?: string | undefined;
}): JSX.Element {
  return (
    <Show
      when={props.menu}
      fallback={
        <Show
          when={props.onTitle}
          fallback={
            <Show when={props.subtitle} fallback={<h1 data-kit="app-bar-title" data-part={props.part} data-text="control">{props.title}</h1>}>
              {/* a title with a line under it and nothing to open (Crew's computer, R2-18): the button's layout, no button */}
              {(s) => (
                <h1 data-kit="app-bar-title" data-part={props.part} data-sub="">
                  <span data-kit="app-bar-title-button">
                    <span data-kit="app-bar-title-main">
                      <span data-text="control">{props.title}</span>
                    </span>
                    <span data-kit="app-bar-sub" data-text="control" data-part={sub(props.part, 'sub')}>
                      {s()}
                    </span>
                  </span>
                </h1>
              )}
            </Show>
          }
        >
          {(go) => (
            <h1 data-kit="app-bar-title" data-part={props.part} data-sub={flag(props.subtitle !== undefined)}>
              <button type="button" data-kit="app-bar-title-button" aria-haspopup={props.subtitle === undefined ? undefined : 'dialog'} onClick={() => go()()}>
                <Show
                  when={props.subtitle !== undefined || props.logo !== undefined}
                  fallback={
                    <>
                      <span data-text="control">{props.title}</span>
                      <Icon name="chevron" size="sm" />
                    </>
                  }
                >
                  <span data-kit="app-bar-title-main">
                    <Show when={props.logo}>{(src) => <img data-kit="app-bar-title-logo" src={src()} alt="" />}</Show>
                    <span data-text="control">{props.title}</span>
                    <Icon name="chevron" size="sm" />
                  </span>
                  <Show when={props.subtitle}>
                    {(s) => (
                      <span data-kit="app-bar-sub" data-text="control" data-part={sub(props.part, 'sub')}>
                        {s()}
                      </span>
                    )}
                  </Show>
                </Show>
              </button>
            </h1>
          )}
        </Show>
      }
    >
      {(m) => (
        <h1 data-kit="app-bar-title" data-part={props.part}>
          <TitleMenu menu={m()} part={sub(props.part, 'menu')}>
            {(trigger) => (
              <button {...trigger()} data-kit="app-bar-title-button" title={m().label}>
                <span data-text="control">{props.title}</span>
                <Icon name="chevron" size="sm" />
              </button>
            )}
          </TitleMenu>
        </h1>
      )}
    </Show>
  );
}

/** iOS's pull-down from the title (UIMenu from a navigation bar's title): the kit's menu under the title's button. */
function TitleMenu(props: { readonly menu: TopAppBarMenu; readonly part: PartName; readonly children: (trigger: () => Record<string, unknown>) => JSX.Element }): JSX.Element {
  return (
    <MenuOn items={props.menu.items} onSelect={(v) => props.menu.onSelect(v)} placement="bottom-start" part={props.part}>
      {props.children}
    </MenuOn>
  );
}

function WebBar(props: TopAppBarProps & { readonly part: PartName }): JSX.Element {
  return (
    <Inline as="header" gap="4" align="center" {...(props.id === undefined ? {} : { id: props.id })} part={props.part}>
      <Show when={props.back}>{(b) => <IconButton icon="back" label={b().label} onClick={() => b().onBack()} part={sub(props.part, 'back')} />}</Show>
      <Text weight="semibold" truncate part={sub(props.part, 'title')}>
        {props.title}
      </Text>
      <Box grow>
        <Show when={props.actions?.length}>
          <Toolbar aria-label={props.actionsLabel ?? props.title} items={props.actions ?? []} justify="end" part={sub(props.part, 'actions')} />
        </Show>
      </Box>
      <Show when={props.search}>{(q) => <IconButton icon="search" label={q().label} onClick={() => q().onOpen()} part={sub(props.part, 'search')} />}</Show>
      <Show when={props.menu}>
        {(m) => <Menu trigger={{ icon: 'dots', 'aria-label': m().label }} items={m().items} onSelect={m().onSelect} placement="bottom-end" part={sub(props.part, 'menu')} />}
      </Show>
      <Show when={props.confirm}>
        {(c) => (
          <Button variant="primary" size="sm" disabled={c().disabled === true} onClick={() => c().onSelect()} part={sub(props.part, 'confirm')}>
            {c().label}
          </Button>
        )}
      </Show>
    </Inline>
  );
}

/** Back (a pushed page), or a compose bar's way out: Android's × / ←, iOS's titled Back or plain Cancel. */
function BackControl(props: { readonly back: TopAppBarBack; readonly ios: boolean; readonly part: PartName; readonly t: Translate }): JSX.Element {
  const go = (): void => props.back.onBack();
  return (
    <Show when={props.ios} fallback={<IconButton icon={props.back.close === undefined ? 'back' : 'x'} label={props.back.label} onClick={go} part={props.part} />}>
      <Show
        when={props.back.close}
        fallback={
          <Button variant="ghost" icon="back" aria-label={props.back.label} onClick={go} part={props.part}>
            {backTitle(props.back.label, props.t)}
          </Button>
        }
      >
        {(word) => (
          <Button variant="ghost" onClick={go} part={props.part}>
            {word()}
          </Button>
        )}
      </Show>
    </Show>
  );
}

/** Android's page actions as an M3 modal bottom sheet (the kit's phone ActionSheet: submenus drill in, Back out). */
function SheetMenu(props: { readonly menu: TopAppBarMenu; readonly title: string; readonly part: PartName }): JSX.Element {
  const [open, setOpen] = createSignal(false);
  const press = (): void => {
    setOpen(true);
    void phoneOverlays.load().catch(() => setOpen(false));
  };
  let trigger: HTMLButtonElement | undefined;
  return (
    <>
      <IconButton icon="dots-v" label={props.menu.label} variant="ghost" part={sub(props.part, 'trigger')} ref={(el) => (trigger = el)} onClick={press} haspopup="menu" expanded={open()} />
      <Show when={open() && phoneOverlays.ready()}>
        {(m) => (
          <Dynamic
            component={m().PhoneMenu}
            look="android"
            items={props.menu.items}
            onSelect={props.menu.onSelect}
            onClose={() => (setOpen(false), trigger?.focus())}
            target={trigger as HTMLElement}
            x={0}
            title={props.title}
            part={props.part}
          />
        )}
      </Show>
    </>
  );
}

/** The bar's end after its actions: the page's menu (⋮ on Android, ⋯ on iOS) and a compose bar's confirm (Send). */
function PageEnd(props: { readonly menu: TopAppBarMenu | undefined; readonly confirm: TopAppBarConfirm | undefined; readonly ios: boolean; readonly part: PartName }): JSX.Element {
  return (
    <>
      <Show when={props.menu}>
        {(m) => (
          <Show
            when={!props.ios && m().sheet}
            fallback={<Menu trigger={{ icon: props.ios ? 'dots' : 'dots-v', 'aria-label': m().label, variant: 'ghost' }} items={m().items} onSelect={m().onSelect} placement="bottom-end" part={sub(props.part, 'menu')} />}
          >
            {(title) => <SheetMenu menu={m()} title={title()} part={sub(props.part, 'menu')} />}
          </Show>
        )}
      </Show>
      <Show when={props.confirm}>
        {(c) => (
          <span data-kit="app-bar-confirm">
            <Button variant="ghost" disabled={c().disabled === true} onClick={() => c().onSelect()} part={sub(props.part, 'confirm')}>
              {c().label}
            </Button>
          </span>
        )}
      </Show>
    </>
  );
}

function PhoneBar(props: TopAppBarProps & { readonly part: PartName }): JSX.Element {
  const t = useT(() => props.t);
  const look = usePlatform();
  const kind = (): 'root' | 'page' | 'compose' => props.kind ?? 'page';
  const ios = (): boolean => look() === 'ios';
  if (props.grouped && ios()) onCleanup(markRoot('data-grouped'));
  // the screen's selector is the title menu, not one more control among the actions: M3's title menu on Android, and
  // the large title's pull-down on iOS (Mail's mailboxes, Notes' folders; UX 2026-11-18 phone #11)
  const select = (): TopAppBarProps['titleSelect'] => (!props.onTitle ? props.titleSelect : undefined);
  const title = (): string => select()?.title ?? props.title;
  const onTitle = (): (() => void) | undefined => select()?.onOpen ?? props.onTitle;
  const actions = (): readonly ToolbarItem[] => {
    const s = select();
    return s ? (props.actions ?? []).filter((a) => a.id !== s.action) : (props.actions ?? []);
  };
  // the iOS large title on a destination's root only: a pushed page is one line on both, its title beside Back from the
  // first frame (owner 2026-11-21: Android's M3 medium bar hid the title under the arrow until the page scrolled)
  const large = (): boolean => ios() && kind() === 'root';
  const host = useComposeHost();
  claimCompose(host, ios() && kind() === 'root');
  const [collapsed, setCollapsed] = createSignal(false);
  const swipe = useTaskSwipe(() => props.swipe ?? {});
  // iOS edit mode: the same header (its large title, its folded state), its buttons and words swapped
  // (any kind: TopAppBar keeps the bar for `selection` on iOS whatever its kind, so it must offer Done)
  const editing = (): TopAppBarSelection | undefined => (ios() ? props.selection : undefined);
  const selPart = (): PartName => editing()?.part ?? sub(props.part, 'select');
  const words = () => {
    const e = editing();
    return e ? selectionWords(t, true, e.count, e.allPicked) : undefined;
  };
  let el: HTMLElement | undefined;
  let largeEl: HTMLDivElement | undefined;
  onMount(() => {
    // the frame around it (its panes scroll under it), else the box it sits in
    const box = el?.closest('[data-kit="frame"]') ?? el?.parentElement;
    if (!box || !largeEl) return;
    const h = largeEl.offsetHeight;
    const onScroll = (e: Event): void => {
      const tg = e.target;
      if (!(tg instanceof Element) || tg.scrollHeight <= tg.clientHeight) return;
      const next = barCollapsed(collapsed(), tg.scrollTop, h);
      if (next !== collapsed()) setCollapsed(next);
    };
    box.addEventListener('scroll', onScroll, { capture: true, passive: true });
    onCleanup(() => box.removeEventListener('scroll', onScroll, { capture: true }));
  });
  return (
    <header
      ref={(h) => {
        el = h;
        if (props.swipe) swipe(h);
      }}
      id={props.id}
      data-kit="app-bar" data-part={props.part} data-kind={kind()} data-large={flag(large())} data-collapsed={flag(large() && collapsed())} data-selecting={flag(editing() !== undefined)}>
      <Show when={editing()} fallback={
      // every action pinned (a task page's head: what plugins put there): none folds, so the actions keep their width and
      // the title takes its ellipsis (a pinned head item ran under a long title)
      <div data-kit="app-bar-row" data-pins={flag(actions().length > 0 && actions().every((a) => a.priority === 'pin'))}>
        <Show when={props.back}>{(b) => <BackControl back={b()} ios={ios()} part={sub(props.part, 'back')} t={t} />}</Show>
        <Title title={title()} onTitle={onTitle()} menu={ios() ? props.titleMenu : undefined} part={sub(props.part, 'title')} subtitle={props.subtitle} logo={props.titleLogo} />
        <div data-kit="app-bar-actions">
          <Show when={props.search}>
            {(q) => (
              <span data-kit="app-bar-search-icon">
                <IconButton icon="search" label={q().label} onClick={() => q().onOpen()} part={sub(props.part, 'search')} />
              </span>
            )}
          </Show>
          <Show when={actions().length}>
            <Toolbar aria-label={props.actionsLabel ?? props.title} items={actions()} justify="end" part={sub(props.part, 'actions')} t={t} />
          </Show>
          <PageEnd menu={props.menu} confirm={props.confirm} ios={ios()} part={props.part} />
          <ComposeButton when={ios() && kind() === 'root'} />
        </div>
      </div>
      }>
        {(e) => (
          <div data-kit="app-bar-row">
            <Button variant="ghost" onClick={() => e().onAll()} part={sub(selPart(), 'all')}>
              {words()?.all}
            </Button>
            <h1 data-kit="app-bar-title" data-text="control" data-part={sub(selPart(), 'title')} aria-live="polite">
              {words()?.title}
            </h1>
            <div data-kit="app-bar-actions">
              <span data-kit="app-bar-confirm">
                <Button variant="ghost" onClick={() => e().onExit()} part={sub(selPart(), 'exit')}>
                  {t('done')}
                </Button>
              </span>
            </div>
          </div>
        )}
      </Show>
      <Show when={large()}>
        <div ref={largeEl} data-kit="app-bar-large">
          <Show when={words()} fallback={
          <Show
            when={ios() ? props.titleMenu : undefined}
            fallback={
              // the screen's selector (titleSelect) is the large title too: its words and its pull-down (UX 2026-11-18 phone #11)
              <Show when={onTitle()} fallback={<span data-kit="app-bar-large-title" aria-hidden="true">{title()}</span>}>
                {(go) => (
                  <button type="button" data-kit="app-bar-title-button" data-large="" aria-hidden="true" tabIndex={-1} onClick={() => go()()}>
                    <span data-kit="app-bar-large-title">{title()}</span>
                    <Icon name="chevron" size="md" />
                  </button>
                )}
              </Show>
            }
          >
            {/* the large title opens the same pull-down, from under itself (the inline copy is hidden until it folds) */}
            {(m) => (
              <TitleMenu menu={m()} part={sub(sub(props.part, 'title'), 'large-menu')}>
                {(trigger) => (
                  <button {...trigger()} data-kit="app-bar-title-button" data-large="" aria-hidden="true" tabIndex={-1}>
                    <span data-kit="app-bar-large-title">{props.title}</span>
                    <Icon name="chevron" size="md" />
                  </button>
                )}
              </TitleMenu>
            )}
          </Show>
          }>
            {(w) => <span data-kit="app-bar-large-title" aria-hidden="true">{w().title}</span>}
          </Show>
        </div>
      </Show>
      {/* iOS: the search field under the large title, folding away with it (the bar's icon takes over then) */}
      <Show when={ios() && kind() === 'root' ? props.search : undefined}>
        {(q) => (
          <div data-kit="app-bar-search">
            <button type="button" data-kit="app-bar-search-field" data-part={sub(props.part, 'search-field')} disabled={editing() !== undefined} onClick={() => q().onOpen()}>
              <Icon name="search" size="sm" />
              <span data-text="control">{q().label}</span>
            </button>
          </div>
        )}
      </Show>
      <Show when={props.below && editing() === undefined}>
        <div data-kit="app-bar-below" data-part={sub(props.part, 'below')}>
          {props.below}
        </div>
      </Show>
    </header>
  );
}

export function TopAppBar(props: TopAppBarProps): JSX.Element {
  const look = usePlatform();
  const part = (): PartName => props.part ?? 'ui.app-bar';
  // selection: iOS keeps this bar (edit mode, nothing remounts); elsewhere SelectionBar takes its place
  const shown = (): boolean => look() === 'ios' || props.selection === undefined;
  return (
    <Show when={shown()}>
      <Show when={look() !== 'web'} fallback={<WebBar {...props} part={part()} />}>
        <PhoneBar {...props} part={part()} />
      </Show>
    </Show>
  );
}
