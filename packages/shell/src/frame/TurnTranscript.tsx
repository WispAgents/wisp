// A finished turn's full transcript (v1 features/transcript.js renderTranscript), drawn with the kit's Timeline:
// the head ("Transcript · 1 message · 4 steps"), each step on the rail (an edit with its +/−, a command that isn't
// already its label, what it printed or the error in full behind a chevron), the agent's messages as prose, and
// where the turn ended. The answer follows it (TaskView). What a step printed of a .env file (`cat .env`) reads
// KEY=•••• under v1's Reveal line (env-reveal.ts keeps what's shown, per task).
import { Index, Show, createEffect, createMemo, createSignal, type JSX } from 'solid-js';
import { Answer, Button, EnvMask, Icon, Markdown, Text, Timeline, TimelineEnd, TimelineGroup, TimelineMessage, TimelineReply, TimelineStep, TimelineOutput, DOTS, envFileNamed, envName, maskText, readsEnvFile, type BlockContext, type EnvReveal, type IconName } from '@wisp/ui';
import type { ShellContext, TurnStepRef } from '../contract.ts';
import { parseInlineChatBlocks } from './chat-blocks.ts';
import { changeFigures } from './rows-view.ts';
import { stepIdOf, stepOpen, type StepOpen } from './step-open.ts';
import { groupFinishedSteps, groupLine, shownSteps, type ClusterCounts, type TranscriptEntry } from './transcript-group.ts';
import '../i18n/lazy.ts';

const ICON: Readonly<Record<string, IconName>> = { read: 'read', edit: 'pen', run: 'terminal', error: 'warn', text: 'text', thinking: 'spark', tool: 'tool', search: 'search', agent: 'agent', ask: 'ask' };

function groupIcon(c: ClusterCounts): IconName {
  if ((c.edits ?? 0) > 0) return 'pen';
  if (c.reads > 0) return 'read';
  if (c.searches > 0) return 'search';
  if (c.commands > 0) return 'terminal';
  if (c.thoughts > 0) return 'spark';
  return 'tool';
}

/** An `answer` step's words in its bubble: what you typed or picked, without runtime's "You answered: " (ask.rs);
 *  an approval's ("You allowed: …", "You denied: …") reads whole, as it says which way you went. */
export function replyText(label: string): string {
  // an answer to the agent's question, or a follow-up that joined the running turn (ADR-0217)
  for (const said of ['You answered: ', 'You added: ']) if (label.startsWith(said)) return label.slice(said.length);
  return label;
}

export interface TranscriptStepRow {
  readonly kind: string;
  readonly label?: string;
  /** the whole title when the label was cut (v1 #780): what the opened step shows */
  readonly title?: string;
  readonly detail?: string;
  readonly out?: string;
  readonly bad?: boolean;
  readonly file?: string;
  /** the event (its per-session seq) that carried `out`: what Reveal asks the server for */
  readonly seq?: number;
  /** a tool's own event, when `seq` is its separate output's or it has none: what Find's server hit may name */
  readonly at?: number;
  /** `out` is the start and end of a longer output the server keeps whole: Show all asks for it (`runtime.fullOutput`) */
  readonly full?: { readonly lines: number };
  /** a hand-off wisp wrote ("Delegated to …"): when (ms), which a plugin drawing it reads to find its subagents */
  readonly t?: number;
}

/** Draws a step in a plugin's place (`shell.turn:step`), or `fallback` when none takes it. */
export type StepView = (step: () => TurnStepRef, fallback: () => JSX.Element) => JSX.Element;

type Change = Parameters<typeof changeFigures>[0][number];

/** What a step's opened detail shows of its output: masked when it read a .env file and isn't revealed. The server
 *  sends it masked already (ADR-0050): shown, it is what Reveal brought back (`raw`), the masked text until then;
 *  masking here again is the second layer for an older server's step. */
export function stepOutput(a: TranscriptStepRow, maskOn: boolean, shown: boolean, raw?: string): { readonly text: string; readonly env: boolean } | undefined {
  if (a.out === undefined) return undefined;
  const masked = maskText(a.out);
  const env = maskOn && readsEnvFile(a) && (masked !== a.out || a.out.includes(DOTS));
  if (!env) return { text: a.out, env };
  // shown: the server's copy; until it comes, the masked text (an older server's step is its own copy already)
  return { text: shown ? (raw ?? (a.out.includes(DOTS) ? masked : a.out)) : masked, env };
}

/** Asks the server for a step's whole output by the event that carried it (`runtime.fullOutput`); rejects with nothing
 *  more to show (the caller says why). */
export type WholeOutput = (seq: number) => Promise<string>;

type FileFigures = ReadonlyMap<string, { readonly plus: number; readonly minus: number }>;

/** An agent's message mid-turn: Markdown, or (chat mode) an Answer once it holds a ```wisp fence. The Answer draws
 *  its entries by index, so the prose before a fence keeps its DOM node while the block streams in and lands. */
export function MessageBody(props: { readonly text: string; readonly here: (s: string) => string; readonly chat: boolean; readonly answerCtx?: BlockContext | undefined }): JSX.Element {
  const raw = createMemo(() => props.here(props.text));
  const inline = createMemo(() => (props.chat && props.answerCtx ? parseInlineChatBlocks(raw()) : undefined));
  return (
    <Show when={inline() && props.answerCtx} fallback={<Markdown source={raw()} />}>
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

function sameStep(a: TranscriptStepRow, b: TranscriptStepRow): boolean {
  return (
    a === b ||
    (a.kind === b.kind &&
      a.label === b.label &&
      a.title === b.title &&
      a.detail === b.detail &&
      a.out === b.out &&
      a.bad === b.bad &&
      a.file === b.file &&
      a.seq === b.seq &&
      a.at === b.at &&
      a.t === b.t &&
      a.full?.lines === b.full?.lines)
  );
}

/** Keep prior entry object references for unchanged indices so <Index> only updates newly appended/changed steps. */
function reuseEntries(prev: readonly TranscriptEntry[] | undefined, next: TranscriptEntry[]): TranscriptEntry[] {
  if (!prev || prev.length === 0) return next;
  for (let i = 0; i < next.length && i < prev.length; i++) {
    const a = prev[i]!;
    const b = next[i]!;
    if (a.kind !== b.kind) continue;
    if (a.kind === 'step' && b.kind === 'step') {
      if (a.index === b.index && sameStep(a.step, b.step)) next[i] = a;
    } else if (a.kind === 'group' && b.kind === 'group') {
      if (a.key === b.key && a.items.length === b.items.length && a.rest.length === b.rest.length && a.files.length === b.files.length && a.items.every((x, k) => sameStep(x.step, b.items[k]!.step))) {
        next[i] = a;
      }
    }
  }
  return next;
}

function Step(props: {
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
    const n = props.a.kind === 'edit' && props.a.file ? props.figures.get(props.a.file) : undefined;
    return n ? { add: n.plus, del: n.minus } : undefined;
  };
  const command = (): string | undefined =>
    props.a.kind === 'run' && props.a.detail && !(props.a.label ?? '').includes(props.a.detail.slice(0, 24)) ? props.here(props.a.detail) : undefined;
  // an opened run step's box starts with the whole command, even when the label already quotes it (v1 .tx-cmdline)
  const cmdline = (): string | undefined => (props.a.kind === 'run' && props.a.detail ? props.here(props.a.detail) : undefined);
  const more = (): string | undefined => props.a.out ?? (props.a.kind === 'error' ? props.a.label : undefined);
  // a step whose label was cut opens to its whole title (v1 #779/#780), with its output when it has one
  const opens = (): boolean => more() !== undefined || props.a.title !== undefined;
  const detailView = (): JSX.Element => {
    const m = more();
    return m === undefined ? null : (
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
        <TimelineOutput part="turn.transcript.out" command={cmdline()} text={props.here(wholeText() ?? out()?.text ?? m)} />
        <Show when={props.a.seq !== undefined && props.whole && !out()?.env && wholeText() === undefined ? props.a.full : undefined}>
          {(full) => <ShowAll lines={full().lines} seq={props.a.seq ?? 0} whole={props.whole!} got={(seq, text) => props.open.setWhole(seq, text)} t={t} />}
        </Show>
      </>
    );
  };
  const copyText = (): string => {
    const cur = out() ?? stepOutput(props.a, props.env?.on() ?? true, shown(), rawOut());
    const whole = props.a.seq !== undefined && !cur?.env ? props.open.whole(props.a.seq) : undefined;
    return props.here(whole ?? cur?.text ?? more() ?? '');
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
    />
  );
}

export function TurnTranscript(props: {
  readonly steps: readonly TranscriptStepRow[];
  /** masked .env output shown (Reveal), per task; without it the output stays masked */
  readonly env?: EnvReveal;
  /** a clipped step's whole output, on Show all; without it the step shows what it kept */
  readonly whole?: WholeOutput;
  readonly changes: readonly Change[];
  readonly here: (s: string) => string;
  readonly status: string;
  /** Chat mode: inline stream without the Transcript head or Finished footer. */
  readonly chat?: boolean;
  /** Chat mode with Transcript off: fold every run of actions between messages into a compact expandable pill. */
  readonly quiet?: boolean;
  /** Block host context so mid-chat messages containing ```wisp fences render rich blocks inline. */
  readonly answerCtx?: BlockContext;
  /** what of this turn is open (step-open.ts): the turn's own, shared by its live and finished transcripts */
  readonly open?: StepOpen;
  /** a step a plugin draws in its place (`shell.turn:step`: a hand-off with its subagents); without it, the shell's */
  readonly stepView?: StepView;
  readonly t: ShellContext['t'];
}): JSX.Element {
  const t = props.t;
  const open = props.open ?? stepOpen();
  const step = (a: () => TranscriptStepRow, index: () => number): JSX.Element => {
    const own = (): JSX.Element => <Step a={a()} index={index()} figures={figuresByFile()} here={props.here} env={props.env} open={open} whole={props.whole} t={t} />;
    return props.stepView ? props.stepView(() => ({ ...a(), anchor: stepIdOf(a(), index()) }), own) : own();
  };
  const live = (): boolean => props.status === 'running' || props.status === 'starting';
  // a stopped turn's trailing wait lines are gone (R5-03, shownSteps)
  const shown = createMemo(() => shownSteps(props.steps, props.status));
  const msgs = (): number => shown().filter((a) => a.kind === 'text').length;
  const steps = (): number => shown().length - msgs();
  const entries = createMemo<TranscriptEntry[]>((prev) => reuseEntries(prev, groupFinishedSteps(shown(), live(), props.here, props.quiet === true)));
  // pre-index per-file +/− counts once per turn change update instead of scanning & splitting inside every edit Step
  const figuresByFile = createMemo((): FileFigures => {
    const out = new Map<string, { readonly plus: number; readonly minus: number }>();
    for (const c of props.changes) {
      const f = (c as { file?: string }).file;
      if (f && !out.has(f)) {
        const fig = changeFigures([c]);
        out.set(f, { plus: fig.plus, minus: fig.minus });
      }
    }
    return out;
  });
  // a step asked into sight (Find's hit) inside a folded cluster: the cluster opens with it
  createEffect(() => {
    const want = open.wanted();
    if (want === undefined) return;
    for (const e of entries()) {
      if (e.kind !== 'group' || !e.items.some((it) => stepIdOf(it.step, it.index) === want)) continue;
      open.openAll([e.key]);
      open.took(want);
      return;
    }
    if (entries().some((e) => e.kind === 'step' && stepIdOf(e.step, e.index) === want)) open.took(want);
  });
  const count = (): string =>
    [
      msgs() ? t(msgs() === 1 ? 'shell.task.messages.one' : 'shell.task.messages.other', { n: msgs() }) : '',
      steps() ? t(steps() === 1 ? 'shell.task.steps.one' : 'shell.task.steps.other', { n: steps() }) : '',
    ]
      .filter(Boolean)
      .join(' · ');
  return (
    <Timeline
      part="turn.transcript"
      live={live()}
      {...(props.chat !== undefined && { chat: props.chat })}
      {...(!props.chat && {
        head: (
          <>
            <Icon name="transcript" size="sm" />
            <Text size="sm" weight="medium" tone="muted">
              {t('shell.task.transcript')}
            </Text>
            <Show when={count()}>
              <Text size="sm" tone="faint" truncate>{`· ${count()}`}</Text>
            </Show>
          </>
        ),
      })}
    >
      {/* by place, updated in place: the steps are made again as new objects whenever the turn's row changes (a 👍),
          and a list keyed by object made every step again */}
      <Index each={entries()}>
        {(entry) => (
          <Show
            when={entry().kind === 'group'}
            fallback={(() => {
              const s = (): TranscriptStepRow => (entry() as { kind: 'step'; step: TranscriptStepRow; index: number }).step;
              const idx = (): number => (entry() as { kind: 'step'; step: TranscriptStepRow; index: number }).index;
              return (
                <Show
                  when={s().kind === 'text' || s().kind === 'thinking'}
                  fallback={
                    <Show when={s().kind === 'answer'} fallback={step(s, idx)}>
                      <TimelineReply part="turn.transcript.reply" anchor={stepIdOf(s(), idx())} label={s().label ?? ''}>
                        {replyText(s().label ?? '')}
                      </TimelineReply>
                    </Show>
                  }
                >
                  <TimelineMessage anchor={stepIdOf(s(), idx())}>
                    <MessageBody text={(s().kind === 'thinking' ? s().out : undefined) ?? s().label ?? ''} here={props.here} chat={props.chat === true} answerCtx={props.answerCtx} />
                  </TimelineMessage>
                </Show>
              );
            })()}
          >
            {(() => {
              const g = () => entry() as Extract<ReturnType<typeof entries>[number], { kind: 'group' }>;
              return (
                <TimelineGroup
                  part="turn.transcript.group"
                  icon={groupIcon(g().counts)}
                  label={groupLine(g(), props.chat === true, t)}
                  count={g().items.length}
                  files={g().files}
                  expanded={open.isOpen(g().key)}
                  onToggle={() => open.toggle(g().key)}
                >
                  {g().rest.length > 0 ? (
                    <Index each={g().rest}>
                      {(it) => step(() => it().step, () => it().index)}
                    </Index>
                  ) : undefined}
                </TimelineGroup>
              );
            })()}
          </Show>
        )}
      </Index>
      {/* a running turn's timeline so far (v1 renderLiveTranscript) has no end yet; Chat mode omits Finished */}
      <Show when={!props.chat && !live()}>
        <TimelineEnd
          icon={props.status === 'error' ? 'warn' : 'done'}
          label={t(props.status === 'error' ? 'shell.task.endedError' : 'shell.task.finished')}
          tone={props.status === 'error' ? 'bad' : 'good'}
        />
      </Show>
    </Timeline>
  );
}
