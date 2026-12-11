// The one project selector (owner, 2026-11-12; multi-pick 2026-11-13; everywhere a project is chosen, 2026-11-15): one
// control where a row of chips was. It reads like the chip that's on: the project's dot (several overlapping when
// several are picked), its name ("api + web"), how many need you, and a ▾ that says it opens a switcher. The sidebar's
// head, New task's place and the phone apps' Tasks bar all draw this one; what it opens (the ⌘P list) is the host's.
import { For, Show, type JSX } from 'solid-js';
import { flag, type PartName } from '../core/props.ts';
import { Icon } from '../content/Icon.tsx';
import { ProjectBadge } from '../shell-list/ProjectBadge.tsx';
import type { IconName } from '../content/icons.ts';
import { ContextMenu, type MenuEntry } from '../controls/Menu.tsx';

export interface ProjectSelectProps {
  /** one name, "api + web", "4 projects", All projects or No folder */
  readonly label: string;
  /** the picked projects' colours: one badge, overlapping badges for several, none for the icon */
  readonly colors: readonly string[];
  /** the picked projects' names, in the colours' order: each badge's two letters (owner 2026-12-11); unset, the
   *  label's (one project) */
  readonly names?: readonly string[] | undefined;
  /** with no colour: All projects' grid, No folder's page */
  readonly icon?: IconName;
  readonly need?: number | undefined;
  readonly needLabel?: string | undefined;
  readonly title?: string | undefined;
  readonly ariaLabel?: string | undefined;
  readonly part: PartName;
  /** where it sits: the sidebar's head, New task's place line, a phone app bar (the platform look) */
  readonly where?: 'head' | 'launcher' | 'bar';
  /** a bar too narrow for the name (a toolbar's icon form): the dot and the need count, the name in its label */
  readonly compact?: boolean | undefined;
  readonly onOpen: () => void;
  /** added 2026-12-03 (additive): a right-click on it (one project on): Edit project… and Remove project (v1 #663) */
  readonly menu?: { readonly items: readonly MenuEntry[]; readonly onSelect: (value: string) => void } | undefined;
}

export function ProjectSelect(props: ProjectSelectProps): JSX.Element {
  return (
    <Show when={props.menu} fallback={<SelectButton {...props} />}>
      {(m) => (
        <ContextMenu items={m().items} onSelect={(v) => m().onSelect(v)} part={`${props.part}.menu` as PartName}>
          <SelectButton {...props} />
        </ContextMenu>
      )}
    </Show>
  );
}

function SelectButton(props: ProjectSelectProps): JSX.Element {
  const several = (): boolean => props.colors.length > 1;
  return (
    <button
      type="button"
      data-kit="p-select"
      data-part={props.part}
      data-where={props.where}
      data-color={props.colors.length === 1 ? props.colors[0] : undefined}
      data-several={flag(several())}
      data-compact={flag(props.compact)}
      title={props.title ?? (props.compact ? props.label : undefined)}
      aria-label={props.ariaLabel ?? (props.compact ? props.label : undefined)}
      aria-haspopup="dialog"
      onClick={() => props.onOpen()}
    >
      <Show
        when={several()}
        fallback={
          <Show when={props.colors.length === 1} fallback={<Icon name={props.icon ?? 'feed'} />}>
            <ProjectBadge name={props.names?.[0] ?? props.label} size="sm" decorative />
          </Show>
        }
      >
        <span data-kit="p-dots" data-part="topbar.project-dots">
          <For each={props.colors.slice(0, 3)}>
            {(c, i) => (
              <span data-kit="p-dot-badge" data-color={c}>
                <ProjectBadge name={props.names?.[i()] ?? ''} size="xs" decorative />
              </span>
            )}
          </For>
        </span>
      </Show>
      <span data-kit="p-name" data-text="control">
        {props.label}
      </span>
      <Show when={(props.need ?? 0) > 0}>
        <span data-kit="p-need" title={props.needLabel}>
          {props.need}
        </span>
      </Show>
      <Icon name="chevron" />
    </button>
  );
}
