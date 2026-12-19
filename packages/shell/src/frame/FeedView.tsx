// The chat feed of one turn (ADR-0221): its rows (@wisp/client's projection) as the
// kit's ChatFeed draws them. The words are the shell's (t()), a call is the transcript's own Step (its output behind a
// chevron, .env Reveal, Show all, Copy, an edit's +N −M), the agent's prose its MessageBody, and the text being written
// now streams at the end until its stored step lands. Quiet is the chat timeline, Detailed the railed one.
import '../i18n/lazy.ts';
import { createEffect, createMemo, Show, type JSX } from 'solid-js';
import { isOpen, settledLabel, waitReports, withoutBlocks, type Count, type FeedItem, type FeedRow, type LiveBlock, type TurnFeed } from '@wisp/client';
import { ChatFeed, Markdown, StepSummary, Text, TimelineReply, type BlockContext, type EnvReveal, type FeedEntry, type IconName } from '@wisp/ui';
import type { ShellContext } from '../contract.ts';
import { duration } from './rows-view.ts';
import { stepIdOf, type StepOpen } from './step-open.ts';
import { replyText } from './chat-steps.ts';
import { MessageBody, Step, type FileFigures, type StepView, type TranscriptStepRow, type WholeOutput } from './TurnTranscript.tsx';

export interface FeedViewProps {
  readonly feed: TurnFeed;
  readonly rows: () => readonly FeedRow[];
  /** bumps once per batch that changed an item: what a row draws of its items is read again */
  readonly version: () => number;
  readonly streaming: () => LiveBlock | undefined;
  readonly running: () => boolean;
  /** the finished turn's whole time (prompt → end), as its footer shows it: what "Worked 12s" says, not only the calls' */
  readonly took?: () => number | undefined;
  readonly density: () => 'quiet' | 'detailed';
  /** the answer drawn under the feed, in the ways it may be written: the last prose that is it isn't drawn twice */
  readonly finals: () => readonly (string | undefined)[];
  readonly figures: () => FileFigures;
  readonly env: EnvReveal | undefined;
  readonly open: StepOpen;
  readonly whole: WholeOutput | undefined;
  readonly here: (s: string) => string;
  readonly chat: boolean;
  readonly answerCtx?: BlockContext | undefined;
  readonly stepView?: StepView | undefined;
  readonly t: ShellContext['t'];
}

/** A call as the transcript's Step reads it: the id Reveal and Show all ask by is the event that carried its output. */
export function stepRowOf(i: FeedItem): TranscriptStepRow {
  const kind = i.kind === 'tool' ? (i.tool ?? 'tool') : i.kind === 'subagent' ? 'agent' : i.kind;
  // wisp's "Waiting on subagents" opens to what each came back with, not its JSON (QA #9)
  const out = i.out === undefined ? undefined : i.tool === 'wait' ? (waitReports(i.out.text) ?? i.out.text) : i.out.text;
  return {
    kind,
    // "Reading a.ts" while it runs, "Read a.ts" once it ended (QA #3)
    label: settledLabel(i.label ?? i.text ?? kind, i.status),
    ...(i.title !== undefined && { title: i.title }),
    ...(i.detail !== undefined && { detail: i.detail }),
    ...(out !== undefined && { out }),
    ...(i.status === 'failed' && { bad: true }),
    ...(i.file !== undefined && { file: i.file }),
    seq: i.out?.seq ?? i.id,
    at: i.id,
    ...(i.out?.full !== undefined && { full: { lines: i.out.full.lines } }),
    t: i.t,
  };
}

/** How many calls of each kind a row holds, as its count sentence says them. */
export interface ClusterCounts {
  readonly reads: number;
  readonly edits: number;
  readonly searches: number;
  readonly commands: number;
  readonly thoughts: number;
  readonly other: number;
}

/** A group's line, said as what the agent did (owner 2026-12-02, option A): "Edited 2 files, read 12 files, searched 3
 *  times". Each part's key is lowercase; the line starts with a capital. The Rust frontends say it the same way
 *  (wisp_runtime_api::feed_words::counts_line). */
export function chatClusterLabel(counts: ClusterCounts, total: number, t: ShellContext['t']): string {
  const kinds: readonly [string, number][] = [
    ['edits', counts.edits],
    ['reads', counts.reads],
    ['searches', counts.searches],
    ['commands', counts.commands],
    ['thoughts', counts.thoughts],
    ['actions', counts.other],
  ];
  const parts = kinds.filter(([, n]) => n > 0).map(([k, n]) => t(`shell.task.chatGroup.${k}.${n === 1 ? 'one' : 'other'}`, { n }));
  const line = parts.length > 0 ? parts.join(', ') : t(total === 1 ? 'shell.task.chatGroup.actions.one' : 'shell.task.chatGroup.actions.other', { n: total });
  return line.charAt(0).toLocaleUpperCase() + line.slice(1);
}

/** The runtime's call kinds as the chat's count sentence groups them. */
export function clusterOf(counts: readonly Count[]): ClusterCounts {
  const c = { reads: 0, edits: 0, searches: 0, commands: 0, thoughts: 0, other: 0 };
  for (const { tool, n } of counts) {
    if (tool === 'read') c.reads += n;
    else if (tool === 'edit') c.edits += n;
    else if (tool === 'search' || tool === 'web') c.searches += n;
    else if (tool === 'run') c.commands += n;
    else c.other += n;
  }
  return c;
}

const callsIn = (counts: readonly Count[] | undefined): number => (counts ?? []).reduce((n, c) => n + c.n, 0);
/** Text compared as words: line ends and runs of spaces don't make two messages different. */
const squash = (s: string): string => s.replace(/\s+/g, ' ').trim();

export function FeedView(props: FeedViewProps): JSX.Element {
  const t = props.t;
  // read under `version`: a row's view is drawn once per key and reads its items again as they change
  const item = (id: number): FeedItem | undefined => {
    props.version();
    return props.feed.item(id);
  };
  const rowById = createMemo(() => new Map(props.rows().map((r) => [r.id, r])));
  /** the wisp hand-off joined to the call row `id`, once it's there */
  const handoffOf = (id: number): FeedItem | undefined => {
    props.version();
    for (const n of rowById().get(id)?.items ?? []) {
      const i = item(n);
      if (i?.kind === 'subagent' && i.via === 'wisp') return i;
    }
    return undefined;
  };
  /** what a running subagent does now: its newest open call, else its newest call */
  const doingNow = (kids: readonly FeedRow[]): string | undefined => {
    let last: FeedItem | undefined;
    let open: FeedItem | undefined;
    for (const k of kids)
      for (const n of k.items) {
        const i = item(n);
        if (i && (i.kind === 'tool' || i.kind === 'subagent')) {
          last = i;
          if (isOpen(i.status)) open = i;
        }
      }
    return (open ?? last)?.label;
  };
  // Find's hit or a Reveal inside a closed group: the rows that hold it open too, then the ask is taken (R4-5)
  const ids = (i: FeedItem): readonly string[] => [`step:${i.out?.seq ?? i.id}`, `step:${i.id}`];
  const holders = (rows: readonly FeedRow[], want: string): string[] | undefined => {
    for (const r of rows) {
      const key = r.kind === 'group' ? `group:${r.id}` : r.kind === 'edits' ? `edits:${r.id}` : r.kind === 'worked' ? `worked:${r.id}` : r.kind === 'subagent' ? `step:${r.items[0] ?? -1}` : undefined;
      if (r.items.some((n) => { const i = item(n); return i !== undefined && ids(i).includes(want); })) return key && key !== want ? [key] : [];
      const deeper = holders(r.children ?? [], want);
      if (deeper) return key ? [key, ...deeper] : deeper;
    }
    return undefined;
  };
  createEffect(() => {
    const want = props.open.wanted();
    if (want === undefined) return;
    props.version();
    const keys = holders(props.rows(), want);
    if (!keys) return;
    props.open.openAll(keys);
    props.open.took(want);
  });
  // an edit's place among the edits to its file that worked: its row reads that edit's own figures (QA r3)
  const nthEdit = (it: FeedItem): number | undefined => {
    if (it.tool !== 'edit' || !it.file || it.status === 'failed') return undefined;
    let n = 0;
    for (const id of props.feed.ids()) {
      if (id === it.id) return n;
      const o = item(id);
      if (o?.tool === 'edit' && o.file === it.file && o.status !== 'failed') n++;
    }
    return undefined;
  };
  const stepOf = (i: FeedItem): JSX.Element => {
    const a = (): TranscriptStepRow => {
      const it = item(i.id) ?? i;
      const nth = nthEdit(it);
      return nth === undefined ? stepRowOf(it) : { ...stepRowOf(it), nth };
    };
    const own = (): JSX.Element => (
      <Step a={a()} index={0} running={isOpen((item(i.id) ?? i).status)} figures={props.figures()} here={props.here} env={props.env} open={props.open} whole={props.whole} t={t} />
    );
    // a hand-off wisp wrote ("Delegated to …") draws as its plugin says (shell-task's subagent rows)
    return i.kind === 'subagent' && i.via === 'wisp' && props.stepView ? props.stepView(() => ({ ...a(), anchor: stepIdOf(a(), 0) }), own) : own();
  };
  const message = (i: FeedItem): FeedEntry => ({
    kind: 'message',
    key: `m:${i.id}`,
    anchor: `step:${i.id}`,
    body: () => <MessageBody text={item(i.id)?.text ?? ''} here={props.here} chat={props.chat} answerCtx={props.answerCtx} />,
  });
  const thought = (i: FeedItem, end: number | undefined): FeedEntry => {
    const id = `step:${i.id}`;
    // a thought the harness hid (no text) is a line, not something to open (QA #5)
    const text = (i.text ?? '').trim();
    // the newest thought ends when the answer starts streaming, not when it's stored (QA #5)
    const live = props.streaming();
    if (end === undefined && live && !live.thinking && live.text.trim() !== '') end = Math.max(i.t + 1000, live.at ?? i.t + 1000);
    return {
      kind: 'step',
      key: `th:${i.id}`,
      icon: 'spark',
      tone: 'quiet',
      stepKind: 'thinking',
      anchor: id,
      label: end === undefined ? t('shell.feed.thinkingNow') : t('shell.feed.thinking', { time: duration(Math.max(1000, end - i.t)) }),
      ...(text !== '' && { detail: () => <Markdown source={props.here(text)} />, expanded: props.open.isOpen(id), onToggle: () => props.open.toggle(id) }),
    };
  };
  const view = (i: FeedItem): FeedEntry => ({ kind: 'view', key: `v:${i.id}`, view: () => stepOf(i) });
  const line = (key: string, icon: IconName, label: string, tone?: 'quiet' | 'warn' | 'bad'): FeedEntry => ({ kind: 'step', key, icon, label, ...(tone && { tone }) });

  /** One item's entry inside a group or a fold. */
  const inner = (id: number): FeedEntry | undefined => {
    const i = item(id);
    if (!i) return undefined;
    if (i.kind === 'text') return message(i);
    if (i.kind === 'thinking') return thought(i, i.end);
    return view(i);
  };
  const innerAll = (ids: readonly number[]): FeedEntry[] => ids.map(inner).filter((e): e is FeedEntry => e !== undefined);

  const groupLabel = (r: FeedRow): string => {
    const newest = item(r.items.at(-1) ?? -1);
    const said = (r.counts ?? []).length === 0 ? props.here(newest ? settledLabel(newest.label ?? '', newest.status) : '') : chatClusterLabel(clusterOf(r.counts ?? []), r.items.length, t);
    return r.failed ? `${said} · ${t(r.failed === 1 ? 'shell.feed.failed.one' : 'shell.feed.failed.other', { count: r.failed })}` : said;
  };

  const entryOf = (r: FeedRow): FeedEntry | undefined => {
    const first = item(r.items[0] ?? -1);
    switch (r.kind) {
      case 'prose':
      case 'answer':
        return first ? message(first) : undefined;
      case 'thinking':
        return first ? thought(first, r.end) : undefined;
      case 'group': {
        const key = `group:${r.id}`;
        // Detailed: one call is its own row, not a group of one ("Used 1 tool · 1"); Quiet keeps its one line
        if (props.density() === 'detailed' && r.items.length === 1 && first) return { kind: 'view', key: `g:${r.id}`, view: () => stepOf(first) };
        return {
          kind: 'group',
          key: `g:${r.id}`,
          icon: 'read',
          // wait lines alone count nothing (v1 R3-09): the group says its newest; a failure in it is counted (QA #1)
          label: groupLabel(r),
          count: r.items.length,
          running: isOpen(r.status),
          expanded: props.open.isOpen(key),
          onToggle: () => props.open.toggle(key),
          children: innerAll(r.items),
        };
      }
      case 'edits': {
        const key = `edits:${r.id}`;
        // the files' net lines, each file once (QA #12: the folded row had none)
        const files = new Set(r.items.map((n) => item(n)?.file).filter((f): f is string => typeof f === 'string'));
        const fig = props.figures();
        const sum = [...files].reduce((a, f) => ({ add: a.add + (fig.get(f)?.plus ?? 0), del: a.del + (fig.get(f)?.minus ?? 0) }), { add: 0, del: 0 });
        return {
          ...(sum.add + sum.del > 0 && { nums: sum }),
          kind: 'group',
          key: `e:${r.id}`,
          icon: 'pen',
          label: chatClusterLabel(clusterOf(r.counts ?? []), r.items.length, t),
          count: r.items.length,
          expanded: props.open.isOpen(key),
          onToggle: () => props.open.toggle(key),
          children: innerAll(r.items),
        };
      }
      case 'worked': {
        const key = `worked:${r.id}`;
        const time = duration(Math.max(0, props.took?.() ?? (r.end ?? r.t) - r.t));
        const actions = t('shell.work.actions', { count: callsIn(r.counts) });
        const said = t(r.status === 'interrupted' ? 'shell.feed.stopped' : 'shell.feed.worked', { time, actions });
        const failed = r.failed ? t(r.failed === 1 ? 'shell.feed.failed.one' : 'shell.feed.failed.other', { count: r.failed }) : undefined;
        return {
          kind: 'group',
          key: `w:${r.id}`,
          icon: r.status === 'interrupted' ? 'stop' : 'check',
          label: failed ? `${said} · ${failed}` : said,
          count: callsIn(r.counts),
          expanded: props.open.isOpen(key),
          onToggle: () => props.open.toggle(key),
          children: innerAll(r.items),
        };
      }
      case 'subagent': {
        if (!first) return undefined;
        const kids = r.children ?? [];
        const id = `step:${first.id}`;
        // wisp's hand-off joined the call that asked for it (one delegation, one row): drawn as its plugin draws it
        // (shell-task's subagents, live, each one opening inline), read again as the hand-off lands under the same key
        if (kids.length === 0) return { kind: 'view', key: `s:${r.id}`, view: () => <Show when={handoffOf(r.id)} keyed fallback={stepOf(first)}>{(w) => stepOf(w)}</Show> };
        const calls = kids.reduce((n, k) => n + (k.kind === 'worked' || k.kind === 'group' || k.kind === 'edits' ? callsIn(k.counts) : k.kind === 'tool' || k.kind === 'subagent' ? 1 : 0), 0);
        const running = isOpen(r.status);
        const doing = running ? doingNow(kids) : undefined;
        const took = running || r.end === undefined ? undefined : duration(Math.max(0, r.end - r.t));
        const said = [doing && props.here(doing), t('shell.work.actions', { count: calls }), took].filter((x): x is string => !!x).join(' · ');
        return {
          kind: 'step',
          key: `s:${r.id}`,
          icon: 'agent',
          stepKind: 'agent',
          anchor: id,
          label: props.here(first.label ?? ''),
          running,
          ...(r.status === 'failed' && { tone: 'bad' as const }),
          summary: (
            <StepSummary part="turn.feed.subagent.summary">
              <Text size="sm" tone={running ? 'accent-ink' : 'faint'} truncate>
                {said}
              </Text>
            </StepSummary>
          ),
          expanded: props.open.isOpen(id),
          onToggle: () => props.open.toggle(id),
          children: kids.map(entryOf).filter((e): e is FeedEntry => e !== undefined),
        };
      }
      case 'blocked':
        return first ? line(`b:${r.id}`, 'warn', t('shell.feed.blocked', { what: props.here(`${first.label ?? ''} ${first.detail ?? ''}`.trim()) }), 'warn') : undefined;
      case 'notice':
        return first ? line(`n:${r.id}`, 'info', first.text ?? '', first.tone === 'danger' ? 'bad' : first.tone === 'warn' ? 'warn' : 'quiet') : undefined;
      case 'ask':
        // your words in the turn (an answer, a follow-up that joined it: ADR-0217) as the old feed drew them: a reply
        if (first?.tool === 'answer')
          return {
            kind: 'view',
            key: `v:${r.id}`,
            view: () => (
              <TimelineReply part="turn.feed.reply" anchor={`step:${first.id}`} label={item(first.id)?.label ?? ''}>
                {replyText(item(first.id)?.label ?? '')}
              </TimelineReply>
            ),
          };
        return first ? view(first) : undefined;
      case 'tool':
      case 'error':
        return first ? view(first) : undefined;
      case 'now':
        // the working panel says it (TaskTurn.tsx): what it does now, its count and time, beside Stop
        return undefined;
    }
  };

  const entries = createMemo((): readonly FeedEntry[] => {
    props.version();
    const rows = props.rows();
    // the answer drawn under the feed isn't drawn twice: the last prose, when it is that answer
    const finals = props.running() ? [] : props.finals().filter((x): x is string => !!x?.trim()).map(squash);
    const last = rows.at(-1);
    const lastText = last && (last.kind === 'answer' || last.kind === 'prose') ? item(last.items[0] ?? -1)?.text : undefined;
    const drop = lastText !== undefined && finals.some((f) => f === squash(lastText) || f.startsWith(squash(lastText)) || squash(lastText).startsWith(f));
    const out = (drop ? rows.slice(0, -1) : rows).map(entryOf).filter((e): e is FeedEntry => e !== undefined);
    // the block being written now, until its stored step lands
    const live = props.running() ? props.streaming() : undefined;
    // a thought streams even when its harness hides the words: "Thinking…" from its first frame (QA #5)
    // a thought with no words yet: Quiet's working line says "Thinking…", the feed doesn't say it twice (QA r2 #2)
    if (live && live.thinking && live.text.trim() === '') {
      if (props.density() === 'detailed') out.push({ kind: 'step', key: `live:${live.key}`, icon: 'spark', tone: 'quiet', running: true, stepKind: 'thinking', label: t('shell.feed.thinkingNow') });
    } else if (live && withoutBlocks(live.text).trim() !== '') {
      out.push(
        live.thinking
          ? { kind: 'step', key: `live:${live.key}`, icon: 'spark', tone: 'quiet', running: true, stepKind: 'thinking', label: t('shell.feed.thinkingNow'), detail: () => <Markdown source={props.here(live.text)} />, expanded: props.open.isOpen(`live:${live.key}`), onToggle: () => props.open.toggle(`live:${live.key}`) }
          : // a ```wisp block being written shows once stored, as blocks, never as its JSON (QA #8)
            { kind: 'message', key: `live:${live.key}`, body: () => <Markdown source={props.here(withoutBlocks(props.streaming()?.text ?? live.text))} /> },
      );
    }
    return out;
  });

  return <ChatFeed part="turn.feed" density={props.density()} live={props.running()} entries={entries()} aria-label={t('shell.feed.label')} />;
}
