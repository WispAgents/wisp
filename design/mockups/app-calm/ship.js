// Example pull requests, runs and pages the tasks carry. A check is [name, ok|run|fail|wait, time, the failing line].
export const CHECKS = ['lint', 'clippy', 'rust', 'node 22', 'node 24'];
const ok = (l) => l.map((n, i) => [n, 'ok', `${i + 1}m`]);
export const SHIP = {
  rate: { prs: [{ n: 213, repo: 'api', title: 'Limit /login to 5 tries a minute', checks: ok(['lint', 'test', 'build']), review: 'Reviewer: good to merge' }], runs: [] },
  vlist: { prs: [{ n: 1568, repo: 'wisp', title: 'The list draws only the rows on screen', checks: [['node 22', 'fail', '9m', 'list.test.tsx: expected 40 rows, got 41'], ['rust', 'ok', '8m'], ['node 24', 'ok', '9m'], ['clippy', 'ok', '3m'], ['lint', 'ok', '1m']], review: 'Reviewer: two things to fix' }, { n: 88, repo: 'docs', title: 'Say how long lists work', checks: ok(['build', 'links']), review: '' }], runs: [{ name: 'Preview deploy', st: 'ok', t: '2m' }] },
  hero: { prs: [], runs: [] },
};
export const EXTRA = [
  { id: 'vlist', st: 'run', repo: 'wisp', who: 0, agent: 'Claude Code', model: 'Opus 5.6', branch: 'virtual-list', t: '14m', title: 'Draw only the rows on screen', ask: 'The list draws all 5,000 rows. Draw only what is on screen.', now: 'Fixing the check that failed on #1568', plan: [['Drew only the visible rows', 'edit packages/ui/src/list.tsx', '48 lines'], ['Opened two pull requests', 'gh pr create', '#1568, #88'], ['Fix the check that failed', 'npm test -- list']], at: 2, files: [{ f: 'packages/ui/src/list.tsx', add: 48, del: 12, l: [['-', '<For each={rows()}>'], ['+', '<VirtualList rows={rows()} height={52}>']] }] },
  { id: 'hero', st: 'fin', page: 'localhost:5173/pricing', repo: 'web', who: 2, agent: 'Claude Code', model: 'Opus 5.6', branch: 'pricing', t: '3m', took: '8 min', title: 'Make the pricing page simpler', ask: 'The pricing page has too much on it. One plan per person, one per team.', res: 'The pricing page has two plans now', body: ['Five plans became two, and the comparison table is gone. The page is running, so you can look at it and point at what to change.'], plan: [['Read the page', 'read src/pricing.tsx', '310 lines'], ['Cut it to two plans', 'edit src/pricing.tsx', '92 lines']], at: 2, files: [{ f: 'src/pricing.tsx', add: 31, del: 214, l: [['-', '<PlanTable plans={all} />'], ['+', '<Plans one={solo} two={team} />']] }] },
];
