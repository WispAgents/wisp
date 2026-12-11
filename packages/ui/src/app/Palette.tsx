// v1 web/js/palette.js (⌘K): one sheet, the input along its top (a search glyph, 16px text), the grouped list
// under it (a faint group line, then 38px rows: the lead, a project's dot or an icon, the label with what the query
// found marked, a faint second part on the same line, the shortcut at the end), and the keys along the bottom.
// The caller owns the query, the ranking and the selection; this draws them.
// The phone apps (design/mobile.md §A.2 Search): the same sheet full screen as the platform's search: Android's M3
// search view (Back at the field's start, the results under it), iOS's search field with Cancel at its end; no
// keyboard hints. `close` names those controls; the browser draws neither.
import { createMemo, For, Show, type JSX } from 'solid-js';
import type { ProjectColor } from '@wisp/tokens';
import { flag, type PartName } from '../core/props.ts';
import { Icon } from '../content/Icon.tsx';
import type { IconName } from '../content/icons.ts';
import { Dot } from '../shell-list/Dot.tsx';
import { ProjectBadge } from '../shell-list/ProjectBadge.tsx';
import { Skeleton } from '../content/Skeleton.tsx';
import { Button, IconButton } from '../controls/Button.tsx';
import { usePlatform } from '../platform/PlatformLook.tsx';
import '../css/palette.css';
// the phone looks' search page (css/platform/<look>-palette.css): with the palette, not on the phone's first screen
import '../css/platform/android-palette.css';
import '../css/platform/ios-palette.css';

export interface PaletteRow {
  readonly id: string;
  /** the group line over this row (only on a group's first row) */
  readonly head?: string;
  /** the label in runs, the found ones marked */
  readonly label: readonly (readonly [string, boolean])[];
  readonly sub?: string;
  readonly dot?: ProjectColor;
  /** the dot's project: its two letters in the dot's colour instead (owner 2026-12-11) */
  readonly dotName?: string;
  readonly icon?: IconName;
  readonly kbd?: readonly string[];
  readonly tip?: string;
  /** added 2026-11-14: a + at the row's end (hover and the keyboard's row; always on touch) that adds it without
   *  closing; `on` shows a check and turns the + into − (a project in the pick) */
  readonly toggle?: { readonly on: boolean; readonly label: string };
  /** added 2026-12-03: the row has a right-click menu (a project's Edit project… and Remove project, v1 #663); the
   *  caller's ContextMenu around the sheet opens it, `onMenu` saying which row */
  readonly menu?: boolean;
}

export interface PaletteSheetProps {
  readonly value: string;
  readonly placeholder: string;
  /** the listbox's name (Command palette) */
  readonly label: string;
  readonly rows: readonly PaletteRow[];
  readonly selected: number;
  /** shown when there are no rows (No results for “…”) */
  readonly empty: string;
  readonly foot: { readonly navigate: string; readonly open: string; readonly close: string };
  readonly onInput: (value: string) => void;
  readonly onKeyDown: (e: KeyboardEvent) => void;
  readonly onPick: (i: number) => void;
  /** a row's + / − (added 2026-11-14) */
  readonly onToggle?: (i: number) => void;
  /** a right-click on a row with a `menu` (added 2026-12-03): the caller's ContextMenu opens at the pointer */
  readonly onMenu?: (i: number) => void;
  /** the pointer moved over a row (mousemove, not enter: rows sliding under a still pointer don't take it) */
  readonly onHover: (i: number) => void;
  readonly inputRef?: (el: HTMLInputElement) => void;
  readonly part?: PartName;
  /** added 2026-11-12: v1's issue picker (.palette.issues): two lines a row, the list one height whatever it holds */
  readonly variant?: 'issues';
  /** added 2026-11-12: a line over the rows (v1 .pal-note): why there's nothing, with what to do about it */
  readonly note?: { readonly text: string; readonly tone?: 'info' | 'warn'; readonly action?: { readonly label: string; readonly onClick: () => void } } | undefined;
  /** added 2026-11-12: still asking: a group line and rows of placeholders in the rows' shape (v1 .pal-sk) */
  readonly loading?: boolean;
  /** added 2026-11-17: how many placeholder rows `loading` shows (default 4, under a group line); one row alone for a
   *  list whose length isn't known yet (the issue picker) */
  readonly skeletonRows?: number;
  /** The phone apps' way out of the search (Android's Back, iOS's Cancel). The browser closes with Esc and outside. */
  readonly close?: { readonly back: string; readonly cancel: string; readonly onClose: () => void };
}

/** what a row reads in the beat between its id leaving and its node going */
const GONE: PaletteRow = { id: '', label: [] };

export const paletteRowId = (i: number): string => `palette-row-${i}`;

export function PaletteSheet(props: PaletteSheetProps): JSX.Element {
  const look = usePlatform();
  // keyed by id, not by the row object: a list redrawn (typing, a task that lands, is renamed or leaves) moves the rows
  // it kept and repaints what changed in them, never remaking their nodes (no entry animation replays, nothing jumps)
  // (a second row with the same id gets its own key, so each draws its own row)
  const keyed = createMemo(() => {
    const seen = new Map<string, number>();
    return props.rows.map((r): [string, PaletteRow] => {
      const n = seen.get(r.id) ?? 0;
      seen.set(r.id, n + 1);
      return [n === 0 ? r.id : `${r.id}\u0000${n}`, r];
    });
  });
  const ids = createMemo(() => keyed().map(([k]) => k));
  const byId = createMemo(() => new Map(keyed()));
  const close = (): PaletteSheetProps['close'] => (look() === 'web' ? undefined : props.close);
  return (
    <div data-kit="pal" data-part={props.part ?? 'shell.palette'} data-variant={props.variant}>
      <div data-kit="pal-input" data-part="shell.palette.input">
        <Show when={look() === 'android' ? close() : undefined} fallback={<Icon name="search" size="md" />}>
          {(c) => <IconButton icon="back" label={c().back} onClick={() => c().onClose()} part="shell.palette.back" />}
        </Show>
        <input
          ref={(el) => props.inputRef?.(el)}
          type="text"
          value={props.value}
          placeholder={props.placeholder}
          spellcheck={false}
          autocomplete="off"
          role="combobox"
          aria-expanded="true"
          aria-controls="palList"
          aria-label={props.label}
          aria-activedescendant={props.rows.length > 0 ? paletteRowId(props.selected) : undefined}
          onInput={(e) => props.onInput(e.currentTarget.value)}
          onKeyDown={(e) => props.onKeyDown(e)}
        />
        <Show when={look() === 'ios' ? close() : undefined}>
          {(c) => (
            <Button variant="ghost" onClick={() => c().onClose()} part="shell.palette.cancel">
              {c().cancel}
            </Button>
          )}
        </Show>
      </div>
      <Show when={props.note}>
        {(n) => (
          <div data-kit="pal-note" role="status" data-part="shell.palette.note">
            <Icon name={n().tone === 'warn' ? 'warn' : 'info'} />
            <p>{n().text}</p>
            <Show when={n().action}>
              {(a) => (
                <Button variant="ghost" size="sm" onClick={() => a().onClick()}>
                  {a().label}
                </Button>
              )}
            </Show>
          </div>
        )}
      </Show>
      <div data-kit="pal-list" id="palList" role={props.rows.length > 0 ? 'listbox' : 'presentation'} aria-label={props.label} data-part="shell.palette.list">
        <Show when={props.loading}>
          <div data-kit="pal-sk-wrap" aria-hidden="true">
            <Show when={(props.skeletonRows ?? 4) > 1}>
              <span data-kit="pal-sk-group">
                <Skeleton shape="pill" width="full" />
              </span>
            </Show>
            <For each={Array.from({ length: Math.max(1, props.skeletonRows ?? 4) })}>
              {() => (
                <div data-kit="pal-sk">
                  <Skeleton shape="circle" />
                  <span data-kit="pal-sk-lines">
                    <Skeleton shape="pill" width="2/3" />
                    <span data-kit="pal-sk-sub">
                      <Skeleton shape="pill" width="full" />
                    </span>
                  </span>
                </div>
              )}
            </For>
          </div>
        </Show>
        <Show when={props.rows.length > 0 || props.loading || props.note} fallback={<div data-kit="pal-empty">{props.empty}</div>}>
          <For each={ids()}>
            {(id, i) => {
              // the row as it is now: its words, marks and group line follow it while its node stays
              const r = (): PaletteRow => byId().get(id) ?? GONE;
              return (
                <>
                  <Show when={r().head}>
                    <div data-kit="pal-group" data-part="shell.palette.group">
                      {r().head}
                    </div>
                  </Show>
                  <div
                    id={paletteRowId(i())}
                    data-kit="pal-row"
                    data-part="shell.palette.row"
                    data-on={flag(i() === props.selected)}
                    role="option"
                    aria-selected={i() === props.selected}
                    title={r().tip}
                    onMouseMove={() => i() !== props.selected && props.onHover(i())}
                    onClick={() => props.onPick(i())}
                    // a row with a menu tells the caller which row it is and lets the right-click reach its ContextMenu;
                    // any other row keeps the browser's own menu
                    onContextMenu={(e) => (r().menu && props.onMenu ? props.onMenu(i()) : e.stopPropagation())}
                  >
                    <span data-kit="pal-lead">
                      <Show when={r().dot} fallback={<Icon name={r().icon ?? 'arrow'} size="sm" />}>
                        {(c) => (r().dotName ? <ProjectBadge name={r().dotName as string} color={c()} size="sm" /> : <Dot size="project" color={c()} />)}
                      </Show>
                    </span>
                    <span data-kit="pal-label">
                      <For each={r().label}>{([text, hit]) => (hit ? <mark>{text}</mark> : text)}</For>
                    </span>
                    <Show when={r().sub}>
                      <span data-kit="pal-sub">{r().sub}</span>
                    </Show>
                    <Show when={r().toggle?.on}>
                      <span data-kit="pal-check" data-part="shell.palette.check">
                        <Icon name="check" size="sm" />
                      </span>
                    </Show>
                    <Show when={r().kbd}>
                      {(k) => (
                        <span data-kit="pal-kbd">
                          <For each={k()}>{(key) => <kbd data-kit="kbd">{key}</kbd>}</For>
                        </span>
                      )}
                    </Show>
                    <Show when={r().toggle}>
                      {(tg) => (
                        <button
                          type="button"
                          tabIndex={-1}
                          data-kit="pal-add"
                          data-part="shell.palette.add"
                          data-on={flag(tg().on)}
                          title={tg().label}
                          aria-label={tg().label}
                          // the row's own click means "only this one": the + is a second act that leaves it open, the
                          // caret kept in the input
                          onMouseDown={(e) => e.preventDefault()}
                          onClick={(e) => (e.stopPropagation(), props.onToggle?.(i()))}
                        >
                          <Icon name={tg().on ? 'minus' : 'plus'} size="sm" />
                        </button>
                      )}
                    </Show>
                  </div>
                </>
              );
            }}
          </For>
        </Show>
      </div>
      <footer data-kit="pal-foot" data-part="shell.palette.foot">
        <span>
          <kbd data-kit="kbd">↑</kbd>
          <kbd data-kit="kbd">↓</kbd> {props.foot.navigate}
        </span>
        <span>
          <kbd data-kit="kbd">↵</kbd> {props.foot.open}
        </span>
        <span>
          <kbd data-kit="kbd">esc</kbd> {props.foot.close}
        </span>
      </footer>
    </div>
  );
}
