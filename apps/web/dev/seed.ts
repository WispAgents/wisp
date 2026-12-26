// The mock peer's data: what a real wisp holds after a week of use, shaped like the Rust store's rows
// (plugins/runtime/host/src/rows.rs) and v1's JSON (server/runner.js summarize, server/crew.js,
// server/machines.js, server/stuff.js). Deterministic: the same `now` gives the same rows, so
// screenshots and tests don't drift. `extra` adds plain sessions for a long list (5k for perf).

import type { PeerInfo, Topic } from '@wisp/protocol';
import { accountRows } from './mock-reads.ts';
import { SEED_ACCOUNTS } from './mock-cloud.ts';
import { THREAD_TASK, threadRows } from './mock-threads.ts';
import { MACHINES, machineRows } from './mock-machines.ts';
import { withChanged } from './mock-git.ts';

/** MOCK_BUSY=1: a busy machine (the machine chip in the top bar). */
const BUSY = typeof process !== 'undefined' && process.env['MOCK_BUSY'] === '1';

interface Row {
  e: string;
  id: string;
  v: unknown;
}

/** The harnesses Settings → Agents lists (wisp.accounts' topic), as v1's reference had them: Claude Code and Codex
 * with their own sign-in, opencode wanting a key, the others signed in. */
const HARNESS_ROWS: Row[] = [
  ...(
    [
      { id: 'claude', name: 'Claude Code', version: '9.9.9 (Fake Claude Code)', models: 4, signIn: 'cli', brand: 'Claude' },
      { id: 'codex', name: 'Codex', version: 'fake-codex 9.9.9', models: 2, signIn: 'cli', brand: 'Codex', provider: 'ChatGPT' },
      { id: 'opencode', name: 'opencode', version: '1.99.0', models: 2, signIn: 'key' },
      { id: 'cursor', name: 'Cursor', version: 'fake-cursor-agent 9.9.9', models: 2, signIn: 'none' },
      { id: 'antigravity', name: 'Antigravity', version: 'fake-agy 9.9.9', models: 2, signIn: 'cli' },
      { id: 'grok', name: 'Grok', version: 'fake-grok 9.9.9', models: 2, signIn: 'cli' },
      { id: 'copilot', name: 'Copilot', version: 'fake-copilot 9.9.9', models: 2, signIn: 'none' },
    ] as const
  ).map((h, ord) => ({
    e: 'accounts.harness',
    id: h.id,
    v: { ...h, ord, available: true, models: Array.from({ length: h.models }, (_, i) => ({ id: `${h.id}-m${i}`, label: `Model ${i + 1}` })) },
  })),
  // Antigravity and Grok signed in through their CLIs (v1's reference: "✓ Signed in · Sign out")
  ...(['antigravity', 'grok'] as const).map((agent) => ({ e: 'accounts.login', id: agent, v: { agent, account: '', state: 'done', signedIn: true } })),
  // what Ship it needs: git and the GitHub CLI, both installed
  { e: 'accounts.tool', id: 'git', v: { id: 'git', name: 'git', installed: true } },
  { e: 'accounts.tool', id: 'gh', v: { id: 'gh', name: 'GitHub CLI', installed: true } },
];

/** MOCK_HARNESSES=1 (ADR-0066): wisp.runtime's `harnesses` topic mid-detection: Claude Code, Codex and Copilot
 * answered, opencode, Cursor and Antigravity still checking (a hung CLI), Grok not on this machine. Off by default: the
 * picker then shows `runtime.agents`' answer and Settings → Agents wisp.accounts' rows (qa/parity.mjs's shots). */
const HARNESSES_MID = typeof process !== 'undefined' && process.env['MOCK_HARNESSES'] === '1';
const DETECT_ROWS: Row[] = (
  [
    ['claude', 'Claude Code', 'installed', '9.9.9 (Fake Claude Code)'],
    ['codex', 'Codex', 'installed', 'fake-codex 9.9.9'],
    ['opencode', 'opencode', 'checking', undefined],
    ['cursor', 'Cursor', 'checking', undefined],
    ['antigravity', 'Antigravity', 'checking', undefined],
    ['grok', 'Grok', 'missing', undefined],
    ['copilot', 'Copilot', 'installed', 'fake-copilot 9.9.9'],
  ] as const
).map(([id, name, state, version], ord) => ({
  e: 'runtime.harness',
  id,
  v: {
    id,
    ord,
    state,
    at: 0,
    agent: {
      id,
      name,
      available: state === 'installed',
      ...(version && { version }),
      ...(state === 'missing' && { setup: { tip: `Install the ${name} CLI and sign in, then re-check` } }),
      // Default names the model it runs, as each plugin reads its harness's config (UX 2026-11-18 #9): Claude Code's
      // settings, Codex's config.toml; the others can't tell, so they say Default
      models: state === 'installed' ? [{ id: '', label: 'Default', ...(id === 'claude' && { resolves: 'Opus' }), ...(id === 'codex' && { resolves: 'GPT-6.1-Sol' }) }, { id: `${id}-m0`, label: 'Model 1' }, { id: `${id}-m1`, label: 'Model 2' }] : [],
      efforts: [],
      delegates: false,
    },
  },
}));

/** Settings → Connectors (wisp.connectors' topic), as v1's reference had it: none added, two found in OpenCode and
 * Cursor's own configs, and the harnesses that take connectors per turn. */
const CONNECTOR_ROWS: Row[] = [
  { e: 'connectors.found', id: 'posthog', v: { name: 'posthog', from: ['OpenCode'], transport: 'remote', url: 'https://mcp.posthog.com/mcp' } },
  { e: 'connectors.found', id: 'unstyle', v: { name: 'unstyle', from: ['Cursor'], transport: 'local', command: 'npx', args: ['-y', 'unstyle-mcp'] } },
  { e: 'connectors.reach', id: 'this', v: { harnesses: ['claude', 'codex', 'copilot', 'opencode', 'grok'] } },
];

/** Settings → Worktrees (wisp.worktrees' topic), as v1's reference had it: four tasks' folders, one uncommitted
 * file each, 8 KB apiece, 91.7 GB free. */
const WORKTREE_ROWS: Row[] = [
  ...(
    [
      ['wt-login', 'Fix the login bug', 'wisp/fix-the-login-bug-784f69c2'],
      ['wt-docs', 'Write docs for the API', 'wisp/write-docs-for-the-api-e5a1b7d0'],
      ['wt-store', 'Refactor the store', 'wisp/refactor-the-store-3c9e0a14'],
      ['wt-tests', 'Make the tests pass', 'wisp/make-the-tests-pass-b28d6f51'],
    ] as const
  ).map(([id, title, branch]) => ({ e: 'worktrees.item', id, v: { id, title, project: 'wisp-repo-ZaGhoN', branch, status: 'dirty', only: 1, size: 8192, used_at: 0, clean_at: null } })),
  { e: 'worktrees.status', id: 'status', v: { size: 32768, disk: { free: 91.7 * 1024 ** 3, total: 494 * 1024 ** 3 }, looking: false, cleaning: null, last: null } },
];

/** The terminals a Mac offers (Settings → General → Take over in), In wisp first as in v1's reference. */
const TERMINALS = [
  { e: 'terminal.app', id: 'wisp', v: { id: 'wisp', label: 'In wisp' } },
  { e: 'terminal.app', id: 'terminal', v: { id: 'terminal', label: 'Terminal' } },
  { e: 'terminal.app', id: 'iterm', v: { id: 'iterm', label: 'iTerm' } },
  { e: 'terminal.app', id: 'custom', v: { id: 'custom', label: 'Custom command…' } },
];

export interface Seeded {
  topics: Map<Topic, Row[]>;
  plugins: PeerInfo['plugins'];
  words: readonly string[];
  turn(session: string, id: string, idx: number, prompt: string, at: number): unknown;
  presentation(): unknown;
}

const MIN = 60_000;
const HOUR = 60 * MIN;

interface Task {
  title: string;
  agent: 'claude' | 'codex' | 'opencode';
  state: 'running' | 'review' | 'done' | 'error';
  ago: number;
  cwd: string;
  prompt: string;
  answer: string;
  live?: string;
  unread?: boolean;
  archived?: boolean;
  turns?: number;
  branch?: string;
  /** it works in its own worktree (wisp.worktrees): Changes is git's diff of it; without, the edits wisp saw */
  worktree?: true;
  cost?: number;
  /** a crew member's job (body.ext["wisp.crew"]): a delegated one sits under its member in the phone's Crew section */
  crew?: { id: string; job: string; from?: { id: string; title: string } };
  /** a channel's mode cap (runtime's `capped` list field, F-chan-10) */
  capped?: 'plan' | 'edits';
  /** '': ran on the harness's Default (runtime's `model: ""`); else the agent's model */
  model?: string;
}

const TASKS: Task[] = [
  {
    title: 'Review the reconnect fix against the sync spec',
    agent: 'claude',
    state: 'running',
    ago: 3 * MIN,
    cwd: '~/code/wisp',
    prompt: 'Ada, check the reconnect fix against docs/sync.md and say what it misses.',
    answer: 'Reading the spec next to the diff.',
    live: 'Reading docs/sync.md',
    // handed out by the flaky-test task (s0001): its Team tab lists it (F-crew-11)
    crew: { id: 'crew:ada', job: 'delegated', from: { id: 's0001', title: 'Fix the flaky reconnect test in sync' } },
  },
  {
    title: 'Fix the flaky reconnect test in sync',
    agent: 'claude',
    state: 'running',
    ago: 1 * MIN,
    cwd: '~/code/wisp',
    prompt: 'The reconnect test in packages/sync fails one run in ten. Find out why and fix it at the root.',
    answer: 'Reading the test and the retry timer…',
    live: 'Running npm test -- sync',
    turns: 2,
    branch: 'fix/sync-reconnect',
    cost: 0.42,
  },
  {
    title: 'Add rate limiting to /login',
    agent: 'claude',
    state: 'review',
    ago: 12 * MIN,
    cwd: '~/code/api',
    prompt: 'Add a sliding-window rate limit to /login: 5 attempts per minute per IP.',
    answer: 'Added a sliding-window limiter to /login. Five attempts per minute per IP, then 429 with Retry-After. Tests cover the window edge and X-Forwarded-For.',
    unread: true,
    turns: 3,
    branch: 'feat/login-limit',
    worktree: true,
    cost: 1.18,
  },
  {
    title: 'Why is the list query slow on 5k sessions?',
    agent: 'codex',
    state: 'review',
    ago: 40 * MIN,
    cwd: '~/code/wisp',
    prompt: 'List query takes 40 ms on 5k sessions. Profile it and tell me what to change.',
    answer: 'The list query sorts in JS after reading every row. An index on (archived, updated_at) and a LIMIT bring it to 1.8 ms.',
    turns: 1,
    cost: 0.31,
  },
  {
    title: 'Ship the settings redesign',
    agent: 'claude',
    state: 'done',
    ago: 3 * HOUR,
    cwd: '~/code/wisp',
    prompt: 'Commit the settings redesign, open a PR and merge it once CI is green.',
    answer: 'Merged #812 into main. CI passed on Node 22 and 24.',
    turns: 4,
    branch: 'feat/settings-v2',
    cost: 2.05,
  },
  {
    title: 'Migrate the grid box image to Debian 13',
    agent: 'opencode',
    state: 'error',
    ago: 5 * HOUR,
    cwd: '~/code/grid',
    prompt: 'Move the box image from Debian 12 to 13 and keep gVisor working.',
    answer: 'The build failed: runsc 2025-10 does not start on the 6.12 kernel. Pinning runsc 2026-02 fixes it, but I need you to approve the kernel change.',
    turns: 2,
    cost: 0.88,
  },
  {
    title: 'Write the onboarding email copy',
    agent: 'claude',
    state: 'done',
    ago: 26 * HOUR,
    cwd: '~/notes',
    prompt: 'Three short onboarding emails for new grid users. Plain words, one action each.',
    answer: 'Three emails: Welcome (open your first task), Day 2 (add your laptop), Day 7 (invite a teammate). Each under 90 words.',
    turns: 1,
    cost: 0.12,
  },
  {
    title: 'Review PR #806: virtual list measuring',
    agent: 'codex',
    state: 'review',
    ago: 2 * HOUR,
    cwd: '~/code/wisp',
    prompt: 'Review PR #806 and leave comments where it reads layout after writing.',
    answer: 'Two places read offsetHeight after a write in the same frame (VirtualList.tsx:88 and :141). Suggested batching both into the ResizeObserver callback.',
    turns: 1,
    cost: 0.27,
  },
  {
    title: 'Bump the Android app to SDK 36',
    agent: 'claude',
    state: 'running',
    ago: 4 * MIN,
    cwd: '~/code/wisp/mobile',
    prompt: 'Update targetSdk to 36 and fix whatever breaks.',
    answer: 'Updating Gradle and the manifest…',
    live: 'Running ./gradlew assembleDebug',
    turns: 1,
    cost: 0.19,
  },
  {
    title: 'Archive: old Electron notes',
    agent: 'claude',
    state: 'done',
    ago: 9 * 24 * HOUR,
    cwd: '~/notes',
    prompt: 'Summarise why we dropped Electron.',
    answer: 'Tauri: 36 MB vs 180 MB, one Rust shell, no Node in the app.',
    archived: true,
    turns: 1,
    cost: 0.04,
  },
  {
    title: 'A very long task title that goes on and on to check that the row truncates with an ellipsis and never wraps onto a second line in the list',
    agent: 'claude',
    state: 'review',
    ago: 7 * HOUR,
    cwd: '~/code/wisp',
    prompt: 'Check long titles.',
    answer: 'They truncate.',
    turns: 1,
  },
  {
    // started from a Slack thread: held at Edits until you lift it (F-chan-10)
    title: 'Bump the retry limit the #ops thread asked for',
    agent: 'claude',
    state: 'review',
    ago: 8 * HOUR,
    cwd: '~/code/api',
    prompt: 'From #ops: the webhook retry limit is too low, raise it to 8.',
    answer: 'Raised the webhook retry limit to 8 in config/retry.ts. The test for the backoff cap still passes.',
    turns: 1,
    cost: 0.09,
    capped: 'edits',
  },
];

const WORDS =
  'I read the test and the retry timer. The flake comes from a timer that fires after the stream closes, so the second connect sees a stale cursor. The fix clears the timer in the scope that owns the stream, and the test now waits on the welcome instead of a fixed delay. I ran it 200 times with no failure.'.split(
    ' ',
  );

export const PRESENTATION = {
  v: 1,
  dropped: [],
  blocks: [
    {
      type: 'hero',
      title: 'Reconnect test fixed',
      topic: 'Flaky reconnect test',
      summary: 'A retry timer outlived its stream. It now belongs to the stream scope; 200 runs, no failure.',
      status: 'done',
    },
    {
      type: 'steps',
      title: 'What I did',
      items: [
        { title: 'Reproduced', detail: '1 in 9 runs failed locally', status: 'done' },
        { title: 'Found the timer', detail: 'peers.ts retry fired after dispose', status: 'done' },
        { title: 'Moved it into the scope', status: 'done' },
        { title: 'Ran it 200 times', status: 'done' },
      ],
    },
    { type: 'diff', file: 'packages/client/src/peers.ts', before: 'setTimeout(() => feed(p, { kind: "open" }), delay);', after: 'p.scope.timeout(delay, () => feed(p, { kind: "open" }));' },
    { type: 'tests', command: 'npm test -- sync', passed: 48, failed: 0, skipped: 2, durationMs: 4100 },
    {
      type: 'files',
      items: [
        { path: 'packages/client/src/peers.ts', change: 'modified', note: 'retry belongs to the scope' },
        { path: 'packages/client/test/peers.test.ts', change: 'modified', note: 'waits on welcome' },
      ],
    },
    { type: 'callout', tone: 'info', title: 'Assumption', text: 'The 15 s heartbeat stays; only the retry moved.' },
    { type: 'actions', items: [{ label: 'Commit and open a PR', reply: 'Commit this and open a PR' }] },
  ],
};

const PLUGINS: PeerInfo['plugins'] = [
  {
    id: 'wisp.runtime',
    version: '1.0.0-alpha.1',
    commands: [
      'runtime.create',
      'runtime.followUp',
      'runtime.stop',
      'runtime.rename',
      'runtime.retitle',
      'runtime.archive',
      'runtime.markRead',
      'runtime.setState',
      'runtime.delete',
      'runtime.rerun',
      'runtime.fork',
      'runtime.rewind',
      'runtime.setMode',
      'runtime.setAgent',
      'runtime.forLater',
      'goal.set',
      'ship.open',
      'checkpoint.restore',
    ],
    topics: ['list', 'session:*'],
    blocks: ['hero', 'steps', 'diff', 'tests', 'files', 'callout', 'actions'],
  },
  { id: 'wisp.settings', version: '1.0.0-alpha.1', commands: ['settings.set'], topics: ['config'], blocks: [] },
  { id: 'wisp.threads', version: '1.0.0-alpha.1', commands: ['threads.notes', 'threads.notesUpdate', 'threads.revisions', 'threads.health', 'threads.freshBrief', 'threads.fresh'], topics: [], blocks: [] },
  { id: 'wisp.crew', version: '1.0.0-alpha.1', commands: [], topics: ['crew'], blocks: [] },
  { id: 'wisp.machines', version: '1.0.0-alpha.1', commands: [], topics: ['machines'], blocks: [] },
  { id: 'wisp.stuff', version: '1.0.0-alpha.1', commands: ['stuff.delete', 'stuff.remove'], topics: ['stuff'], blocks: [] },
];

const MODEL: Record<Task['agent'], string> = { claude: 'claude-opus-5-5', codex: 'gpt-5.5-codex', opencode: 'anthropic/claude-sonnet-5-5' };

function turnRow(session: string, id: string, idx: number, prompt: string, at: number, answer = '', status = 'running', agent: Task['agent'] = 'claude'): unknown {
  const done = status === 'done';
  const body = {
    id,
    session_id: session,
    idx,
    prompt,
    agent,
    model: MODEL[agent],
    effort: 'high',
    mode: 'auto',
    attachments: [],
    status,
    started_at: at,
    n_events: 4,
    is_error: status === 'error',
    ext: {},
    ...(answer && { text: answer }),
    ...(done && { presentation: PRESENTATION, ended_at: at + 2 * MIN, stats: { cost_usd: 0.42, input_tokens: 18200, output_tokens: 2100, ms: 96000 } }),
  };
  return { id, session_id: session, idx, status, started_at: at, ended_at: status === 'running' ? null : at + 2 * MIN, prompt, answer, body };
}

function sessionRow(peer: string, i: number, t: Task, now: number): { id: string; v: Record<string, unknown> } {
  const id = `${peer}:s${String(i).padStart(4, '0')}`;
  const at = now - t.ago;
  const status = t.state === 'running' ? 'running' : t.state === 'error' ? 'blocked' : 'done';
  return {
    id,
    v: {
      id,
      parent_id: null,
      title: t.title,
      state: t.state,
      agent: t.agent,
      archived: t.archived === true,
      unread: t.unread === true,
      created_at: at - (t.turns ?? 1) * 20 * MIN,
      updated_at: at,
      rev: 1,
      summary: {
        status,
        turnCount: t.turns ?? 1,
        queued: 0,
        preview: t.answer.slice(0, 90),
        live: t.live ?? '',
        // runtime's row: when the last run started and ended (a running one since `ago`, one that's back took 2 minutes)
        ...(t.state === 'running' ? { startedAt: at } : { startedAt: at - 2 * MIN, endedAt: at }),
        cwd: t.cwd,
        // the runtime's row names its repo's folder (Manage projects counts by it, audit C1)
        project: t.cwd.split('/').pop() ?? '',
        model: t.model ?? MODEL[t.agent],
        mode: t.capped ?? 'auto',
        ...(t.capped && { capped: t.capped }),
        forLater: false,
        ...(t.cost !== undefined && { costUsd: t.cost }),
        ...(t.branch && { branch: t.branch }),
        ...(t.worktree && { worktree: { path: `${t.cwd}-${t.branch?.replace(/\W+/g, '-') ?? 'task'}`, branch: t.branch ?? '', base: 'main' } }),
      },
      body: { cwd: t.cwd, dirs: [], queue_held: false, tags: [], ext: t.crew ? { 'wisp.crew': t.crew } : {} },
    },
  };
}

function events(sid: string, turnId: string, t: Task, at: number): unknown[] {
  const list = [
    { kind: 'thinking', body: { kind: 'thinking', text: 'Looking at where this starts.' } },
    { kind: 'tool', body: { kind: 'tool', tool: 'read', label: `Read ${t.cwd}/README.md`, file: 'README.md' } },
    { kind: 'tool', body: { kind: 'tool', tool: 'bash', label: 'npm test', detail: '48 passed' } },
    { kind: 'text', body: { kind: 'text', text: t.answer } },
  ];
  return list.map((e, i) => ({ session_id: sid, seq: i + 1, turn_id: turnId, t: at + i * 1000, ...e }));
}

const CREW = [
  { id: 'crew:ada', name: 'Ada', role: 'Reviewer', agent: 'claude', color: 'violet', skills: ['review', 'tests'], status: 'idle', jobs: 12 },
  { id: 'crew:linus', name: 'Linus', role: 'Release manager', agent: 'codex', color: 'teal', skills: ['ship', 'changelog'], status: 'working', jobs: 31 },
  { id: 'crew:grace', name: 'Grace', role: 'On call', agent: 'claude', color: 'amber', skills: ['logs', 'grid'], status: 'idle', jobs: 4 },
  // two more, so the phone's Crew section folds the quiet ones into a row of faces (F-crew-16)
  { id: 'crew:hopper', name: 'Hopper', role: 'Docs writer', agent: 'claude', color: 'rose', skills: ['docs'], status: 'idle', jobs: 2 },
  { id: 'crew:turing', name: 'Turing', role: 'Bench watcher', agent: 'codex', color: 'sky', skills: ['bench'], status: 'idle', jobs: 1, paused: true },
];

// Ada's kit and what her delegated job proposed for it (F-crew-10, F-crew-19): the member page's Skills and
// instructions, and the offer under that job in her thread
const ADA_KIT = {
  kit: [
    { id: 'k0agents01', kind: 'rules', name: 'AGENTS.md', body: '- Run the tests before you report.\n- Never push to main.', on: true },
    { id: 'k0review01', kind: 'skill', name: 'review-sync', description: 'Reviewing a change to the sync protocol against docs/sync.md.', body: '1. Read docs/sync.md.\n2. Diff the change.', on: true },
    { id: 'k0flaky001', kind: 'skill', name: 'flaky-tests', description: 'A test that fails only some of the time.', body: '1. Run it 50 times.', on: false },
  ],
  notebook: 'The reconnect test is flaky on macOS.',
  offers: [
    {
      id: 'o0ada0001',
      state: 'open',
      files: [
        { kind: 'skill', name: 'reconnect-check', description: 'Checking a reconnect fix: cursors, resume, the outbox.', body: '1. Kill the socket mid-patch.\n2. Check the cursor resumes.' },
        { kind: 'rules', name: 'AGENTS.md', body: '- Run the tests before you report.\n- Read docs/sync.md before any sync change.' },
      ],
    },
  ],
};

const STUFF = [
  { id: 'st1', kind: 'doc', title: 'wisp v2 rewrite plan', path: '~/.wisp/stuff/r9-wisp-rewrite-plan.md', size: 98_000 },
  { id: 'st2', kind: 'app', title: 'Token budget dashboard', path: '~/.wisp/stuff/budget/index.html', size: 14_000 },
  { id: 'st3', kind: 'image', title: 'Settings, phone, dark', path: '~/.wisp/stuff/settings-390-dark.png', size: 220_000 },
];

/** What went into a first request (ADR-0208), as runtime merges it: a real Claude Code 2.1.345 run's init, `/context`
 *  and first usage, its lists cut short. */
const SAMPLE_CONTEXT = {
  total: 37_134,
  estimate: 25_900,
  window: 400_000,
  model: 'claude-opus-5-5',
  version: '2.1.345',
  mode: 'auto',
  deferred: 100_200,
  categories: [
    { id: 'system', label: 'System prompt', tokens: 3500 },
    { id: 'tools', label: 'System tools', tokens: 1300 },
    { id: 'mcp', label: 'MCP tools', tokens: 723 },
    { id: 'mcpInstructions', label: 'MCP server instructions', tokens: 784 },
    { id: 'agents', label: 'Custom agents', tokens: 60 },
    { id: 'files', label: 'Memory files', tokens: 8800 },
    { id: 'skills', label: 'Skills', tokens: 9900 },
    { id: 'message', label: 'Messages', tokens: 823 },
  ],
  files: [
    { path: '/Users/ada/code/wisp/CLAUDE.md', kind: 'project', tokens: 182 },
    { path: '/Users/ada/code/wisp/AGENTS.md', kind: 'project', tokens: 5500 },
    { path: '/Users/ada/.claude/projects/-Users-ada-code-wisp/memory/MEMORY.md', kind: 'memory', tokens: 3100 },
  ],
  mcp: [
    { name: 'wisp', status: 'connected', tools: 41 },
    { name: 'claude.ai Claude Docs', status: 'connected', tools: 8 },
    { name: 'claude.ai Google Drive', status: 'needs-auth' },
    { name: 'posthog', status: 'failed' },
  ],
  skills: [
    { name: 'deploy-wisp-grid', source: 'user', tokens: 110 },
    { name: 'add-plugin', source: 'project', tokens: 60 },
    { name: 'change-a-contract', source: 'project', tokens: 55 },
    { name: 'record-decision', source: 'project', tokens: 48 },
  ],
  agents: [{ name: 'Explore' }, { name: 'general-purpose' }, { name: 'Plan' }, { name: 'posthog:error-analyzer', source: 'plugin', tokens: 60 }],
  tools: ['Bash', 'Edit', 'Read', 'Write', 'Glob', 'Grep', 'WebFetch', 'WebSearch', 'Task', 'TodoWrite', 'NotebookEdit', 'Skill'],
};

function sessionTopic(peer: string, i: number, t: Task, now: number): { list: Row; own: Row[] } {
  const s = sessionRow(peer, i, t, now);
  const own: Row[] = [{ e: 'session', id: s.id, v: s.v }];
  const n = t.turns ?? 1;
  for (let k = 0; k < n; k++) {
    const tid = `${s.id}:t${k + 1}`;
    const last = k === n - 1;
    const status = last && t.state === 'running' ? 'running' : last && t.state === 'error' ? 'error' : 'done';
    const row = turnRow(s.id, tid, k, k === 0 ? t.prompt : 'Keep going.', now - t.ago - (n - k) * 10 * MIN, last ? t.answer : 'Done that.', status, t.agent) as { body: { ext: Record<string, unknown> } };
    // the first task's first turn with what went into it (ADR-0208: `runtime.contextPeek` on), from a real Claude run
    if (i === 0 && k === 0) row.body.ext['wisp.runtime'] = { context: SAMPLE_CONTEXT };
    own.push({ e: 'turn', id: tid, v: row });
  }
  own.push({ e: 'event', id: s.id, v: events(s.id, `${s.id}:t${n}`, t, now - t.ago - 2 * MIN) });
  return { list: { e: 'session', id: s.id, v: s.v }, own };
}

/** `res`: the flaky-test task (s0001) as This computer sees it, for its Resources line and card: its run's processes (the
 *  agent, a test run, a watcher), a dev server it left running, its folder with build output, and the commands it ran
 *  (runtime's run steps: the command in `detail`, what it does in `label`). */
function withRes(topics: Map<Topic, Row[]>, now: number): void {
  const GB = 1024 ** 3;
  const MB = 1024 ** 2;
  const id = 's0001';
  const p = (pid: number, command: string, rss: number, cpu: number, ago: number, root = false): Record<string, unknown> => ({ pid, command, rss, cpu, since: now - ago, root });
  topics.set('plugin:wisp.machine:snapshot', [
    {
      e: 'machine.snapshot',
      id: 'this',
      v: {
        id: 'this',
        at: now,
        platform: 'darwin',
        mem: { total: 24 * GB, freePct: 48, pressure: null, per: 'footprint' },
        cpu: { pct: 31, cores: 10 },
        disk: { free: 212 * GB, total: 926 * GB, worktrees: 38 * GB, reclaimable: 0 },
        wisp: { rss: 210 * MB, cpu: 1.2 },
        guard: { held: null, why: null, floor: 15, ceiling: 200, maxRuns: 8, runs: 2, pausedUntil: 0, battery: null },
        tasks: [
          {
            id,
            title: 'Fix the flaky reconnect test in sync',
            crew: null,
            rss: 1.6 * GB,
            cpu: 142.5,
            procs: 4,
            worktreeBytes: 3.4 * GB,
            list: [
              p(48211, '/usr/local/bin/node node_modules/.bin/vitest run packages/sync --repeat 50', 820 * MB, 96.4, 2 * MIN),
              p(48102, '/Users/ada/.local/bin/claude --output-format stream-json --verbose', 540 * MB, 12.1, 9 * MIN, true),
              p(48230, '/usr/local/bin/node node_modules/esbuild/bin/esbuild --service=0.25.0 --ping', 190 * MB, 33.8, 2 * MIN),
              p(48190, 'tsc -b --watch packages/sync', 88 * MB, 0.2, 6 * MIN),
            ],
          },
        ],
        crew: [],
        leftovers: [{ pid: 47011, command: '/usr/local/bin/node node_modules/.bin/vite --port 5199', rss: 310 * MB, cpu: 0.4, task: id, since: now - 41 * MIN }],
        leftover_groups: [],
        history: [],
        reclaim: [],
        folders: [{ id, bytes: 3.4 * GB, build: 2.7 * GB, busy: true }],
      },
    },
  ]);
  const own = topics.get(`session:${id}`);
  const ev = own?.find((r) => r.e === 'event');
  if (!ev || !Array.isArray(ev.v)) return;
  const turnId = (ev.v[0] as { turn_id?: string } | undefined)?.turn_id ?? `${id}:t1`;
  const runs: [string, string, number, number | null][] = [
    ['Run the sync tests', 'npm test -- packages/sync', 8 * MIN, 41_000],
    ['Show the retry timer', 'git log -p --follow packages/sync/src/retry.ts | head -200', 7 * MIN, 900],
    ['Start the type checker', 'tsc -b --watch packages/sync', 6 * MIN, 2_400],
    ['Run the reconnect test 50 times', 'npx vitest run packages/sync --repeat 50', 2 * MIN, null],
  ];
  const base = 100;
  ev.v = [
    ...(ev.v as unknown[]),
    ...runs.map(([label, detail, ago, took], i) => ({ session_id: id, seq: base + i, turn_id: turnId, t: now - ago, kind: 'tool', body: { kind: 'tool', tool: 'run', label, detail, ...(took !== null && { outAt: now - ago + took }) } })),
  ];
}

function withMedia(topics: Map<Topic, Row[]>): void {
  for (const rows of topics.values()) {
    const turn = rows.find((r) => r.e === 'turn' && (r.v as { body?: { presentation?: unknown } }).body?.presentation);
    if (!turn) continue;
    const v = turn.v as { body: Record<string, unknown> };
    v.body = { ...v.body, attachments: MEDIA_ATTACHMENTS, presentation: { ...PRESENTATION, blocks: [PRESENTATION.blocks[0], ...MEDIA_BLOCKS, ...PRESENTATION.blocks.slice(1)] } };
    return;
  }
}

/** `ask`: the first finished task's latest answer ends in a question with options (the `question` block, Needs your
 *  call); its turn edited two files and its PR #812 passed its checks (the side panel's Changes 2 and #812 ✓) */
function withAsk(topics: Map<Topic, Row[]>, list: Row[]): void {
  for (const [topic, rows] of topics) {
    const turn = rows.filter((r) => r.e === 'turn').at(-1);
    const v0 = turn?.v as { status?: string; body?: { presentation?: unknown } } | undefined;
    if (!turn || v0?.status !== 'done' || !v0.body?.presentation) continue;
    const v = turn.v as { body: Record<string, unknown> };
    const question = { type: 'question', question: 'Which way should the retry go?', options: [{ label: 'Keep it in the scope', detail: 'what this change does' }, { label: 'Drop the retry', detail: 'the stream reconnects itself' }, { label: 'Back off exponentially' }] };
    // the figures its footer says, as runtime sends them (camelCase)
    const at = Number((turn.v as { started_at?: number }).started_at ?? 0);
    const stats = { costUsd: 0.93, inputTokens: 6000, outputTokens: 623, ms: 149_000 };
    const changes = [
      { file: 'packages/client/src/peers.ts', op: 'modify', beforeFile: 'setTimeout(() => feed(p, { kind: "open" }), delay);\n', edits: [{ before: 'setTimeout(() => feed(p, { kind: "open" }), delay);', after: 'p.scope.timeout(delay, () => feed(p, { kind: "open" }));' }] },
      { file: 'packages/client/test/peers.test.ts', op: 'modify', beforeFile: 'await sleep(50);\n', edits: [{ before: 'await sleep(50);', after: 'await welcome(peer);' }] },
    ];
    v.body = { ...v.body, endedAt: at + 149_000, stats, changes, presentation: { ...PRESENTATION, blocks: [...PRESENTATION.blocks.filter((b) => b.type !== 'actions'), question] } };
    const id = topic.slice(topic.indexOf(':') + 1);
    const pr = { number: 812, url: 'https://github.com/WispAgents/wisp/pull/812', title: 'Keep the retry in the stream scope', state: 'OPEN', checks: { pass: 3, fail: 0, pending: 0 } };
    for (const r of [...rows.filter((x) => x.e === 'session'), ...list.filter((x) => x.e === 'session' && x.id.endsWith(`:${id}`))]) {
      const sv = r.v as { summary?: Record<string, unknown> };
      sv.summary = { ...sv.summary, pr };
    }
    return;
  }
}

/** `risk`: on top of `ask`'s PR #812, the task has PR #44 attached in another repo; Settings → Merge risk is on and
 *  Codex judged both heads: #812 low, #44 high (the PR row's worst-of button, each chip's word, the PR pane, Merge's
 *  red confirm; ADR-0143), and its review by another vendor found a bug and a change nobody asked for (TRY-36). */
function withRisk(topics: Map<Topic, Row[]>, list: Row[], now: number): void {
  withAsk(topics, list);
  const own = { number: 812, url: 'https://github.com/WispAgents/wisp/pull/812', head: 'a1b2c3', branch: 'feat/login-limit', base: 'main', title: 'Keep the retry in the stream scope', state: 'OPEN', checks: { pass: 3, fail: 0, pending: 0 } };
  const lib = { number: 44, url: 'https://github.com/WispAgents/sync-lib/pull/44', head: 'd4e5f6', branch: 'drop-cursor', base: 'main', title: 'Drop the legacy cursor column', state: 'OPEN', checks: { pass: 2, fail: 0, pending: 0 } };
  const by = { agent: 'codex', model: '' };
  const risk = [
    { url: own.url, repo: 'wisp', number: 812, head: own.head, status: 'done', level: 'low', score: 18, summary: 'A scoped retry in one client file, covered by its test.', reasons: ['packages/client/src/peers.ts: the timer moves into the peer scope, nothing else changes', 'packages/client/test/peers.test.ts covers the reconnect'], by, at: now - 4 * MIN, current: true },
    { url: lib.url, repo: 'sync-lib', number: 44, head: lib.head, status: 'done', level: 'high', score: 81, summary: 'A migration drops a column old clients still read.', reasons: ['migrations/0042_drop_cursor.sql drops sessions.cursor with no backfill', 'clients before 1.4 read cursor on resume: they lose their place', 'no down migration: hard to revert'], by, at: now - 3 * MIN, current: true },
  ];
  // the review by another vendor of #812's head (TRY-36): a bug, and a change nobody asked for in its own group
  const review = {
    status: 'done', head: own.head, current: true, by: { agent: 'codex', model: 'gpt-6.2' }, at: now - 5 * MIN,
    summary: 'The retry is scoped right; one missed case, and a rename the task didn\'t need.',
    findings: [
      { severity: 'high', file: 'packages/client/src/peers.ts', line: 88, text: 'A close during the backoff wait leaves the timer armed: clear it in the scope\'s dispose.' },
      { severity: 'medium', file: 'packages/client/src/util.ts', text: 'Renamed every helper from snake_case to camelCase: not part of the retry fix.', unasked: true },
    ],
  };
  for (const r of [...list.filter((x) => x.e === 'session'), ...[...topics.values()].flat().filter((x) => x.e === 'session')]) {
    const sv = r.v as { summary?: Record<string, unknown> };
    if (!sv.summary?.['pr']) continue;
    sv.summary = { ...sv.summary, pr: own, prs: [{ repo: 'sync-lib', pr: lib }], riskOn: true, risk, review };
  }
}

/** `runs` (ADR-0176): `ask`'s task follows three GitHub Actions runs: the release it waits on, running (its jobs part done,
 *  waking on), a deploy that failed at `npm publish`, and a docs build that passed (folded); its answer links the release:
 *  the Runs card under the PR card, the row's chip, the link's live chip, the phone's dock. */
function withRuns(topics: Map<Topic, Row[]>, list: Row[], now: number): void {
  withAsk(topics, list);
  const iso = (ago: number): string => new Date(now - ago).toISOString();
  const repo = 'WispAgents/wisp';
  const url = (id: number): string => `https://github.com/${repo}/actions/runs/${id}`;
  const job = (id: number, name: string, status: string, conclusion: string, from: number, to?: number, failedStep?: string) => ({
    id, name, status, conclusion, startedAt: from ? iso(from) : '', completedAt: to !== undefined ? iso(to) : '', url: `${url(4821000)}/job/${id}`, ...(failedStep && { failedStep }),
  });
  const base = { repo, attempt: 1, event: 'push', branch: 'main', sha: 'a1b2c3d4e5f6', woke: 0, checkedAt: now };
  const release = {
    ...base, id: 4821000, number: 4821, workflow: 'Release', title: 'chore: release 2.4.0 (#1360)', url: url(4821000), status: 'in_progress', conclusion: '',
    createdAt: iso(253_000), startedAt: iso(252_000), updatedAt: iso(5_000), wake: true, attachedAt: now - 250_000,
    jobs: [
      job(1, 'build', 'completed', 'success', 252_000, 190_000),
      job(2, 'test (22)', 'completed', 'success', 190_000, 30_000),
      job(3, 'test (24)', 'completed', 'success', 190_000, 32_000),
      job(4, 'publish-npm', 'in_progress', '', 31_000),
      job(5, 'github-release', 'queued', '', 0),
      job(6, 'tap', 'queued', '', 0),
    ],
  };
  const deploy = {
    ...base, id: 4819000, number: 4819, workflow: 'Deploy site to Cloudflare Pages', title: 'docs: the Runs card', url: url(4819000), status: 'completed', conclusion: 'failure',
    createdAt: iso(900_000), startedAt: iso(898_000), updatedAt: iso(500_000), wake: true, woke: 1, attachedAt: now - 900_000,
    jobs: [job(11, 'build', 'completed', 'success', 898_000, 700_000), job(12, 'upload', 'completed', 'failure', 700_000, 500_000, 'wrangler deploy')],
  };
  const docs = {
    ...base, id: 4818000, number: 4818, workflow: 'Docs', title: 'docs: the Runs card', url: url(4818000), status: 'completed', conclusion: 'success',
    createdAt: iso(1_000_000), startedAt: iso(999_000), updatedAt: iso(889_000), wake: false, attachedAt: now - 1_000_000,
    jobs: [job(21, 'build', 'completed', 'success', 999_000, 889_000)],
  };
  // the PR's own checks, as wisp's `pr` workflow names them: `pr · run #2870` (never `pr #2870` under PR #812), the
  // called jobs without their shared `quick / `, and `full` (skipped without ci:full) saying skipped, not 0s
  const pr = {
    ...base, id: 2870000, number: 2870, workflow: 'pr', title: 'fix(ui): the Runs card', event: 'pull_request', branch: 'fix/runs-card', url: url(2870000), status: 'in_progress', conclusion: '',
    createdAt: iso(274_000), startedAt: iso(272_000), updatedAt: iso(5_000), wake: true, attachedAt: now - 60_000,
    jobs: [
      job(31, 'affected set (report only)', 'in_progress', '', 154_000),
      job(32, 'quick / lint', 'in_progress', '', 272_000),
      job(33, 'quick / clippy (ubuntu-latest)', 'in_progress', '', 17_000),
      job(34, 'quick / rust (ubuntu-latest)', 'in_progress', '', 9_000),
      job(35, 'quick / node (ubuntu-latest, node 22)', 'in_progress', '', 38_000),
      job(36, 'quick / node (ubuntu-latest, node 24)', 'in_progress', '', 272_000),
      job(37, 'quick / server budgets', 'in_progress', '', 272_000),
      job(38, 'full', 'completed', 'skipped', 272_000, 272_000),
    ],
  };
  for (const [topic, rows] of topics) {
    const id = topic.slice(topic.indexOf(':') + 1);
    const own = [...rows.filter((x) => x.e === 'session'), ...list.filter((x) => x.e === 'session' && x.id.endsWith(`:${id}`))];
    if (!own.some((r) => (r.v as { summary?: Record<string, unknown> }).summary?.['pr'])) continue;
    for (const r of own) {
      const sv = r.v as { summary?: Record<string, unknown> };
      sv.summary = { ...sv.summary, runs: [pr, release, deploy, docs] };
    }
    const turn = rows.filter((r) => r.e === 'turn').at(-1);
    const v = turn?.v as { body?: Record<string, unknown> } | undefined;
    const pres = v?.body?.['presentation'] as { blocks?: unknown[] } | undefined;
    if (v?.body && pres?.blocks) {
      const md = { type: 'markdown', text: `Merged #812. The release is running: ${url(4821000)}. I'll pick it up when it ends.` };
      v.body = { ...v.body, presentation: { ...pres, blocks: [pres.blocks[0], md, ...pres.blocks.slice(1)] } };
    }
    return;
  }
}

/** `prlink` (ADR-0145): `risk`'s task without the risk row, whose latest prompt pasted its two PRs' links (and one the
 *  task doesn't have), and whose answer names them: the prompt's and the answer's PR links read as live chips. */
function withPrLink(topics: Map<Topic, Row[]>, list: Row[], now: number): void {
  withRisk(topics, list, now);
  const own = 'https://github.com/WispAgents/wisp/pull/812';
  const lib = 'https://github.com/WispAgents/sync-lib/pull/44/files';
  for (const r of [...list.filter((x) => x.e === 'session'), ...[...topics.values()].flat().filter((x) => x.e === 'session')]) {
    const sv = r.v as { summary?: Record<string, unknown> };
    if (!sv.summary?.['riskOn']) continue;
    const prs = (sv.summary['prs'] as { repo: string; pr: Record<string, unknown> }[]).map((x) => ({ ...x, pr: { ...x.pr, checks: { pass: 5, fail: 1, pending: 1 } } }));
    sv.summary = { ...sv.summary, riskOn: false, risk: [], prs };
  }
  for (const rows of topics.values()) {
    const turn = rows.filter((r) => r.e === 'turn').at(-1);
    const v = turn?.v as { prompt?: string; body?: Record<string, unknown> } | undefined;
    const pres = v?.body?.['presentation'] as { blocks?: unknown[] } | undefined;
    if (!v?.body || !pres?.blocks?.some((b) => (b as { type?: string }).type === 'question')) continue;
    const prompt = `Check ${own} against ${lib} before we merge, and see if https://github.com/WispAgents/wisp/pull/799 already fixed it.`;
    v.prompt = prompt;
    v.body = { ...v.body, prompt };
    const md = { type: 'markdown', text: `[#812](${own}) keeps the retry in the stream scope. It needs ${lib.replace('/files', '')} first: that PR drops the cursor column the retry reads. https://github.com/WispAgents/wisp/pull/799 touched another path.` };
    v.body = { ...v.body, presentation: { ...pres, blocks: [pres.blocks[0], md, ...pres.blocks.slice(1)] } };
    return;
  }
}

/** `firstRun`: no tasks yet (New task's first-run launcher, F-comp-35); the rest of the seed as it is. */
/**
 * `computers`: a second computer, Studio (its own mock peer at /api/peer/studio), listed on this one's machines, and one
 * project here (`wisp`, a repo with an origin), to run a task over there (v1 places.js; New task's Run on, Rerun…).
 */
export const STUDIO = 'studio';
export const COMPUTERS_PROJECT = { id: 'local:wisp', name: 'wisp', path: '/Users/me/code/wisp', color: 'violet' };

/** `media`: the first finished task's answer shows two pictures and a video (the viewer, Copy, Show in folder; the
 *  mock serves each at /api/sessions/<id>/file as a drawn SVG, the video as a missing file), and its prompt went out
 *  with a screenshot and a log (MEDIA_ATTACHMENTS: the mock serves each upload at /api/uploads/<id>). */
export const MEDIA_BLOCKS = [
  { type: 'image', path: 'shots/before.png', caption: 'Before: the retry fires after dispose' },
  { type: 'image', path: '/tmp/after.png', caption: 'After: 200 runs, no failure' },
  { type: 'video', path: 'shots/run.mp4', caption: 'The run' },
];

/** `env`: the worktree task's first turn changed `.env.local` and `src/config.ts` (F-page-41: Changes masks the .env).
 *  Changes is git's diff in a worktree only (side-panel audit 2026-11-19), so the edits go to the task that has one. */
export const MEDIA_ATTACHMENTS = [
  { id: 'up-shot', name: 'Screenshot 2026-11-21 at 12.04.png', mime: 'image/png', size: 182044 },
  { id: 'up-log', name: 'retry.log', mime: 'text/plain', size: 4120 },
];

export const ENV_CHANGES = [
  { file: '.env.local', op: 'modify', beforeFile: 'API_URL=https://api.dev.example\nSTRIPE_KEY=sk_test_51Hb0rk\n# local only\nDEBUG=\n', edits: [{ before: 'sk_test_51Hb0rk', after: 'sk_test_77Qx2m' }] },
  { file: 'src/config.ts', op: 'modify', beforeFile: "export const retries = 2;\nexport const timeout = 5000;\n", edits: [{ before: 'retries = 2', after: 'retries = 3' }] },
];

function withEnv(topics: Map<Topic, Row[]>): void {
  // the task with a worktree (Add rate limiting): Changes is git's diff there, and the head's Changes +n −n says it
  const all = [...topics.values()];
  const inWorktree = all.filter((rows) => rows.some((r) => r.e === 'session' && (r.v as { summary?: { worktree?: unknown } }).summary?.worktree));
  for (const rows of [...inWorktree, ...all]) {
    const turn = rows.find((r) => r.e === 'turn');
    if (!turn) continue;
    const v = turn.v as { body: Record<string, unknown> };
    v.body = { ...v.body, changes: ENV_CHANGES };
    return;
  }
}

/** A lead's usage (v1 #785): its own numbers, two subagents (one on Codex: another plan), the server's sum and how
 * full its context is, as wisp.runtime puts them on the row (usage_row.rs). */
/** `vendorDown` (ADR-0168): Codex fails on four tasks in the last 20 minutes, three at capacity and one with a 503, while
 * its plan has room: the server's rows say `stuck`, so Home's card leads Needs you. */
function withVendorDown(peer: string, now: number, list: Row[], topics: Map<Topic, Row[]>, at: number): void {
  const stuck: [string, string, number][] = [
    ['Fix the flaky upload test', 'capacity', 19],
    ['Port the billing page', 'capacity', 12],
    ['Bump the deps', 'server', 7],
    ['Write the API docs', 'capacity', 2],
  ];
  stuck.forEach(([title, why, ago], i) => {
    const t: Task = { title, agent: 'codex', state: 'error', ago: ago * MIN, cwd: '~/code/wisp', prompt: title, answer: why === 'server' ? 'unexpected status 503 Service Unavailable' : 'ERROR: Selected model is at capacity. Please try a different model.', unread: true, model: 'gpt-5.5-codex' };
    const made = sessionTopic(peer, at + i, t, now);
    ((made.list.v as { summary: Record<string, unknown> }).summary)['stuck'] = why;
    list.push(made.list);
    topics.set(`session:${made.list.id.slice(made.list.id.indexOf(':') + 1)}` as Topic, made.own);
  });
}

function withUsage(list: Row[]): void {
  const done = list.filter((r) => (r.v as { summary: { status: string } }).summary.status === 'done');
  const [lead, sub] = done;
  if (!lead || !sub) return;
  const v = lead.v as { summary: Record<string, unknown> };
  const bare = (id: string): string => id.slice(id.indexOf(':') + 1);
  v.summary = {
    ...v.summary,
    tokens: 912_000,
    plan: { seven_day: 0.04, five_hour: 0.18 },
    planOn: ['claude default'],
    context: { tokens: 170_000, window: 200_000 },
    subUsage: [
      { id: bare(sub.id), name: 'tester', title: String((sub.v as { title: string }).title), agent: 'claude', tokens: 288_000, plan: { seven_day: 0.02, five_hour: 0.03 } },
      { id: 'gone', name: 'reviewer', title: 'Review the diff', agent: 'codex', tokens: 41_000, plan: { seven_day: 0.1 }, samePlan: false },
    ],
    usage: { tokens: 1_241_000, plan: { seven_day: 0.06, five_hour: 0.21 } },
  };
}

/** `crew`: the crew at work, for the phone's stories (ADR-0065 step 13b): Grace asks you something (her ring red, the
 *  task page's answers in her story), Linus works (green), Hopper has a report you haven't read (accent), Ada works on
 *  her delegated review and has an older report, Hopper and Turing (paused) are otherwise idle. Rows as runtime sends
 *  them: the ask under `body.ext["wisp.runtime"].ask`, the job under `body.ext["wisp.crew"]`. */
function withCrew(peer: string, now: number, list: Row[], topics: Map<Topic, Row[]>, at: number, setup = false): void {
  const job = (i: number, t: Task, patch?: (v: Record<string, unknown>) => void): void => {
    const r = sessionTopic(peer, at + i, t, now);
    for (const row of [r.list, ...r.own.filter((x) => x.e === 'session')]) patch?.(row.v as Record<string, unknown>);
    list.push(r.list);
    topics.set(`session:${r.list.id.slice(r.list.id.indexOf(':') + 1)}`, r.own);
  };
  const asks = (question: string, options: string[]) => (v: Record<string, unknown>): void => {
    const body = v['body'] as { ext: Record<string, unknown> };
    v['state'] = 'waiting';
    v['summary'] = { ...(v['summary'] as object), status: 'waiting', question, live: '' };
    v['body'] = { ...body, ext: { ...body.ext, 'wisp.runtime': { ask: { id: 'ask-1', question, options } } } };
  };
  job(0, { title: 'Bump to 0.61.0', agent: 'claude', state: 'running', ago: 6 * MIN, cwd: '~/code/wisp', prompt: 'Cut 0.61.0: changelog, version bump, tag.', answer: 'CHANGELOG has 18 entries; main green for 24 h.', crew: { id: 'crew:grace', job: 'task' } }, asks('Merge #812 and tag 0.61.0?', ['Yes', 'No']));
  job(1, { title: 'Phone Tasks polish', agent: 'codex', state: 'running', ago: 2 * MIN, cwd: '~/code/wisp', prompt: 'Polish the phone Tasks screen against v1.', answer: 'Comparing v1 and v2.', live: 'Comparing v1 and v2 at 390 px', crew: { id: 'crew:linus', job: 'task' } });
  job(2, { title: 'Competitor matrix', agent: 'claude', state: 'review', ago: 20 * MIN, cwd: '~/code/wisp', prompt: 'Compare the six tools we track.', answer: 'Report ready: 6 tools compared. Paseo added a queue; nobody has a ledger.', unread: true, crew: { id: 'crew:hopper', job: 'checkin' } });
  // `setup`: Ada's job asks to add a connector, as runtime puts a setup card on its task (ADR-0113)
  if (setup) {
    const headline = 'Ada wants to add the connector “linear”: runs npx -y @linear/mcp';
    const lines = ['Every task will start it, on this computer.', 'needs LINEAR_API_KEY from you'];
    job(4, { title: 'Triage the Linear backlog', agent: 'claude', state: 'running', ago: 3 * MIN, cwd: '~/code/wisp', prompt: 'Triage the Linear backlog: label and size each issue.', answer: 'I need the Linear connector to read the issues.', crew: { id: 'crew:ada', job: 'task' } }, (v) => {
      asks([headline, ...lines].join('\n'), ['Allow', 'Deny'])(v);
      const ext = (v['body'] as { ext: Record<string, Record<string, Record<string, unknown>>> }).ext;
      const ask = ext['wisp.runtime']?.['ask'];
      if (ask) ask['setup'] = { command: 'connectors.agent.add', headline, lines, commands: ['npx -y @linear/mcp'], action: 'add the connector “linear”', full: JSON.stringify({ name: 'linear', command: 'npx', args: ['-y', '@linear/mcp'], env: ['LINEAR_API_KEY'], transport: 'local' }, null, 2) };
    });
  }
  job(3, { title: 'Review PR #806', agent: 'claude', state: 'done', ago: 26 * HOUR, cwd: '~/code/wisp', prompt: 'Review PR #806.', answer: 'PR #806: 2 layout reads after writes; fixed.', crew: { id: 'crew:ada', job: 'task' } });
}

/** `team`: the flaky-test task (s0001) leads a team of three (v1 team.js teamLiveHtml, F-crew-11): Ada's review runs here
 *  (TASKS' first), Hopper's notes came back 2m 30s after they started, and Linus's job runs on Studio (`farJob`, Studio's
 *  own mock peer): its row comes from that peer, so its Team row shows Studio's chip. */
const LEAD = { id: 's0001', title: 'Fix the flaky reconnect test in sync' };
function withTeam(peer: string, now: number, list: Row[], topics: Map<Topic, Row[]>, at: number): void {
  const r = sessionTopic(peer, at, { title: 'Hopper · Job', agent: 'claude', state: 'review', ago: 4 * MIN, cwd: '~/code/wisp', prompt: 'Write up the retry timer for docs/sync.md.', answer: 'Documented the retry timer and its jitter in docs/sync.md.', crew: { id: 'crew:hopper', job: 'delegated', from: LEAD } }, now);
  for (const row of [r.list, ...r.own.filter((x) => x.e === 'session')]) {
    const v = row.v as { summary: Record<string, unknown> };
    v.summary = { ...v.summary, startedAt: now - 4 * MIN - 150_000, endedAt: now - 4 * MIN };
  }
  list.push(r.list);
  topics.set(`session:${r.list.id.slice(r.list.id.indexOf(':') + 1)}`, r.own);
}
function withFarJob(peer: string, now: number, list: Row[], topics: Map<Topic, Row[]>): void {
  const r = sessionTopic(peer, 0, { title: 'Linus · Job', agent: 'codex', state: 'running', ago: 47_000, cwd: '~/code/wisp', prompt: 'Run the sync suite on the Linux box.', answer: 'Running the suite.', live: 'Running the sync suite on Linux', crew: { id: 'crew:linus', job: 'delegated', from: LEAD } }, now);
  list.push(r.list);
  topics.set(`session:${r.list.id.slice(r.list.id.indexOf(':') + 1)}`, r.own);
}

/** `subs`: the flaky-test task (s0001) delegated three subagents (wisp's `delegate`: their `parent_id` is it), on three
 *  harnesses, one asking, one working, one done: its row's fork pill says 3 and unfolds them, and the three fit under
 *  it in a 900 px window (the site's screenshots, owner 2026-12-11). */
function withSubs(peer: string, now: number, list: Row[], topics: Map<Topic, Row[]>, at: number): void {
  const subs: Task[] = [
    { title: 'Sign and package the macOS build', agent: 'claude', state: 'review', ago: 2 * MIN, cwd: '~/code/wisp', prompt: 'Sign and package the macOS app.', answer: 'Needs your OK to use the signing key.', unread: true },
    { title: 'Audit the retry timer’s jitter', agent: 'codex', state: 'running', ago: 60_000, cwd: '~/code/wisp', prompt: 'Audit the retry jitter.', answer: 'Reading.', live: 'Reading packages/sync/src/retry.ts' },
    { title: 'Check the fix on a cold start', agent: 'opencode', state: 'done', ago: 5 * MIN, cwd: '~/code/wisp', prompt: 'Check a cold start.', answer: 'Cold start reconnects in 180 ms.' },
  ];
  subs.forEach((t, i) => {
    const r = sessionTopic(peer, at + i, t, now);
    for (const row of [r.list, ...r.own.filter((x) => x.e === 'session')]) (row.v as { parent_id: string | null }).parent_id = `${peer}:${LEAD.id}`;
    list.push(r.list);
    topics.set(`session:${r.list.id.slice(r.list.id.indexOf(':') + 1)}`, r.own);
  });
}

/** `checkIns`: a task that opened a PR and waits on its CI through check-ins it scheduled for itself (resume_later):
 *  two done, the third running, the next one scheduled (wisp.later's mirror), then the strip (the owner's pick C). */
function withCheckIns(peer: string, now: number, list: Row[], topics: Map<Topic, Row[]>, at: number): void {
  const t: Task = {
    title: 'Merge the login rate limit once CI is green',
    agent: 'claude',
    state: 'running',
    ago: 50 * MIN,
    cwd: '~/code/api',
    prompt: 'Add a rate limit to /login, open a PR and merge it once CI is green.',
    answer: 'PR #1502 is open. CI takes about 15 min; I scheduled a check-in.',
    live: 'Running gh pr checks 1502',
    turns: 1,
  };
  const r = sessionTopic(peer, at, t, now);
  const sid = r.list.id;
  const first = r.own.find((x) => x.e === 'turn')?.v as { status: string; body: { status: string; presentation?: unknown } };
  first.status = 'done';
  first.body.status = 'done';
  first.body.presentation = { v: 1, blocks: [{ type: 'hero', title: 'PR #1502 is open', status: 'partial' }, { type: 'markdown', text: t.answer }] };
  const start = now - 50 * MIN;
  const note = (set: number, due: number, late = 0): string =>
    `(wisp: this is the follow-up you scheduled at ${clockOf(set)} for ${clockOf(due)}. Carry on from where this conversation left off.${late ? ` It was due at ${clockOf(due)} but wisp wasn't running then, so it's ${late} min late: check the current state before you act on anything you saw before.` : ''})`;
  const checks = [
    { text: 'Check CI on #1502; merge on green.', set: start, due: start + 15 * MIN, ran: start + 15 * MIN, hero: '2 of 3 checks green', status: 'done' },
    { text: 'Check CI on #1502 again.', set: start + 16 * MIN, due: start + 31 * MIN, ran: start + 38 * MIN, hero: 'node 24 still running', status: 'done', late: 7 },
    { text: 'Check CI; merge if green.', set: start + 39 * MIN, due: start + 49 * MIN, ran: start + 49 * MIN, hero: '', status: 'running' },
  ];
  checks.forEach((c, k) => {
    const id = `${sid}:c${k + 1}`;
    const row = turnRow(sid, id, k + 1, `${note(c.set, c.due, c.late ?? 0)}\n\n${c.text}`, c.ran, c.hero ? `${c.hero}. Next check-in in 15 min.` : '', c.status, 'claude') as {
      body: { by?: string; ext: Record<string, unknown>; presentation?: { v?: number; blocks: unknown[] } };
    };
    row.body.by = 'later';
    row.body.ext['wisp.later'] = { checkIn: { by: 'agent', setAt: c.set, at: c.due, text: c.text, waitingOn: 'CI on #1502', ...(c.late && { late: true }) } };
    if (c.hero) row.body.presentation = { v: 1, blocks: [{ type: 'hero', title: c.hero, status: 'info' }, { type: 'markdown', text: `${c.hero}. Next check-in in 15 min.` }] };
    r.own.push({ e: 'turn', id, v: row });
  });
  // the next one the agent scheduled, as wisp.later mirrors it on the task's row
  for (const row of [r.list, ...r.own.filter((x) => x.e === 'session')]) {
    const v = row.v as { body?: { ext?: Record<string, unknown> } };
    v.body = { ...(v.body ?? {}), ext: { ...(v.body?.ext ?? {}), 'wisp.later': { later: [{ id: 'l-next', at: now + 14 * MIN, text: 'Merge if CI is green.', by: 'agent', setAt: now - MIN, waitingOn: 'CI on #1502' }] } } };
  }
  list.push(r.list);
  topics.set(`session:${sid.slice(sid.indexOf(':') + 1)}` as Topic, r.own);
}

/** "01:26", the note's clock (later's `clock`, local time). */
const clockOf = (at: number): string => new Date(at).toTimeString().slice(0, 5);

/** `multi`: the flaky-test task (s0001) also works in ~/code/api (runtime.create's `dirs`), and the seed's folders are
 *  projects: its row's badge stacks api's behind wisp's, the list's api filter shows it, its page names both. */
const MULTI_PROJECTS = [
  { id: 'local:wisp', name: 'wisp', path: '~/code/wisp', color: 'violet' },
  { id: 'local:api', name: 'api', path: '~/code/api', color: 'teal' },
  { id: 'local:grid', name: 'grid', path: '~/code/grid', color: 'amber' },
];
function withMulti(list: Row[], topics: Map<Topic, Row[]>): void {
  const also = (row: Row): void => {
    const v = row.v as { body?: { dirs?: string[] } };
    if (v.body) v.body.dirs = ['~/code/api'];
  };
  for (const row of list) if (row.id.endsWith(`:${LEAD.id}`)) also(row);
  for (const row of topics.get(`session:${LEAD.id}` as Topic) ?? []) if (row.e === 'session') also(row);
}

/** A factory run (ADR-0114) at its review station, round 2 of 3: the run's task carries wisp.factory's line on its row
 * (`factory`), so its header and reply box say "Factory · default" and the reply box has no harness chip (rule 14). */
function withFactory(peer: string, now: number, list: Row[], topics: Map<Topic, Row[]>, at: number): void {
  const t: Task = {
    title: 'Rate-limit the signup form',
    agent: 'claude',
    state: 'running',
    ago: 12 * MIN,
    cwd: '~/code/wisp',
    prompt: 'Rate-limit the signup form: 5 attempts a minute per IP.',
    answer: 'Spec approved; build done; review round 2 of 3.',
    turns: 1,
  };
  const r = sessionTopic(peer, at, t, now);
  const st = (id: string, state: string, round: number, output: string) => ({ id, state, round, tasks: [], output, why: '' });
  const factory = {
    name: 'default',
    state: 'running',
    station: 'review',
    round: 2,
    max: 3,
    stations: [st('spec', 'done', 1, 'A sliding window per IP.'), st('build', 'done', 2, '3 files changed'), st('checks', 'done', 2, '48 passed'), st('review', 'running', 2, ''), st('ship', 'waiting', 0, '')],
    why: '',
  };
  for (const row of [r.list, ...r.own.filter((x) => x.e === 'session')]) {
    const v = row.v as { summary: Record<string, unknown> };
    v.summary = { ...v.summary, factory };
  }
  list.push(r.list);
  topics.set(`session:${r.list.id.slice(r.list.id.indexOf(':') + 1)}`, r.own);
}

/** Try it two ways (F-comp-31, ADR-0056): one task run twice on Claude Code, run B with Skills off, both done; the
 * rows carry runtime's trial link (group.rs) as the peer sends it, so Compare runs says what differed. */
function withTrial(peer: string, now: number, list: Row[], topics: Map<Topic, Row[]>, at: number): void {
  const base: Task = {
    title: 'Speed up the session list query',
    agent: 'claude',
    state: 'review',
    ago: 40 * MIN,
    cwd: '~/code/wisp',
    prompt: 'The session list query takes 30 ms on 5k sessions. Get it under 5 ms.',
    answer: 'Added a covering index on (archived, updated_at); the query runs in 2.1 ms on 5k sessions.',
    turns: 1,
    cost: 0.61,
  };
  const runs = [
    sessionTopic(peer, at, base, now),
    sessionTopic(peer, at + 1, { ...base, ago: 38 * MIN, cost: 0.44, answer: 'Rewrote the query to read the summary column only and added an index; 3.4 ms on 5k sessions.' }, now),
  ];
  const ids = runs.map((r) => r.list.id.slice(r.list.id.indexOf(':') + 1));
  const differs = [{ key: 'skills', values: ['on', 'off'] }];
  runs.forEach((r, run) => {
    for (const row of [r.list, ...r.own.filter((x) => x.e === 'session')]) {
      const v = row.v as { summary: Record<string, unknown> };
      v.summary = { ...v.summary, groupId: 'g-trial', trial: { group: 'g-trial', run, runs: ids, differs, kept: null }, ...(run === 1 && { variant: { skills: 'off' } }) };
    }
    list.push(r.list);
    topics.set(`session:${ids[run] ?? ''}`, r.own);
  });
}

/** The `sandbox.launch` rows of ?seed=sandbox, one per state the list and the launch page draw. */
function sandboxLaunches(now: number): Row[] {
  const launch = (id: string, title: string, state: string, step: string, ago: number, error: string | null = null): Row => ({
    e: 'sandbox.launch',
    id,
    v: { id, title, state, step, error, at: now - ago, agent: 'claude', peer: null, task: null, setup: null },
  });
  return [
    launch('sbx-1', 'Fix the login rate limit', 'preparing', 'copy', 20_000),
    launch('sbx-2', 'Profile the list query', 'signin', 'start', 2 * MIN),
    launch('sbx-3', 'Bump the Android SDK', 'failed', 'copy', 6 * MIN, 'the box ran out of disk while copying'),
  ];
}

export function seed(o: { peer: string; now: number; extra: number; harnesses?: boolean; firstRun?: boolean; computers?: boolean; media?: boolean; ask?: boolean; risk?: boolean; prlink?: boolean; runs?: boolean; env?: boolean; usage?: boolean; vendorDown?: boolean; trial?: boolean; cloud?: boolean; crew?: boolean; setup?: boolean; team?: boolean; farJob?: boolean; factory?: boolean; sandbox?: boolean; machines?: boolean; res?: boolean; subs?: boolean; multi?: boolean; checkIns?: boolean }): Seeded {
  const topics = new Map<Topic, Row[]>();
  const list: Row[] = [];
  (o.firstRun ? [] : TASKS).forEach((t, i) => {
    const s = sessionTopic(o.peer, i, t, o.now);
    list.push(s.list);
    topics.set(`session:${s.list.id.slice(s.list.id.indexOf(':') + 1)}`, s.own); // the bare id, as the client subscribes
  });
  for (let i = 0; i < o.extra; i++) {
    const t: Task = {
      title: `Background task ${i + 1}: tidy module ${i % 97}`,
      agent: i % 3 === 0 ? 'codex' : 'claude',
      state: i % 11 === 0 ? 'running' : 'done',
      ago: (i + 30) * 7 * MIN,
      cwd: '~/code/wisp',
      prompt: 'Tidy it.',
      answer: 'Tidied.',
    };
    const s = sessionTopic(o.peer, TASKS.length + i, t, o.now);
    list.push(s.list);
    topics.set(`session:${s.list.id.slice(s.list.id.indexOf(':') + 1)}`, s.own); // the bare id, as the client subscribes
  }
  if (o.res && !o.firstRun) withRes(topics, o.now);
  // with the harnesses topic: a task that ran on Claude Code's Default (`model: ""`), named as its Default runs (QA r10 #2)
  if (o.harnesses && !o.firstRun) {
    const t: Task = { title: 'Greeting', agent: 'claude', state: 'done', ago: 50 * MIN, cwd: '~/code/wisp', prompt: 'Say hi.', answer: 'Hi.', model: '' };
    const s = sessionTopic(o.peer, TASKS.length + o.extra + 40, t, o.now);
    list.push(s.list);
    topics.set(`session:${s.list.id.slice(s.list.id.indexOf(':') + 1)}`, s.own);
  }
  // long threads (ADR-0079): one task's Notes, revisions and a Worn health, for its Thread tab
  topics.get(`session:${THREAD_TASK}`)?.push(...threadRows(o.now));
  if (o.media) withMedia(topics);
  if (o.ask) withAsk(topics, list);
  if (o.risk) withRisk(topics, list, o.now);
  if (o.prlink) withPrLink(topics, list, o.now);
  if (o.runs) withRuns(topics, list, o.now);
  if (o.env) withEnv(topics);
  if (o.usage) withUsage(list);
  if (o.vendorDown) withVendorDown(o.peer, o.now, list, topics, TASKS.length + o.extra + 20);
  if (o.trial) withTrial(o.peer, o.now, list, topics, TASKS.length + o.extra);
  if (o.crew) withCrew(o.peer, o.now, list, topics, TASKS.length + o.extra + 2, o.setup === true);
  if (o.team) withTeam(o.peer, o.now, list, topics, TASKS.length + o.extra + 8);
  if (o.farJob) withFarJob(o.peer, o.now, list, topics);
  if (o.factory) withFactory(o.peer, o.now, list, topics, TASKS.length + o.extra + 12);
  if (o.subs) withSubs(o.peer, o.now, list, topics, TASKS.length + o.extra + 14);
  if (o.multi) withMulti(list, topics);
  if (o.checkIns) withCheckIns(o.peer, o.now, list, topics, TASKS.length + o.extra + 18);
  topics.set('list', list);
  // three `/sandbox` launches on top of the list (?seed=sandbox): one comes up, one waits for Claude's sign-in, one failed
  if (o.sandbox) topics.set('plugin:wisp.sandbox:launches', sandboxLaunches(o.now));
  topics.set('config', [
    { e: 'setting', id: 'shell.theme', v: { key: 'shell.theme', value: 'system', locked_by: null } },
    { e: 'setting', id: 'defaults.agent', v: { key: 'defaults.agent', value: 'claude', locked_by: null } },
    // the token dashboard pinned on Home (wisp.stuff's panes setting)
    { e: 'setting', id: 'stuff.panes', v: { key: 'stuff.panes', value: 'st2@home,st2@task', locked_by: null } },
    ...(o.vendorDown ? [{ e: 'setting', id: 'runtime.vendorDown', v: { key: 'runtime.vendorDown', value: true, locked_by: null } }] : []),
    ...TERMINALS,
    ...(o.computers ? [{ e: 'project', id: COMPUTERS_PROJECT.id, v: COMPUTERS_PROJECT }] : []),
    ...(o.multi ? MULTI_PROJECTS.map((v) => ({ e: 'project', id: v.id, v })) : []),
  ]);
  // two accounts on Claude Code, Codex's own one (fromV1 adds none, so qa/parity.mjs's shots don't change)
  topics.set('plugin:wisp.accounts:harnesses', [...HARNESS_ROWS, ...accountRows(o.now)]);
  // the runtime's harnesses topic (ADR-0066), as a real wisp serves it: MOCK_HARNESSES=1, or a test's `harnesses`
  if (HARNESSES_MID || o.harnesses) topics.set('plugin:wisp.runtime:harnesses', DETECT_ROWS);
  topics.set('plugin:wisp.connectors:list', CONNECTOR_ROWS);
  topics.set('plugin:wisp.worktrees:worktrees', WORKTREE_ROWS);
  // usage stats off by the environment, as on v1's QA box (DO_NOT_TRACK)
  // the machine guard's reading, as v1's QA box showed it (Settings → Usage → Machine load: Now)
  topics.set('plugin:wisp.machine:load', LOAD_ROWS);
  topics.set('plugin:wisp.router:view', ROUTER_ROWS);
  topics.set('plugin:wisp.telemetry:state', [{ e: 'telemetry.state', id: 'this', v: { on: false, setting: true, blocked: true, feedback: true } }]);
  // signed in to wisp Cloud (?seed=cloud): Settings → Cloud's account, API keys and My shares (grid-client view.rs's row)
  if (o.cloud)
    topics.set('plugin:wisp.grid-client:cloud', [
      { e: 'grid-client.cloud', id: 'this', v: { signedIn: true, grid: 'https://grid.trywisp.dev', handle: 'ada', machine: '', computer: { on: false, state: 'off', label: '', url: '', error: '' }, signin: null, accounts: SEED_ACCOUNTS.map((a) => ({ ...a })) } },
    ]);
  // MOCK_UPDATE=2.1.0: a newer wisp is out (the top bar's Update pill, Settings → Updates); no release feed is read
  const latest = typeof process === 'undefined' ? undefined : process.env['MOCK_UPDATE'];
  if (latest) topics.set('plugin:wisp.update:state', [{ e: 'update.state', id: 'update', v: { id: 'update', body: { current: '1.0.0-alpha.1', latest, available: true, method: 'global', channel: 'stable', status: 'idle', error: null, enabled: true, command: 'npm install -g wisp-agents@latest', checked_at: o.now, checking: false, running: 1 } } }]); // as the store syncs it: the state under `body` (B6)
  topics.set(
    'crew',
    // joined in the seed's order (the rail and the crew list keep joining order: createdAt)
    CREW.map((c, i) => ({ e: 'crew_member', id: c.id, v: { createdAt: o.now - (CREW.length - i) * 86_400_000, ...(c.id === 'crew:ada' ? { ...c, ...ADA_KIT, offers: ADA_KIT.offers.map((x) => ({ ...x, job: `${o.peer}:s0000`, at: o.now - 2 * MIN })) } : c) } })),
  );
  topics.set('machines', [
    ...MACHINES.map((m) => ({ e: 'machine', id: m.id, v: { ...m, addedAt: o.now - 30 * 24 * HOUR } })),
    // Studio as wisp.machines keeps a peer (`machines_peer`): the app adds it as a peer of its own
    ...(o.computers ? [{ e: 'machines_peer', id: `${o.peer}:${STUDIO}`, v: { id: `${o.peer}:${STUDIO}`, body: { peer: STUDIO, name: 'Studio' } } }] : []),
    // `machines` (POST /__mock/reset?seed=machines): the Machines dialog's rows as wisp.machines writes them, one machine
    // in each state it draws (online with an update, asleep, can't connect)
    ...(o.machines ? machineRows(o.peer, o.now) : []),
  ]);
  topics.set(
    'stuff',
    // wisp.stuff's rows (its UI reads `stuff.item`): name, when, who kept it; the dashboard may read and start tasks
    STUFF.map((s, i) => ({
      e: 'stuff.item',
      id: s.id,
      v: {
        ...s,
        name: s.path.slice(s.path.lastIndexOf('/') + 1),
        at: o.now - (i + 1) * 5 * HOUR,
        by: 'you',
        ...(s.kind === 'app' && { uses: ['tasks:read', 'tasks:write'], allowed: ['tasks:read', 'tasks:write'], rev: 1 }),
      },
    })),
  );
  // the head's Changes +n −n, as wisp.ship counts it onto the row (summary.changed)
  withChanged(topics as Map<string, { e: string; id: string; v: unknown }[]>);
  return {
    topics,
    plugins: PLUGINS,
    words: WORDS,
    turn: (session, id, idx, prompt, at) => turnRow(session, id, idx, prompt, at),
    presentation: () => PRESENTATION,
  };
}

// ---------- Replaying v1's reference data (design/v1-reference/seed.json) ----------
// qa/parity.mjs starts the mock with MOCK_SEED=<seed.json>: vite-mock.ts reads the file and hands its
// JSON here, and the mock's clock starts at `captured`. The rows carry v1's exact strings (titles,
// the temp repo's name and paths, branches) and times, so a screen renders what v1 rendered.

interface V1Turn {
  id: string;
  prompt: string;
  agent: string;
  model: string;
  mode: string;
  startedAt: number;
  endedAt?: number | null;
  status: string;
  presentation?: unknown;
  stats?: unknown;
  checkpoint?: unknown;
  changes?: unknown;
  activity?: { t: number; kind: string; label?: string; detail?: string; file?: string }[];
  [k: string]: unknown;
}

interface V1Summary {
  id: string;
  title: string;
  agent: string;
  cwd: string;
  model: string;
  state: string;
  unread: boolean;
  archived: boolean;
  createdAt: number;
  updatedAt: number;
  status: string;
  preview: string;
  live: string;
  [k: string]: unknown;
}

export interface V1Seed {
  captured: string;
  list: V1Summary[];
  sessions: Record<string, { turns?: V1Turn[]; worktree?: unknown; [k: string]: unknown }>;
  crew: { id: string; [k: string]: unknown }[];
  config: { projects?: { id: string; [k: string]: unknown }[]; [k: string]: unknown };
}

const V1_STATE: Record<string, Task['state']> = { running: 'running', review: 'review', done: 'done', error: 'error', waiting: 'review' };

/** The capture time of a v1 seed: the mock's clock starts there. */
export const v1Captured = (v1: V1Seed): number => Date.parse(v1.captured);

/** The files each task changed (its turns' changes): v1 lists two open tasks of one project that
 * change the same file as overlapping (web/js/features/overlaps.js), oldest first. */
function overlaps(v1: V1Seed, peer: string): Map<string, { id: string; files: string[]; conflicts: string[] }[]> {
  const files = new Map<string, Set<string>>();
  for (const s of v1.list) files.set(s.id, new Set((v1.sessions[s.id]?.turns ?? []).flatMap((t) => ((t.changes as { file: string }[] | undefined) ?? []).map((c) => c.file))));
  const byAge = [...v1.list].filter((s) => !s.archived).sort((a, b) => a.createdAt - b.createdAt);
  const out = new Map<string, { id: string; files: string[]; conflicts: string[] }[]>();
  for (const s of byAge) {
    const mine = files.get(s.id) ?? new Set<string>();
    const with_ = byAge
      .filter((o) => o.id !== s.id && o['projectId'] === s['projectId'])
      .map((o) => ({ id: `${peer}:${o.id}`, files: [...(files.get(o.id) ?? [])].filter((f) => mine.has(f)), conflicts: [] as string[] }));
    out.set(
      s.id,
      with_.filter((o) => o.files.length > 0),
    );
  }
  return out;
}

const LOAD_ROWS: Row[] = [
  // MOCK_BUSY=1: the machine is busy (CPU over its ceiling, automations held): the top bar's machine chip shows
  { e: 'machine.load', id: 'this', v: { at: 0, platform: 'darwin', mem_free_pct: BUSY ? 21 : 71, cpu: BUSY ? 357 : 50, runs: BUSY ? 3 : 0, held: BUSY ? { kind: 'cpu', why: 'Waiting for the CPU: load at 357% of its cores, needs under 200%' } : null, limits: { floor: 15, maxRuns: 8 }, paused_until: 0, left_behind: 0 } },
];

/** Settings → Auto (wisp.router's view), as v1's QA box showed it: its defaults (learn from picks, try new models,
 * hand over on error; scout bigger tasks), every harness installed, 4 picks of yours and 3 runs learned from. */
const ROUTER_ROWS: Row[] = [
  {
    e: 'router_view',
    id: 'view',
    v: {
      priors: {},
      learned: 3,
      routed: 3,
      picks: 4,
      corrections: 0,
      arms: (
        [
          ['claude', 'Claude Code'],
          ['codex', 'Codex'],
          ['opencode', 'opencode'],
          ['cursor', 'Cursor'],
          ['antigravity', 'Antigravity'],
          ['grok', 'Grok'],
          ['copilot', 'Copilot'],
        ] as const
      ).map(([agent, name], tier) => ({ key: agent, agent, model: '', effort: '', label: name, tier, state: 'ready', chance: 0, n: 0, usd: 0, minutes: 0, prior: true })),
      recent: [],
      goal: 'balanced',
      settings: { explore: true, allowed: null, blocked: [], prefer: [], habits: true, escalate: true, best2: false, scout: 'big' },
      projects: [],
    },
  },
];

/** A v1 task's tokens: its turns' input and output, summed (v1 task-usage.js `tokens`). */
const tokensOf = (turns: readonly { stats?: unknown }[] | undefined): number =>
  (turns ?? []).reduce((n, t) => {
    const st = (t.stats ?? {}) as { inputTokens?: number; outputTokens?: number };
    return n + (st.inputTokens ?? 0) + (st.outputTokens ?? 0);
  }, 0);

export function fromV1(v1: V1Seed, peer: string): Seeded {
  const topics = new Map<Topic, Row[]>();
  const list: Row[] = [];
  const shared = overlaps(v1, peer);
  for (const s of v1.list) {
    const id = `${peer}:${s.id}`;
    const full = v1.sessions[s.id] ?? {};
    const { id: _id, title, agent, state, unread, archived, createdAt, updatedAt, ...summary } = s;
    const v = {
      id,
      parent_id: null,
      title,
      state: V1_STATE[state] ?? 'review',
      agent,
      archived,
      unread,
      created_at: createdAt,
      updated_at: updatedAt,
      rev: 1,
      // the server sums the turns' tokens on the row (usage_row.rs), as v1's task view did (the details' "15 tokens")
      summary: { ...summary, forLater: false, worktree: full.worktree ?? null, overlaps: shared.get(s.id) ?? [], tokens: tokensOf(full.turns) },
      body: { cwd: s.cwd, dirs: [], queue_held: false, tags: [], ext: {}, ...(full.turns?.length && { resumeId: `fake-${s.id}` }) }, // the fake claude named a conversation (v1's agentSessionId)
    };
    list.push({ e: 'session', id, v });
    const own: Row[] = [{ e: 'session', id, v }];
    const turns = full.turns ?? [];
    turns.forEach((t, idx) => {
      const tid = `${id}:${t.id}`;
      const text = typeof t['raw'] === 'string' ? t['raw'] : '';
      own.push({
        e: 'turn',
        id: tid,
        v: {
          id: tid,
          session_id: id,
          idx,
          status: t.status,
          started_at: t.startedAt,
          ended_at: t.endedAt ?? null,
          prompt: t.prompt,
          answer: text,
          body: { ...t, id: tid, session_id: id, idx, started_at: t.startedAt },
        },
      });
    });
    const last = turns[turns.length - 1];
    if (last) own.push({ e: 'event', id, v: (last.activity ?? []).map((a, i) => ({ session_id: id, seq: i + 1, turn_id: `${id}:${last.id}`, t: a.t, kind: a.kind, body: { ...a } })) });
    // the server names a task's topic by its bare id (as the client subscribes: `session:<id>`), whatever its rows' keys
    topics.set(`session:${s.id}`, own);
  }
  topics.set('list', list);
  topics.set('config', [
    { e: 'setting', id: 'shell.theme', v: { key: 'shell.theme', value: 'system', locked_by: null } },
    ...(v1.config.projects ?? []).map((p) => ({ e: 'project', id: p.id, v: p })),
    ...TERMINALS,
  ]);
  topics.set('plugin:wisp.accounts:harnesses', HARNESS_ROWS);
  topics.set('plugin:wisp.connectors:list', CONNECTOR_ROWS);
  topics.set('plugin:wisp.worktrees:worktrees', WORKTREE_ROWS);
  // usage stats off by the environment, as on v1's QA box (DO_NOT_TRACK)
  // the machine guard's reading, as v1's QA box showed it (Settings → Usage → Machine load: Now)
  topics.set('plugin:wisp.machine:load', LOAD_ROWS);
  topics.set('plugin:wisp.router:view', ROUTER_ROWS);
  // feedback as v1's capture had it (its config.feedback: off on the QA box, so Home had no feedback line)
  topics.set('plugin:wisp.telemetry:state', [{ e: 'telemetry.state', id: 'this', v: { on: false, setting: true, blocked: true, feedback: v1.config['feedback'] !== false } }]);
  topics.set(
    'crew',
    v1.crew.map((c) => ({ e: 'crew_member', id: c.id, v: c })),
  );
  topics.set('machines', []);
  topics.set('stuff', []);
  // the head's Changes +n −n, as wisp.ship counts it onto the row (summary.changed)
  withChanged(topics as Map<string, { e: string; id: string; v: unknown }[]>);
  return {
    topics,
    plugins: PLUGINS,
    words: WORDS,
    turn: (session, id, idx, prompt, at) => turnRow(session, id, idx, prompt, at),
    presentation: () => PRESENTATION,
  };
}
