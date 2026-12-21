// The PR pane's review section (wisp.review, ADR-0132 rule 5, TRY-36), DOM-free: the review on the task's row when it
// read the picked PR's head, its findings split into the bugs and what nobody asked for, and what Ask to fix puts in
// the reply box. The row's review is of the task's own PR (`pr`), so another PR of the task shows none.

export type FindingSeverity = 'high' | 'medium' | 'low';

/** One finding as the row has it (wisp-review-api Finding). */
export interface ReviewFinding {
  readonly severity: FindingSeverity;
  readonly text: string;
  readonly file?: string;
  readonly line?: number;
  /** the user's words it breaks */
  readonly rule?: string;
  /** a change the task didn't ask for */
  readonly unasked?: boolean;
}

/** The row's review (wisp-review-api ReviewView), the fields the section reads. */
export interface RowReview {
  readonly status: 'running' | 'done' | 'failed' | 'held';
  readonly current: boolean;
  readonly by?: { readonly agent: string; readonly model?: string };
  readonly summary?: string;
  readonly findings: readonly ReviewFinding[];
}

type Fields = { readonly review?: RowReview | null; readonly pr?: { readonly url?: string } | null };

function fieldsOf(row: unknown): Fields {
  const top = (row ?? {}) as Fields & { readonly summary?: Fields };
  return top.review !== undefined ? top : (top.summary ?? {});
}

export interface ReviewSection {
  readonly review: RowReview;
  readonly bugs: readonly ReviewFinding[];
  readonly unasked: readonly ReviewFinding[];
}

/** The finished review of the PR at `url`'s current head, or undefined: none, running, failed, stale, another PR. */
export function reviewSection(row: unknown, url: string): ReviewSection | undefined {
  const f = fieldsOf(row);
  const r = f.review;
  const own = (row as { pr?: { url?: string } } | undefined)?.pr?.url ?? f.pr?.url;
  if (!r || r.status !== 'done' || !r.current || (own !== undefined && own !== url)) return undefined;
  const findings = r.findings ?? [];
  return { review: r, bugs: findings.filter((x) => !x.unasked), unasked: findings.filter((x) => x.unasked) };
}

export const at = (f: ReviewFinding): string => (f.file ? `${f.file}${f.line ? `:${f.line}` : ''}` : '');

const line = (f: ReviewFinding): string => {
  const where = at(f);
  return `- ${f.severity}${where ? ` \`${where}\`` : ''}: ${f.text}${f.rule ? ` (breaks: ${f.rule})` : ''}`;
};

/** Ask to fix: the findings in the reply box (not sent: you look first), what nobody asked for under its own head. */
export function findingsText(by: string, pr: number, s: ReviewSection): string {
  const out = [`${by}'s review of PR #${pr} found these. Fix each one, or say why it's wrong.`];
  if (s.bugs.length) out.push('', ...s.bugs.map(line));
  if (s.unasked.length) out.push('', 'Not asked for (undo each one unless the task needs it, then say why):', ...s.unasked.map(line));
  return out.join('\n');
}

/** Where another harness's review of the PR's head stands: `none` never asked for, `stale` pushed to since, `other` the
 *  row's review is of another of the task's PRs. */
export function reviewStand(row: unknown, url: string): 'done' | 'running' | 'none' | 'stale' | 'failed' | 'other' {
  const f = fieldsOf(row);
  const own = (row as { pr?: { url?: string } } | undefined)?.pr?.url ?? f.pr?.url;
  if (own !== undefined && own !== url) return 'other';
  const r = f.review;
  if (!r) return 'none';
  if (r.status === 'running') return 'running';
  if (r.status === 'failed') return 'failed';
  return r.status === 'held' ? 'none' : r.current ? 'done' : 'stale';
}

/** Who reviewed, or is reviewing. */
export const reviewBy = (row: unknown): string => fieldsOf(row).review?.by?.agent ?? '';
