// size-ok: one component, the picker (its two panes and their keys); a phone draws it in a sheet (owner 2026-11-21)
// The harness picker (v1 runner-picker.js, launcher.css .picker): ONE two-pane popover under the runner pill. Left,
// HARNESS: Auto ("Picks per task"), then every harness with its logo and a sub-line ("4 models", "Checking…", how full
// its plan is), a dot on the one in use, the one whose pane shows lit. Right: that harness's pane: Auto's GOAL list, or
// its models (a search past six), its thinking level and, with two or more, its accounts; a harness that can't run
// shows how to set it up or sign in (`body`). 580 wide (the window less 24px), inside the launcher box when it fits,
// under the pill or above it. Under 560px the harnesses become one row of chips over the pane (v1 @media 560).
// Keys (v1 keys()): ↑↓ move in a pane (on the left the right pane follows), → or Enter go right (Enter uses the
// harness), ← goes back left, Enter picks, a letter types into the search, Escape or a click outside closes.
// With `find` (harness audit r2): one search over every harness and model sits across the top, focused on open; its
// results come as the pane's groups (one per harness), ↓ goes into them, Tab jumps to the next group, Enter picks.
// A model row with `star` set shows a star that toggles it as a favourite (or f on the row).
import { Index, Show, createSignal, onCleanup, onMount, type JSX } from 'solid-js';
import { Portal } from 'solid-js/web';
import { flag, styleOf } from '../core/props.ts';
import { Icon } from '../content/Icon.tsx';
import type { IconName } from '../content/icons.ts';
import { ThinkingSlider, type ThinkingSliderProps } from '../controls/ThinkingSlider.tsx';
import '../css/app-picker.css';
import '../css/platform/android-picker.css';
import { usePlatform } from '../platform/PlatformLook.tsx';
import { HarnessSheet } from './HarnessSheet.tsx';

export interface HarnessPickerRow {
  readonly id: string;
  /** a small action under the row (a signed-out harness's Sign in). Additive (2026-11-25). */
  readonly action?: { readonly label: string; readonly onClick: () => void } | undefined;
  readonly name: string;
  /** the harness's logo (an image URL); Auto draws the spark */
  readonly logo?: string | undefined;
  readonly auto?: boolean;
  /** a kit icon in place of a logo (a factory's row, ADR-0114). Additive (2026-11-20). */
  readonly icon?: IconName | undefined;
  readonly sub: string;
  /** the sub-line in the warning tone (a plan near its line) */
  readonly warn?: boolean;
  /** dimmed: not set up or signed out (still focusable: its pane says how to get it) */
  readonly off?: boolean;
  readonly title?: string;
  /** a phone's tap opens its list rather than using it (Recent & favourites). Additive (2026-12-04). */
  readonly opens?: boolean;
}

export interface HarnessPickerOption {
  readonly id: string;
  readonly label: string;
  readonly hint?: string | undefined;
  /** a favourite (true) or one that can be (false); undefined: no star. Additive (2026-11-25). */
  readonly star?: boolean | undefined;
  /** a logo before the label (a Recent pick's harness). Additive (2026-11-25). */
  readonly logo?: string | undefined;
}

export interface HarnessPickerPane {
  /** the list's name ("Goal", "Model") */
  readonly label: string;
  readonly groups: readonly { readonly head?: string | undefined; readonly items: readonly HarnessPickerOption[] }[];
  readonly value: string;
  readonly onPick: (id: string) => void;
  readonly search?: { readonly placeholder: string; readonly value: string; readonly onInput: (v: string) => void } | undefined;
  /** shown when the search leaves nothing */
  readonly empty: string;
  /** a help line under the list, ending in a link (Auto's "How Auto picks") */
  readonly note?: { readonly text: string; readonly link: string; readonly onLink: () => void } | undefined;
  readonly thinking?: ThinkingSliderProps | undefined;
  readonly accounts?:
    | {
        readonly label: string;
        readonly options: readonly { readonly id: string; readonly label: string; readonly off?: boolean; readonly title?: string }[];
        readonly value: string;
        readonly onPick: (id: string) => void;
        readonly note?: string | undefined;
      }
    | undefined;
  /** the browser its agent drives (ADR-0128): segments like the accounts', one it can't take greyed out with why (its
   *  title), and a line under them; a pick commits in place. Additive (2026-11-26). */
  readonly browser?:
    | {
        readonly label: string;
        readonly options: readonly { readonly id: string; readonly label: string; readonly off?: boolean; readonly title?: string }[];
        readonly value: string;
        readonly onPick: (id: string) => void;
        readonly note?: string | undefined;
      }
    | undefined;
  /** Try it two ways' What's different (v1 .pk-vary): a row of segments per setting under the rest; a pick commits in place */
  readonly vary?:
    | {
        readonly label: string;
        readonly rows: readonly {
          readonly id: string;
          readonly label: string;
          readonly options: readonly { readonly id: string; readonly label: string; readonly title?: string | undefined }[];
          readonly value: string;
          readonly onPick: (id: string) => void;
        }[];
      }
    | undefined;
  /** in place of the list: how to set up or sign in to a harness that can't run yet */
  readonly body?: JSX.Element;
  /** a star pressed (or f on a row): toggle that option as a favourite; `starLabel` names the star. Additive (2026-11-25). */
  readonly onStar?: ((id: string) => void) | undefined;
  readonly starLabel?: string | undefined;
}

export interface HarnessPickerProps {
  /** the pill it opens from */
  readonly anchor: () => Element | null | undefined;
  readonly label: string;
  /** "Harness" */
  readonly head: string;
  readonly rows: readonly HarnessPickerRow[];
  /** the harness in use (its dot) and the dot's tooltip */
  readonly inUse: string;
  readonly inUseLabel: string;
  /** the harness whose pane shows */
  readonly focused: string;
  /** arrowed to: its pane shows, nothing is picked */
  readonly onPreview: (id: string) => void;
  /** pressed (or Enter): it's used at once, the picker stays open */
  readonly onUse: (id: string) => void;
  readonly pane: HarnessPickerPane;
  readonly onClose: () => void;
  /** the way to a harness that isn't installed, under the list (UX 2026-11-18 #9: only the ones that can run are
   *  listed). Additive (2026-11-18). */
  readonly setup?: { readonly label: string; readonly onClick: () => void } | undefined;
  /** one search across every harness and model, over both panes and focused on open; while it holds text the caller
   *  gives the results as `pane`'s groups. Additive (2026-11-25). */
  readonly find?: { readonly placeholder: string; readonly value: string; readonly onInput: (v: string) => void } | undefined;
  /** the phone sheet's words (HarnessSheet): its first page's title, the heading over the in-use harness's choices
   *  ("For this task") and Back. Additive (2026-12-04). */
  readonly phone?: { readonly title: string; readonly section: string; readonly back: string } | undefined;
}

const EDGE = 12;
/** v1 @media (max-width: 560px): the harnesses are one row of chips */
const narrow = (): boolean => typeof matchMedia === 'function' && matchMedia('(max-width: 560px)').matches;
const GAP = 6;
/** v1: under the pill when 440px fit below it */
const ROOM = 440;
const WIDTH = 580;

/** Where the card goes (v1 runnerPicker): left edge, width, and its top (below) or bottom (above) edge. Pure. */
export function pickerPlace(
  a: { readonly left: number; readonly top: number; readonly bottom: number },
  box: { readonly right: number; readonly width: number } | undefined,
  view: { readonly w: number; readonly h: number },
): { x: number; w: number; top?: number; bottom?: number } {
  const w = Math.min(WIDTH, view.w - EDGE * 2);
  const right = Math.min(view.w - EDGE, box && box.width >= w ? box.right : view.w - EDGE);
  const x = Math.max(EDGE, Math.min(a.left, right - w));
  return a.bottom + ROOM < view.h ? { x, w, top: a.bottom + GAP } : { x, w, bottom: view.h - a.top + GAP };
}

export function HarnessPicker(props: HarnessPickerProps): JSX.Element {
  const look = usePlatform();
  let box: HTMLDivElement | undefined;
  let input: HTMLInputElement | undefined;
  let findInput: HTMLInputElement | undefined;
  const [pos, setPos] = createSignal<{ x: number; w: number; top?: number; bottom?: number }>({ x: EDGE, w: WIDTH, top: EDGE });
  const place = (): void => {
    const el = props.anchor();
    if (!el) return;
    const a = el.getBoundingClientRect();
    const host = el.closest('[data-kit="launcher"],[data-kit="composer"]')?.getBoundingClientRect();
    setPos(pickerPlace(a, host, { w: innerWidth, h: innerHeight }));
  };
  const sideRows = (): HTMLButtonElement[] => [...(box?.querySelectorAll<HTMLButtonElement>('[data-kit="pk-h"]') ?? [])];
  const options = (): HTMLButtonElement[] => [...(box?.querySelectorAll<HTMLButtonElement>('[data-kit="pk-m"]') ?? [])];
  const focusSide = (id: string): void => sideRows().find((b) => b.dataset['id'] === id)?.focus();
  const focusOptions = (): boolean => {
    const list = options();
    const target = list.find((b) => b.getAttribute('aria-selected') === 'true') ?? list[0];
    target?.focus();
    target?.scrollIntoView?.({ block: 'nearest' });
    return target !== undefined;
  };
  const step = <T extends HTMLElement>(list: T[], d: number): T | undefined => {
    if (!list.length) return undefined;
    const i = list.indexOf(document.activeElement as T);
    const next = list[i < 0 ? (d > 0 ? 0 : list.length - 1) : (i + d + list.length) % list.length];
    next?.focus();
    next?.scrollIntoView?.({ block: 'nearest' });
    return next;
  };
  const close = (): void => {
    props.onClose();
    (props.anchor() as HTMLElement | null | undefined)?.focus?.();
  };
  const keys = (e: KeyboardEvent): void => {
    const at = document.activeElement as HTMLElement | null;
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      return close();
    }
    if (!at || !box?.contains(at)) return;
    const inSide = at.dataset['kit'] === 'pk-h';
    const inList = at.dataset['kit'] === 'pk-m';
    const inSearch = at === input || at === findInput;
    const inFind = at === findInput;
    // Tab in the find results: the next harness's group (Shift: the one before); from the find box, the first
    if (e.key === 'Tab' && props.find?.value && (inList || inFind)) {
      const groups = [...(box?.querySelectorAll<HTMLElement>('[data-kit="pk-group"]') ?? [])];
      if (groups.length > 0) {
        e.preventDefault();
        e.stopPropagation();
        const gi = inList ? groups.findIndex((g) => g.contains(at)) : -1;
        const d = e.shiftKey ? -1 : 1;
        const next = groups[gi < 0 ? (d > 0 ? 0 : groups.length - 1) : (gi + d + groups.length) % groups.length];
        const first = next?.querySelector<HTMLButtonElement>('[data-kit="pk-m"]');
        first?.focus();
        first?.scrollIntoView?.({ block: 'nearest' });
        return;
      }
    }
    if ((e.key === 'f' || e.key === 'F') && inList && props.pane.onStar && !e.metaKey && !e.ctrlKey && !e.altKey) {
      const id = at.dataset['id'];
      const opt = props.pane.groups.flatMap((g) => g.items).find((o) => o.id === id);
      if (id !== undefined && opt?.star !== undefined) {
        e.preventDefault();
        e.stopPropagation();
        props.pane.onStar(id);
        return;
      }
    }
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      if (!inSide && !inList && !inSearch) return; // the slider and the accounts keep their own keys
      e.preventDefault();
      e.stopPropagation();
      const d = e.key === 'ArrowDown' ? 1 : -1;
      if (inFind && props.find?.value) {
        if (d > 0) step(options(), 1);
        return;
      }
      if (inSide) {
        const next = step(sideRows(), d);
        if (next?.dataset['id']) props.onPreview(next.dataset['id']);
      } else step(options(), d);
      return;
    }
    // the chips' row on a phone runs left to right: ←→ move along it there
    const chips = narrow();
    if ((e.key === 'ArrowLeft' || e.key === 'ArrowRight') && inSide && chips) {
      e.preventDefault();
      const next = step(sideRows(), e.key === 'ArrowRight' ? 1 : -1);
      if (next?.dataset['id']) props.onPreview(next.dataset['id']);
      return;
    }
    if (e.key === 'ArrowLeft' && (inList || (inSearch && input?.value === ''))) {
      e.preventDefault();
      return focusSide(props.focused);
    }
    if ((e.key === 'ArrowRight' || e.key === 'Enter') && inSide) {
      e.preventDefault();
      e.stopPropagation();
      if (e.key === 'Enter') props.onUse(props.focused);
      // after the pane has drawn for it
      queueMicrotask(() => void focusOptions());
      return;
    }
    if (e.key === 'Enter' && inSearch) {
      e.preventDefault();
      const first = options()[0]?.dataset['id'];
      if (first !== undefined) props.pane.onPick(first);
      return;
    }
    const typeInto = props.find ? findInput : input;
    if (e.key.length === 1 && e.key !== ' ' && !e.metaKey && !e.ctrlKey && !e.altKey && typeInto && !inSearch && (inSide || inList)) typeInto.focus(); // type-to-search
  };
  const onDown = (e: PointerEvent): void => {
    // the phone's sheet closes on its own scrim, ✕ and swipe; its handle and head are outside the card
    if (look() !== 'web') return;
    const t = e.target as Node;
    if (box?.contains(t) || props.anchor()?.contains(t)) return;
    props.onClose();
  };
  // the press's frame draws the card and the harnesses; the pane (models, thinking, accounts, a factory's list) the
  // frame after (audit H tasks NEW #3: building both in the press took 102–130 ms in WebKit, over ADR-0017's 100)
  const [drawn, setDrawn] = createSignal(typeof requestAnimationFrame !== 'function');
  const focusPick = (): void => {
    // v1 focusModels: the pick, then the search when there is one; the find box over both panes first of all
    if (!focusOptions()) focusSide(props.focused);
    if (props.find) findInput?.focus({ preventScroll: true });
    else if (props.pane.search) input?.focus({ preventScroll: true });
  };
  onMount(() => {
    place();
    if (drawn()) queueMicrotask(focusPick);
    else {
      // the side row the pick is on has the keys at once; the pick itself once its pane is there, unless the keys moved
      // on meanwhile (an arrow along the harnesses on a slow frame)
      let first: Element | null = null;
      queueMicrotask(() => {
        focusSide(props.focused);
        first = document.activeElement;
      });
      const frame = requestAnimationFrame(() => {
        setDrawn(true);
        queueMicrotask(() => {
          const at = document.activeElement;
          if (first && at !== first && box?.contains(at)) return;
          focusPick();
        });
      });
      onCleanup(() => cancelAnimationFrame(frame));
    }
    addEventListener('keydown', keys, true);
    addEventListener('pointerdown', onDown, true);
    addEventListener('resize', place);
  });
  onCleanup(() => {
    removeEventListener('keydown', keys, true);
    removeEventListener('pointerdown', onDown, true);
    removeEventListener('resize', place);
  });
  const p = (): HarnessPickerPane => props.pane;
  const count = (): number => p().groups.reduce((n, g) => n + g.items.length, 0);
  const card = (): JSX.Element => (
      <div
        ref={(el) => (box = el)}
        data-kit="picker"
        data-part="runner.picker"
        data-up={flag(pos().bottom !== undefined)}
        data-find={flag(props.find !== undefined)}
        role="dialog"
        aria-label={props.label}
        style={styleOf({ '--k-x': `${pos().x}px`, '--k-w': `${pos().w}px`, '--k-top': pos().top === undefined ? 'auto' : `${pos().top}px`, '--k-bottom': pos().bottom === undefined ? 'auto' : `${pos().bottom}px` })}
      >
        <Show when={props.find}>
          {(f) => (
            <label data-kit="pk-search" data-find="" data-part="runner.find">
              <Icon name="search" />
              <input ref={(el) => (findInput = el)} spellcheck={false} autocomplete="off" placeholder={f().placeholder} aria-label={f().placeholder} value={f().value} onInput={(e) => f().onInput(e.currentTarget.value)} />
            </label>
          )}
        </Show>
        <div data-kit="pk-side" role="listbox" aria-label={props.head} aria-orientation={narrow() ? 'horizontal' : 'vertical'}>
          <div data-kit="pk-head" aria-hidden="true">
            {props.head}
          </div>
          {/* by place, not by object: a row updated in place (a harness settling, ADR-0066) keeps its node and its focus */}
          <Index each={props.rows}>
            {(r) => (
              <>
              <button
                type="button"
                data-kit="pk-h"
                data-part="runner.harness"
                data-id={r().id}
                role="option"
                aria-selected={r().id === props.focused ? 'true' : 'false'}
                data-on={flag(r().id === props.focused)}
                data-off={flag(r().off)}
                title={r().title ?? `${r().name} · ${r().sub}`}
                tabIndex={r().id === props.focused ? 0 : -1}
                onClick={() => props.onUse(r().id)}
              >
                <span data-kit="pk-logo">
                  <Show when={!r().auto && !r().icon} fallback={<Icon name={r().icon ?? 'spark'} />}>
                    <Show when={r().logo}>{(src) => <img src={src()} alt="" />}</Show>
                  </Show>
                </span>
                <span data-kit="pk-text">
                  <b data-text="control">{r().name}</b>
                  <Show when={r().sub}>
                    <small data-warn={flag(r().warn)}>{r().sub}</small>
                  </Show>
                </span>
                <Show when={r().id === props.inUse}>
                  <span data-kit="pk-dot" title={props.inUseLabel} />
                </Show>
              </button>
              <Show when={r().action}>
                {(a) => (
                  <button type="button" data-kit="pk-hact" data-part="runner.harness.action" onClick={() => a().onClick()}>
                    {a().label}
                  </button>
                )}
              </Show>
              </>
            )}
          </Index>
          <Show when={props.setup}>
            {(x) => (
              <button type="button" data-kit="pk-setup" data-part="runner.picker.setup" onClick={() => x().onClick()}>
                {x().label}
              </button>
            )}
          </Show>
        </div>
        <div data-kit="pk-main" data-drawn={flag(drawn())}>
          <Show when={drawn()}>
          <Show when={p().search}>
            {(s) => (
              <label data-kit="pk-search">
                <Icon name="search" />
                <input ref={(el) => (input = el)} spellcheck={false} autocomplete="off" placeholder={s().placeholder} aria-label={s().placeholder} value={s().value} onInput={(e) => s().onInput(e.currentTarget.value)} />
              </label>
            )}
          </Show>
          <div data-kit="pk-list">
            <Show when={p().body === undefined} fallback={<div data-kit="pk-setup">{p().body}</div>}>
              <Index each={p().groups}>
                {(g) => (
                  <div data-kit="pk-group" role="listbox" aria-label={g().head || p().label}>
                    <Show when={g().head}>
                      <div data-kit="pk-head" aria-hidden="true">
                        {g().head}
                      </div>
                    </Show>
                    <Index each={g().items}>
                      {(m) => (
                        <button type="button" data-kit="pk-m" data-part="runner.option" data-id={m().id} role="option" aria-selected={m().id === p().value ? 'true' : 'false'} onClick={() => p().onPick(m().id)}>
                          <Show when={m().logo}>
                            {(src) => (
                              <span data-kit="pk-logo">
                                <img src={src()} alt="" />
                              </span>
                            )}
                          </Show>
                          <span data-kit="pk-text">
                            <b data-text="control">{m().label}</b>
                            <small>{m().hint ?? ''}</small>
                          </span>
                          <Show when={m().star !== undefined && p().onStar}>
                            <span
                              data-kit="pk-star"
                              data-on={flag(m().star === true)}
                              role="switch"
                              aria-checked={m().star === true ? 'true' : 'false'}
                              aria-label={p().starLabel}
                              title={p().starLabel}
                              onClick={(e) => {
                                e.stopPropagation();
                                p().onStar?.(m().id);
                              }}
                            >
                              <Icon name="star" />
                            </span>
                          </Show>
                          <Icon name="check" />
                        </button>
                      )}
                    </Index>
                  </div>
                )}
              </Index>
              <Show when={count() === 0}>
                <div data-kit="pk-empty">{p().empty}</div>
              </Show>
              <Show when={p().note}>
                {(n) => (
                  <p data-kit="pk-note">
                    {n().text}{' '}
                    <a
                      href="#"
                      onClick={(e) => {
                        e.preventDefault();
                        n().onLink();
                      }}
                    >
                      {n().link}
                    </a>
                  </p>
                )}
              </Show>
            </Show>
          </div>
          <Show when={p().body === undefined && p().thinking}>
            {(th) => (
              <div data-kit="pk-effort">
                <ThinkingSlider {...th()} />
              </div>
            )}
          </Show>
          <Show when={p().body === undefined && p().accounts}>
            {(acc) => (
              <div data-kit="pk-effort" data-acct="" role="radiogroup" aria-label={acc().label}>
                <span data-kit="pk-ehead">{acc().label}</span>
                <span data-kit="pk-seg" data-layout="wrap" data-part="runner.account-wrap">
                  <Index each={acc().options}>
                    {(o) => (
                      <button
                        type="button"
                        role="radio"
                        aria-checked={o().id === acc().value ? 'true' : 'false'}
                        aria-disabled={o().off ? 'true' : undefined}
                        data-off={flag(o().off)}
                        title={o().title}
                        onClick={() => !o().off && acc().onPick(o().id)}
                      >
                        <span data-text="control">{o().label}</span>
                      </button>
                    )}
                  </Index>
                </span>
                <Show when={acc().note}>
                  <p data-kit="pk-anote">{acc().note}</p>
                </Show>
              </div>
            )}
          </Show>
          <Show when={p().body === undefined && p().browser}>
            {(br) => (
              <div data-kit="pk-effort" data-acct="" data-part="runner.browser" role="radiogroup" aria-label={br().label}>
                <span data-kit="pk-ehead">{br().label}</span>
                <span data-kit="pk-seg" data-layout="wrap" data-part="runner.browser-wrap">
                  <Index each={br().options}>
                    {(o) => (
                      <button
                        type="button"
                        role="radio"
                        aria-checked={o().id === br().value ? 'true' : 'false'}
                        aria-disabled={o().off ? 'true' : undefined}
                        data-off={flag(o().off)}
                        title={o().title}
                        onClick={() => !o().off && br().onPick(o().id)}
                      >
                        <span data-text="control">{o().label}</span>
                      </button>
                    )}
                  </Index>
                </span>
                <Show when={br().note}>
                  <p data-kit="pk-anote">{br().note}</p>
                </Show>
              </div>
            )}
          </Show>
          <Show when={p().body === undefined && p().vary}>
            {(v) => (
              <div data-kit="pk-vary" data-part="runner.vary" role="group" aria-label={v().label}>
                <div data-kit="pk-head" aria-hidden="true">
                  {v().label}
                </div>
                <Index each={v().rows}>
                  {(r) => (
                    <div data-kit="pk-effort" role="radiogroup" aria-label={r().label} data-id={r().id}>
                      <span data-kit="pk-ehead">{r().label}</span>
                      <span data-kit="pk-seg">
                        <Index each={r().options}>
                          {(o) => (
                            <button type="button" role="radio" aria-checked={o().id === r().value ? 'true' : 'false'} title={o().title} onClick={() => r().onPick(o().id)}>
                              <span data-text="control">{o().label}</span>
                            </button>
                          )}
                        </Index>
                      </span>
                    </div>
                  )}
                </Index>
              </div>
            )}
          </Show>
          </Show>
        </div>
      </div>
  );
  return (
    // the phone apps: one bottom sheet that steps in (HarnessSheet, owner 2026-12-04: the harnesses as a list, each
    // choice a row that opens its page), not the two panes
    <Show
      when={look() === 'web'}
      fallback={
        <HarnessSheet {...props} close={close} />
      }
    >
      {/* inside the modal dialog it opens from, if any (its focus trap keeps the keys inside it), else on the page: a
          popover's card is moved with a transform, which `fixed` would follow (a goal judge's picker opened off screen) */}
      <Portal mount={props.anchor()?.closest('[role="dialog"][aria-modal="true"]') ?? document.body}>{card()}</Portal>
    </Show>
  );
}
