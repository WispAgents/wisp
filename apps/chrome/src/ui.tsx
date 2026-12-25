// The few controls wisp for Chrome is made of, drawn as the app draws them (ADR-0235): an icon, a button, a line in a list, and
// the list that opens over the page. Their look is look.ts's, by `data-ui`.

import { Show, createSignal, onCleanup, onMount, type JSX } from 'solid-js';
import { menuAt } from './geometry.ts';
import { icon, type IconName } from './icons.ts';

export const Icon = (props: { readonly name: IconName }): JSX.Element => <>{icon(props.name)}</>;

/** Each starts from the page's own beginning, so all of them turn together. */
const together = (e: AnimationEvent & { currentTarget: Element }): void => {
  for (const a of e.currentTarget.getAnimations()) a.startTime = 0;
};

/** At work: a circle half full that turns over every 2.4 s, as the app's own (ADR-0240). */
export const AtWork = (): JSX.Element => <span data-ui="at-work" aria-hidden="true" onAnimationStart={together} />;

export function Button(props: { readonly children: JSX.Element; readonly main?: boolean; readonly title?: string; readonly onPress: () => void }): JSX.Element {
  return (
    <button type="button" data-ui="btn" data-main={props.main ? '' : undefined} title={props.title} onClick={() => props.onPress()}>
      {props.children}
    </button>
  );
}

export function IconButton(props: { readonly name: IconName; readonly label: string; readonly small?: boolean; readonly onPress: () => void }): JSX.Element {
  return (
    <button type="button" data-ui="icon" data-small={props.small ? '' : undefined} aria-label={props.label} title={props.label} onClick={() => props.onPress()}>
      <Icon name={props.name} />
    </button>
  );
}

/** One choice of a list: its name, a line about it, and a check when it's the one. */
export function Option(props: { readonly name: string; readonly says?: string; readonly picked: boolean; readonly lead?: JSX.Element; readonly inline?: boolean; readonly onPress: () => void }): JSX.Element {
  return (
    <button type="button" role="menuitemradio" aria-checked={props.picked} data-ui="row" data-two={props.says && !props.inline ? '' : undefined} data-inline={props.inline ? '' : undefined} onClick={() => props.onPress()}>
      {props.lead}
      <span data-ui="cut">
        {props.name}
        <Show when={props.says && !props.inline}>
          <small>{props.says}</small>
        </Show>
      </span>
      <Show when={props.inline && props.says}>
        <span data-ui="cut" data-says="">
          <span data-ui="small">{props.says}</span>
        </span>
      </Show>
      <span data-ui="grow" />
      <Show when={props.picked}>
        <span data-tone="fin">
          <Icon name="check" />
        </span>
      </Show>
    </button>
  );
}

const PRESSABLE = 'button:not(:disabled)';

/** A list over the page, beside the box that opened it and never over its words while there's room. Escape and a press
 *  elsewhere close it; the arrows go through what's in it. */
export function Menu(props: { readonly label: string; readonly width: number; readonly by: () => HTMLElement | undefined; readonly box: () => HTMLElement | undefined; readonly onClose: () => void; readonly children: JSX.Element }): JSX.Element {
  let me!: HTMLDivElement;
  const [at, setAt] = createSignal<{ x: number; y: number; w: number; h?: number }>({ x: 0, y: 0, w: Math.min(props.width, innerWidth - 24) });
  // measured once, as it opens: a list that grew or shrank as you type would move under the pointer
  let tall = 0;
  const put = (): void => {
    tall ||= me.scrollHeight + 2;
    const by = props.by()?.getBoundingClientRect();
    const box = props.box()?.getBoundingClientRect();
    if (by && box) setAt(menuAt(by.left, box.top, box.bottom, props.width, tall, innerWidth, innerHeight));
  };
  onMount(() => {
    put();
    (me.querySelector<HTMLElement>('input') ?? me.querySelector<HTMLElement>('[aria-checked="true"]') ?? me.querySelector<HTMLElement>(PRESSABLE))?.focus();
    const away = (e: PointerEvent): void => {
      const to = e.target as Node;
      if (!me.contains(to) && !props.by()?.contains(to)) props.onClose();
    };
    window.addEventListener('pointerdown', away, true);
    window.addEventListener('resize', put);
    onCleanup(() => {
      window.removeEventListener('pointerdown', away, true);
      window.removeEventListener('resize', put);
    });
  });
  const onKey = (e: KeyboardEvent): void => {
    if (e.key === 'Escape') {
      e.preventDefault();
      e.stopPropagation();
      return props.onClose();
    }
    const down = e.key === 'ArrowDown';
    if (down || e.key === 'ArrowUp') {
      e.preventDefault();
      const on = document.activeElement;
      // the arrows stay in the column they're in; from the search they go to the first one under it
      const list = on?.closest('[data-ui="list"]') ?? me;
      const all = [...list.querySelectorAll<HTMLElement>(PRESSABLE)];
      const i = all.indexOf(on as HTMLElement);
      const to = i < 0 ? (down ? all[0] : all[all.length - 1]) : all[i + (down ? 1 : -1)];
      (to ?? (down ? undefined : me.querySelector<HTMLElement>('input')))?.focus();
      return;
    }
    // side by side: agents on the left, models on the right
    if ((e.key === 'ArrowRight' || e.key === 'ArrowLeft') && !(e.target instanceof HTMLInputElement)) {
      const both = me.querySelectorAll('[data-ui="both"] > [data-ui="list"]');
      const to = both[e.key === 'ArrowRight' ? 1 : 0];
      (to?.querySelector<HTMLElement>('[data-on], [aria-checked="true"]') ?? to?.querySelector<HTMLElement>(PRESSABLE))?.focus();
    }
  };
  return (
    <div
      ref={me}
      data-ui="menu"
      role="menu"
      aria-label={props.label}
      style={{ '--x': `${at().x}px`, '--y': `${at().y}px`, '--w': `${at().w}px`, '--h': at().h === undefined ? 'auto' : `${at().h}px` }}
      onKeyDown={onKey}
      onFocusOut={(e) => e.relatedTarget instanceof Node && !me.contains(e.relatedTarget) && props.onClose()}
    >
      {props.children}
    </div>
  );
}

/** What you type to find something in a list. Enter takes the first thing it found. */
export function Find(props: { readonly hint: string; readonly value: string; readonly onInput: (v: string) => void; readonly onEnter: () => void }): JSX.Element {
  return (
    <>
      <label data-ui="find">
        <Icon name="search" />
        <input
          data-ui="input"
          type="text"
          aria-label={props.hint}
          placeholder={props.hint}
          value={props.value}
          autocomplete="off"
          spellcheck={false}
          onInput={(e) => props.onInput(e.currentTarget.value)}
          onKeyDown={(e) => {
            if (e.key === 'Enter' && !e.isComposing) {
              e.preventDefault();
              props.onEnter();
            }
          }}
        />
      </label>
      <div data-ui="rule" />
    </>
  );
}
