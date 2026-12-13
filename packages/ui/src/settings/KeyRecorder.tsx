// KeyRecorder: one shortcut's keys as a button (Settings → Keyboard shortcuts, ADR-0217). Pressed, it listens: the
// modifiers held show as they're pressed, the first other key is handed to `onKey` (the caller turns it into a combo
// and checks it), and Esc or leaving the button gives up. While it listens no key reaches the page's own shortcuts,
// or ⌘K would open search instead of being recorded.
import { For, Show, createSignal, type JSX } from 'solid-js';
import { flag, type KitProps } from '../core/props.ts';
import '../css/settings.css';

export interface KeyRecorderProps extends KitProps {
  /** the keys as they read on this computer (['⌘', 'K']); none: `empty` shows instead */
  readonly keys: readonly string[] | undefined;
  readonly recording: boolean;
  /** what it sets, for a screen reader: "Search and commands" */
  readonly label: string;
  /** with no keys ("Not set") */
  readonly empty: string;
  /** while it listens ("Press keys…") */
  readonly prompt: string;
  /** the person changed it from its default: marked */
  readonly changed?: boolean;
  /** a clash on it, waiting for Override or Discard: marked */
  readonly clash?: boolean;
  onStart(): void;
  /** a key that isn't a modifier alone, while recording (Esc alone cancels instead) */
  onKey(e: KeyboardEvent): void;
  onCancel(): void;
}

const MODS: readonly (readonly [keyof Pick<KeyboardEvent, 'ctrlKey' | 'altKey' | 'shiftKey' | 'metaKey'>, string])[] = [
  ['ctrlKey', '⌃'],
  ['altKey', '⌥'],
  ['shiftKey', '⇧'],
  ['metaKey', '⌘'],
];
const MODIFIER = new Set(['Shift', 'Control', 'Alt', 'Meta', 'OS', 'CapsLock', 'Fn', 'AltGraph']);

export function KeyRecorder(props: KeyRecorderProps): JSX.Element {
  const [held, setHeld] = createSignal<readonly string[]>([]);
  const onKeyDown = (e: KeyboardEvent): void => {
    if (!props.recording) return;
    // every key is the recorder's while it listens: no shortcut, no browser default it can stop
    e.preventDefault();
    e.stopPropagation();
    if (e.key === 'Escape' && !e.metaKey && !e.ctrlKey && !e.altKey && !e.shiftKey) {
      setHeld([]);
      props.onCancel();
      return;
    }
    if (MODIFIER.has(e.key)) {
      setHeld(MODS.filter(([k]) => e[k]).map(([, s]) => s));
      return;
    }
    setHeld([]);
    props.onKey(e);
  };
  const onKeyUp = (e: KeyboardEvent): void => {
    if (props.recording) setHeld(MODS.filter(([k]) => e[k]).map(([, s]) => s));
  };
  const shown = (): readonly string[] | undefined => (props.recording ? undefined : props.keys);
  return (
    <button
      type="button"
      id={props.id}
      data-kit="key-recorder"
      data-part={props.part ?? 'ui.key-recorder'}
      data-recording={flag(props.recording)}
      data-changed={flag(props.changed)}
      data-clash={flag(props.clash)}
      aria-label={props.label}
      aria-pressed={props.recording}
      onClick={(e) => {
        // Safari doesn't focus a clicked button: the keys would go to the page's shortcuts instead
        e.currentTarget.focus();
        if (!props.recording) props.onStart();
      }}
      onKeyDown={onKeyDown}
      onKeyUp={onKeyUp}
      onBlur={() => {
        if (props.recording) {
          setHeld([]);
          props.onCancel();
        }
      }}
    >
      <Show
        when={shown()}
        fallback={
          <Show when={props.recording} fallback={<span data-kit="key-recorder-empty">{props.empty}</span>}>
            <span data-kit="key-recorder-prompt">
              <For each={held()}>{(k) => <kbd data-kit="kbd">{k}</kbd>}</For>
              <Show when={held().length === 0}>{props.prompt}</Show>
            </span>
          </Show>
        }
      >
        {(keys) => <For each={keys()}>{(k) => <kbd data-kit="kbd">{k}</kbd>}</For>}
      </Show>
    </button>
  );
}

/** a row's recorders on one line, wrapping as a set of choices does (⌘1…⌘9) */
export function KeyRecorders(props: KitProps & { readonly children: JSX.Element }): JSX.Element {
  return (
    <div data-kit="key-recorders" data-layout="wrap" data-part={props.part ?? 'ui.key-recorders'} id={props.id}>
      {props.children}
    </div>
  );
}

export interface KeyClashProps extends KitProps {
  /** what already has the key: "⇧D is already used by Design mode." */
  readonly text: JSX.Element;
  /** Override and Discard */
  readonly actions: JSX.Element;
}

/** A clash under its row (a SettingsRow's `below`): what has the key, then the choice. Announced as it appears. */
export function KeyClash(props: KeyClashProps): JSX.Element {
  return (
    <div data-kit="key-clash" data-layout="wrap" data-part={props.part ?? 'ui.key-clash'} id={props.id} role="alert">
      <span data-kit="key-clash-text">{props.text}</span>
      <span data-kit="key-clash-actions">{props.actions}</span>
    </div>
  );
}
