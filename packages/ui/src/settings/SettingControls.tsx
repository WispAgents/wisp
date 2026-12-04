// Setting rows bound to a source: a switch, a select or a choice (a segmented control), each with
// its title as the control's name. A setting another plugin locked shows its value, can't be
// changed, and says who set it (the caller words that note: the kit has no copy of its own).
import { For, Show, createSignal, type JSX } from 'solid-js';
import { useSignal, type Readable } from '../core/signal.ts';
import type { KitProps } from '../core/props.ts';
import type { IconName } from '../content/icons.ts';
import { SettingsRow } from '../composites/Section.tsx';
import { Switch } from '../controls/Switch.tsx';
import { Select, type SelectOption } from '../controls/Select.tsx';
import { Tabs } from '../controls/Tabs.tsx';
import { Icon } from '../content/Icon.tsx';
import { Sheet } from '../controls/Dialog.tsx';
import { usePlatform } from '../platform/PlatformLook.tsx';
import '../css/settings.css';
import '../css/platform/android-settings.css';
import '../css/platform/ios-settings.css';

/** One setting as a row reads it: @wisp/client's TypedSettings `get(key)` / `lockedBy(key)` / `set`. */
export interface SettingSource<V> {
  readonly value: Readable<V>;
  /** The plugin that locked it, if one did. */
  readonly lockedBy?: Readable<string | undefined>;
  readonly set: (value: V) => unknown;
  /** the registry key it reads, when it has one: the row carries it, so Settings' search can find it. Additive. */
  readonly key?: string | undefined;
}

interface BoundRowProps<V> extends KitProps {
  readonly title: string;
  readonly description?: JSX.Element;
  readonly source: SettingSource<V>;
  /** The note under a locked setting: "Set by the plugin Focus · Plugins". */
  readonly locked?: (by: string) => JSX.Element;
  readonly disabled?: boolean;
  /** a mark before the title (a harness's logo: Usage's per-harness stop lines) */
  readonly logo?: string | undefined;
}

const none: Readable<undefined> = () => undefined;

function useLock<V>(p: BoundRowProps<V>): () => string | undefined {
  return useSignal(p.source.lockedBy ?? none);
}

function Description<V>(props: { readonly row: BoundRowProps<V>; readonly by: string | undefined }): JSX.Element {
  return (
    <>
      {props.row.description}
      <Show when={props.by}>
        {(by) => (
          <span data-kit="setting-locked" data-part="settings.locked">
            {props.row.locked?.(by())}
          </span>
        )}
      </Show>
    </>
  );
}

export function SwitchSetting(props: BoundRowProps<boolean>): JSX.Element {
  const value = useSignal(props.source.value);
  const by = useLock(props);
  return (
    <SettingsRow
      part={props.part ?? 'settings.row'}
      settingKey={props.source.key}
      title={props.title}
      description={<Description row={props} by={by()} />}
      control={<Switch checked={value() === true} onChange={(v) => props.source.set(v)} disabled={props.disabled === true || by() !== undefined} aria-label={props.title} />}
    />
  );
}

export interface SelectSettingProps extends BoundRowProps<string> {
  readonly items: readonly SelectOption[];
  readonly mono?: boolean;
}

/** The phone apps' choice (owner 2026-12-04, docs/ux/2026-12-04-phone-agents.md S3): the row says the value, and the
 *  whole row opens a sheet with what the setting does and its choices as a radio list; a pick sets it and closes. */
export function PickRow(props: {
  readonly title: string;
  readonly why?: JSX.Element;
  readonly items: readonly { readonly value: string; readonly label: string; readonly disabled?: boolean | undefined; readonly group?: string | undefined }[];
  readonly value: string;
  readonly onPick: (value: string) => void;
  readonly disabled?: boolean;
}): JSX.Element {
  const [open, setOpen] = createSignal(false);
  const label = (): string => props.items.find((i) => i.value === props.value)?.label ?? '';
  return (
    <>
      <button type="button" data-kit="pick-row" aria-haspopup="dialog" aria-expanded={open() ? 'true' : 'false'} aria-label={`${props.title}: ${label()}`} disabled={props.disabled === true} onClick={() => setOpen(true)}>
        <span data-kit="pick-value">{label()}</span>
        <Icon name="chevron" />
      </button>
      <Sheet title={props.title} open={open()} onOpenChange={setOpen} part="settings.pick">
        <Show when={props.why}>
          <p data-kit="pick-why">{props.why}</p>
        </Show>
        <div data-kit="pick-list" role="radiogroup" aria-label={props.title}>
          <For each={props.items}>
            {(o, at) => (
              <>
                <Show when={o.group && o.group !== props.items[at() - 1]?.group ? o.group : undefined}>{(g) => <p data-kit="pick-group">{g()}</p>}</Show>
                <button
                  type="button"
                  role="radio"
                  data-kit="pick-opt"
                  aria-checked={o.value === props.value ? 'true' : 'false'}
                  aria-disabled={o.disabled ? 'true' : undefined}
                  onClick={() => {
                    if (o.disabled) return;
                    if (o.value !== props.value) props.onPick(o.value);
                    setOpen(false);
                  }}
                >
                  <span data-text="control">{o.label}</span>
                  <span data-kit="pick-radio" aria-hidden="true" />
                </button>
              </>
            )}
          </For>
        </div>
      </Sheet>
    </>
  );
}

export function SelectSetting(props: SelectSettingProps): JSX.Element {
  const value = useSignal(props.source.value);
  const by = useLock(props);
  const look = usePlatform();
  return (
    <Show
      when={look() === 'web'}
      fallback={
        <SettingsRow
          part={props.part ?? 'settings.row'}
          settingKey={props.source.key}
          title={props.title}
          pick
          description={<Description row={props} by={by()} />}
          control={<PickRow title={props.title} why={props.description} items={props.items} value={value()} onPick={(v) => props.source.set(v)} disabled={props.disabled === true || by() !== undefined} />}
        />
      }
    >
    <SettingsRow
      part={props.part ?? 'settings.row'}
      settingKey={props.source.key}
      title={props.title}
      wideControl
      description={<Description row={props} by={by()} />}
      control={
        <Select
          aria-label={props.title}
          items={props.items}
          value={value()}
          onChange={(v) => props.source.set(v)}
          disabled={props.disabled === true || by() !== undefined}
          mono={props.mono === true}
        />
      }
    />
    </Show>
  );
}

export interface ChoiceOption {
  readonly value: string;
  readonly label: string;
  readonly icon?: IconName;
}

export interface ChoiceSettingProps extends BoundRowProps<string> {
  readonly items: readonly ChoiceOption[];
  /** v1 drew this strip as a `<fieldset>` (its 2px side margin): Theme, Automations stop at; see Tabs `fieldset` */
  readonly fieldset?: boolean;
}

/** A few choices side by side (v1 .pk-seg): Theme, Automations stop at, Scout first. */
export function ChoiceSetting(props: ChoiceSettingProps): JSX.Element {
  const value = useSignal(props.source.value);
  const by = useLock(props);
  const locked = (): boolean => props.disabled === true || by() !== undefined;
  const look = usePlatform();
  return (
    <Show
      when={look() === 'web'}
      fallback={
        <SettingsRow
          part={props.part ?? 'settings.row'}
          settingKey={props.source.key}
          title={props.title}
          {...(props.logo && { logo: props.logo })}
          pick
          description={<Description row={props} by={by()} />}
          control={<PickRow title={props.title} why={props.description} items={props.items} value={value()} onPick={(v) => props.source.set(v)} disabled={locked()} />}
        />
      }
    >
    <SettingsRow
      part={props.part ?? 'settings.row'}
      settingKey={props.source.key}
      title={props.title}
      {...(props.logo && { logo: props.logo })}
      wideControl
      description={<Description row={props} by={by()} />}
      control={
        <Tabs
          variant="seg"
          {...(props.fieldset && { fieldset: true })}
          aria-label={props.title}
          value={value()}
          onChange={(v) => {
            if (!locked() && v !== value()) props.source.set(v);
          }}
          items={props.items.map((o) => ({ value: o.value, label: o.label, ...(o.icon && { icon: o.icon }), disabled: locked() && o.value !== value() }))}
        />
      }
    />
    </Show>
  );
}
