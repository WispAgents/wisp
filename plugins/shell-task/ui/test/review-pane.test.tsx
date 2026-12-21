// The Review page (ADR-0225) on the real client and the mock peer, with wisp.ship's and git's answers stubbed.
import { expect, test } from 'vitest';
import type { CommandDef } from '@wisp/client';
import { ReviewPane } from '../src/side/ReviewPane.tsx';
import { useTask } from '../src/task-context.tsx';
import { useShell } from '../src/shell.ts';
import { mountTask, part, parts, until } from './helpers.tsx';
import type { PrPanel } from '../src/side/pr.ts';
import { reviewSection, reviewStand } from '../src/side/review.ts';

const PR: PrPanel = {
  repo: 'o/r',
  number: 42,
  url: 'https://github.com/o/r/pull/42',
  title: 'Fix add in math.js',
  state: 'OPEN',
  branch: 'wisp/fix-add',
  base: 'main',
  author: 'wisp-bot',
  checks: { fail: 1, pending: 0, pass: 2 },
  checkList: [
    { name: 'lint', state: 'pass', ms: 12_000 },
    { name: 'test (node 22)', state: 'fail', ms: 72_000, url: 'https://ci/1' },
    { name: 'build', state: 'pass', ms: 30_000 },
  ],
  reviewers: [{ author: 'lena', state: 'APPROVED' }],
  notes: [
    { author: 'lena', body: 'Looks right; add a test for negatives?', at: 1 },
    { author: 'ci-bot', bot: true, body: 'Coverage 91%' },
  ],
  threads: [{ path: 'math.js', line: 2, notes: [{ author: 'lena', body: 'nit: spacing' }] }],
  additions: 3,
  deletions: 1,
  changedFiles: 1,
  files: [{ path: 'math.js', additions: 3, deletions: 1 }],
};

const ROWS = [
  { op: '-', text: 'a - b', a: 2 },
  { op: '+', text: 'a + b', b: 2 },
];
const WT = { worktree: { path: '/w/s1', baseRef: 'origin/main', branch: 'wisp/fix-add' } };
const REVIEW = {
  status: 'done',
  current: true,
  by: { agent: 'codex', model: 'gpt-6.2' },
  findings: [
    { severity: 'high', file: 'math.js', line: 2, text: 'negatives return NaN' },
    { severity: 'medium', file: 'util.js', text: 'renamed every helper', unasked: true },
  ],
};

interface Page {
  readonly calls: { id: string; args: Record<string, unknown> }[];
  readonly went: unknown[];
  readonly reply: () => string;
}
/** The page over `row`, git listing `files` (path → is it committed), ship answering `details`. */
async function page(row: Record<string, unknown>, o: { files?: Record<string, boolean>; details?: () => Promise<PrPanel[]> } = {}): Promise<Page> {
  const calls: Page['calls'] = [];
  const went: unknown[] = [];
  let typed = '';
  await mountTask({ sessionId: 's1', rows: {}, plugin: 'shell-task' }, () => {
    const task = useTask();
    const shell = useShell();
    const box = { text: () => typed, set: (v: string) => void (typed = v), focus: () => {} };
    (shell as { prompts: unknown }).prompts = { provide: () => () => {}, get: (n: string) => (n === 'reply' ? box : undefined) };
    (shell as { navigate: unknown }).navigate = (i: unknown) => void went.push(i);
    (task as { task: unknown }).task = () => ({ id: 's1', ...row });
    (task.client as { run: unknown }).run = (cmd: CommandDef<unknown, unknown>, args: Record<string, unknown>) => {
      calls.push({ id: cmd.id, args });
      if (cmd.id === 'ship.details') return (o.details ?? (() => Promise.resolve([PR])))();
      if (cmd.id === 'ship.check_log') return Promise.resolve('FAIL math.test.js\n  expected 3, got -1');
      if (cmd.id === 'git.changes')
        return Promise.resolve({ base: 'origin/main', body: { kind: 'inline', files: Object.entries(o.files ?? {}).map(([path, done]) => ({ path, status: 'M', add: 1, del: 1, binary: false, rows: ROWS, staged: false, unstaged: !done })) } });
      if (cmd.id === 'git.commit') return Promise.resolve({ ok: true, sha: 'abc1234' });
      return Promise.resolve(null);
    };
    return <ReviewPane />;
  });
  return { calls, went, reply: () => typed };
}
const line = (id: string): HTMLElement | null => part(`side.review.line.${id}`);
const acts = (): string[] => [...(part('side.review.foot')?.querySelectorAll('button') ?? [])].map((b) => b.textContent ?? '');

// first: what was dismissed is kept in one store per plugin, made on the first test's client, and only this one writes it
test('a_finding_sits_under_its_line_dismiss_takes_it_from_everywhere_and_fix_all_asks_for_the_rest', async () => {
  const p = await page({ pr: { number: 42, url: PR.url }, review: REVIEW, summary: WT }, { files: { 'math.js': true, 'util.js': true } });
  await until(() => parts('side.review.note').length > 0 && line('findings') !== null);
  const note = parts('side.review.note').find((n) => n.textContent?.includes('negatives return NaN'));
  expect(note?.closest('tr')?.previousElementSibling?.textContent).toContain('a + b');
  expect(parts('changes.mark').map((m) => m.textContent)).toEqual(['1 finding', 'not asked for']);
  expect(acts()).toEqual(['Fix all 3']); // the check and the two findings; no Merge over a failing check
  note?.querySelector<HTMLElement>('[data-part="side.review.note.dismiss"]')?.click();
  await until(() => acts()[0] === 'Fix all 2');
  expect(parts('changes.mark').map((m) => m.textContent)).toEqual(['not asked for']);
  part('side.review.fixAll')?.click();
  await until(() => p.reply() !== '');
  expect(p.reply()).toContain('expected 3, got -1');
  expect(p.reply()).toContain('renamed every helper');
  expect(p.reply()).not.toContain('negatives return NaN');
});

test('a_line_per_thing_the_worst_first_what_is_fine_folded_and_the_conversation_in_its_own', async () => {
  const p = await page({ pr: { number: 42 } });
  await until(() => line('check') !== null);
  expect(p.calls.find((c) => c.id === 'ship.details')?.args).toMatchObject({ session: 's1' });
  expect(part('side.review.head')?.textContent).toContain('Fix add in math.js');
  expect(part('side.pr.link')?.getAttribute('href')).toBe(PR.url);
  expect([...document.querySelectorAll('[data-kit="rv-line"]')].map((l) => l.getAttribute('data-tone'))).toEqual(['bad', 'wait', 'good', 'good']);
  expect(line('check')?.textContent).toContain('test (node 22) failed');
  // the two that passed are one line, opening to them
  expect(document.querySelectorAll('[data-kit="check-row"]').length).toBe(0);
  line('ok')?.querySelector('button')?.click();
  expect(document.querySelectorAll('[data-kit="check-row"]').length).toBe(2);
  // people and live threads; bots folded
  line('talk')?.querySelector('button')?.click();
  expect(line('talk')?.textContent).toContain('nit: spacing');
  expect(line('talk')?.textContent).not.toContain('Coverage 91%');
  part('side.pr.talk')?.querySelector<HTMLElement>('[data-kit="fold-row"]')?.click();
  expect(line('talk')?.textContent).toContain('Coverage 91%');
  // the folder's gone or never was: the PR's own files stand in
  expect(part('side.pr.files')?.textContent).toContain('math.js');
});

test('the_tasks_row_says_what_it_knows_before_github_answers_and_when_it_cannot', async () => {
  await page({ summary: { pr: { number: 42, url: PR.url, title: 'Fix add', state: 'OPEN', base: 'main', checks: { fail: 2, pending: 0, pass: 1 } } } }, { details: () => Promise.reject(new Error('offline')) });
  await until(() => line('failing') !== null);
  expect(part('side.review.head')?.textContent).toContain('Fix add');
  expect(line('failing')?.textContent).toContain('2 checks failing');
  expect(part('side.pr.skeleton')).toBeNull();
});

// audit E4: v1's Ask to fix (panel.js askToFix): the check's name, the PR, its link and the end of its log
test('fix_puts_the_failing_check_and_its_log_tail_in_the_reply_box_and_sends_nothing_audit_e4', async () => {
  const p = await page({ pr: { number: 42 } });
  await until(() => line('check') !== null);
  line('check')?.querySelector<HTMLElement>('[data-part="side.review.act"]')?.click();
  await until(() => p.reply() !== '');
  expect(p.calls.find((c) => c.id === 'ship.check_log')?.args).toMatchObject({ url: 'https://ci/1' });
  expect(p.reply()).toBe('The `test (node 22)` check failed on PR #42 (https://ci/1). Find out why, fix it and push.\n\n```\nFAIL math.test.js\n  expected 3, got -1\n```');
});

test('before_a_pr_the_foot_commits_or_opens_one', async () => {
  const p = await page({ title: 'Fix add', summary: WT }, { files: { 'math.js': false, 'util.js': true } });
  await until(() => part('side.review.foot') !== null);
  expect(part('side.review.head')?.textContent).toContain('2 files changed, no pull request yet');
  expect(part('side.review.head')?.textContent).toContain('wisp/fix-add, from main');
  expect(acts()).toEqual(['Commit', 'Open pull request']);
  part('side.review.open')?.click();
  expect(p.went.at(-1)).toMatchObject({ t: 'openOverlay', overlay: { id: 'ship.dialog' } });
  part('side.review.commit')?.click();
  part('panel.changes.commit')?.querySelector<HTMLElement>('[data-kit="cx-cm-go"]')?.click();
  await until(() => p.calls.some((c) => c.id === 'git.commit'));
  expect(p.calls.find((c) => c.id === 'git.commit')?.args).toMatchObject({ message: 'Fix add', all: true });
  expect(part('panel.changes.commit')).toBeNull();
});

test('merge_asks_first_and_a_working_agent_is_not_asked_to_fix', async () => {
  const clean: PrPanel = { ...PR, checkList: [{ name: 'lint', state: 'pass' }] };
  const p = await page({ pr: { number: 42 } }, { details: () => Promise.resolve([clean]) });
  await until(() => part('side.review.merge') !== null);
  part('side.review.merge')?.click();
  await until(() => part('side.pr.mergeAsk') !== null);
  expect(p.calls.some((c) => c.id === 'ship.merge')).toBe(false);
  part('side.pr.mergeAsk.ok')?.click();
  await until(() => p.calls.some((c) => c.id === 'ship.merge'));
});

test('nothing_is_offered_to_an_agent_at_work', async () => {
  await page({ pr: { number: 42 }, state: 'running' });
  await until(() => line('check') !== null);
  expect(line('check')?.querySelector('[data-part="side.review.act"]')).toBeNull();
  expect(acts()).toEqual([]);
});

test('a_review_of_an_older_head_or_another_pr_lists_nothing', () => {
  const row = { pr: { url: PR.url }, review: REVIEW };
  expect(reviewSection(row, PR.url)?.bugs.length).toBe(1);
  expect(reviewSection({ ...row, review: { ...REVIEW, current: false } }, PR.url)).toBeUndefined();
  expect(reviewSection(row, 'https://github.com/o/other/pull/1')).toBeUndefined();
  expect(reviewStand({ ...row, review: { ...REVIEW, current: false } }, PR.url)).toBe('stale');
  expect(reviewStand(row, 'https://github.com/o/other/pull/1')).toBe('other');
  expect(reviewStand({ pr: { url: PR.url } }, PR.url)).toBe('none');
});
