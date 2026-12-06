// The phone apps' destinations (ADR-0065 step 8): the kit's NavigationBar (an M3 navigation bar or rail on Android,
// the tab bar on iOS) under the Stage. Selecting one navigates at once (navigate() never waits on data); the
// selected one follows from what's open (destinations.ts). Only the phone apps draw it (App passes it when
// `platform.phone`); the kit draws nothing for it in a browser either way.
import { createMemo, type JSX } from 'solid-js';
import { NavigationBar, useSignal, type IconName, type NavigationItem } from '@wisp/ui';
import { useShell } from '../context.tsx';
import { destinationOf, destinationsOf, intentOf, railNew, waitsFor } from './destinations.ts';

/** `onNew`: New task, the rail's FAB where the rail is the screen's chrome (a phone in landscape, design/mobile.md §A.3). */
export function PhoneNav(props: { readonly onNew?: () => void }): JSX.Element {
  const shell = useShell();
  const nav = useSignal(shell.nav);
  const offered = createMemo(() => destinationsOf((v) => shell.view(v) !== undefined));
  // Tasks, Crew and Stuff wait for a computer: the phone app says when one you opened has connected (shell.tasksReady). The
  // destination stays drawn like the others (an M3 destination is never greyed out: it read as broken, UI score rounds
  // 1 and 2); a tap before then says what to do instead of opening an empty list
  const ready = shell.tasksReady ? useSignal(shell.tasksReady) : () => true;
  const items = createMemo((): readonly NavigationItem[] =>
    offered().map((d) => ({
      id: d.id,
      label: shell.t(d.label),
      icon: d.icon as IconName,
      ...(d.iconSelected && { iconSelected: d.iconSelected as IconName }),
    })),
  );
  const select = (id: string): void => {
    const d = offered().find((x) => x.id === id);
    if (!d) return;
    const wait = waitsFor(d.id, ready());
    if (wait) {
      shell.platform.haptic('select');
      shell.toast.show(shell.t(wait));
      return;
    }
    shell.platform.haptic('select');
    shell.navigate(intentOf(d));
  };
  const onNew = props.onNew;
  const fab = (): { label: string; icon: 'plus'; onClick: () => void; part: 'phone.rail.new' } | undefined =>
    onNew && railNew(destinationOf(nav().main)) ? { label: shell.t('shell.side.new'), icon: 'plus', onClick: onNew, part: 'phone.rail.new' } : undefined;
  return <NavigationBar aria-label={shell.t('shell.dest.label')} items={items()} selected={destinationOf(nav().main)} onSelect={select} fab={fab()} />;
}
export default PhoneNav;
