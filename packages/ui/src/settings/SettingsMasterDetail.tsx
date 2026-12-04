// SettingsMasterDetail: a list on the left and the picked item's settings on the right, inside a settings pane
// (Settings → Agents: General, then one item per harness; harness audit r2). A search box above the list narrows it
// (the caller filters: by name and by the settings each item holds); ↑↓ on the list moves the pick, and the pick shows
// at once. Under 720px the list sits over the detail as one row of chips, or, with `stack` (Machines), the list alone
// until a pick, then the detail alone with Back; in the phone apps, `phone`: the list and its foot, each item a page.
import { createSignal, For, Show, type JSX } from 'solid-js';
import { flag, sub, type KitProps, type PartName } from '../core/props.ts';
import { Icon } from '../content/Icon.tsx';
import type { IconName } from '../content/icons.ts';
import { usePlatform } from '../platform/PlatformLook.tsx';
import '../css/settings-master.css';
import '../css/platform/android-settings.css';
import '../css/platform/ios-settings.css';

export interface SettingsMasterItem {
  readonly id: string;
  readonly label: string;
  readonly logo?: string | undefined;
  readonly icon?: IconName | undefined;
  /** a quiet second line (its state in words) */
  readonly sub?: string | undefined;
  /** the state dot: ready, needs you, can't run, nothing to say */
  readonly dot?: 'good' | 'warn' | 'bad' | 'muted' | undefined;
  /** a heading over the first item of a run with the same group (Machines: This computer, then Machines) */
  readonly group?: string | undefined;
}

export interface SettingsMasterDetailProps extends KitProps {
  /** the list's name, for a screen reader */
  readonly label: string;
  readonly items: readonly SettingsMasterItem[];
  readonly selected: string;
  readonly onSelect: (id: string) => void;
  /** none: a short list with nothing to narrow (Machines) */
  readonly search?: { readonly placeholder: string; readonly value: string; readonly onInput: (v: string) => void } | undefined;
  /** the list when the search leaves nothing */
  readonly empty: string;
  /** under 720px, the list alone, then the picked item alone with this Back label (a phone's push), not a row of chips */
  readonly stack?: { readonly back: string } | undefined;
  /** the phone apps only (the browser ignores it; owner 2026-12-04, docs/ux/2026-12-04-phone-agents.md S1): the list,
   *  then the item's page, opening one being the caller's navigation (`onOpen`; `opened` says the page shows) so the
   *  screen's own Back goes up to the list; `foot` under the list with its heading (Settings → Agents: Every agent),
   *  the items in `hide` left out of it (what the foot holds). Additive. */
  readonly phone?:
    | {
        readonly opened: boolean;
        readonly onOpen: (id: string) => void;
        /** drawn under the list (a function: made in the list's own scope, never where a tap reads `phone`) */
        readonly foot?: () => JSX.Element;
        readonly footLabel?: string | undefined;
        readonly hide?: readonly string[] | undefined;
      }
    | undefined;
  /** the picked item's settings */
  readonly children: JSX.Element;
}

export function SettingsMasterDetail(props: SettingsMasterDetailProps): JSX.Element {
  const part = (): PartName => props.part ?? 'settings.master';
  const look = usePlatform();
  const ph = (): SettingsMasterDetailProps['phone'] => (look() === 'web' ? undefined : props.phone);
  // stack: whether the detail is pushed over the list (narrow only; the CSS ignores it when wide)
  const [own, setOpen] = createSignal(false);
  const open = (): boolean => ph()?.opened ?? own();
  const items = (): readonly SettingsMasterItem[] => ((hide) => (hide.length ? props.items.filter((i) => !hide.includes(i.id)) : props.items))(ph()?.hide ?? []);
  let root: HTMLDivElement | undefined;
  const pick = (id: string): void => {
    const p = ph();
    if (p) return void p.onOpen(id);
    setOpen(true);
    props.onSelect(id);
    // a push starts at the page's top, not where the list was scrolled to
    if (props.stack) queueMicrotask(() => root?.scrollIntoView?.({ block: 'start' }));
  };
  let list: HTMLDivElement | undefined;
  const keys = (e: KeyboardEvent): void => {
    if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp' && e.key !== 'Home' && e.key !== 'End') return;
    const ids = items().map((i) => i.id);
    if (ids.length === 0) return;
    e.preventDefault();
    const at = ids.indexOf(props.selected);
    const next =
      e.key === 'Home' ? 0 : e.key === 'End' ? ids.length - 1 : at < 0 ? 0 : (at + (e.key === 'ArrowDown' ? 1 : -1) + ids.length) % ids.length;
    const id = ids[next];
    if (id === undefined) return;
    props.onSelect(id);
    queueMicrotask(() => list?.querySelector<HTMLButtonElement>(`[data-id="${CSS.escape(id)}"]`)?.focus());
  };
  return (
    <div ref={(el) => (root = el)} id={props.id} data-kit="settings-master" data-part={part()} data-stack={flag(!!props.stack || !!ph())} data-open={flag(open())}>
      <div data-kit="settings-master-side">
        <Show when={props.search}>
          {(q) => (
        <label data-kit="settings-master-search" data-part={sub(part(), 'search')}>
          <Icon name="search" />
          <input
            type="search"
            spellcheck={false}
            autocomplete="off"
            placeholder={q().placeholder}
            aria-label={q().placeholder}
            value={q().value}
            onInput={(e) => q().onInput(e.currentTarget.value)}
            onKeyDown={(e) => {
              if (e.key === 'ArrowDown' && props.items.length > 0) {
                e.preventDefault();
                list?.querySelector<HTMLButtonElement>('[aria-selected="true"]')?.focus();
              }
            }}
          />
        </label>
          )}
        </Show>
        <div ref={(el) => (list = el)} data-kit="settings-master-list" role="listbox" aria-label={props.label} aria-orientation="vertical" onKeyDown={keys}>
          <For each={items()}>
            {(i, at) => (
              <>
              <Show when={i.group && i.group !== items()[at() - 1]?.group ? i.group : undefined}>
                {(g) => (
                  <p data-kit="settings-master-group" data-part={sub(part(), 'group')} role="presentation">
                    {g()}
                  </p>
                )}
              </Show>
              <button
                type="button"
                role="option"
                data-kit="settings-master-item"
                data-part={sub(part(), 'item')}
                data-id={i.id}
                aria-selected={i.id === props.selected ? 'true' : 'false'}
                data-on={flag(i.id === props.selected)}
                tabIndex={i.id === props.selected ? 0 : -1}
                onClick={() => pick(i.id)}
              >
                <span data-kit="settings-master-mark">
                  <Show when={i.logo} fallback={<Icon name={i.icon ?? 'agent'} />}>
                    {(src) => <img src={src()} alt="" />}
                  </Show>
                </span>
                <span data-kit="settings-master-text">
                  <b data-text="control">{i.label}</b>
                  <Show when={i.sub}>
                    <small>{i.sub}</small>
                  </Show>
                </span>
                <Show when={i.dot}>{(d) => <span data-kit="settings-master-dot" data-tone={d()} aria-hidden="true" />}</Show>
                {/* a phone's push: the row says it opens a page (the CSS draws it only there) */}
                <span data-kit="settings-master-chev" aria-hidden="true">
                  <Icon name="chevron" />
                </span>
              </button>
              </>
            )}
          </For>
          <Show when={items().length === 0}>
            <p data-kit="settings-master-empty" data-part={sub(part(), 'empty')}>
              {props.empty}
            </p>
          </Show>
        </div>
        <Show when={ph()?.foot}>
          {(foot) => (
            <div data-kit="settings-master-foot" data-part={sub(part(), 'foot')}>
              <Show when={ph()?.footLabel}>
                {(l) => (
                  <p data-kit="settings-master-group" role="presentation">
                    {l()}
                  </p>
                )}
              </Show>
              {foot()()}
            </div>
          )}
        </Show>
      </div>
      <div data-kit="settings-master-detail" data-part={sub(part(), 'detail')}>
        <Show when={!ph() && props.stack}>
          {(st) => (
            <button type="button" data-kit="settings-master-back" data-part={sub(part(), 'back')} onClick={() => setOpen(false)}>
              <Icon name="back" />
              <span data-text="control">{st().back}</span>
            </button>
          )}
        </Show>
        {props.children}
      </div>
    </div>
  );
}
