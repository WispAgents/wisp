// The overlays' phone halves (ADR-0065 build step 5, design/mobile.md §A.4–§A.7), loaded apart (./phone-part.ts): the
// browser never fetches this module. What it holds:
//   - PhoneMenu: a long-press's menu. Android: an M3 modal bottom sheet of the row's actions with *Select* first (the
//     kit's Sheet, so it drags down to close and its × is the twin). iOS: the context menu, the pressed row lifted as
//     its preview over a blurred page and the menu beside it (UIContextMenuInteraction's layout, ./phone-math.ts).
//   - bindSheet: a phone sheet's drag (step 7's bindSheetDrag): down closes (a draft stays); on iOS it steps the
//     detents (large → medium → closed) and a drag up grows it.
//   - bindTip: Android's M3 plain tooltip on a long-press of an icon button (1.5 s); the press then opens nothing.
//   - SelectSheet (step 6): a Select's long list. Android: an M3 modal bottom sheet of radio rows; iOS: a sheet of the
//     choices as a checkmark list (HIG's pushed list for a long set). A choice closes it.
// Words come from props and the kit's strings (t()); every number from the platform tokens, mirrored here only where
// the layout must be decided before the menu draws (the iOS row height, separator and width).
//   - The browser's menus on a touch-first or narrow screen (owner 2026-11-19, Menu.tsx SHEET_SCREEN): PhoneMenu's sheet in
//     the web look (./menu-sheet.css, loaded with this chunk), opened from a button or a right-click / long-press alike;
//     a submenu drills in place under its back row, the sheet's height following, focus moving in and back out.
import { createEffect, createMemo, createSignal, createUniqueId, For, Match, onCleanup, onMount, Show, Switch, untrack, type JSX } from 'solid-js';
import { Portal } from 'solid-js/web';
import { flag, sub, type PartName } from '../core/props.ts';
import { useT } from '../core/i18n.tsx';
import { Icon } from '../content/Icon.tsx';
import { Sheet } from './Dialog.tsx';
import type { MenuEntry, MenuItem, MenuSubmenu } from './menu-entries.ts';
import { filteredItems, firstMatch } from './menu-filtering.ts';
import { MenuFilterBox } from './menu-filter.tsx';
import type { MenuMachineProps } from './menu-machine.tsx';
import type { ContextMenuProps } from './Menu.tsx';
import type { SelectOption } from './Select.tsx';
import { bound } from './lazy-part.ts';
import { usePlatform } from '../platform/PlatformLook.tsx';
import { markRoot } from '../platform/root-mark.ts';
import { contextPlace, detentAfter, detentsFor, detentsOf, phoneRows, rowsHeight, SELECT_VALUE, tipPlace, TIP_MS, type Detent, type PhoneRow } from './phone-math.ts';
import { bindSheetDrag } from '../gestures/bind-vertical.ts';
import { all, listen } from '../gestures/bind.ts';
import { GESTURE_SLOP, LONG_PRESS_MS } from '../gestures/gesture-math.ts';
import type { GestureHost } from '../gestures/host.tsx';
import { markGesture } from '../gestures/use.ts';
import { pressTimers, type Schedule } from '../gestures/press-scope.ts';
import '../css/menu-sheet.css';
import '../css/platform/android-scrim.css';
import '../css/platform/android-sheet-full.css';
import '../css/platform/ios-sheet-full.css';
import { leave, leavesOnCleanup } from '../motion/leave.ts';
export { sheetFirstFocus } from '../core/focus-settled.ts';

// the iOS tokens the context menu's place needs before it draws (ios.json: ctx-row-h, ctx-w, ctx-gap)
const IOS_ROW = 44;
const IOS_SEP = 8;
const IOS_W = 250;
const IOS_GAP = 8;

export interface PhoneMenuProps {
  /** web: the browser's sheet on a touch-first or narrow screen (Menu.tsx SHEET_SCREEN). Additive (2026-11-19). */
  readonly look: 'android' | 'ios' | 'web';
  readonly items: readonly MenuEntry[];
  readonly onSelect: (value: string) => void;
  readonly onClose: () => void;
  /** the pressed row: the iOS preview, the Android sheet's title */
  readonly target: HTMLElement;
  /** where the finger was across: the iOS menu sits under the near half's edge */
  readonly x: number;
  readonly part: PartName;
  /** Android: *Select* first (the list's selection mode) */
  readonly onSelectMode?: (() => void) | undefined;
  /** the Android sheet's title when it isn't the pressed row's (a page's ⋮: the task's name). Additive. */
  readonly title?: string | undefined;
  /** opened from a menu's button, not a long-press: iOS too draws the sheet (a context menu's preview is a row's).
   *  Additive (2026-11-21). */
  readonly button?: boolean | undefined;
}

/** what a long-press lifts as the iOS preview: the pressed row */
const ROW = "[data-kit='swipe'], [data-kit='list-row'], [data-kit='card']";

/** A menu button's props while the sheet is its menu: a press, ↓ or ↑ opens it from the button. */
function buttonProps(id: string, expanded: boolean, open: (target: HTMLElement, x: number) => void): Record<string, unknown> {
  return {
    type: 'button',
    id,
    'aria-haspopup': 'menu',
    'aria-expanded': expanded,
    'data-state': expanded ? 'open' : 'closed',
    onClick: (e: MouseEvent) => open(e.currentTarget as HTMLElement, e.clientX),
    onKeyDown: (e: KeyboardEvent) => {
      if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
      e.preventDefault();
      open(e.currentTarget as HTMLElement, 0);
    },
  };
}

/** A ContextMenu's machine in the phone apps, and every menu's in the browser on a sheet screen (Menu.tsx binds it in
 * place of menu-machine's, with the same props): a contextmenu on the area (a long-press dispatches one: Swipe's
 * onLongPress) opens PhoneMenu on the pressed row; a menu's button (the browser's) opens it from the button. */
export function MenuMachine(props: MenuMachineProps): JSX.Element {
  const look = usePlatform();
  const id = createUniqueId();
  const [press, setPress] = createSignal<{ readonly target: HTMLElement; readonly x: number }>();
  const open = (target: HTMLElement, x: number): void => {
    setPress({ target, x });
    props.base.onOpenChange?.(true);
  };
  const close = (): void => {
    setPress(undefined);
    props.base.onOpenChange?.(false);
  };
  createEffect(() => {
    if (props.base.open === false) setPress(undefined);
    // opened by its caller (a shortcut): from its button
    else if (props.base.open === true && props.at !== 'pointer' && untrack(press) === undefined) {
      const el = document.getElementById(id);
      if (el) setPress({ target: el, x: 0 });
    }
  });
  props.bind(() =>
    props.at === 'pointer'
      ? {
          onContextMenu: (e: MouseEvent) => {
            e.preventDefault();
            const at = e.target instanceof Element ? e.target : null;
            open((at?.closest<HTMLElement>(ROW) ?? at ?? e.currentTarget) as HTMLElement, e.clientX);
          },
        }
      : buttonProps(id, press() !== undefined, open),
  );
  // a long-press before this chunk was there: that press again, now
  onMount(() => bound(undefined, props.pending));
  return (
    <Show when={press()}>
      {(p) => (
        <PhoneMenu
          look={look() === 'web' ? 'web' : look() === 'ios' ? 'ios' : 'android'}
          items={props.base.items}
          onSelect={props.base.onSelect}
          onClose={close}
          target={p().target}
          x={p().x}
          part={props.part}
          onSelectMode={(props.base as ContextMenuProps).onSelectMode}
          title={props.base.title}
          button={props.at !== 'pointer'}
        />
      )}
    </Show>
  );
}

/** audit-B #1: a long-press opens the menu under the finger, so that finger's lift (its pointerup, then the click the
 * browser makes of it) lands on an item, the backdrop or the sheet's scrim. Until a new press starts after the menu
 * opened, a pointer's click is swallowed (iOS context menu, M3 sheet, v1: the menu stays; an item runs on a new tap).
 * A click no pointer made (`detail` 0: a key, VoiceOver, TalkBack) is never the lift's. Returns the stop. */
export function swallowOpeningLift(): () => void {
  let pressed = false;
  const down = (): void => {
    pressed = true;
    stop();
  };
  const click = (e: MouseEvent): void => {
    if (pressed || e.detail === 0) return;
    e.preventDefault();
    e.stopImmediatePropagation();
  };
  const stop = (): void => {
    removeEventListener('pointerdown', down, true);
    removeEventListener('click', click, true);
  };
  addEventListener('pointerdown', down, true);
  addEventListener('click', click, true);
  return stop;
}

export function PhoneMenu(props: PhoneMenuProps): JSX.Element {
  onCleanup(swallowOpeningLift());
  return (
    <Show when={props.look === 'ios' && !props.button} fallback={<ActionSheet {...props} />}>
      <ContextPreview {...props} />
    </Show>
  );
}

/** The pressed row's name: its title's text, else its own. */
const titleOf = (el: HTMLElement): string => (el.querySelector("[data-kit='list-row-title']")?.textContent ?? el.textContent ?? '').trim();

/** Rows with submenus drilled into one level (v1 #786): a submenu's rows under a Back row. */
function useRows(props: PhoneMenuProps, select: () => string | undefined) {
  const [pane, setOpenPane] = createSignal<MenuSubmenu>();
  // what's typed in the open submenu's filter (Goal…, Recipes); emptied as one opens or closes
  const [query, setQuery] = createSignal('');
  const setPane = (p: MenuSubmenu | undefined): void => {
    setQuery('');
    setOpenPane(p);
  };
  const rows = createMemo<PhoneRow[]>(() => {
    const p = pane();
    return p ? phoneRows(filteredItems(p, query())) : phoneRows(props.items, select());
  });
  const choose = (item: MenuItem): void => {
    if (item.disabled) return;
    props.onClose();
    if (item.value === SELECT_VALUE) props.onSelectMode?.();
    else props.onSelect(item.value);
  };
  /** Enter in the filter: its first match */
  const chooseFirst = (): void => {
    const p = pane();
    const v = p ? firstMatch(filteredItems(p, query())) : undefined;
    const item = v === undefined ? undefined : rows().find((r): r is Extract<PhoneRow, { kind: 'item' }> => r.kind === 'item' && r.item.value === v)?.item;
    if (item) choose(item);
  };
  return { pane, setPane, rows, choose, query, setQuery, chooseFirst };
}

/** A phone menu's row ends: one leading column (QA r7 #7), a choice's ✓ in it rather than at the screen's edge. Android
 * (M3 menu items): the icons lead, a row without one keeps the slot. iOS (UIKit's menu): the icons trail, and the
 * column holds only the ✓, every row indented by it once any row is a choice. */
function rowMarks(kit: 'sheet' | 'context', rows: () => readonly PhoneRow[]): { lead: (i: MenuItem) => JSX.Element; trail: (i: MenuItem) => JSX.Element } {
  const ios = kit === 'context';
  const choices = (): boolean => rows().some((r) => r.kind === 'item' && r.item.checked !== undefined);
  const icons = (): boolean => rows().some((r) => (r.kind === 'item' && r.item.icon !== undefined) || (r.kind === 'sub' && r.entry.icon !== undefined));
  const gap = (): JSX.Element => <span data-kit={`${kit}-icon-gap`} aria-hidden="true" />;
  return {
    lead: (item) => {
      if (item.checked && (ios || item.icon === undefined)) return <Icon name="check" size="md" />;
      if (ios) return choices() ? gap() : null;
      if (item.icon !== undefined) return <Icon name={item.icon} size="md" />;
      return icons() || choices() ? gap() : null;
    },
    // the icon after the text: iOS's own, Android's ✓ beside its icon (a choice that has both)
    trail: (item) => {
      if (ios) return item.icon ? <Icon name={item.icon} size="md" /> : null;
      return item.checked && item.icon !== undefined ? <Icon name="check" size="sm" tone="accent-ink" /> : null;
    },
  };
}

/** `escape`: a submenu is open, so Escape on a row steps back (the sheet's dialog leaves it to the row: `data-escape`) */
function Rows(props: { readonly rows: readonly PhoneRow[]; readonly part: PartName; readonly kit: 'sheet' | 'context'; readonly choose: (i: MenuItem) => void; readonly drill: (s: MenuSubmenu) => void; readonly escape?: boolean }): JSX.Element {
  const { lead, trail } = rowMarks(props.kit, () => props.rows);
  return (
    <For each={props.rows}>
      {(row) => (
        <Switch>
          <Match when={row.kind === 'separator'}>
            <div role="separator" data-kit={`${props.kit}-separator`} />
          </Match>
          <Match when={row.kind === 'label' && row}>{(r) => <div role="presentation" data-kit={`${props.kit}-label`}>{r().label}</div>}</Match>
          <Match when={row.kind === 'sub' && row}>
            {(r) => (
              <button type="button" role="menuitem" aria-haspopup="menu" data-kit={`${props.kit}-item`} data-part={r().entry.part ?? sub(props.part, 'sub')} data-value={r().entry.value} data-sub="" onClick={() => props.drill(r().entry)}>
                <Show when={r().entry.icon}>{(name) => <Icon name={name()} size="md" />}</Show>
                <span data-kit={`${props.kit}-item-label`} data-text="control">
                  {r().entry.label}
                </span>
                <Icon name="chevron" size="sm" tone="faint" />
              </button>
            )}
          </Match>
          <Match when={row.kind === 'item' && row}>
            {(r) => (
              <button
                type="button"
                role={r().item.checked === undefined ? 'menuitem' : 'menuitemcheckbox'}
                aria-checked={r().item.checked === undefined ? undefined : r().item.checked}
                disabled={r().item.disabled}
                data-kit={`${props.kit}-item`}
                data-part={r().item.part ?? sub(props.part, 'item')}
                data-value={r().item.value}
                data-danger={flag(r().item.danger)}
                data-escape={flag(props.escape)}
                onClick={() => props.choose(r().item)}
              >
                {lead(r().item)}
                <span data-kit={`${props.kit}-item-text`}>
                  <span data-kit={`${props.kit}-item-label`} data-text="control">
                    {r().item.label}
                  </span>
                  <Show when={r().item.hint}>{(hint) => <span data-kit={`${props.kit}-item-hint`}>{hint()}</span>}</Show>
                </span>
                {trail(r().item)}
              </button>
            )}
          </Match>
        </Switch>
      )}
    </For>
  );
}

/** A sheet's duration token in ms (`0.2s` or `200ms`). */
const tokenMs = (s: CSSStyleDeclaration, name: string): number => {
  const v = s.getPropertyValue(name).trim();
  const n = Number.parseFloat(v);
  return Number.isFinite(n) ? (v.endsWith('ms') ? n : n * 1000) : 0;
};

/** The sheet grows or shrinks to its new rows (a submenu in or out) from the height it had, unless motion is reduced. */
function fitHeight(el: HTMLElement, from: number): void {
  if (typeof el.animate !== 'function' || matchMedia('(prefers-reduced-motion: reduce)').matches) return;
  const to = el.getBoundingClientRect().height;
  if (Math.abs(to - from) < 1) return;
  const s = getComputedStyle(el);
  el.animate([{ height: `${from}px`, overflow: 'hidden' }, { height: `${to}px`, overflow: 'hidden' }], { duration: tokenMs(s, '--dur-slow'), easing: s.getPropertyValue('--ease').trim() || 'ease' });
}

const ITEMS = "[role^='menuitem']:not(:disabled)";

/** Android: the row's actions in an M3 modal bottom sheet, *Select* first, the row's title as its headline. The browser
 * on a sheet screen (`look` web): the same sheet in the web's look, titled by the button that opened it. Either way a
 * submenu drills in under its back row (focus on its first item; back, on the row that opened it); ↑ ↓ Home End move,
 * → opens a submenu, ← or Escape steps back out of one (Escape at the top closes the sheet). */
function ActionSheet(props: PhoneMenuProps): JSX.Element {
  const t = useT();
  const web = props.look === 'web';
  const named = web ? props.target.getAttribute('aria-label') || props.target.getAttribute('title') || undefined : undefined;
  const title = props.title ?? (named || titleOf(props.target) || t('gesture.actions'));
  const m = useRows(props, () => (props.onSelectMode ? t('select') : undefined));
  let list: HTMLDivElement | undefined;
  let filterBox: HTMLInputElement | undefined;
  const items = (): HTMLElement[] => [...(list?.querySelectorAll<HTMLElement>(ITEMS) ?? [])];
  const drill = (s: MenuSubmenu | undefined): void => {
    const was = m.pane();
    const sheet = web ? list?.closest<HTMLElement>("[data-kit='sheet']") : undefined;
    const from = sheet?.getBoundingClientRect().height;
    m.setPane(s);
    if (sheet && from !== undefined) fitHeight(sheet, from);
    // a submenu with a filter, on a keyboard's screen: its box (a touch screen keeps the keyboard down: its first row)
    const typing = s?.filter && !matchMedia('(pointer: coarse)').matches;
    const to = typing ? filterBox : s ? items().find((el) => !el.hasAttribute('data-back')) : items().find((el) => el.dataset['value'] === was?.value);
    to?.focus({ preventScroll: true });
  };
  const keys = (e: KeyboardEvent): void => {
    const at = items();
    const i = at.indexOf(document.activeElement as HTMLElement);
    let next: HTMLElement | undefined;
    if ((e.key === 'Escape' || e.key === 'ArrowLeft') && m.pane()) drill(undefined);
    else if (e.key === 'ArrowRight' && at[i]?.hasAttribute('data-sub')) at[i]?.click();
    else if (e.key === 'ArrowDown') next = at[(i + 1) % at.length];
    else if (e.key === 'ArrowUp') next = at[(i - 1 + at.length) % at.length];
    else if (e.key === 'Home') next = at[0];
    else if (e.key === 'End') next = at[at.length - 1];
    else return;
    e.preventDefault();
    e.stopPropagation();
    next?.focus({ preventScroll: true });
  };
  onMount(() => list?.addEventListener('keydown', keys));
  // the dialog's trap takes focus a moment after it opens: a row already focused in the list (a submenu drilled into
  // before that) keeps it rather than going back to the first row
  const firstFocus = (): HTMLElement | null => {
    const at = document.activeElement;
    return at instanceof HTMLElement && list?.contains(at) ? at : (items()[0] ?? null);
  };
  return (
    <Sheet open title={title} onOpenChange={(open) => !open && props.onClose()} part={sub(props.part, 'sheet')} {...(web && { size: 'menu' as const, initialFocus: firstFocus })}>
      <div ref={list} role="menu" aria-label={title} data-kit="sheet-menu" data-part={sub(props.part, 'list')} data-look={web ? 'web' : undefined}>
        <Show when={m.pane()}>
          {(p) => (
            <button type="button" role="menuitem" data-kit="sheet-item" data-part={sub(props.part, 'back')} data-back="" data-escape="" onClick={() => drill(undefined)}>
              <Icon name="back" size="md" />
              <span data-kit="sheet-item-label" data-text="control">
                {/* names the menu it goes back from: ‹ Goal, not ‹ Goal… (the row's … says a choice follows) */}
                {p().label.replace(/…$/, '')}
              </span>
            </button>
          )}
        </Show>
        <Show when={m.pane()?.filter}>
          {(f) => (
            <MenuFilterBox
              filter={f()}
              value={m.query()}
              onInput={m.setQuery}
              onDown={() => items().find((el) => !el.hasAttribute('data-back'))?.focus({ preventScroll: true })}
              onEnter={m.chooseFirst}
              part={props.part}
              ref={(el) => {
                filterBox = el;
                // Escape in it steps back out of the submenu: the sheet's dialog leaves it to the list
                el.dataset['escape'] = '';
              }}
            />
          )}
        </Show>
        <Rows rows={m.rows()} part={props.part} kit="sheet" choose={m.choose} drill={drill} escape={m.pane() !== undefined} />
      </div>
    </Sheet>
  );
}


/** iOS: the context menu. The row lifts in place over a blurred page; the menu opens under it (or over it, or the
 * preview slides up to make room); a tap outside, Escape or a choice closes it. */
function ContextPreview(props: PhoneMenuProps): JSX.Element {
  const t = useT();
  const m = useRows(props, () => undefined);
  // one layout read as it opens: where the row is
  const r = props.target.getBoundingClientRect();
  const row = { top: r.top, left: r.left, width: r.width, height: r.height };
  const vp = { width: window.innerWidth, height: window.innerHeight, safeTop: 0, safeBottom: 0 };
  const place = createMemo(() => contextPlace(row, vp, { width: Math.min(IOS_W, vp.width - 16), height: rowsHeight(m.rows(), IOS_ROW, IOS_SEP) + (m.pane() ? IOS_ROW : 0) }, IOS_GAP, props.x));
  // the preview is a picture of the row: nothing in it takes focus or counts as the row's controls and marks
  const clone = props.target.cloneNode(true) as HTMLElement;
  clone.inert = true;
  for (const el of [clone, ...clone.querySelectorAll('[id], [data-gesture], [data-part]')]) for (const a of ['id', 'data-gesture', 'data-twin', 'data-part']) el.removeAttribute(a);
  let menu: HTMLDivElement | undefined;
  // focus goes into the menu, and back to where it was (or the row) when it closes
  const before = document.activeElement instanceof HTMLElement ? document.activeElement : undefined;
  const pressed = props.target;
  const escape = (e: KeyboardEvent): void => {
    if (e.key !== 'Escape') return;
    e.preventDefault();
    props.onClose();
  };
  onMount(() => {
    menu?.querySelector<HTMLElement>("[data-kit='context-item']:not([disabled])")?.focus();
    document.addEventListener('keydown', escape, true);
  });
  onCleanup(() => {
    document.removeEventListener('keydown', escape, true);
    const back = before?.isConnected && before !== document.body ? before : pressed;
    if (back.isConnected) back.focus({ preventScroll: true });
  });
  const keys = (e: KeyboardEvent): void => {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    e.preventDefault();
    const items = [...(menu?.querySelectorAll<HTMLElement>("[data-kit='context-item']:not([disabled])") ?? [])];
    const at = items.indexOf(document.activeElement as HTMLElement);
    items[(at + (e.key === 'ArrowDown' ? 1 : items.length - 1)) % items.length]?.focus();
  };
  return (
    <Portal>
      <div ref={(el) => leavesOnCleanup(el, 'backdrop')} data-kit="context-backdrop" data-part={sub(props.part, 'backdrop')} onClick={() => props.onClose()} />
      <div
        aria-hidden="true"
        data-kit="context-preview"
        data-part={sub(props.part, 'preview')}
        style={{ '--k-cx-top': `${place().previewTop}px`, '--k-cx-left': `${row.left}px`, '--k-cx-w': `${row.width}px`, '--k-cx-h': `${row.height}px` }}
        ref={(el) => {
          el.append(clone);
          leavesOnCleanup(el, 'context');
        }}
        onClick={() => props.onClose()}
      />
      <div
        ref={(el) => {
          menu = el;
          leavesOnCleanup(el, 'context');
        }}
        role="menu"
        aria-modal="true"
        aria-label={titleOf(props.target) || t('gesture.actions')}
        data-kit="context-menu"
        data-part={props.part}
        data-below={flag(place().below)}
        style={{ '--k-cx-mtop': `${place().menuTop}px`, '--k-cx-mleft': `${place().menuLeft}px` }}
        onKeyDown={keys}
      >
        <Show when={m.pane()}>
          {(p) => (
            <button type="button" role="menuitem" data-kit="context-item" data-part={sub(props.part, 'back')} data-back="" onClick={() => m.setPane(undefined)}>
              <span data-kit="context-item-label" data-text="control">
                {p().label}
              </span>
              <Icon name="back" size="sm" />
            </button>
          )}
        </Show>
        <Rows rows={m.rows()} part={props.part} kit="context" choose={m.choose} drill={m.setPane} />
      </div>
    </Portal>
  );
}

// -------------------------------------------------------------------------------------------------------------------

export interface SheetBind {
  readonly host: GestureHost;
  readonly look: 'android' | 'ios';
  /** the iOS sheet's detents and where it is now (Android: one, closing only) */
  readonly detents: readonly Detent[];
  readonly detent: () => Detent;
  readonly setDetent: (d: Detent) => void;
  readonly onClose: () => void;
  /** the close button's words, the screen reader's action */
  readonly closeLabel: string;
}

/** A phone sheet's drag: it follows the finger (`--k-sheet-dy`), closes past the line or on a flick (the caller keeps
 * the draft); a drag down steps to the detent below (iOS: large to medium; full to the first) and a drag up grows it to
 * the next (Android: only to full, when offered: detentsFor). Returns the stop. */
export function bindSheet(el: HTMLElement, o: SheetBind): () => void {
  markGesture(el, 'sheet.drag-down');
  const body = (): HTMLElement | undefined => el.querySelector<HTMLElement>("[data-kit='dialog-body']") ?? undefined;
  const step = (dir: 'down' | 'up'): void => {
    const next = detentAfter(o.detents, o.detent(), dir);
    if (next === 'close') o.onClose();
    else if (next !== o.detent()) {
      o.setDetent(next);
      o.host.haptic('select');
    }
  };
  // a drag up grows it while it has a larger detent (Android's only when offered full: detentsFor)
  const canLift = (): boolean => o.detent() !== o.detents.at(-1);
  const stop = bindSheetDrag(el, {
    host: o.host,
    content: body,
    onClose: () => step('down'),
    onDrag: (dy) => {
      el.toggleAttribute('data-dragging', dy !== 0);
      el.style.setProperty('--k-sheet-dy', `${dy}px`);
    },
    ...(o.detents.length > 1 ? { onLift: () => step('up'), canLift } : {}),
  });
  // iOS: scrolling the content at medium grows the sheet first (UISheetPresentationController)
  const grow = (): void => {
    if (o.look === 'ios' && canLift() && (body()?.scrollTop ?? 0) > 0) step('up');
  };
  const content = body();
  content?.addEventListener('scroll', grow, { passive: true });
  const off = o.host.actions?.(el, [{ label: o.closeLabel, run: o.onClose }]);
  return () => {
    stop();
    content?.removeEventListener('scroll', grow);
    off?.();
  };
}

/** What Dialog.tsx hands a phone surface as it draws. */
export interface PhoneSurface {
  readonly host: GestureHost;
  readonly look: 'android' | 'ios';
  readonly kind: 'dialog' | 'sheet';
  readonly role?: 'dialog' | 'alertdialog' | undefined;
  readonly size?: string | undefined;
  readonly bare?: boolean | undefined;
  readonly place?: 'top' | undefined;
  readonly detents?: readonly Detent[] | undefined;
  readonly part: PartName;
  readonly onClose: () => void;
  readonly closeLabel: string;
}

/** A confirm on a phone: `alertdialog`, or a small dialog (M3 basic dialog without ×, the iOS alert). */
export const isAlert = (o: Pick<PhoneSurface, 'kind' | 'role' | 'size'>): boolean => o.kind === 'dialog' && (o.role === 'alertdialog' || o.size === 'sm');

/** A phone dialog's or sheet's surface (Dialog.tsx draws the browser's; this gives it the platform's shape): a confirm
 * is marked `data-alert`; on iOS any other dialog becomes a sheet (HIG: a modal task is a sheet; its part stays the
 * dialog's); a sheet gets the twin's name the gesture registry reads (`ui.sheet.close`) on its × whatever its part,
 * the iOS detents (`data-detent`, opening at the first; a tap on the grabber steps them) and the drag. Returns the stop. */
export function phoneSurface(el: HTMLElement, o: PhoneSurface): () => void {
  // R2-12: a dialog's field brings the keyboard up, the page shrinks over it, and the navigation bar rode on the
  // keyboard under the scrim: it hides while an Android dialog (an alert too: the SSH password one) is up
  // (body[data-dialog], android.css)
  const hideNav = o.kind === 'dialog' && o.look === 'android' && !o.bare && o.place !== 'top';
  // R2-19: an Android dialog's or sheet's scrim stopped under the status bar (the WebView doesn't draw there): while one
  // is up the body says so (data-scrim) and the app dims the bars' colour with it (mobile/web/src/bars.ts)
  // a bare sheet (the side panel) has its scrim too; a full-screen one (Settings) covers the page, nothing shows through
  // R5-01: and the page's canvas is dimmed with it (android-scrim.css): the strip a closing keyboard leaves is painted
  // with the canvas colour until the page lays out at the new height, white under a grey scrim
  const scrim = o.look === 'android' && o.place !== 'top' && o.size !== 'full' && o.size !== 'xl' ? markRoot('data-scrim') : (): void => undefined;
  const both = (stop: () => void): (() => void) => () => {
    stop();
    scrim();
  };
  if (isAlert(o)) {
    el.setAttribute('data-alert', '');
    return both(hideNav ? markRoot('data-dialog') : () => undefined);
  }
  if (o.kind === 'dialog') {
    if (hideNav) return both(markRoot('data-dialog'));
    if (o.look === 'android' || o.bare || o.place === 'top') return scrim;
    el.setAttribute('data-kit', 'sheet');
    el.parentElement?.setAttribute('data-sheet', '');
    el.parentElement?.previousElementSibling?.setAttribute('data-sheet', '');
    const grabber = document.createElement('button');
    grabber.type = 'button';
    grabber.setAttribute('data-kit', 'sheet-handle');
    grabber.setAttribute('aria-label', o.closeLabel);
    el.prepend(grabber);
  }
  const close = el.querySelector("[data-kit='dialog-head'] > [data-kit='icon-button']");
  if (close && o.part !== 'ui.sheet') close.setAttribute('data-part', `${sub(o.part, 'close')} ui.sheet.close`);
  // a dialog drawn as a sheet holds a form: it opens large unless it names its detents
  const detents = detentsFor(o.look, detentsOf(o.detents ?? (o.kind === 'dialog' ? ['large'] : undefined)));
  let at: Detent = detents[0] ?? 'large';
  // full fills the screen: its positioner drops the gap above it, and the sheet's own head (its ✕) shows
  const setDetent = (d: Detent): void => {
    at = d;
    if (o.look === 'ios' || detents.includes('full')) el.setAttribute('data-detent', d);
    el.parentElement?.toggleAttribute('data-full', d === 'full');
  };
  setDetent(at);
  const grabber = el.querySelector<HTMLElement>("[data-kit='sheet-handle']");
  // a finger's tap on an iOS grabber steps the detents (UIKit); any other press closes the sheet
  const steps = o.look === 'ios' && detents.length > 1;
  const tap = steps ? (): void => setDetent(at === detents.at(-1) ? (detents[0] ?? at) : (detents.at(-1) ?? at)) : o.onClose;
  const unbind = grabber ? bindGrabber(grabber, { tap, activate: o.onClose }) : undefined;
  const stop = bindSheet(el, { host: o.host, look: o.look, detents, detent: () => at, setDetent, onClose: o.onClose, closeLabel: o.closeLabel });
  return () => {
    stop();
    unbind?.();
    scrim();
  };
}

/** how far a finger may move on the grabber and still have tapped it (px; past it the press was a drag) */
const GRABBER_SLOP = 10;
/** a click this long after the finger went down is not that finger's (ms: a press let go elsewhere is forgotten) */
const GRABBER_TAP_MS = 1000;

/** A sheet's grabber, a button named Close (QA r7 #1): a finger's tap runs `tap`; a click no finger made (VoiceOver's
 * or TalkBack's activation, the Enter key) runs `activate`, a screen reader's way out of the sheet; the click that
 * ends a drag begun on it does nothing. Returns the stop. */
export function bindGrabber(el: HTMLElement, o: { readonly tap: () => void; readonly activate: () => void }): () => void {
  let down: { x: number; y: number; t: number; moved: boolean } | undefined;
  // the finger may let go anywhere (a drag of the sheet): its lift is read on the window
  const lift = (e: PointerEvent): void => {
    removeEventListener('pointerup', lift, true);
    if (down) down.moved = Math.hypot(e.clientX - down.x, e.clientY - down.y) > GRABBER_SLOP;
  };
  const press = (e: PointerEvent): void => {
    down = { x: e.clientX, y: e.clientY, t: e.timeStamp, moved: false };
    addEventListener('pointerup', lift, true);
  };
  const click = (e: MouseEvent): void => {
    const was = down && e.timeStamp - down.t < GRABBER_TAP_MS ? down : undefined;
    down = undefined;
    if (!was) o.activate();
    else if (!was.moved) o.tap();
  };
  el.addEventListener('pointerdown', press);
  el.addEventListener('click', click);
  return () => {
    removeEventListener('pointerup', lift, true);
    el.removeEventListener('pointerdown', press);
    el.removeEventListener('click', click);
  };
}

// -------------------------------------------------------------------------------------------------------------------

export interface TipBind {
  readonly host: GestureHost;
  readonly label: () => string;
  readonly hint?: () => string | undefined;
  readonly schedule?: Schedule;
}

/** Android: a long-press on the trigger shows its M3 plain tooltip for TIP_MS after the finger lifts; that press opens
 * nothing (its click is swallowed). One at a time; it never takes focus. Returns the stop. */
export function bindTip(el: HTMLElement, o: TipBind): () => void {
  const timers = pressTimers();
  const schedule = o.schedule ?? timers.schedule;
  let press: { x: number; y: number; cancel: () => void } | undefined;
  let tip: HTMLElement | undefined;
  let hideAfter: (() => void) | undefined;
  let fired = false;
  const hide = (): void => {
    hideAfter?.();
    leave(tip, 'tooltip');
    tip?.remove();
    tip = undefined;
  };
  const show = (): void => {
    press = undefined;
    fired = true;
    hide();
    o.host.haptic('tap');
    const box = document.createElement('div');
    box.setAttribute('role', 'tooltip');
    box.setAttribute('data-kit', 'plain-tip');
    box.textContent = o.label();
    const hint = o.hint?.();
    if (hint) {
      const h = document.createElement('span');
      h.setAttribute('data-kit', 'plain-tip-hint');
      h.textContent = hint;
      box.append(' ', h);
    }
    document.body.append(box);
    // two layout reads as it shows: the anchor and the tip, then one write
    const a = el.getBoundingClientRect();
    const b = box.getBoundingClientRect();
    const at = tipPlace({ top: a.top, left: a.left, width: a.width, height: a.height }, { width: b.width, height: b.height }, { width: window.innerWidth, height: window.innerHeight, safeTop: 0, safeBottom: 0 }, 4);
    box.style.setProperty('--k-tip-top', `${at.top}px`);
    box.style.setProperty('--k-tip-left', `${at.left}px`);
    tip = box;
  };
  const up = (): void => {
    press?.cancel();
    press = undefined;
    if (tip) hideAfter = schedule(hide, TIP_MS);
  };
  return all([
    timers.dispose,
    hide,
    listen(el, 'pointerdown', (e) => {
      press?.cancel();
      fired = false;
      if (e.pointerType !== 'touch' || !e.isPrimary) return;
      press = { x: e.clientX, y: e.clientY, cancel: schedule(show, LONG_PRESS_MS) };
    }),
    listen(el, 'pointermove', (e) => {
      if (press && Math.hypot(e.clientX - press.x, e.clientY - press.y) > GESTURE_SLOP) up();
    }),
    listen(el, 'pointerup', up),
    listen(el, 'pointercancel', up),
    listen(el, 'contextmenu', (e) => {
      if (press || fired) e.preventDefault();
    }),
    listen(el, 'keydown', () => void (fired = false), { capture: true }),
    listen(
      el,
      'click',
      (e) => {
        if (!fired) return;
        fired = false;
        e.preventDefault();
        e.stopPropagation();
      },
      { capture: true },
    ),
  ]);
}

export interface SelectSheetProps {
  readonly look: 'android' | 'ios';
  readonly items: readonly SelectOption[];
  readonly value: string | undefined;
  /** the field's name (its aria-label, its Field's label, its placeholder) */
  readonly title: string | undefined;
  readonly part: PartName;
  readonly onChoose: (value: string) => void;
  readonly onClose: () => void;
}

/** A Select's long list in the phone apps: Android's bottom sheet of radio rows, iOS's checkmark list in a sheet. The
 * picked row takes focus first; a choice (or a drag down, Escape, the scrim) closes it, focus back on the button. */
export function SelectSheet(props: SelectSheetProps): JSX.Element {
  const t = useT();
  const title = (): string => props.title?.trim() || t('select');
  let list: HTMLDivElement | undefined;
  const pick = (item: SelectOption): void => {
    props.onChoose(item.value);
    props.onClose();
  };
  const keys = (e: KeyboardEvent): void => {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return;
    e.preventDefault();
    const rows = [...(list?.querySelectorAll<HTMLElement>("[data-kit='select-sheet-item']:not([disabled])") ?? [])];
    const at = rows.indexOf(document.activeElement as HTMLElement);
    const next = at < 0 ? (e.key === 'ArrowDown' ? 0 : rows.length - 1) : (at + (e.key === 'ArrowDown' ? 1 : rows.length - 1)) % rows.length;
    rows[next]?.focus();
  };
  return (
    <Sheet
      open
      title={title()}
      onOpenChange={(open) => !open && props.onClose()}
      part={sub(props.part, 'sheet')}
      initialFocus={() => list?.querySelector<HTMLElement>("[data-kit='select-sheet-item'][aria-checked='true']:not([disabled])") ?? list?.querySelector<HTMLElement>("[data-kit='select-sheet-item']:not([disabled])") ?? null}
    >
      <div ref={list} role="radiogroup" aria-label={title()} data-kit="select-sheet" data-look={props.look} data-part={sub(props.part, 'list')} onKeyDown={keys}>
        <For each={props.items}>
          {(item, i) => (
            <>
              <Show when={item.group && props.items[i() - 1]?.group !== item.group}>
                <div role="presentation" data-kit="select-sheet-group">
                  {item.group}
                </div>
              </Show>
              <button
                type="button"
                role="radio"
                aria-checked={item.value === props.value}
                disabled={item.disabled}
                data-kit="select-sheet-item"
                data-part={sub(props.part, 'option')}
                data-value={item.value}
                onClick={() => pick(item)}
              >
                <Show when={props.look === 'android'}>
                  <span data-kit="select-sheet-radio" aria-hidden="true" data-checked={flag(item.value === props.value)} />
                </Show>
                <span data-kit="select-sheet-label" data-text="control">
                  {item.label}
                </span>
                <Show when={props.look === 'ios' && item.value === props.value}>
                  <Icon name="check" size="md" tone="accent-ink" />
                </Show>
              </button>
            </>
          )}
        </For>
      </div>
    </Sheet>
  );
}
