// One turn of the open task as the page draws it (TaskView.tsx): its prompt card, its working panel while it runs, its
// transcript and answer, its trail and tools. Made once per turn id (B35): `turn` and `b` read the latest row, and
// what's derived from them is a function, read where it's shown.
import '../i18n/lazy.ts';
import { Show, createMemo, getOwner, on, runWithOwner, untrack, type JSX, type Accessor } from 'solid-js';
import { entityKey, type EntityKey, type PeerId } from '@wisp/client';
import { Answer, Button, RateButtons, TurnView, WhyForm, WorkingPanel, useSignal, type EnvReveal } from '@wisp/ui';
import { Dynamic, Portal } from 'solid-js/web';
import { Slot } from '../slot.tsx';
import { useStepView } from '../step-view.tsx';
import { changeFigures, duration, editFigures, ticking, trailActs } from './rows-view.ts';
import { readComments } from './comment-text.ts';
import { turnLongTime } from './turn-clock.ts';
import { turnSteps } from './chat-steps.ts';
import { noOutputLine } from './no-output.ts';
import { ratingOf, fullOutput } from './commands.ts';
import { answerContext } from './answer-ctx.ts';
import { answerComments } from './answer-comments.ts';
import { blockedOf } from './answer-of.ts';
import type { FileFigures, TranscriptStepRow } from './TurnTranscript.tsx';
import { FeedView } from './FeedView.tsx';
import { useTurnFeed, type TurnFeedView } from './turn-feed.ts';
import { isStub, type turnOpener } from './turn-window.ts';
import { envReveal } from './env-reveal.ts';
import { promptHarness } from './prompt-harness.ts';
import type { useShell } from '../context.tsx';
import type { useChatSettings } from './chat-settings.ts';
import type { Runner } from './runner.ts';
import type { StepOpen } from './step-open.ts';
import { SESSION, type SessionRow } from '../rows.ts';
import { senderName, taskSender } from './task-message.ts';
import { ACT_ICON, shownAnswers, through, type EventRow, type TurnBody, type TurnRow } from './task-rows.ts';
import { chipOf, contextOf } from './context-chip.ts';
import { nextCheckIn, runView, withoutNote, type RunPlace } from './check-ins.ts';
import { checkInStrip } from './check-in-strip.ts';

type Shell = ReturnType<typeof useShell>;

/** What a turn reads of its page: the task, its settings, and the page's handlers (TaskView.tsx). */
export interface TurnCtx {
  readonly shell: Shell;
  readonly t: Shell['t'];
  readonly key: EntityKey;
  readonly peer: PeerId;
  /** the task's row, as the page's <Show> gives it */
  readonly s: () => SessionRow;
  readonly row: () => SessionRow | undefined;
  readonly turns: () => readonly TurnRow[];
  readonly stepsOf: (turnId: string) => readonly EventRow[];
  readonly chatStepsOf: (turn: TurnRow, b: TurnBody, events: readonly EventRow[]) => TranscriptStepRow[];
  readonly findEnvs: Map<string, EnvReveal>;
  readonly openOf: (turnId: string) => StepOpen;
  readonly opener: ReturnType<typeof turnOpener>;
  readonly chat: ReturnType<typeof useChatSettings>;
  readonly clients: { client(plugin: string): ReturnType<Shell['client']['plugin']> };
  readonly clock: (at: number) => string;
  readonly now: Accessor<number>;
  readonly tick: Accessor<number>;
  readonly showStream: () => boolean;
  readonly stepsShown: () => boolean;
  readonly toggleTranscript: () => void;
  readonly delegating: () => boolean;
  /** the task's last Send hasn't reached its computer (task-page.ts) */
  readonly unsent: () => boolean;
  readonly harnessName: () => string;
  readonly harnessView: (id: string) => { name: string; logo?: string };
  readonly replyRun: () => Runner | undefined;
  readonly attachmentUrl: (id: string) => string | undefined;
  readonly rates: () => boolean;
  readonly rate: (turnId: string, rating: 'up' | 'down' | null, text?: string) => void;
  readonly whyFor: () => string | undefined;
  readonly setWhyFor: (turnId: string | undefined) => void;
  readonly notesOpen: () => boolean;
  readonly setNotesOpen: (open: boolean) => void;
  readonly restoring: () => boolean;
  readonly setRestoreAsk: (turnId: string) => void;
  readonly stopping: () => boolean;
  readonly askStop: () => void;
  readonly openFork: (turn?: string) => void;
  /** Edit from here (ADR-0256), and whether this task offers it */
  readonly openRewind: (turn: string) => void;
  readonly canRewind: () => boolean;
  readonly copyTurn: (turn: TurnRow, b: TurnBody, prompt: string, steps: readonly TranscriptStepRow[], env: EnvReveal, here: (s: string) => string) => void;
  readonly side: (kind: 'changes' | 'shell') => void;
  /** an answer's chip, reply or option: sent as a follow-up */
  readonly reply: (v: string) => void | Promise<boolean | void>;
  /** an answer's chip without ⌘: into the reply box, to read first */
  readonly draft: (v: string) => void;
  /** the agent's own check-ins: a turn's place in its run, and which earlier ones show their answer (task-page.ts) */
  readonly checkIns: {
    runOf(id: string): RunPlace | undefined;
    open(id: string): boolean;
    toggle(id: string): void;
    /** an open row's place inside the strip, once drawn */
    slotOf(id: string): HTMLElement | undefined;
    slot(id: string, el: HTMLElement | undefined): void;
  };
}

/** One turn, made once for its id (B35). */
export function renderTaskTurn(c: TurnCtx, tr: () => TurnRow): JSX.Element {
  const { shell, t, key, peer, s, row, turns, stepsOf, chatStepsOf, findEnvs, openOf, opener, chat, clients, clock, now, tick } = c;
  const { unsent, showStream, stepsShown, toggleTranscript, delegating, harnessName, harnessView, replyRun, attachmentUrl, rates, rate, whyFor, setWhyFor } = c;
  const { notesOpen, setNotesOpen, restoring, setRestoreAsk, stopping, askStop, openFork, openRewind, canRewind, copyTurn, side, reply, draft, checkIns } = c;
  const turn = through(tr);
  const b = through(() => tr().body);
  // the harness this turn ran on, not the reply box's pick (audit B #6)
  const turnHarness = (): { name: string; logo?: string } => harnessView(promptHarness(b as { agent?: unknown }, replyRun()?.agent, row()?.agent ?? ''));
  const hero = (): { title?: string; summary?: string } | undefined => b.presentation?.blocks?.find((x) => x.type === 'hero');
  // the steps come as the turn's events (the task's topic); a turn row that carries its own still reads
  // the turn's events, once per change of them: its steps, the working panel's count, ticker and quiet note all read
  // these (the note read them again, filtered and sorted from every event, on each streamed token: perf r1 #15)
  const turnEvents = createMemo(() => stepsOf(turn.id));
  // its tool calls, each failed one carrying its error (audit F3)
  const steps = createMemo(() => turnSteps(turnEvents(), b.activity ?? []));
  const cwd = String((s() as { body?: { cwd?: string } }).body?.cwd ?? s().summary['cwd'] ?? '');
  // the task's folder out of a step's words: one expression for the turn, not one per line per token
  const inFolder = cwd ? new RegExp(`(/private)?${cwd.replace(/^\/private/, '').replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}/?`, 'g') : undefined;
  const here = (text: string): string => (inFolder ? text.replace(inFolder, '') : text);
  // the quiet note's view of the steps: a memo, not work done on every token (perf r1 #15)
  const quietSteps = createMemo(() => turnEvents().map((e) => ({ kind: e.kind ?? e.body?.kind, t: e.t, outAt: e.body?.outAt, call: e.body?.callId, output: e.body?.output })));
  const count = (k: string): number => steps().filter((a) => a.kind === k).length;
  const blocks = () => b.presentation?.blocks ?? [];
  // a step a plugin draws in its place (`shell.turn:step`): shell-task's hand-off with its subagents
  const stepView = useStepView(entityKey(peer, turn.id));
  const stubbed = () => isStub(b);
  const changes = () => b.ext?.['wisp.runtime']?.changes ?? b.changes ?? [];
  const figures = createMemo(() => changeFigures(changes()));
  const tokens = () => (b.stats?.inputTokens ?? 0) + (b.stats?.outputTokens ?? 0);
  // a follow-up with comments on lines: the cards over the words typed with them (v1 sentComments)
  // a follow-up later sent goes to the agent with wisp's note before it ("(wisp: this is the follow-up …)"): the page
  // shows its own words (a turn's `by` never changes)
  const sent = readComments(untrack(() => b.by) === 'later' ? withoutNote(turn.prompt) : turn.prompt);
  // a check-in the agent scheduled for itself (check-ins.ts, the owner's pick C): no prompt card; the first of a run
  // draws the run's strip, and an earlier one's answer shows only when its row is opened, inside the box under that
  // row (the last's always shows, under the strip)
  const place = (): RunPlace | undefined => checkIns.runOf(turn.id);
  const answerShownHere = (): boolean => {
    const p = place();
    return p === undefined || p.i === p.ids.length - 1;
  };
  const inBox = (): HTMLElement | undefined => {
    const p = place();
    return p !== undefined && p.i < p.ids.length - 1 && checkIns.open(turn.id) ? checkIns.slotOf(turn.id) : undefined;
  };
  const strip = createMemo(() => {
    const p = place();
    if (p?.i !== 0) return undefined;
    const all = turns();
    const latest = all.at(-1)?.id;
    return runView(p.ids, (id) => all.find((x) => x.id === id), {
      t,
      clock,
      now: now(),
      open: checkIns.open,
      toggle: checkIns.toggle,
      slot: checkIns.slot,
      next: p.ids.at(-1) === latest ? nextCheckIn(s().body) : undefined,
    });
  });
  // a message another task sent (ADR-0184): the sender's live title, from this computer's tasks (a turn's `by` never changes)
  const fromId = taskSender(untrack(() => b.by));
  const fromRow = fromId === undefined ? undefined : useSignal(shell.client.entities.row<SessionRow>(SESSION, entityKey(peer, fromId)));
  const from = (): { label: string; name: string; title: string; onOpen?: () => void } | undefined => {
    if (fromId === undefined) return undefined;
    const r = fromRow?.();
    return {
      label: t('shell.task.messageFrom'),
      name: senderName(fromId, r?.title),
      title: fromId,
      ...(r && { onOpen: () => shell.navigate({ t: 'openTask', id: entityKey(peer, fromId) as never }) }),
    };
  };
  // comments on this answer (v1 comments.js): words or a whole block, for the next follow-up
  const comment = answerComments({ shell, client: (pl) => clients.client(pl), task: key, turn: turn.id, of: () => (turn.id === turns().at(-1)?.id ? undefined : sent.rest) });
  // what a step printed of a .env file: masked, revealed per task (env-reveal.ts)
  const env = envReveal(shell, key, `${turn.id}:`);
  findEnvs.set(turn.id, env);
  // what of it is open: one store for its live and its finished transcripts (step-open.ts)
  const open = openOf(turn.id);
  // a clipped step's whole output, asked for on Show all (audit F8)
  const whole = (step: number): Promise<string> =>
    shell.client.commands.run(fullOutput, { id: key, turnId: turn.id, step }).then(
      (r) => r.text,
      (e: unknown) => {
        shell.toast.error(e instanceof Error ? e.message : String(e));
        throw e;
      },
    );
  // the working panel, made once for this turn and only while it runs, under the turn's own owner: made inside
  // the props' spread it was made again on every change of the task's row (its live line, ~3 a second while it
  // streams), so the panel and its Stop were taken down and put back each time (B31). Its words update in place.
  const latest = (): boolean => turn.id === turns().at(-1)?.id;
  // not sent yet (its computer is away): nothing runs, so no working panel, timer or Stop (IOS-16)
  const held = (): boolean => latest() && unsent();
  const live = createMemo(() => turn.status === 'running' && latest() && !unsent() && (s().state === 'running' || s().state === 'waiting'));
  const owner = getOwner();
  let made: JSX.Element | undefined;
  // v1 transcript.js renderLiveTranscript: with Transcript on, a running turn shows its timeline so far above the
  // working panel, growing as steps come (owner, 2026-11-17: Transcript did nothing on a working task). Made once.
  const turnAnswerCtx = Object.assign(
    answerContext({
      shell,
      key,
      turnId: turn.id,
      env,
      blocked: () => blockedOf(b),
      latest: () => turn.id === turns().at(-1)?.id,
      answered: () => {
        const all = turns();
        return all[all.findIndex((x) => x.id === turn.id) + 1]?.prompt;
      },
      title: () => s().title,
      transcript: showStream,
      meta: () => [
        ...(b.endedAt && b.endedAt > turn.started_at ? [duration(b.endedAt - turn.started_at)] : []),
        ...(b.stats?.costUsd ? [`$${b.stats.costUsd.toFixed(2)}`] : []),
        ...(changes().length ? [t(changes().length === 1 ? 'shell.task.touched.one' : 'shell.task.touched.other', { n: changes().length })] : []),
      ],
      reply,
      draft,
      openChanges: () => side('changes'),
      changes,
      apps: () => ((b as { ext?: Record<string, unknown> }).ext?.['wisp.apps'] ?? {}) as Record<string, unknown>,
      tour: s().agent === 'wisp',
    }),
    { comment },
  );
  // the chat feed (ADR-0221): one per turn, made the first time it's drawn, shared by the live turn and its finished
  // view (FeedView.tsx, turn-feed.ts)
  let tfeed: TurnFeedView | undefined;
  const turnFeed = (): TurnFeedView =>
    (tfeed ??= runWithOwner(owner, () =>
      useTurnFeed({
        turnId: turn.id,
        taskId: key.slice(key.indexOf(':') + 1),
        peer,
        events: turnEvents,
        status: () => turn.status ?? '',
        endedAt: () => b.endedAt ?? undefined,
        density: chat.feedDensity,
        thinking: chat.showThinking,
        open,
        onNotice: (fn) => shell.client.peers.onNotice(fn),
      }),
    )!);
  // each file's net lines, as the diff counts them, and each edit's own (QA #12, r3)
  const feedFigures = createMemo((): FileFigures => editFigures(changes()));
  // one feed per turn, made once: the running turn's slot and the finished turn's place hold the same node, which
  // moves at the turn's end rather than being drawn again (QA #14: every row was rebuilt when the turn ended)
  let feedNode: JSX.Element | undefined;
  const feedEl = (): JSX.Element => (feedNode ??= runWithOwner(owner, feedMake));
  const feedMake = (): JSX.Element => {
    const f = turnFeed();
    return (
      <FeedView
        feed={f.feed}
        rows={f.rows}
        version={f.version}
        streaming={f.streaming}
        running={() => turn.status === 'running' || turn.status === 'starting'}
        took={() => (b.endedAt && b.endedAt > turn.started_at ? b.endedAt - turn.started_at : undefined)}
        density={chat.feedDensity}
        finals={() => shownAnswers(turn, b)}
        figures={feedFigures}
        env={env}
        open={open}
        whole={whole}
        here={here}
        chat={chat.chatMode()}
        answerCtx={turnAnswerCtx}
        stepView={stepView}
        t={t}
      />
    );
  };
  // the feed shows in Chat mode, and in Ledger mode with Transcript on (v1 transcript.js renderLiveTranscript)
  const working = (): JSX.Element =>
    (made ??= runWithOwner(owner, () => (
      <WorkingPanel
        part="task.working"
        // with Transcript or Chat mode on, the steps above are the log (owner, 2026-11-21): one live last line
        inline={showStream()}
        waiting={s().state === 'waiting'}
        status={
          (b as { by?: string }).by === 'compact'
            ? t('shell.work.compacting')
            : stopping()
              ? // Stop confirmed: said at once, until the run has ended (QA #17)
                t('shell.stop.stopping')
              : s().state !== 'waiting' && showStream() && turnFeed().now()?.doing
              ? // writing its answer or thinking, live: said so, not the last call it ran (QA #6)
                t(turnFeed().now()?.doing === 'thinking' ? 'shell.feed.thinkingNow' : 'shell.work.writing')
              : s().state !== 'waiting' && showStream() && turnFeed().now()?.label
              ? // the feed's now line: its newest call, beside Stop (ADR-0221 §3)
                here(turnFeed().now()?.label ?? '')
              : t(s().state === 'waiting' ? 'shell.work.waiting' : 'shell.work.working', { name: harnessName() })
        }
        // a first turn counts from the send: its worktree and setup are part of the wait
        elapsed={ticking(Math.max(0, tick() - (turn.idx === 0 ? Math.min(turn.started_at, s().created_at || turn.started_at) : turn.started_at)))}
        // a turn that called nothing yet has no count to say ("0 actions": QA r2)
        count={(turnFeed().now()?.actions ?? 0) > 0 ? t('shell.work.actions', { count: turnFeed().now()?.actions ?? 0 }) : ''}
        note={noOutputLine(
          {
            running: turn.status === 'running',
            waiting: s().state === 'waiting',
            startedAt: turn.started_at,
            steps: quietSteps(),
            // a delegate of this task still works: its row says so
            delegating: delegating(),
          },
          now(),
          t,
        )}
        ticker={steps()
          .filter((a) => a.kind !== 'text')
          .slice(-5)
          .reverse()
          .map((a) => ({ icon: ACT_ICON[a.kind] ?? 'tool', text: here(a.label ?? a.kind) }))}
        actions={
          <>
            <Show when={Number(s().summary.queued ?? 0) > 0}>
              <span data-kit="working-queued">{t('shell.work.queued', { count: Number(s().summary.queued ?? 0) })}</span>
            </Show>
            <span data-kit="working-grow" />
            {/* Stopping…: the words, not a spinner over them (QA r2: the small ghost button showed a speck) */}
            <Button size="sm" variant="ghost" tone="bad" icon="stop" part="task.stop" disabled={stopping()} onClick={askStop}>
              {stopping() ? t('shell.stop.stopping') : t('shell.stop.ok')}
            </Button>
          </>
        }
      />
    )));
  // the answer, made once while it shows: a 👍 patched the turn's ext, which made its body a new object, and a
  // spread that read blocks() built the answer, its timeline and its bar again (owner, 2026-11-17)
  const answerShown = createMemo(() => !stubbed() && blocks().length > 0);
  const answerView = createMemo(on(answerShown, (shown) => (shown ? untrack(() => (
            <Answer blocks={blocks()} ctx={turnAnswerCtx} />
  )) : undefined)));
  // plain reactive props (no dynamic {...(cond && ...)} spreads that compile to mergeProps thunks re-evaluated on every
  // streaming tick) and memoized turn sub-views; `activity` has open: false so never eagerly maps/regex-replaces steps
  const liveText = (): string | undefined =>
    held()
      ? t('shell.task.unsent', { name: shell.client.peers.name(peer) })
      : turn.status === 'starting'
        ? t('shell.task.waitingToStart')
        : turn.status === 'running'
          ? s().summary.live || t('shell.task.starting')
          : undefined;
  const answerEl = (): JSX.Element | undefined =>
    answerView() ??
    (stubbed() ? (
      <Button size="sm" variant="ghost" icon="chevron" part="turn.open" loading={opener.opening(turn.id)} onClick={() => opener.open(turn.id)}>
        {t('shell.task.openTurn')}
      </Button>
    ) : undefined);
  const rateEl = createMemo(() =>
    rates() ? <RateButtons rating={ratingOf(b)} labels={{ up: t('shell.rate.up'), down: t('shell.rate.down') }} onRate={(next) => rate(turn.id, next)} /> : undefined,
  );
  const trailBodyEl = createMemo(() =>
    whyFor() === turn.id ? (
      <WhyForm
        labels={{ placeholder: t('shell.rate.why'), note: t('shell.rate.whyNote'), skip: t('shell.rate.skip'), send: t('shell.rate.send') }}
        onSend={(text) => rate(turn.id, 'down', text)}
        onSkip={() => {
          setWhyFor(undefined);
          shell.toast.success(t('shell.rate.thanks'));
        }}
        onClose={() => setWhyFor(undefined)}
      />
    ) : undefined,
  );
  const contextChip = createMemo(() => {
    const c = turn.idx === 0 ? contextOf(b) : undefined;
    if (!c) return undefined;
    const harness = turnHarness().name;
    return {
      ...chipOf(c, t),
      onOpen: () => shell.navigate({ t: 'openOverlay', overlay: { kind: 'dialog', id: 'shell.context' as never, params: { task: key, turn: entityKey(peer, turn.id), harness } } }),
    };
  });
  const attachmentsView = createMemo(() => {
    const list = b.attachments ?? [];
    if (list.length === 0) return undefined;
    return list.map((a) => ({
      name: a.name ?? a.id ?? '',
      ...((u) => (u ? { src: u } : {}))(attachmentUrl(a.id ?? '')),
      ...(a.mime?.startsWith('image/') && { image: true }),
    }));
  });
  const askNotesView = sent.notes.map((c) => ({
    n: c.n,
    on: c.kind === 'text' && c.quote ? `“${c.quote.replace(/\s+/g, ' ')}”` : c.label,
    removed: c.removed,
    removedLabel: t('shell.task.commentRemoved'),
    say: c.note,
  }));
  const activityProp = { open: false, onToggle: toggleTranscript, items: [] as never[] };
  const turnEl = (): JSX.Element => (
    <>
      {/* over each turn, what plugins mark before it (shell-task's harness-switch divider): `shell.turn:head` */}
      <Slot input="shell.turn:head" layout="contents" id={entityKey(peer, turn.id)} session={() => s() as never} />
      <TurnView
        id={turn.id}
        latest={latest()}
        chat={chat.chatMode()}
        rate={rateEl()}
        trailBody={trailBodyEl()}
        from={from()}
        noAsk={place() !== undefined}
        prompt={sent.rest}
        // a mention in the prompt opens what it names (v1 a.mn), on the computer this task runs on: its runtime read it
        onMention={(m) =>
          shell.navigate((m.kind === 'stuff' ? { t: 'openView', id: 'stuff.page', params: null } : { t: m.kind === 'task' ? 'openTask' : 'openCrew', id: entityKey(peer, m.id) }) as never)
        }
        attachments={attachmentsView()}
        askNotes={askNotesView}
        harness={turnHarness().name}
        logo={turnHarness().logo}
        time={clock(turn.started_at)}
        timeTitle={turnLongTime(turn.started_at, chat.timeFormat())}
        // what went into the first request, once runtime kept it (ADR-0208, `runtime.contextPeek`)
        context={contextChip()}
        sha={b.checkpoint?.commit ? { short: b.checkpoint.commit.slice(0, 7), title: t('shell.task.checkpoint', { branch: b.checkpoint.branch ?? '', sha: b.checkpoint.commit }) } : undefined}
        hero={((h) => (h?.title ? { title: h.title, summary: h.summary ?? '' } : undefined))(hero())}
        answer={answerEl()}
        live={liveText()}
        untold={turn.status === 'held'}
        // v1 transcript.js renderTranscript & Chat mode: the turn's feed, one node in one slot from its start to its end
        feed={showStream() && !stubbed() && (live() || steps().length > 0) ? feedEl() : undefined}
        working={live() ? working() : undefined}
        actsTitle={t('shell.task.activity')}
        acts={trailActs(stepsShown() ? 0 : steps().length, { read: count('read'), edit: count('edit'), run: count('run') }, t)}
        stats={[
          // v1 renderTrail: each only when there is something to say; a turn refused before it ran (no stats,
          // no steps) took no time worth a figure ("1ms": B9)
          ...(b.endedAt && b.endedAt > turn.started_at && (b.stats || steps().length) ? [{ text: duration(b.endedAt - turn.started_at) }] : []),
          ...(b.stats?.costUsd ? [{ text: `$${b.stats.costUsd.toFixed(2)}` }] : []),
        ]}
        receipt={tokens() > 0 && turn.status !== 'running' ? { text: t('shell.task.tokens', { n: tokens() }), title: t('shell.task.tokensTitle', { n: tokens() }) } : undefined}
        // after the tokens, on their line: the receipt's cache and plan share (shell-task, ADR-0095; QA r1 #19)
        receiptMore={<Slot input="shell.turn:trail" layout="contents" id={entityKey(peer, turn.id)} session={() => s() as never} />}
        files={
          changes().length > 0
            ? { label: t(figures().files === 1 ? 'shell.task.files.one' : 'shell.task.files.other', { count: figures().files }), plus: `+${figures().plus}`, minus: `−${figures().minus}`, act: { onClick: () => side('changes') } }
            : undefined
        }
        activity={activityProp}
        notes={notesOpen() ? String((b as { presentation?: { notes?: string } }).presentation?.notes ?? t('shell.task.noNotes')) : undefined}
        tools={[
          { id: 'notes', icon: 'text', label: t('shell.task.notes'), on: notesOpen(), act: { onClick: () => setNotesOpen(!notesOpen()) } },
          {
            id: 'rollback',
            icon: 'replay',
            label: t('shell.task.rollback'),
            act: {
              pending: restoring(),
              onClick: () => setRestoreAsk(turn.id),
            },
          },
          ...(canRewind() && !b.by ? [{ id: 'rewind', icon: 'pen' as const, label: t('shell.rewind.menu'), part: 'turn.rewind', act: { onClick: () => openRewind(turn.id) } }] : []),
          { id: 'fork', icon: 'fork', label: t('shell.task.fork'), part: 'turn.fork', act: { onClick: () => openFork(turn.id) } },
          // on the trail on a computer, in the answer's menu on a phone (R4-6)
          { id: 'copy-md', icon: 'transcript', label: t('shell.task.copyMarkdown'), part: 'turn.copy-md', act: { onClick: () => copyTurn(turn, b, sent.rest, chatStepsOf(turn, b, turnEvents()), env, here) } },
        ]}
        // a phone's answer menu (its ⋯ and a long-press, UX 2026-11-18 phone #8, QA r9 #2): Copy, Comment… on the
        // block held, the tools above, and Good / Bad result (their buttons are on the trail already)
        phoneMenu={{
          copy: { label: t('shell.answer.copy'), onCopy: (text) => void shell.platform.copy(text).then((ok) => ok || shell.toast.show(t('shell.task.copyFailed'), { tone: 'error' })) },
          comment: t('shell.answer.comment'),
          more: rates()
            ? (['up', 'down'] as const).map((r) => ({
                id: `rate:${r}`,
                icon: r === 'up' ? ('thumb-up' as const) : ('thumb-down' as const),
                label: t(r === 'up' ? 'shell.rate.good' : 'shell.rate.bad'),
                on: ratingOf(b) === r,
                act: { onClick: () => rate(turn.id, ratingOf(b) === r ? null : r) },
              }))
            : [],
        }}
      />
      {/* under each turn, what plugins say of it (shell-task's cards: why it stopped, held, what changed, the receipt): `shell.turn:foot`, the turn's key as its id */}
      <Slot input="shell.turn:foot" layout="stack" id={entityKey(peer, turn.id)} session={() => s() as never} />
    </>
  );
  return (
    <>
      <Show when={strip()}>{(v) => <Show when={checkInStrip()}>{(C) => <Dynamic component={C()} {...v()} />}</Show>}</Show>
      <Show when={inBox()} fallback={<Show when={answerShownHere()}>{turnEl()}</Show>}>
        {(el) => <Portal mount={el()}>{turnEl()}</Portal>}
      </Show>
    </>
  );
}
