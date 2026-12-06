// The header of a message another task sent (ADR-0184, pick B): "Message from <task>", the task's name opening it. Its
// CSS (the card's accent edge too) loads with it, off the first screen.
import type { JSX } from 'solid-js';
import { Icon } from '../content/Icon.tsx';
import '../css/ask-from.css';

export interface AskFromProps {
  readonly label: string;
  readonly name: string;
  readonly title?: string;
  readonly onOpen?: () => void;
}

export function AskFrom(p: AskFromProps): JSX.Element {
  return (
    <div data-kit="ask-from" data-part="turn.from">
      <Icon name="discuss" />
      <span data-kit="ask-from-label">{p.label}</span>
      <button type="button" data-kit="ask-from-task" title={p.title ?? p.name} disabled={!p.onOpen} onClick={() => p.onOpen?.()}>
        {p.name}
      </button>
    </div>
  );
}
