// The side panel's Review page (ADR-0225): what stands between the task's work and its merge, then its files, one page
// that scrolls whole, over a foot that holds the one next step. The pieces only: the caller says what each line is.
import { Show, type JSX } from 'solid-js';
import { flag, type PartName } from '../core/props.ts';
import { Icon } from '../content/Icon.tsx';
import type { IconName } from '../content/icons.ts';
import '../css/review.css';

export function ReviewPage(props: { readonly children: JSX.Element; readonly foot?: JSX.Element; readonly scrollRef?: (el: HTMLElement) => void; readonly part?: PartName }): JSX.Element {
  return (
    <section data-kit="rv" data-part={props.part ?? 'side.review'}>
      <div data-kit="rv-scroll" ref={(el) => props.scrollRef?.(el)}>
        {props.children}
      </div>
      {props.foot}
    </section>
  );
}

/** What this is: a PR's title, or how much changed; under it, where it goes. */
export function ReviewHead(props: { readonly title: string; readonly children?: JSX.Element; readonly part?: PartName }): JSX.Element {
  return (
    <header data-kit="rv-head" data-part={props.part ?? 'side.review.head'}>
      <h3 data-kit="rv-title">{props.title}</h3>
      <Show when={props.children}>
        <div data-kit="rv-sub">{props.children}</div>
      </Show>
    </header>
  );
}

export type ReviewTone = 'bad' | 'warn' | 'wait' | 'good';
const GLYPH: Readonly<Record<ReviewTone, IconName>> = { bad: 'x', warn: 'warn', wait: 'clock', good: 'check' };

export interface ReviewLineProps {
  readonly tone: ReviewTone;
  readonly label: string;
  /** more about it, muted, cut short when the panel is narrow (whole in the tooltip) */
  readonly detail?: string | undefined;
  /** at its end: a button, a link, a short fact */
  readonly aside?: JSX.Element;
  /** it opens to more: `children` */
  readonly open?: boolean | undefined;
  readonly onToggle?: (() => void) | undefined;
  readonly children?: JSX.Element;
  readonly part?: PartName;
}

/** One thing about the work: failing, to look at, under way or fine. */
export function ReviewLine(props: ReviewLineProps): JSX.Element {
  const words = (): JSX.Element => (
    <span data-kit="rv-words" title={props.detail ? `${props.label} ${props.detail}` : props.label}>
      {props.label}
      <Show when={props.detail}>
        <span data-kit="rv-detail"> {props.detail}</span>
      </Show>
    </span>
  );
  return (
    <li data-kit="rv-line" data-tone={props.tone} data-part={props.part}>
      <div data-kit="rv-row">
        <Show
          when={props.onToggle}
          fallback={
            <span data-kit="rv-main">
              <Icon name={GLYPH[props.tone]} />
              {words()}
            </span>
          }
        >
          <button type="button" data-kit="rv-main" aria-expanded={props.open === true} onClick={() => props.onToggle?.()}>
            <Icon name={GLYPH[props.tone]} />
            {words()}
            <span data-kit="rv-chev" data-open={flag(props.open === true)}>
              <Icon name="chevron" size="sm" />
            </span>
          </button>
        </Show>
        {props.aside}
      </div>
      <Show when={props.open === true}>
        <div data-kit="rv-more">{props.children}</div>
      </Show>
    </li>
  );
}

export function ReviewLines(props: { readonly label: string; readonly children: JSX.Element }): JSX.Element {
  return (
    <ul data-kit="rv-lines" aria-label={props.label} data-part="side.review.lines">
      {props.children}
    </ul>
  );
}

/** What a reviewer said about a line, under that line in the diff. */
export function ReviewNote(props: { readonly text: string; readonly by: string; readonly children?: JSX.Element }): JSX.Element {
  return (
    <div data-kit="rv-note" data-part="side.review.note">
      <p>{props.text}</p>
      <div data-kit="rv-note-foot">
        <span>{props.by}</span>
        {props.children}
      </div>
    </div>
  );
}

/** The next step, always in sight: what's left on the left, the main button last. */
export function ReviewFoot(props: { readonly note: string; readonly children?: JSX.Element }): JSX.Element {
  return (
    <footer data-kit="rv-foot" data-part="side.review.foot">
      <span data-kit="rv-left" role="status" title={props.note}>
        {props.note}
      </span>
      {props.children}
    </footer>
  );
}
