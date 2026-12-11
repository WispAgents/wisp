// AvatarStack: small square avatars overlapping on one line, then "+n". Its CSS loads with it (only the screens that
// draw one pay for it: a hand-off's step in the feed).
import { For, Show, type JSX } from 'solid-js';
import type { KitProps } from '../core/props.ts';
import { Avatar } from './Avatar.tsx';
import '../css/avatar-stack.css';

export interface AvatarStackProps extends KitProps {
  /** who, in order: each one's name and picture */
  readonly items: readonly { readonly name: string; readonly src?: string | undefined }[];
  /** how many show before a "+n" (default 4) */
  readonly max?: number;
}

/** Small square avatars overlapping on one line (a hand-off's subagents by harness): the first `max`, then "+n". */
export function AvatarStack(props: AvatarStackProps): JSX.Element {
  const max = (): number => Math.max(1, props.max ?? 4);
  const shown = (): AvatarStackProps['items'] => props.items.slice(0, max());
  const more = (): number => props.items.length - shown().length;
  return (
    <span data-kit="avatar-stack" data-part={props.part ?? 'ui.avatarStack'}>
      <For each={shown()}>{(it) => <Avatar name={it.name} {...(it.src && { src: it.src })} size="sm" shape="square" />}</For>
      <Show when={more() > 0}>
        <span data-kit="avatar-stack-more" data-text="control">{`+${more()}`}</span>
      </Show>
    </span>
  );
}
