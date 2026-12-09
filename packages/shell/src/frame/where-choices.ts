// The places inside a plugin's place in New task's Run on (`LaunchTargetDef.choices`: wisp.sandbox's destinations,
// ADR-0192), listed under their own heading in the menu and in Go to. Loaded once the first screen is up (HomeView's
// choicesPart): a plugin's choices only come once its own lazy code has answered, so nothing is missing before.
import type { MenuEntry } from '@wisp/ui';
import type { PluginClient } from '@wisp/client';
import type { LaunchTargetDef, PaletteItem } from '../contract.ts';
import { targetValue } from './where.ts';

/** Each place's choices, under its heading ("Run the sandbox on"). */
export function choiceSets(targets: readonly LaunchTargetDef[], client: PluginClient) {
  return targets.map((d) => ({ id: d.id, title: d.choicesTitle?.() ?? d.label(), choices: d.choices?.(client) ?? [] }));
}
type Sets = ReturnType<typeof choiceSets>;

/** The choices as Run on's menu shows them: one group each, the one a launch goes to checked while its place is picked.
 *  A choice's value is `launch:<target>#<choice>`: picking it picks the place before the `#` ({@link pickWhere}). */
export function choiceGroups(groups: Sets, picked: string): MenuEntry[] {
  return groups
    .filter((g) => g.choices.length > 0)
    .map((g): MenuEntry => ({
      kind: 'group',
      id: `choices:${g.id}`,
      label: g.title,
      items: g.choices.map((c) => ({
        value: `${targetValue(g.id)}#${c.id}`,
        label: c.label,
        icon: c.icon,
        ...(c.hint !== undefined && { hint: c.hint }),
        ...(c.disabled === true && { disabled: true }),
        checked: picked === targetValue(g.id) && c.on === true,
      })),
    }));
}

/** A pick in Run on: a choice (`<place>#<choice>`) tells its place, then the place is the one picked. */
export function pickWhere(targets: readonly LaunchTargetDef[], v: string, setRunOn: (v: string) => void): void {
  const [place = v, choice] = v.split('#');
  if (choice !== undefined) targets.find((d) => targetValue(d.id) === place)?.choose?.(choice);
  setRunOn(place);
}

/** Go to's rows for them: one that can't take a launch now is listed with why, and picks nothing. */
export function choiceRows(sets: Sets, runOn: string, picked: string, pick: (v: string) => void): PaletteItem[] {
  return sets.flatMap((cs) =>
    cs.choices.map((ch, i): PaletteItem => ({
      id: `runon:${cs.id}#${ch.id}`,
      group: cs.title,
      label: ch.label,
      icon: ch.icon,
      rank: i,
      sub: runOn === targetValue(cs.id) && ch.on ? [picked, ch.hint].filter(Boolean).join(' · ') : (ch.hint ?? ''),
      ...(!ch.disabled && { run: () => pick(`${targetValue(cs.id)}#${ch.id}`) }),
    })),
  );
}
