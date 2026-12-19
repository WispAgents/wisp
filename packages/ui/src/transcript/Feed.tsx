// ChatFeed: a turn's rows as the new chat feed draws them (ADR-0221 §3), on the Timeline's pieces so it looks as the
// transcript always did. Quiet is the chat timeline (no rail, no icons, groups as one line of counts); Detailed is the
// railed one with an icon per step. Entries are keyed: a row that keeps its key keeps its element, so a group that
// gains a call, a call that ends or a message that streams moves nothing around it.
import { Match, Switch, untrack, type JSX } from 'solid-js';
import type { IconName } from '../content/icons.ts';
import type { KitProps } from '../core/props.ts';
import { ForKeyed } from '../core/keyed.tsx';
import { Timeline, TimelineGroup, TimelineMessage, TimelineStep, type StepTone, type TimelineFileChip } from './Timeline.tsx';

/** The agent's words: prose, an answer, the text streaming now. */
export interface FeedMessageEntry {
  readonly kind: 'message';
  readonly key: string;
  readonly body: () => JSX.Element;
  readonly anchor?: string;
}

/** One line: a call, a thought, a notice, a refusal, a subagent; opening it shows `detail` (or its `children`). */
export interface FeedStepEntry {
  readonly kind: 'step';
  readonly key: string;
  readonly icon: IconName;
  readonly label: string;
  readonly command?: string;
  readonly nums?: { readonly add: number; readonly del: number };
  readonly time?: string;
  readonly timeTitle?: string;
  readonly tone?: StepTone;
  readonly running?: boolean;
  /** `data-kind`: what plugins restyle by */
  readonly stepKind?: string;
  readonly anchor?: string;
  readonly summary?: JSX.Element;
  readonly detail?: () => JSX.Element;
  /** drawn when opened, after `detail`: a subagent's own rows, one level deep */
  readonly children?: readonly FeedEntry[];
  readonly expanded?: boolean;
  readonly onToggle?: () => void;
  readonly copy?: () => string;
  readonly end?: JSX.Element;
}

/** Calls in a row, or a finished turn's folded work: one line that opens to its entries. */
export interface FeedGroupEntry {
  readonly kind: 'group';
  readonly key: string;
  readonly icon: IconName;
  readonly label: string;
  readonly count: number;
  readonly running?: boolean;
  readonly expanded: boolean;
  readonly onToggle: () => void;
  readonly files?: readonly TimelineFileChip[];
  readonly nums?: { readonly add: number; readonly del: number };
  readonly children: readonly FeedEntry[];
}

/** A row the caller draws itself (a `TimelineStep` of its own, with its Reveal and Show all): it must be one `<li>`. */
export interface FeedViewEntry {
  readonly kind: 'view';
  readonly key: string;
  readonly view: () => JSX.Element;
}

export type FeedEntry = FeedMessageEntry | FeedStepEntry | FeedGroupEntry | FeedViewEntry;

export interface ChatFeedProps extends KitProps {
  readonly entries: readonly FeedEntry[];
  /** Quiet (the chat timeline) or Detailed (the railed one) */
  readonly density: 'quiet' | 'detailed';
  /** the turn is still running: the rail runs on past the last row */
  readonly live?: boolean;
  readonly 'aria-label'?: string;
}

export function ChatFeed(props: ChatFeedProps): JSX.Element {
  return (
    <Timeline {...(props.id !== undefined && { id: props.id })} part={props.part ?? 'ui.feed'} chat={props.density === 'quiet'} live={props.live ?? false} aria-label={props['aria-label']}>
      <Entries entries={props.entries} />
    </Timeline>
  );
}

function Entries(props: { readonly entries: readonly FeedEntry[] }): JSX.Element {
  return <ForKeyed each={props.entries} by={(e) => e.key}>{(e) => <Entry e={e} />}</ForKeyed>;
}

/** One entry, read through `e` so a new object for the same key updates its element in place. */
function Entry(props: { readonly e: () => FeedEntry }): JSX.Element {
  const msg = (): FeedMessageEntry | undefined => (props.e().kind === 'message' ? (props.e() as FeedMessageEntry) : undefined);
  const step = (): FeedStepEntry | undefined => (props.e().kind === 'step' ? (props.e() as FeedStepEntry) : undefined);
  const group = (): FeedGroupEntry | undefined => (props.e().kind === 'group' ? (props.e() as FeedGroupEntry) : undefined);
  const view = (): FeedViewEntry | undefined => (props.e().kind === 'view' ? (props.e() as FeedViewEntry) : undefined);
  return (
    <Switch>
      {/* a view or a message body is drawn once per key: it reads what changes itself, so a new entry object for the
          same key (every batch makes them) never rebuilds its DOM (nothing jumps, ADR-0006) */}
      <Match when={view()}>{(v) => untrack(() => v().view())}</Match>
      <Match when={msg()}>{(m) => <TimelineMessage part="ui.feed.message" anchor={m().anchor}>{untrack(() => m().body())}</TimelineMessage>}</Match>
      <Match when={step()}>
        {(s) => {
          const kids = (): readonly FeedEntry[] => s().children ?? [];
          const detail = (): (() => JSX.Element) | undefined => {
            const d = s().detail;
            if (kids().length === 0) return d;
            return () => (
              <>
                {d?.()}
                <ol data-kit="timeline-sublist">
                  <Entries entries={kids()} />
                </ol>
              </>
            );
          };
          return (
            <TimelineStep
              part="ui.feed.step"
              icon={s().icon}
              label={s().label}
              command={s().command}
              nums={s().nums}
              time={s().time}
              timeTitle={s().timeTitle}
              tone={s().tone}
              running={s().running}
              kind={s().stepKind}
              anchor={s().anchor}
              summary={s().summary}
              detail={detail()}
              expanded={s().expanded}
              onToggle={s().onToggle}
              copy={s().copy}
              end={s().end}
            />
          );
        }}
      </Match>
      <Match when={group()}>
        {(g) => (
          <TimelineGroup part="ui.feed.group" icon={g().icon} label={g().label} count={g().count} running={g().running} expanded={g().expanded} onToggle={g().onToggle} files={g().files} nums={g().nums}>
            <Entries entries={g().children} />
          </TimelineGroup>
        )}
      </Match>
    </Switch>
  );
}
