// A turn's step and message as the chat feed draws them (FeedView.tsx, ADR-0221): a step on the rail (an edit with
// its +/−, a command that isn't already its label, what it printed or the error in full behind a chevron) and the
// agent's messages as prose. What a step printed of a .env file (`cat .env`) reads KEY=•••• under v1's Reveal line
// (env-reveal.ts keeps what's shown, per task).
import { Show, createMemo, createSignal, type JSX } from 'solid-js';
import { Answer, Button, EnvMask, Markdown, TimelineStep, TimelineOutput, TimelineMore, DOTS, combinedCommand, envFileNamed, envName, isEnvFile, maskEnvLines, maskText, readsEnvFile, type BlockContext, type EnvReveal, type IconName } from '@wisp/ui';
import type { ShellContext, TurnStepRef } from '../contract.ts';
import { parseInlineChatBlocks } from './chat-blocks.ts';
import { stepIdOf, type StepOpen } from './step-open.ts';
import '../i18n/lazy.ts';

const ICON: Readonly<Record<string, IconName>> = { read: 'read', edit: 'pen', run: 'terminal', error: 'warn', text: 'text', thinking: 'spark', tool: 'tool', search: 'search', agent: 'agent', ask: 'ask' };

export interface TranscriptStepRow {
  readonly kind: string;
  readonly label?: string;
  /** the whole title when the label was cut (v1 #780): what the opened step shows */
  readonly title?: string;
  readonly detail?: string;
  readonly out?: string;
  readonly bad?: boolean;
  readonly file?: string;
  /** an edit: the how-manyth edit to its file that worked in the turn, so its row says that edit's own lines */
  readonly nth?: number;
  /** the event (its per-session seq) that carried `out`: what Reveal asks the server for */
  readonly seq?: number;
  /** a tool's own event, when `seq` is its separate output's or it has none: what Find's server hit may name */
  readonly at?: number;
  /** `out` is the start and end of a longer output the server keeps whole: Show all asks for it (`runtime.fullOutput`) */
  readonly full?: { readonly lines: number };
  /** the turn's answer, drawn under the feed rather than as a step (Find's hit there: chat-steps keepFinal) */
  readonly answer?: boolean;
  /** a hand-off wisp wrote ("Delegated to …"): when (ms), which a plugin drawing it reads to find its subagents */
  readonly t?: number;
}

/** Draws a step in a plugin's place (`shell.turn:step`), or `fallback` when none takes it. */
export type StepView = (step: () => TurnStepRef, fallback: () => JSX.Element) => JSX.Element;


/** What a step's opened detail shows of its output: masked when it read a .env file and isn't revealed. The server
 *  sends it masked already (ADR-0050): shown, it is what Reveal brought back (`raw`), the masked text until then;
 *  masking here again is the second layer for an older server's step. */
export function stepOutput(a: TranscriptStepRow, maskOn: boolean, shown: boolean, raw?: string): { readonly text: string; readonly env: boolean } | undefined {
  if (a.out === undefined) return undefined;
  // a command that did more than print a .env file: only its .env lines are hidden (QA C), a Read of one whole
  const part = !isEnvFile(a.file) && (combinedCommand(a.detail) || combinedCommand(a.label));
  const masked = part ? maskEnvLines(a.out) : maskText(a.out);
  const env = maskOn && readsEnvFile(a) && (masked !== a.out || a.out.includes(DOTS));
  if (!env) return { text: a.out, env };
  // shown: the server's copy; until it comes, the masked text (an older server's step is its own copy already)
  return { text: shown ? (raw ?? (a.out.includes(DOTS) ? masked : a.out)) : masked, env };
}

/** Asks the server for a step's whole output by the event that carried it (`runtime.fullOutput`); rejects with nothing
 *  more to show (the caller says why). */
export type WholeOutput = (seq: number) => Promise<string>;

export type FileFigures = ReadonlyMap<string, { readonly plus: number; readonly minus: number }>;

/** An agent's message mid-turn: Markdown, or (chat mode) an Answer once it holds a ```wisp fence. The Answer draws
 *  its entries by index, so the prose before a fence keeps its DOM node while the block streams in and lands. */
export function MessageBody(props: { readonly text: string; readonly here: (s: string) => string; readonly chat: boolean; readonly answerCtx?: BlockContext | undefined }): JSX.Element {
  const raw = createMemo(() => props.here(props.text));
  const inline = createMemo(() => (props.chat ? parseInlineChatBlocks(raw()) : undefined));
  // no block context to draw them in (a delegate's feed inside its lead's): its words, never a ```wisp fence as code
  const words = (): string => {
    const b = inline();
    if (!b) return raw();
    return b
      .filter((x) => x['type'] === 'markdown' && typeof x['text'] === 'string')
      .map((x) => x['text'] as string)
      .join('\n\n');
  };
  return (
    <Show when={inline() && props.answerCtx} fallback={<Markdown source={words()} />}>
      <Answer blocks={inline() ?? []} ctx={props.answerCtx!} />
    </Show>
  );
}

/** An opened step's "Show all N lines": asks for the whole output only when pressed, busy until it comes. */
function ShowAll(props: { readonly lines: number; readonly seq: number; readonly whole: WholeOutput; readonly got: (seq: number, text: string) => void; readonly t: ShellContext['t'] }): JSX.Element {
  const [fetching, setFetching] = createSignal(false);
  const ask = (): void => {
    const seq = props.seq;
    setFetching(true);
    props.whole(seq).then(
      (text) => {
        setFetching(false);
        props.got(seq, text);
      },
      () => setFetching(false),
    );
  };
  return (
    <Button part="turn.transcript.showAll" variant="link" size="xs" loading={fetching()} onClick={ask}>
      {props.t('shell.task.showAllLines', { n: props.lines })}
    </Button>
  );
}

/** One step of a turn as the transcript draws it: its output behind a chevron, .env Reveal, Show all, Copy. The new
 *  feed (FeedView.tsx) draws its calls with it too. */
export function Step(props: {
  /** still under way: a spinner for its icon (the new feed) */
  readonly running?: boolean | undefined;
  readonly a: TranscriptStepRow;
  readonly index: number;
  readonly figures: FileFigures;
  readonly here: (s: string) => string;
  readonly env: EnvReveal | undefined;
  readonly open: StepOpen;
  readonly whole: WholeOutput | undefined;
  readonly t: ShellContext['t'];
}): JSX.Element {
  // Read props.a and props.figures reactively: <Index> keeps this Step mounted while live tool_output/changes arrive.
  // Open is the turn's (step-open.ts), by this id: a Step under <Index> is a place, and the step in it can change.
  const id = (): string => stepIdOf(props.a, props.index);
  const open = (): boolean => props.open.isOpen(id());
  const shown = (): boolean => props.env?.shown(id()) ?? false;
  const rawOut = (): string | undefined => {
    const r = props.env?.raw?.(id());
    const v = r?.['output'] ?? r?.['text'];
    return typeof v === 'string' ? v : undefined;
  };
  // compute secret-masked output lazily only while the step is expanded (skips maskText regexes on every closed step)
  const out = createMemo(() => (open() ? stepOutput(props.a, props.env?.on() ?? true, shown(), rawOut()) : undefined));
  // a clipped output's whole text, fetched only when Show all is pressed (audit F8), kept by the turn for the step it
  // was asked of (step-open.ts): the finished transcript keeps what the live one fetched, Find and Copy read it
  const wholeText = (): string | undefined => (props.a.seq !== undefined && !out()?.env ? props.open.whole(props.a.seq) : undefined);
  const t = props.t;
  const nums = () => {
    // an edit row says its own lines (`nth`: the nth edit to the file that worked); one that failed changed nothing
    const n = props.a.kind === 'edit' && props.a.file && !props.a.bad ? props.figures.get(props.a.nth === undefined ? props.a.file : `${props.a.file}#${props.a.nth}`) : undefined;
    return n ? { add: n.plus, del: n.minus } : undefined;
  };
  const command = (): string | undefined =>
    props.a.kind === 'run' && props.a.detail && !(props.a.label ?? '').includes(props.a.detail.slice(0, 24)) ? props.here(props.a.detail) : undefined;
  // an opened run step's box starts with the whole command, even when the label already quotes it (v1 .tx-cmdline)
  const cmdline = (): string | undefined => (props.a.kind === 'run' && props.a.detail ? props.here(props.a.detail) : undefined);
  const more = (): string | undefined => props.a.out ?? (props.a.kind === 'error' ? props.a.label : undefined);
  // a step whose label was cut opens to its whole title (v1 #779/#780), with its output when it has one
  const opens = (): boolean => more() !== undefined || props.a.title !== undefined;
  // reads nothing at its top: the kit calls it inside an effect, so a tracked read here rebuilt the opened box (and
  // lost its scroll) when the live call became the stored one at the turn's end (QA r2 perf 1)
  const detailView = (): JSX.Element => (
    <Show when={more() !== undefined}>
      <>
        <Show when={out()?.env}>
          <EnvMask
            part="turn.transcript.envMask"
            shown={shown()}
            what={t(shown() ? 'shell.env.shown' : 'shell.env.hidden', { name: envName(props.a.file || envFileNamed(props.a.detail) || envFileNamed(props.a.label)) })}
            action={t(shown() ? 'shell.env.hide' : 'shell.env.reveal')}
            onToggle={(on) => props.env?.set(id(), on)}
          />
        </Show>
        <TimelineOutput part="turn.transcript.out" command={cmdline()} text={props.here(wholeText() ?? out()?.text ?? more() ?? '')} whole={wholeText() !== undefined} />
        <Show when={props.a.seq !== undefined && props.whole && !out()?.env && wholeText() === undefined ? props.a.full : undefined}>
          {(full) => (
            <TimelineMore part="turn.transcript.more">
              <ShowAll lines={full().lines} seq={props.a.seq ?? 0} whole={props.whole!} got={(seq, text) => props.open.setWhole(seq, text)} t={t} />
            </TimelineMore>
          )}
        </Show>
      </>
    </Show>
  );
  const copyText = (): string => {
    const cur = out() ?? stepOutput(props.a, props.env?.on() ?? true, shown(), rawOut());
    const whole = props.a.seq !== undefined && !cur?.env ? props.open.whole(props.a.seq) : undefined;
    const text = props.here(whole ?? cur?.text ?? more() ?? '');
    // the command line shown above its output is copied with it (QA #13)
    const cmd = cmdline();
    return cmd ? `$ ${cmd}\n${text}` : text;
  };
  return (
    <TimelineStep
      icon={ICON[props.a.kind] ?? 'tool'}
      label={props.here(open() && props.a.title ? props.a.title : (props.a.label ?? props.a.kind))}
      kind={props.a.kind}
      anchor={id()}
      command={command()}
      nums={nums()}
      tone={props.a.bad || props.a.kind === 'error' ? 'bad' : props.a.kind === 'thinking' ? 'quiet' : undefined}
      expanded={opens() ? open() : undefined}
      onToggle={opens() ? () => props.open.toggle(id()) : undefined}
      copy={opens() && more() !== undefined ? copyText : undefined}
      detail={opens() ? detailView : undefined}
      running={props.running}
    />
  );
}
