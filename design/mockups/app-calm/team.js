// Who does the work, where, how freely; goals and helpers. Example data.
const L = '../../../docs/assets/logos/';
export const LOGO = { 'Claude Code': ['claudecode-color'], Codex: ['codex-color'], Cursor: ['cursor', 1], OpenCode: ['opencode', 1] };
export const logo = (a) => { const [f, mono] = LOGO[a] || ['acp', 1]; return `<img class="lg ${mono ? 'mono' : ''}" src="${L}${f}.svg" alt="${a}" title="${a}" width="16" height="16">`; };
export const AGENTS = [['Claude Code', 'Opus 5.6', '62% of this week left'], ['Claude Code', 'Sonnet 5.6', '62% of this week left'], ['Codex', 'GPT-5.6', '81% of this week left'], ['Cursor', 'Composer 3', '40% of this month left'], ['OpenCode', 'Kimi K2', 'pay as you go']];
export const PLACES = [['This computer', '2 tasks working'], ['studio', 'free'], ['the grid', 'on all the time, even when this computer sleeps'], ['a new sandbox', 'nothing it does touches your computers']];
export const MODES = [['Plan', 'Reads and proposes, changes nothing'], ['Edits', 'Changes files, asks before other commands'], ['Full auto', 'Never asks']];
export const ON = { sdk: 'the grid', grid: 'studio', dep: 'the grid', vlist: 'studio' };
export const GOALS = {
  vlist: { x: 'the list scrolls at 60 fps with 5,000 rows and every test passes', round: 2, met: false, rounds: [['Round 1', '31 fps, 2 tests failed']], now: 'Round 2 is being worked on', judges: [['Codex', 'GPT-5.6', 'no', 'Scrolling fast still shows an empty band.'], ['Claude Code', 'Sonnet 5.6', 'yes', 'Smooth on my run, tests aside.']] },
  recon: { x: 'the reconnect test passes 200 times in a row', round: 1, met: true, rounds: [['Round 1', '200 of 200 passed']], judges: [] },
};
export const HELPERS = [
  { id: 'vh1', parent: 'vlist', step: 2, st: 'run', repo: 'wisp', agent: 'Codex', model: 'GPT-5.6', on: 'the grid', branch: 'virtual-list', t: '3m', title: 'Find why the test sees 41 rows', ask: 'list.test.tsx expects 40 rows and gets 41. Find out which row is extra. Don’t change anything.', now: 'Reading how the overscan is counted', plan: [['Ran the failing test', 'npm test -- list', 'expected 40, got 41'], ['Read how rows are counted', 'read packages/ui/src/virtual.ts']], at: 1, files: [] },
  { id: 'vh2', parent: 'vlist', step: 2, st: 'fin', repo: 'wisp', agent: 'Cursor', model: 'Composer 3', on: 'This computer', branch: 'virtual-list', t: '1m', took: '4 min', title: 'Measure scrolling on a phone', ask: 'Measure the frame rate while scrolling 5,000 rows on a phone.', res: '58 frames a second on a phone', body: ['Measured over 20 seconds of fast scrolling. The slowest frame took 24 ms.'], plan: [['Scrolled for 20 seconds', 'node bench/scroll.mjs', '58 fps']], at: 1, files: [] },
];
