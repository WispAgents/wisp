// The Review page (ADR-0225), DOM-free: what stands between the task's work and its merge, one line each, the worst
// first and what's fine last; the one next step its foot offers; and what "Fix all" puts in the reply box.
import { dur, fixText, talk, type CheckItem, type PrPanel } from './pr.ts';
import { findingsText, type ReviewFinding, type ReviewSection } from './review.ts';
import type { RiskSection } from './risk.ts';
import '../i18n/lazy.ts';

type Vars = Readonly<Record<string, string | number>>;
export interface Words {
  readonly key: string;
  readonly vars?: Vars;
}
export type LineTone = 'bad' | 'warn' | 'wait' | 'good';
/** What a line's button does: the agent resolves the conflicts; a check's log, the findings or the ask goes in the reply
 *  box; another harness reviews it. */
export type LineAct = 'conflict' | 'check' | 'findings' | 'changes' | 'review';
/** What a line opens to. */
export type LineMore = 'running' | 'findings' | 'risk' | 'talk' | 'passed' | 'failing';

export interface Line {
  /** stable while the line stands for the same thing: the list keeps its row and whether it's open */
  readonly id: string;
  readonly tone: LineTone;
  readonly words: Words;
  /** more, muted: words of their own, or text as it came (a check's time, the judge's line) */
  readonly detail?: readonly (Words | string)[];
  /** the detail is as much the line as its words: said on, after a comma */
  readonly flat?: boolean;
  readonly act?: LineAct;
  readonly actWords?: Words;
  readonly check?: CheckItem;
  readonly more?: LineMore;
}

/** Another harness's review of the PR's head: where it stands when it isn't finished (`none`: never asked for). */
export type ReviewStand = 'done' | 'running' | 'none' | 'stale' | 'failed' | 'other';

export interface TestsRun {
  readonly passed: number;
  readonly failed: number;
  readonly command?: string;
}

/** The last test run the task's answers show (a `tests` block of a turn's presentation, on the synced row's body). */
export function lastTests(turns: readonly { readonly idx: number; readonly body?: unknown }[]): TestsRun | undefined {
  let last: { idx: number; run: TestsRun } | undefined;
  for (const x of turns) {
    if (last && x.idx <= last.idx) continue;
    const blocks = (x.body as { presentation?: { blocks?: readonly unknown[] } | null } | undefined)?.presentation?.blocks ?? [];
    const b = blocks.filter((y) => (y as { type?: unknown } | null)?.type === 'tests').at(-1) as { passed?: unknown; failed?: unknown; command?: unknown } | undefined;
    if (b) last = { idx: x.idx, run: { passed: Number(b.passed) || 0, failed: Number(b.failed) || 0, ...(typeof b.command === 'string' && { command: b.command }) } };
  }
  return last?.run;
}

export interface LinesInput {
  readonly pr?: PrPanel | undefined;
  /** the finished review of its head, less what was dismissed */
  readonly review?: ReviewSection | undefined;
  readonly stand?: ReviewStand;
  /** who is reviewing or reviewed */
  readonly by?: string;
  readonly risk?: RiskSection;
  /** the last test run the task's answer showed; said only before there is a PR, whose checks say it after */
  readonly tests?: TestsRun | undefined;
  /** the agent is resolving the conflicts */
  readonly fixing?: boolean;
}

/** Failing checks listed by name; the rest behind one line. */
export const FAILS_SHOWN = 3;

const findingsOf = (s: ReviewSection | undefined): readonly ReviewFinding[] => (s ? [...s.bugs, ...s.unasked] : []);
const base = (p: PrPanel): string => p.base || 'main';
const asked = (p: PrPanel): string | undefined => (p.reviewers ?? []).find((r) => r.state === 'CHANGES_REQUESTED')?.author;
const failsOf = (p: PrPanel): { list: readonly CheckItem[]; n: number } => {
  const list = (p.checkList ?? []).filter((c) => c.state === 'fail');
  // the row's own count comes before the list's details do
  return { list, n: p.checkList ? list.length : (p.checks?.fail ?? 0) };
};
const countOf = (p: PrPanel, state: 'pending' | 'pass'): number => (p.checkList ? p.checkList.filter((c) => c.state === state).length : (p.checks?.[state] ?? 0));

/** "a.ts and b.ts", "a.ts and 2 more files": the files' own names, each once. */
function where(list: readonly ReviewFinding[]): Words | undefined {
  const names = [...new Set(list.flatMap((f) => (f.file ? [f.file.slice(f.file.lastIndexOf('/') + 1)] : [])))];
  if (names.length === 0) return undefined;
  if (names.length === 1) return { key: 'shell-task.review.in', vars: { a: names[0] as string } };
  if (names.length === 2) return { key: 'shell-task.review.inTwo', vars: { a: names[0] as string, b: names[1] as string } };
  return { key: 'shell-task.review.inMore', vars: { a: names[0] as string, n: names.length - 1 } };
}

/** What has to be put right before it merges: failing checks, findings, conflicts, changes asked for. */
export function leftOf(i: LinesInput): number {
  const p = i.pr;
  if (p?.state !== 'OPEN') return 0;
  return failsOf(p).n + findingsOf(i.review).length + (p.conflict && !i.fixing ? 1 : 0) + (asked(p) ? 1 : 0);
}

export function reviewLines(i: LinesInput): Line[] {
  const p = i.pr;
  if (!p) {
    const t = i.tests;
    if (!t || t.passed + t.failed === 0) return [];
    const detail = t.command ? { detail: [t.command] } : {};
    return t.failed > 0
      ? [{ id: 'tests', tone: 'bad', words: { key: 'shell-task.review.testsFailed', vars: { count: t.failed } }, ...detail }]
      : [{ id: 'tests', tone: 'good', words: { key: 'shell-task.review.tests', vars: { count: t.passed } }, ...detail }];
  }
  const said = talk(p);
  const approved = (p.reviewers ?? []).filter((r) => r.state === 'APPROVED').map((r) => r.author);
  const comments = said.live.length + said.people.length;
  const quietTalk = said.outdated.length + said.bots.length;
  const talkLine: Line[] =
    comments + approved.length + quietTalk > 0
      ? [
          {
            id: 'talk',
            tone: approved.length > 0 ? 'good' : 'wait',
            words:
              comments > 0
                ? { key: 'shell-task.review.comments', vars: { count: comments } }
                : approved.length > 0
                  ? { key: 'shell-task.review.approved', vars: { name: approved.join(', ') } }
                  : { key: 'shell-task.review.quiet', vars: { count: quietTalk } },
            ...(comments > 0 && approved.length > 0 && { detail: [{ key: 'shell-task.review.approvedBy', vars: { name: approved.join(', ') } }], flat: true }),
            more: 'talk',
          },
        ]
      : [];
  const passed = countOf(p, 'pass');
  if (p.state !== 'OPEN') {
    const words: Words = p.state === 'MERGED' ? { key: 'shell-task.pr.merged', vars: { base: base(p) } } : { key: 'shell-task.pr.closed' };
    return [
      { id: 'ok', tone: p.state === 'MERGED' ? 'good' : 'wait', words, ...(passed > 0 && { detail: [{ key: 'shell-task.review.checksPassed', vars: { count: passed } }], more: 'passed' as const }) },
      ...talkLine,
    ];
  }
  const out: Line[] = [];
  if (p.conflict) {
    out.push(
      i.fixing
        ? { id: 'conflict', tone: 'wait', words: { key: 'shell-task.pr.fixing' } }
        : { id: 'conflict', tone: 'bad', words: { key: 'shell-task.pr.conflict', vars: { base: base(p) } }, act: 'conflict' },
    );
  }
  const fails = failsOf(p);
  const named = fails.list.slice(0, FAILS_SHOWN);
  for (const c of named) {
    const took = dur(c.ms);
    out.push({
      id: `check:${c.workflow ?? ''}/${c.name}`,
      tone: 'bad',
      words: { key: 'shell-task.review.checkFailed', vars: { name: c.name } },
      ...(took && { detail: [{ key: 'shell-task.review.after', vars: { dur: took } }] }),
      act: 'check',
      check: c,
    });
  }
  if (fails.n > named.length)
    out.push({
      id: 'failing',
      tone: 'bad',
      words: named.length ? { key: 'shell-task.review.moreFailing', vars: { count: fails.n - named.length } } : { key: 'shell-task.pr.failing', vars: { count: fails.n } },
      ...(named.length && { more: 'failing' as const }),
    });
  const who = asked(p);
  if (who) out.push({ id: 'changes', tone: 'bad', words: { key: 'shell-task.pr.changes', vars: { name: who } }, act: 'changes' });
  const found = findingsOf(i.review);
  if (found.length) {
    const at = where(found);
    out.push({ id: 'findings', tone: 'warn', words: { key: 'shell-task.review.findings', vars: { count: found.length } }, ...(at && { detail: [at] }), act: 'findings', more: 'findings' });
  }
  const risk = i.risk?.state ?? 'off';
  if (risk === 'high' || risk === 'medium' || risk === 'failed') {
    const line = i.risk?.verdict?.summary;
    out.push({ id: 'risk', tone: risk === 'high' ? 'bad' : 'warn', words: { key: `shell-task.pr.risk.${risk}`, vars: { why: i.risk?.verdict?.why ?? '' } }, ...(risk !== 'failed' && line && { detail: [line] }), more: 'risk' });
  }
  const running = countOf(p, 'pending');
  if (running) out.push({ id: 'running', tone: 'wait', words: { key: 'shell-task.review.running', vars: { count: running } }, ...(p.checkList && { more: 'running' as const }) });
  if (risk === 'running') out.push({ id: 'risk', tone: 'wait', words: { key: 'shell-task.pr.risk.running' } });
  if (i.stand === 'running') out.push({ id: 'review', tone: 'wait', words: { key: 'shell-task.review.reviewing', vars: { name: i.by ?? '' } } });
  if (i.stand === 'none' || i.stand === 'stale' || i.stand === 'failed')
    out.push({ id: 'review', tone: i.stand === 'failed' ? 'warn' : 'wait', words: { key: `shell-task.review.stand.${i.stand}` }, act: 'review', actWords: { key: i.stand === 'none' ? 'shell-task.review.reviewIt' : 'shell-task.review.again' } });
  if (p.draft) out.push({ id: 'draft', tone: 'wait', words: { key: 'shell-task.review.draft' }, detail: [{ key: 'shell-task.review.draftWhy' }] });
  if (p.review === 'REVIEW_REQUIRED') out.push({ id: 'needed', tone: 'wait', words: { key: 'shell-task.pr.needsReview' } });
  out.push(...(approved.length ? [] : talkLine));
  // what's fine, on one line at the end: "Ready to merge" when nothing above has to happen first
  const fine: Words[] = [
    ...(passed > 0 ? [{ key: 'shell-task.review.checksPassed', vars: { count: passed } }] : []),
    ...(risk === 'low' ? [{ key: 'shell-task.review.lowRisk' }] : []),
    ...(i.stand === 'done' && found.length === 0 ? [{ key: 'shell-task.review.noFindings', vars: { name: i.by ?? '' } }] : []),
  ];
  const ready = !p.conflict && fails.n === 0 && !who && found.length === 0 && running === 0 && !p.draft && p.review !== 'REVIEW_REQUIRED';
  const more = p.checkList || risk !== 'off' || i.stand === 'done' ? { more: 'passed' as const } : {};
  if (ready) out.push({ id: 'ok', tone: 'good', words: { key: 'shell-task.pr.ready' }, ...(fine.length && { detail: fine }), ...more });
  else if (fine[0]) out.push({ id: 'ok', tone: 'good', words: fine[0], ...(fine.length > 1 && { detail: fine.slice(1), flat: true }), ...more });
  if (approved.length) out.push(...talkLine);
  return out;
}

/** `commit`: the message in the foot's place. `open` / `push`: Ship it's dialog. `fixAll`: everything left, in the reply box. */
export type FootAct = 'commit' | 'open' | 'push' | 'merge' | 'fixAll';
export interface Foot {
  readonly note: Words;
  /** in order; the last is the next step */
  readonly acts: readonly FootAct[];
}

export interface FootInput extends LinesInput {
  /** a worktree of its own: the only place a commit or a PR is the task's alone */
  readonly worktree: boolean;
  /** files not committed, commits not on the base, commits not pushed */
  readonly dirty: number;
  readonly ahead: number;
  readonly unpushed: number;
  /** the agent is working: nothing can be asked or shipped until it stops */
  readonly busy: boolean;
  /** the agent can be asked (not a task wisp runs itself, not while it works) */
  readonly canAsk: boolean;
  /** one PR only: a task with several merges each on GitHub */
  readonly single: boolean;
}

/** The foot's next step, or nothing to do and nothing to say. */
export function footOf(i: FootInput): Foot | undefined {
  const p = i.pr;
  const note = (key: string, vars?: Vars): Words => ({ key: `shell-task.review.foot.${key}`, ...(vars && { vars }) });
  const commit: FootAct[] = i.worktree && i.dirty > 0 ? ['commit'] : [];
  const work = i.dirty > 0 ? note('dirty', { count: i.dirty }) : undefined;
  if (!p || p.state !== 'OPEN') {
    // merged or closed, and worked on since: that work needs a pull request of its own
    if (i.worktree && i.dirty + (p ? i.unpushed : i.ahead) > 0) return { note: work ?? note('ahead', { count: p ? i.unpushed : i.ahead }), acts: i.busy ? commit : [...commit, 'open'] };
    return p ? { note: p.state === 'MERGED' ? { key: 'shell-task.pr.merged', vars: { base: base(p) } } : { key: 'shell-task.pr.closed' }, acts: [] } : undefined;
  }
  if (i.worktree && i.dirty + i.unpushed > 0) return { note: work ?? note('unpushed', { count: i.unpushed }), acts: i.busy ? commit : [...commit, 'push'] };
  if (i.fixing && p.conflict) return { note: { key: 'shell-task.pr.fixing' }, acts: [] };
  // what merging on GitHub refuses, or what someone asked to change first: not offered over
  const blocked = !!p.conflict || failsOf(p).n > 0 || asked(p) !== undefined;
  const merge: FootAct[] = i.single && !blocked ? ['merge'] : [];
  const left = leftOf(i);
  if (left > 0) return { note: note('left', { count: left }), acts: i.canAsk ? [...merge, 'fixAll'] : merge };
  const running = countOf(p, 'pending');
  if (running > 0) return { note: { key: 'shell-task.review.running', vars: { count: running } }, acts: merge };
  if (p.draft) return { note: { key: 'shell-task.review.draft' }, acts: merge };
  if (p.review === 'REVIEW_REQUIRED') return { note: { key: 'shell-task.pr.needsReview' }, acts: merge };
  return { note: note('none'), acts: merge };
}

export const conflictText = (p: PrPanel): string => `PR #${p.number} conflicts with \`${base(p)}\`. Merge \`${base(p)}\` in, resolve the conflicts and push.`;

/** What a reviewer asked for, with their live threads, so the agent needn't look them up. */
export function changesText(p: PrPanel): string {
  const who = asked(p) ?? '';
  const threads = talk(p).live.map((t) => `- \`${t.path}${t.line ? `:${t.line}` : ''}\`: ${t.notes.map((n) => n.body.replace(/\s+/g, ' ').trim()).join(' / ')}`);
  return [`${who} asked for changes on PR #${p.number}. Make each one, or say why not, then push.`, ...(threads.length ? ['', ...threads] : [])].join('\n');
}

/** Fix all: everything left, one part each, as each line's own Fix words it. `logs`: a check's name → its log's end. */
export function fixAllText(i: LinesInput, logs: ReadonlyMap<string, string>): string {
  const p = i.pr;
  if (!p) return '';
  const parts = [
    ...(p.conflict && !i.fixing ? [conflictText(p)] : []),
    ...failsOf(p).list.map((c) => fixText(c.name, p.number, c.url, logs.get(c.name) ?? '')),
    ...(asked(p) ? [changesText(p)] : []),
    ...(i.review && findingsOf(i.review).length ? [findingsText(i.by ?? '', p.number, i.review)] : []),
  ];
  return parts.join('\n\n');
}

// Dismissed findings: kept per task, by what they say, so a later review saying the same stays quiet.
type Gone = Readonly<Record<string, readonly string[]>>;
const KEEP = 200;
export const findingKey = (f: ReviewFinding): string => `${f.file ?? ''}\n${f.text}`;
export const goneOf = (all: unknown, task: string): ReadonlySet<string> => new Set((all as Gone | undefined)?.[task] ?? []);
export const dismissed = (all: unknown, task: string, f: ReviewFinding): Gone => ({
  ...((all as Gone | undefined) ?? {}),
  [task]: [...new Set([...((all as Gone | undefined)?.[task] ?? []), findingKey(f)])].slice(-KEEP),
});
export function broughtBack(all: unknown, task: string): Gone {
  const { [task]: _gone, ...rest } = (all as Gone | undefined) ?? {};
  return rest;
}
/** The review less its dismissed findings, and how many those were. */
export function lessGone(s: ReviewSection | undefined, gone: ReadonlySet<string>): { section: ReviewSection | undefined; gone: number } {
  if (!s) return { section: undefined, gone: 0 };
  const keep = (f: ReviewFinding): boolean => !gone.has(findingKey(f));
  const bugs = s.bugs.filter(keep);
  const unasked = s.unasked.filter(keep);
  return { section: { ...s, bugs, unasked }, gone: s.bugs.length + s.unasked.length - bugs.length - unasked.length };
}

/** The word on a file's row: how many findings, or that nobody asked for the change. */
export function markOf(s: ReviewSection | undefined, path: string): { readonly words: Words; readonly tone: 'bad' | 'warn' } | undefined {
  const bugs = (s?.bugs ?? []).filter((f) => f.file === path);
  if (bugs.length) return { words: { key: 'shell-task.review.mark', vars: { count: bugs.length } }, tone: bugs.some((f) => f.severity === 'high') ? 'bad' : 'warn' };
  return (s?.unasked ?? []).some((f) => f.file === path) ? { words: { key: 'shell-task.review.unasked' }, tone: 'warn' } : undefined;
}
