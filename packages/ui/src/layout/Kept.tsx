// Kept: content made the first time it's shown and kept after, hidden while something else shows in its place. Tabs over panes that are costly to make again (a diff of hundreds of files, a terminal that reconnects and
// replays its screen, a page in a frame that reloads) switch back in a frame instead of rebuilding: the side panel's
// Changes took 65–150 ms to come back in WebKit, its Shell a reconnect and a replay. The box is a growing column in its
// parent's; hidden, it lies over the parent (a positioned box) with `content-visibility: hidden`, which keeps its style
// and layout, so showing it again is ~10 ms on 5.8k nodes where `display: none` was ~50 (and `inert` another 35 each
// way: hidden content is out of the keys' and a reader's reach already). Content asks `useShown()` to pause what nobody
// sees. Not the `hidden` attribute: the reset's `[hidden] { display: none !important }` would throw that away.
import { Show, createContext, createSignal, createEffect, useContext, type Accessor, type JSX } from 'solid-js';
import type { KitProps, WithChildren } from '../core/props.ts';

export interface KeptProps extends KitProps, WithChildren {
  /** shown now; the content is made the first time this is true and kept from then on */
  readonly shown: boolean;
}

const Shown = createContext<Accessor<boolean>>(() => true);

/** Whether the Kept around this content shows it now (true outside any Kept). */
export const useShown = (): Accessor<boolean> => useContext(Shown);

export function Kept(props: KeptProps): JSX.Element {
  const [made, setMade] = createSignal(false);
  createEffect(() => props.shown && setMade(true));
  const shown = (): boolean => props.shown;
  return (
    <Show when={made() || props.shown}>
      <div data-kit="kept" data-part={props.part ?? 'ui.kept'} data-off={props.shown ? undefined : ''} aria-hidden={props.shown ? undefined : 'true'}>
        <Shown.Provider value={shown}>{props.children}</Shown.Provider>
      </div>
    </Show>
  );
}
