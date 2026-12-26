// The mock peer's commands, named and shaped as the Rust plugins declare them
// (plugins/runtime/api/src/commands, the settings plugin). A handler reads the current rows and
// returns the ops one commit makes; throwing `{ code, message }` refuses the command (the client
// rolls its optimistic patch back and toasts the message). UI agents: add the commands your screen
// sends here, with the args the plugin's api crate has.

import type { EntityOp, PatchOp, Topic } from '@wisp/protocol';
import { changedFor, filesOf, gitChanges, gitCommit, gitRevert, gitStage, type GitCtx } from './mock-git.ts';
import { CLOUD_COMMANDS } from './mock-cloud.ts';
import { HOOK_COMMANDS, keepTriggers } from './mock-hooks.ts';
import { KEY_COMMANDS } from './mock-keys.ts';
import { READS } from './mock-reads.ts';
import { THREAD_COMMANDS } from './mock-threads.ts';
import { AUTO_PROJECT_COLORS } from '@wisp/shell/pure';

const EFFORTS = ['low', 'medium', 'high', 'xhigh'];
// crew.stats' limits (F-crew-13): Claude's windows this period, the crew's part of each (each member's `mine` is set
// where it's used)
const H = 3_600_000;
const LIMITS = [
  { agent: 'claude', account: 'default', window: 'seven_day', label: 'Weekly', used: 0.64, resetsAt: Date.now() + 50 * H, since: Date.now() - 118 * H, crew: 0.3, traced: 0.52 },
  { agent: 'claude', account: 'default', window: 'five_hour', label: '5-hour', used: 0.92, resetsAt: Date.now() + 2 * H, since: Date.now() - 3 * H, crew: 0.12, traced: 0.6 },
];
const MOCK_AGENTS = [
  {
    id: 'claude',
    name: 'Claude Code',
    available: true,
    efforts: EFFORTS,
    models: [
      { id: '', label: 'Default' },
      { id: 'claude-opus-5-5', label: 'Opus 5.5', efforts: EFFORTS },
      { id: 'claude-sonnet-5-5', label: 'Sonnet 5.5', efforts: EFFORTS },
      { id: 'claude-haiku-5-5', label: 'Haiku 5.5' },
    ],
  },
  {
    id: 'codex',
    name: 'Codex',
    available: true,
    efforts: ['low', 'medium', 'high'],
    models: [
      { id: '', label: 'Default' },
      { id: 'gpt-5.5-codex', label: 'GPT-5.5 Codex' },
      { id: 'gpt-5.5', label: 'GPT-5.5' },
    ],
  },
  {
    id: 'opencode',
    name: 'opencode',
    available: true,
    efforts: [],
    models: [
      { id: '', label: 'Default' },
      { id: 'anthropic/claude-sonnet-5-5', label: 'anthropic/claude-sonnet-5-5' },
    ],
  },
  ...[
    ['cursor', 'Cursor'],
    ['copilot', 'Copilot'],
    ['grok', 'Grok'],
    ['antigravity', 'Antigravity'],
  ].map(([id, name]) => ({ id, name, available: false, efforts: [], models: [] })),
];

// Opt-in states for looking at the composer (the default mock stays v1's reference, qa/parity.mjs):
// MOCK_COMPOSER=1: Codex signed out, Claude's plan windows, two recipes; MOCK_NO_AGENTS=1: no harness set up here.
const env = (k: string): boolean => typeof process !== 'undefined' && process.env[k] === '1';
const COMPOSER = env('MOCK_COMPOSER');
/** MOCK_HOLD: Ask near the limit holds Claude's sends (the hold row in New task and the reply box) */
const HOLD = env('MOCK_HOLD');
/** Burn-rate watch (TRY-37): Antigravity's account with two versions, 1.5.17 taking 4x 1.5.16's plan per token */
const BURN = env('MOCK_BURN');
const BURN_VIEW = {
  account: 'default',
  at: null,
  windows: [{ id: 'five_hour', label: '5h', used: 0.46 }],
  burn: [
    { window: 'five_hour', label: '5-hour', model: 'gemini-3-pro', version: '1.5.17', perM: 8, tokens: 2_600_000, runs: 7, enough: true, since: 2 },
    { window: 'five_hour', label: '5-hour', model: 'gemini-3-pro', version: '1.5.16', perM: 2, tokens: 9_400_000, runs: 31, enough: true, since: 1 },
    { window: 'five_hour', label: '5-hour', model: 'gemini-3-flash', version: '1.5.17', perM: 0.6, tokens: 800_000, runs: 3, enough: false, since: 2 },
  ],
  burnJump: { id: 'burn:five_hour|gemini-3-pro|1.5.16|1.5.17', window: 'five_hour', label: '5-hour', model: 'gemini-3-pro', from: '1.5.16', to: '1.5.17', ratio: 4, fromPerM: 2, toPerM: 8 },
};
const NO_AGENTS = env('MOCK_NO_AGENTS');
const agentsNow = (): unknown[] =>
  NO_AGENTS ? MOCK_AGENTS.map((a) => ({ ...a, available: false })) : COMPOSER ? MOCK_AGENTS.map((a) => (a.id === 'codex' ? { ...a, available: false, signedIn: false } : a)) : MOCK_AGENTS;
const RECIPES = [
  // names as the server keeps them (recipeName: no spaces, `wisp run <name>` and `/<name>` type them); titles as written
  { name: 'Prepare-release', title: 'Prepare release', prompt: 'Prepare release {version}: bump, changelog, tag.' },
  { name: 'Fix-lint', title: 'Fix lint', prompt: 'Run the linter and fix what it finds.' },
];

/** The task whose worktree (or folder) is `dir`, and its turns' bodies (their `changes`). */
/** A task's files as its turns left them (mock-git filesOf). */
function taskFiles(ctx: CommandCtx, id: string): Map<string, string> {
  const bare = id.slice(id.indexOf(':') + 1);
  const turns = ctx
    .rows(`session:${bare}` as never)
    .filter((r) => r.e === 'turn')
    .map((r) => {
      const body = (((r.v ?? {}) as Record<string, unknown>)['body'] ?? {}) as { changes?: never[]; ext?: { 'wisp.runtime'?: { changes?: never[] } } };
      return { changes: body.ext?.['wisp.runtime']?.changes ?? body.changes ?? [] };
    });
  return filesOf(turns);
}

/** A write in a task's folder (Revert, stage, commit): wisp.ship counts it again onto the task's row (`summary.changed`). */
function recounted(dir: string, ctx: CommandCtx): EntityOp[] {
  const id = taskAt(dir, ctx)?.id;
  if (!id) return [];
  const changed = changedFor(dir, gitCtx(ctx));
  return [{ topic: 'list', e: 'session', id, op: 'patch', ops: [{ op: 'add', path: '/summary/changed', value: changed ?? null }] }];
}

function taskAt(dir: string, ctx: CommandCtx): { id: string; v: Record<string, unknown> } | undefined {
  return ctx
    .rows('list')
    .map((r) => ({ id: r.id, v: (r.v ?? {}) as Record<string, unknown> }))
    .find((r) => {
      const sum = (r.v['summary'] ?? {}) as Record<string, unknown>;
      const wt = (sum['worktree'] ?? {}) as Record<string, unknown>;
      const body = (r.v['body'] ?? {}) as Record<string, unknown>;
      return [wt['cwd'], wt['path'], body['cwd'], sum['cwd']].includes(dir);
    });
}

function gitCtx(ctx: CommandCtx): GitCtx {
  const task = (dir: string): { id: string; v: Record<string, unknown> } | undefined => taskAt(dir, ctx);
  return {
    turnsOf: (dir) => {
      const t = task(dir);
      if (!t) return undefined;
      const bare = t.id.slice(t.id.indexOf(':') + 1);
      return ctx
        .rows(`session:${bare}` as never)
        .filter((r) => r.e === 'turn')
        // a turn's edits as the runtime keeps them (`ext["wisp.runtime"].changes`), or flat (an older row)
        .map((r) => {
          const body = (((r.v ?? {}) as Record<string, unknown>)['body'] ?? {}) as { changes?: never[]; ext?: { 'wisp.runtime'?: { changes?: never[] } } };
          return { changes: body.ext?.['wisp.runtime']?.changes ?? body.changes ?? [] };
        });
    },
    base: (dir) => {
      const sum = ((task(dir)?.v['summary'] ?? {}) as Record<string, unknown>)['worktree'] as Record<string, unknown> | undefined;
      return typeof sum?.['base'] === 'string' ? sum['base'] : 'main';
    },
  };
}

export interface CommandCtx {
  readonly peer: string;
  now(): number;
  row(topic: Topic, e: string, id: string): unknown;
  rows(topic: Topic): readonly { e: string; id: string; v: unknown }[];
  /** starts a streaming turn in the session */
  stream(id: string, o?: { turnId?: string; prompt?: string }): void;
  /** a commit `ms` from now (a delayed effect) */
  later(ms: number, ops: () => EntityOp[]): void;
}

export type CommandFn = (args: unknown, ctx: CommandCtx) => { ops: EntityOp[]; result?: unknown };

type Args = Record<string, unknown>;
/** A task's own topic: `session:<bare id>`, as the client subscribes (the Rust peer's name), whatever its rows' keys. */
const own = (id: string): Topic => `session:${id.slice(id.indexOf(':') + 1)}` as Topic;
const obj = (a: unknown): Args => (typeof a === 'object' && a !== null ? (a as Args) : {});
const refuse = (code: string, message: string): never => {
  throw { code, message };
};
const str = (a: Args, k: string): string => {
  const v = a[k];
  return typeof v === 'string' && v !== '' ? v : refuse('invalid', `${k} is required`);
};

/** The session's rows live on `list` and on its own topic: a change to it goes to both. */
/** A task's runs with one changed (`undefined`: dropped), named by `owner/repo#id` (ship.run_*). */
function runsWrite(a: unknown, ctx: CommandCtx, change: (r: Record<string, unknown>, x: Record<string, unknown>) => Record<string, unknown> | undefined): { ops: EntityOp[]; result: unknown } {
  const x = obj(a);
  const id = str(x, 'session');
  const key = id.includes(':') ? id : `${ctx.peer}:${id}`;
  const row = obj(ctx.row('list', 'session', key));
  const runs = (obj(row['summary'])['runs'] as Record<string, unknown>[] | undefined) ?? [];
  const ref = str(x, 'run');
  const hit = runs.find((r) => `${String(r['repo'])}#${String(r['id'])}` === ref);
  if (!hit) return refuse('not_found', `This task doesn't follow run ${ref}.`);
  const next = runs.flatMap((r) => (r === hit ? [change(r, x)].filter((v): v is Record<string, unknown> => v !== undefined) : [r]));
  return { ops: sessionPatch(ctx, key, [{ op: 'add', path: '/summary/runs', value: next }]), result: next.find((r) => r['id'] === hit['id']) ?? null };
}

function sessionPatch(ctx: CommandCtx, id: string, ops: PatchOp[]): EntityOp[] {
  if (ctx.row('list', 'session', id) === undefined) refuse('not_found', `no task ${id}`);
  const out: EntityOp[] = [{ topic: 'list', e: 'session', id, op: 'patch', ops }];
  if (ctx.row(own(id), 'session', id) !== undefined) out.push({ topic: own(id), e: 'session', id, op: 'patch', ops });
  return out;
}

interface QItem {
  readonly id: string;
  readonly text: string;
  readonly at: number;
}

/** A task's queued follow-ups (the row's `body.queue`). */
function queueOf(ctx: CommandCtx, id: string): QItem[] {
  const row = obj(ctx.row('list', 'session', id));
  const q = obj(row['body'])['queue'];
  return Array.isArray(q) ? (q as QItem[]) : [];
}

/** wisp.later's commands name the task by its bare id (the server's own): the mock's rows are keyed `<peer>:<id>`. */
const taskKey = (ctx: CommandCtx, id: string): string => (id.includes(':') ? id : `${ctx.peer}:${id}`);

/** The follow-ups set for later in a task (wisp.later's `later` on the row). */
function laterOf(ctx: CommandCtx, id: string): { id: string; at: number; text: string }[] {
  const l = obj(ctx.row('list', 'session', id))['later'];
  return Array.isArray(l) ? (l as { id: string; at: number; text: string }[]) : [];
}

/** The task's queue and its count on the row. */
const setQueue = (ctx: CommandCtx, id: string, q: readonly QItem[]): EntityOp[] =>
  sessionPatch(ctx, id, [{ op: 'add', path: '/body/queue', value: q }, { op: 'replace', path: '/summary/queued', value: q.length }, touch(ctx)]);

const touch = (ctx: CommandCtx): PatchOp => ({ op: 'replace', path: '/updated_at', value: ctx.now() });

/** Rerun and Fork: a copy of a task, running, under the id the client chose. */
function copyTask(x: Args, ctx: CommandCtx, kind: 'rerun' | 'fork'): { ops: EntityOp[]; result: unknown } {
  const from = str(x, 'id');
  const id = str(x, 'newId');
  const src = ctx.row('list', 'session', from) as Record<string, unknown> | undefined;
  if (!src) refuse('not_found', `no task ${from}`);
  const at = ctx.now();
  const { endedAt: _ended, ...had } = (src?.['summary'] ?? {}) as Record<string, unknown>;
  const summary = { ...had, status: 'running', live: 'Starting…', overlaps: [], startedAt: at, ...(kind === 'fork' && { forkedFrom: from }) };
  const row = { ...src, id, state: 'running', unread: false, created_at: at, updated_at: at, agent: typeof x['agent'] === 'string' ? x['agent'] : src?.['agent'], summary };
  ctx.later(10, () => {
    ctx.stream(id);
    return [];
  });
  return {
    ops: [
      { topic: 'list', e: 'session', id, op: 'upsert', v: row },
      { topic: own(id), e: 'session', id, op: 'upsert', v: row },
    ],
    result: { id },
  };
}

/** Edit from here (ADR-0256): a task's turns from one on, and what the last one took out, to bring back */
const mockTaken = new Map<string, { id: string; v: Args }[]>();
const turnsFrom = (ctx: CommandCtx, id: string, turn: string): { id: string; v: Args }[] => {
  const all = ctx
    .rows(own(id))
    .filter((r) => r.e === 'turn')
    .map((r) => ({ id: r.id, v: obj(r.v) }))
    .toSorted((a, b) => Number(a.v['idx']) - Number(b.v['idx']));
  const at = all.findIndex((r) => r.id === turn || r.id.endsWith(`:${turn}`));
  if (at < 0) refuse('conflict', 'That message isn’t in the conversation any more.');
  return all.slice(at);
};

/** the Org layout the mock keeps between calls */
const mockLayout: { value: Record<string, unknown> } = { value: {} };

// Settings → Phone (wisp.channels channels.status / setup / test, plugins/channels/api/src/setup.rs): ntfy working,
// Telegram waiting for its link code, GitHub on, the rest off; this mock isn't a cloud computer, so no email
type MockChannel = { transport: string; installed: boolean; enabled: boolean; state: string; saved: string[]; settings: Record<string, unknown>; missing: string[]; linked: number; notify: string[]; linkCode?: string; error?: string; who?: string };
const ch = (transport: string, more: Partial<MockChannel> = {}): MockChannel => ({ transport, installed: true, enabled: false, state: 'off', saved: [], settings: {}, missing: [], linked: 0, notify: [], ...more });
const mockPhone: { value: MockChannel[] } = {
  value: [
    ch('ntfy', { enabled: true, state: 'connected', settings: { topic: 'wisp-48213907561234', server: 'https://ntfy.sh' }, notify: ['asks', 'finished'] }),
    ch('telegram', { enabled: true, state: 'connected', saved: ['token'], settings: { allowStart: false }, linked: 1, who: 'Ada', notify: ['finished'] }),
    ch('slack', { missing: ['appToken', 'botToken'] }),
    ch('discord', { enabled: true, state: 'connected', saved: ['token'], linked: 2 }),
    ch('github', { enabled: true, state: 'connected', settings: { publicReports: false } }),
    ch('email', { settings: { sender: '' }, missing: ['cloud'] }),
  ],
};
const PHONE_SECRETS: Record<string, string[]> = { ntfy: ['token'], telegram: ['token'], slack: ['appToken', 'botToken', 'signingSecret'], discord: ['token', 'publicKey'] };
const NEEDS: Record<string, (c: MockChannel) => string[]> = {
  ntfy: (c) => (String(c.settings['topic'] ?? '') ? [] : ['topic']),
  telegram: (c) => (c.saved.includes('token') ? [] : ['token']),
  slack: (c) => ['appToken', 'botToken'].filter((f) => !c.saved.includes(f)),
  discord: (c) => (c.saved.includes('token') ? [] : ['token']),
  email: () => ['cloud'],
};
function setupPhone(x: Args): MockChannel {
  const t = str(x, 'transport');
  const at = mockPhone.value.findIndex((c) => c.transport === t);
  const was = mockPhone.value[at];
  if (!was) return refuse('invalid', `transport: Settings → Phone sets up ${mockPhone.value.map((c) => c.transport).join(', ')}`);
  const c: MockChannel = { ...was, saved: [...was.saved], settings: { ...was.settings } };
  for (const [k, v] of Object.entries(obj(x['secrets']))) {
    if (!(PHONE_SECRETS[t] ?? []).includes(k)) refuse('invalid', `secrets.${k}: ${t} has no secret named ${k}`);
    if (t === 'slack' && k === 'botToken' && String(v) && !String(v).startsWith('xoxb-')) refuse('invalid', 'secrets.botToken: The bot token starts with xoxb-.');
    c.saved = c.saved.filter((f) => f !== k).concat(String(v).trim() ? [k] : []);
  }
  Object.assign(c.settings, obj(x['settings']));
  if (typeof x['enabled'] === 'boolean') c.enabled = x['enabled'];
  if (t === 'email' && c.enabled) refuse('invalid', 'Email works on a cloud computer: set it up there.');
  if (t === 'ntfy' && c.enabled && !String(c.settings['topic'] ?? '')) c.settings['topic'] = 'wisp-90817263544132';
  c.missing = NEEDS[t]?.(c) ?? [];
  if (Array.isArray(x['notify'])) {
    if (t !== 'ntfy' && t !== 'telegram') refuse('invalid', `notify: ${t} answers where it was asked, so it sends nothing on its own`);
    c.notify = ['asks', 'finished'].filter((e) => (x['notify'] as unknown[]).includes(e));
  } else if (c.enabled && !was.enabled && c.notify.length === 0 && (t === 'ntfy' || t === 'telegram')) c.notify = ['asks', 'finished'];
  const linking = t === 'telegram' || t === 'slack' || t === 'discord';
  if (x['unlink'] === true) {
    if (!linking) refuse('invalid', `unlink: ${t} links nobody`);
    c.linked = 0;
    delete c.who;
    c.linkCode = String(100000 + Math.floor(Math.random() * 900000));
  }
  if (linking && c.enabled && !c.linkCode && c.linked === 0) c.linkCode = '315702';
  const ready = c.enabled && !c.missing.length;
  // what changed is checked again: the hub says how it went on its own, on the Phone topic, a moment later
  const recheck = ready && (Object.keys(obj(x['secrets'])).length > 0 || Object.keys(obj(x['settings'])).length > 0 || (c.enabled && !was.enabled));
  c.state = !c.enabled ? 'off' : c.missing.length ? 'incomplete' : recheck ? 'checking' : c.linked === 0 && c.linkCode ? 'linking' : 'connected';
  delete c.error;
  mockPhone.value = mockPhone.value.map((y, i) => (i === at ? c : y));
  return c;
}

/** The Phone topic's row for a channel (`chan_phone`): what channels.status says less the link code, email's address and ntfy's topic. */
/** The declared goals past the first two, for `WISP_MOCK_GOALS` (a formula with many). */
const MANY_GOALS: readonly { readonly name: string; readonly text: string }[] = [
  ['a11y', 'axe finds no violation on any screen'],
  ['api-stable', 'the OpenAPI document has no breaking change'],
  ['bench-flat', 'no bench in spikes/ is slower than on main'],
  ['build-fast', 'a cold build finishes in under two minutes'],
  ['changelog', 'the changelog names every user-facing change'],
  ['clippy-clean', 'cargo clippy reports nothing with -D warnings'],
  ['coverage-80', 'line coverage stays at 80 % or more'],
  ['deploy-ok', 'the preview deploy answers 200 on every route'],
  ['deps-pinned', 'every new dependency is pinned and has its ADR'],
  ['e2e-green', 'the end-to-end suite passes on Linux, macOS and Windows'],
  ['first-screen', 'the first screen stays under its ratchet'],
  ['fmt-clean', 'cargo fmt and prettier change nothing'],
  ['i18n-done', 'every new string goes through t() and has its English'],
  ['layout-ok', 'qa/layout.mjs passes from 320 to 1440 px'],
  ['lint-zero', 'eslint reports nothing'],
  ['migrations', 'each migration runs forward on a copy of a real store'],
  ['mobile-fit', 'nothing wraps at 320 px'],
  ['no-flakes', 'the suite passes ten times in a row'],
  ['parity', 'qa/parity.mjs finds no difference from v1'],
  ['perf-budget', 'every budget in tools/budgets.ts holds'],
  ['pr-ready', 'the branch merges cleanly into main and CI is green'],
  ['release-notes', 'the release notes say what changed and how to upgrade'],
  ['security', 'cargo deny and the audit find nothing'],
  ['types-strict', 'tsc --strict passes across every package'],
  ['ux-feedback', 'every click changes the screen within 100 ms'],
  ['windows-ok', 'the Windows suite passes'],
  ['zero-todo', 'no TODO is left in the changed files'],
  ['dark-mode', 'every screen reads well in dark mode'],
].map(([name, text]) => ({ name: name ?? '', text: text ?? '' }));

/** A declared goal's text by its name (the first two, then MANY_GOALS). */
const goalText = (name: string): string => [{ name: 'tests-green', text: 'Every test passes' }, { name: 'docs-clean', text: 'the docs build' }, ...MANY_GOALS].find((g) => g.name === name)?.text ?? name;

export const PHONE_TOPIC = 'plugin:wisp.channels:phone' as Topic;
function phoneOp(peer: string, c: MockChannel): EntityOp {
  const { linkCode: _c, who, settings, ...body } = c;
  const { topic: _t, ...shared } = settings; // ntfy's topic is a read capability: never on the row
  return { topic: PHONE_TOPIC, e: 'chan_phone', id: `${peer}:${c.transport}`, op: 'upsert', v: { id: c.transport, body: { ...body, settings: c.transport === 'ntfy' ? shared : settings, ...(c.transport !== 'email' && who !== undefined && { who }) } } };
}
function settle(transport: string): MockChannel | undefined {
  const c = mockPhone.value.find((y) => y.transport === transport);
  if (!c || c.state !== 'checking') return undefined;
  const next: MockChannel = { ...c, state: c.linked === 0 && c.linkCode ? 'linking' : 'connected' };
  mockPhone.value = mockPhone.value.map((y) => (y.transport === transport ? next : y));
  return next;
}

const LAUNCHES = 'plugin:wisp.sandbox:launches' as Topic;
/** A `/sandbox` launch's row by its id (bare or keyed by its peer). */
function launchRow(ctx: CommandCtx, id: string): { e: string; id: string; v: unknown } {
  const r = ctx.rows(LAUNCHES).find((x) => x.e === 'sandbox.launch' && (x.id === id || x.id.endsWith(`:${id}`)));
  return r ?? refuse('not_found', 'That launch is gone.');
}

export const COMMANDS: Record<string, CommandFn> = {
  ...READS,
  ...THREAD_COMMANDS,
  ...KEY_COMMANDS,
  ...HOOK_COMMANDS,
  ...CLOUD_COMMANDS,
  // a `/sandbox` launch (?seed=sandbox): Dismiss a failed one or Cancel one coming up, its row goes; Try again prepares it
  'sandbox.dismiss': (a, ctx) => {
    const r = launchRow(ctx, str(obj(a), 'id'));
    return { ops: [{ topic: LAUNCHES, e: 'sandbox.launch', id: r.id, op: 'del' }] };
  },
  'sandbox.retry': (a, ctx) => {
    const r = launchRow(ctx, str(obj(a), 'id'));
    return { ops: [{ topic: LAUNCHES, e: 'sandbox.launch', id: r.id, op: 'upsert', v: { ...obj(r.v), state: 'preparing', step: 'make', error: null } }] };
  },
  'runtime.rename': (a, ctx) => {
    const x = obj(a);
    const title = str(x, 'title').trim();
    if (title.length > 200) refuse('invalid', 'A title is at most 200 characters');
    return { ops: sessionPatch(ctx, str(x, 'id'), [{ op: 'replace', path: '/title', value: title }]) };
  },
  // the harness's title, as the mock writes it: the first prompt's first words, capitalised
  'runtime.retitle': (a, ctx) => {
    const id = str(obj(a), 'id');
    const row = obj(ctx.row('list', 'session', id));
    const words = String(row['title'] ?? '').replace(/[^\p{L}\p{N}/ -]/gu, '').split(/\s+/).filter(Boolean).slice(0, 6);
    const t = words.join(' ') || 'Untitled task';
    const title = t.charAt(0).toUpperCase() + t.slice(1);
    return { ops: sessionPatch(ctx, id, [{ op: 'replace', path: '/title', value: title }]), result: { title } };
  },
  'runtime.archive': (a, ctx) => {
    const x = obj(a);
    return { ops: sessionPatch(ctx, str(x, 'id'), [{ op: 'replace', path: '/archived', value: x['archived'] === true }, touch(ctx)]) };
  },
  'runtime.markRead': (a, ctx) => {
    const x = obj(a);
    return { ops: sessionPatch(ctx, str(x, 'id'), [{ op: 'replace', path: '/unread', value: x['unread'] === true }]) };
  },
  'runtime.setState': (a, ctx) => {
    const x = obj(a);
    const state = str(x, 'state');
    if (!['running', 'review', 'done', 'error'].includes(state)) refuse('invalid', `state is running, review, done or error`);
    return { ops: sessionPatch(ctx, str(x, 'id'), [{ op: 'replace', path: '/state', value: state }, touch(ctx)]) };
  },
  'runtime.delete': (a, ctx) => {
    const id = str(obj(a), 'id');
    if (ctx.row('list', 'session', id) === undefined) refuse('not_found', `no task ${id}`);
    const mine: Topic = own(id);
    return { ops: [{ topic: 'list', e: 'session', id, op: 'del' }, ...ctx.rows(mine).map((r): EntityOp => ({ topic: mine, e: r.e, id: r.id, op: 'del' }))] };
  },
  // a Stop keeps the queue, held: nothing goes by itself until you send something or Send now (v1 queued.js)
  'runtime.stop': (a, ctx) => {
    const id = str(obj(a), 'id');
    const held = queueOf(ctx, id).length > 0;
    return {
      ops: sessionPatch(ctx, id, [
        { op: 'replace', path: '/state', value: 'review' },
        { op: 'replace', path: '/summary/live', value: '' },
        // runtime's row: the stopped run's end (the lead's Team tab shows how long it ran)
        { op: 'add', path: '/summary/endedAt', value: ctx.now() },
        ...(held ? [{ op: 'add' as const, path: '/body/queueHeld', value: true }] : []),
      ]),
    };
  },
  'runtime.followUp': (a, ctx) => {
    const x = obj(a);
    const id = str(x, 'id');
    const text = str(x, 'text');
    // Settings → Follow-ups: Queue (the client says so while the task works): it waits behind the run (v1 queued.js)
    if (x['queue'] === true) {
      const item = { id: typeof x['turnId'] === 'string' ? x['turnId'] : `q${ctx.now().toString(36)}`, text, at: ctx.now() };
      return { ops: setQueue(ctx, id, [...queueOf(ctx, id), item]), result: { queued: true } };
    }
    const turnId = typeof x['turnId'] === 'string' ? x['turnId'] : undefined;
    // while it works, a direct follow-up interrupts it (the runtime's Plan::Interrupt): it waits in the queue until the
    // running turn has stopped (Interrupted), then starts as its own turn under the client's id
    if (obj(ctx.row('list', 'session', id))['state'] === 'running') {
      const item = { id: turnId ?? `q${ctx.now().toString(36)}`, text, at: ctx.now() };
      ctx.later(700, () => {
        ctx.stream(id, { prompt: text, ...(turnId !== undefined && { turnId }) });
        return setQueue(
          ctx,
          id,
          queueOf(ctx, id).filter((q) => q.id !== item.id),
        );
      });
      return { ops: setQueue(ctx, id, [...queueOf(ctx, id), item]), result: { queued: item.id, interrupts: true } };
    }
    const ops = sessionPatch(ctx, id, [touch(ctx)]);
    ctx.stream(id, { prompt: text, ...(turnId !== undefined && { turnId }) });
    return { ops, result: { queued: false } };
  },
  // the queue over the reply box (shell-composer's QueueFoot): edit, send now, combine, reorder, cancel
  'runtime.queue.text': (a, ctx) => {
    const x = obj(a);
    const id = str(x, 'id');
    return {
      ops: setQueue(
        ctx,
        id,
        queueOf(ctx, id).map((q) => (q.id === str(x, 'itemId') ? { ...q, text: str(x, 'text') } : q)),
      ),
    };
  },
  'runtime.queue.cancel': (a, ctx) => {
    const x = obj(a);
    const id = str(x, 'id');
    return {
      ops: setQueue(
        ctx,
        id,
        queueOf(ctx, id).filter((q) => q.id !== str(x, 'itemId')),
      ),
    };
  },
  'runtime.queue.order': (a, ctx) => {
    const x = obj(a);
    const id = str(x, 'id');
    const order = Array.isArray(x['order']) ? (x['order'] as string[]) : [];
    const q = queueOf(ctx, id);
    const moved = [...order.map((o) => q.find((i) => i.id === o)).filter((i): i is QItem => i !== undefined), ...q.filter((i) => !order.includes(i.id))];
    return { ops: setQueue(ctx, id, moved) };
  },
  'runtime.queue.sendNow': (a, ctx) => {
    const x = obj(a);
    const id = str(x, 'id');
    const it = queueOf(ctx, id).find((q) => q.id === str(x, 'itemId'));
    if (it) ctx.stream(id, { prompt: it.text });
    return {
      ops: setQueue(
        ctx,
        id,
        queueOf(ctx, id).filter((q) => q.id !== str(x, 'itemId')),
      ),
    };
  },
  'runtime.queue.merge': (a, ctx) => {
    const x = obj(a);
    const id = str(x, 'id');
    const ids = Array.isArray(x['ids']) ? (x['ids'] as string[]) : [];
    const q = queueOf(ctx, id);
    const taken = q.filter((i) => ids.includes(i.id));
    const first = taken[0];
    if (!first) return { ops: [] };
    const merged = { ...first, text: taken.map((i) => i.text).join('\n\n') };
    return {
      ops: setQueue(
        ctx,
        id,
        q.filter((i) => !ids.includes(i.id) || i.id === first.id).map((i) => (i.id === first.id ? merged : i)),
      ),
    };
  },
  // the factories a run can name (New task's picker asks): only the built-in one here
  'factory.names': () => ({ ops: [], result: [{ name: 'default', description: 'Plan, build, check, review', builtin: true, stations: ['plan', 'build', 'check', 'review'] }] }),
  // a follow-up set for later in a task (the reply box's "in 10 min …", F-auto-5): over the box until it goes
  'later.add': (a, ctx) => {
    const x = obj(a);
    const id = taskKey(ctx, str(x, 'sessionId'));
    const item = { id: `l${ctx.now().toString(36)}`, at: Number(x['at']), text: str(x, 'text'), by: 'user', setAt: ctx.now(), ...(x['remind'] === true && { remind: true }) };
    const later = [...laterOf(ctx, id), item].sort((p, q) => p.at - q.at);
    return { ops: sessionPatch(ctx, id, [{ op: 'add', path: '/later', value: later }, touch(ctx)]), result: item };
  },
  'later.cancel': (a, ctx) => {
    const x = obj(a);
    const id = taskKey(ctx, str(x, 'sessionId'));
    return { ops: sessionPatch(ctx, id, [{ op: 'add', path: '/later', value: laterOf(ctx, id).filter((l) => l.id !== str(x, 'item')) }, touch(ctx)]) };
  },
  'later.edit': (a, ctx) => {
    const x = obj(a);
    const id = taskKey(ctx, str(x, 'sessionId'));
    const it = laterOf(ctx, id).find((l) => l.id === str(x, 'item'));
    if (x['now'] === true && it) ctx.stream(id, { prompt: it.text });
    const later = laterOf(ctx, id)
      .filter((l) => !(x['now'] === true && l.id === it?.id))
      .map((l) => (l.id === it?.id ? { ...l, ...(typeof x['at'] === 'number' && { at: x['at'] }), ...(typeof x['text'] === 'string' && { text: x['text'] }) } : l));
    return { ops: sessionPatch(ctx, id, [{ op: 'add', path: '/later', value: later }, touch(ctx)]) };
  },
  // New task, later (wisp.later's plans): a timed task, a reminder, a /draft, an /after <task>; Scheduled or Drafts in the list
  'later.plan': (a, ctx) => {
    const x = obj(a);
    const id = str(x, 'tmp') || `p${ctx.now().toString(36)}`;
    const body = obj(x['body']);
    const v = {
      id,
      kind: str(x, 'kind') || 'task',
      setAt: ctx.now(),
      ...(typeof x['at'] === 'number' && { at: x['at'] }),
      ...(x['draft'] === true && { draft: true }),
      ...(x['after'] !== undefined && { after: x['after'] }),
      ...(x['body'] !== undefined && {
        body,
        title: String(body['prompt'] ?? '')
          .split('\n')[0]
          ?.slice(0, 80),
      }),
      ...(typeof x['text'] === 'string' && { text: x['text'] }),
    };
    return { ops: [{ topic: 'plugin:wisp.later:later' as Topic, e: 'later_plan', id: `${ctx.peer}:${id}`, op: 'upsert', v }], result: v };
  },
  // a task's spec (ADR-0027), what Rerun… starts from: its first prompt, the steps after, how and where it ran
  // a task's turns, oldest first (a dialog opened from the list, with no task page: Fork…)
  'runtime.turns': (a, ctx) => {
    const id = str(obj(a), 'id');
    const turns = ctx
      .rows(own(id))
      .filter((r) => r.e === 'turn')
      .map((r) => obj(r.v))
      .sort((x, y) => Number(x['idx']) - Number(y['idx']));
    return { ops: [], result: turns };
  },
  'runtime.spec': (a, ctx) => {
    const id = str(obj(a), 'id');
    const row = obj(ctx.row('list', 'session', id));
    const sum = obj(row['summary']);
    const turns = ctx
      .rows(own(id))
      .filter((r) => r.e === 'turn')
      .map((r) => obj(r.v))
      .sort((x, y) => Number(x['idx']) - Number(y['idx']));
    const prompts = turns.map((t) => String(t['prompt'] ?? '')).filter(Boolean);
    return {
      ops: [],
      result: {
        prompt: prompts[0] ?? String(row['title'] ?? ''),
        steps: prompts.slice(1),
        agent: String(row['agent'] ?? 'claude'),
        model: String(sum['model'] ?? ''),
        effort: '',
        mode: String(sum['mode'] ?? 'auto'),
        cwd: String(sum['cwd'] ?? ''),
      },
    };
  },
  // /btw (v1 btw.js): the question shows answering, the answer lands a moment later; × drops it
  'runtime.btw': (a, ctx) => {
    const x = obj(a);
    const id = str(x, 'id');
    const entry = { id: `b${ctx.now().toString(36)}`, question: str(x, 'question'), at: ctx.now(), pending: true };
    const list = (): Args[] => ((obj(obj(obj(ctx.row('list', 'session', id))['body'])['ext'])['wisp.runtime'] as Args | undefined)?.['btw'] as Args[] | undefined) ?? [];
    const put = (l: Args[]): EntityOp[] => {
      const ext = obj(obj(obj(ctx.row('list', 'session', id))['body'])['ext']);
      return sessionPatch(ctx, id, [{ op: 'add', path: '/body/ext', value: { ...ext, 'wisp.runtime': { ...obj(ext['wisp.runtime']), btw: l } } }]);
    };
    ctx.later(1500, () =>
      put(list().map((b) => (b['id'] === entry.id ? { ...b, pending: false, answer: 'Yes: **docs/sync.md** says the timer belongs to the stream now, and the README links it.' } : b))),
    );
    return { ops: put([...list(), entry]), result: entry };
  },
  // 👍 / 👎 on a turn (v1 feedback.js): kept on the turn; the line after 👎 only goes out
  'telemetry.feedback': (a, ctx) => {
    const x = obj(a);
    const sid = typeof x['sessionId'] === 'string' ? x['sessionId'] : '';
    const tid = typeof x['turnId'] === 'string' ? x['turnId'] : '';
    const ops: EntityOp[] = [];
    if (sid && tid && 'rating' in x && !x['text']) {
      const topic = `session:${sid}` as Topic;
      const row = ctx.rows(topic).find((r) => r.e === 'turn' && (r.id === tid || r.id.endsWith(`:${tid}`)));
      if (row) {
        const ext = obj(obj(obj(row.v)['body'])['ext']);
        const feedback = x['rating'] === 'up' || x['rating'] === 'down' ? { rating: x['rating'], at: ctx.now() } : null;
        ops.push({ topic, e: 'turn', id: row.id, op: 'patch', ops: [{ op: 'add', path: '/body/ext', value: { ...ext, 'wisp.telemetry': { feedback } } }] });
      }
    }
    return { ops, result: { ok: true, sent: true, available: true } };
  },
  // Show in folder: the mock has no file manager; it names the file it would open on
  'runtime.reveal': (a) => ({ ops: [], result: { ok: true, path: str(obj(a), 'path') } }),
  'runtime.btw.drop': (a, ctx) => {
    const x = obj(a);
    const id = str(x, 'id');
    const ext = obj(obj(obj(ctx.row('list', 'session', id))['body'])['ext']);
    const own = obj(ext['wisp.runtime']);
    const l = (Array.isArray(own['btw']) ? (own['btw'] as Args[]) : []).filter((b) => b['id'] !== str(x, 'btwId'));
    return { ops: sessionPatch(ctx, id, [{ op: 'add', path: '/body/ext', value: { ...ext, 'wisp.runtime': { ...own, btw: l } } }]) };
  },
  'runtime.create': (a, ctx) => {
    const x = obj(a);
    const prompt = typeof x['prompt'] === 'string' ? x['prompt'] : str(x, 'text');
    const at = ctx.now();
    // the client names it (its optimistic row and the page it opens use the id), else the peer does
    const id = typeof x['id'] === 'string' && x['id'] !== '' ? x['id'] : `${ctx.peer}:${at.toString(36)}`;
    const row = {
      id,
      // a subtask (`/side`, a delegate): runtime keeps its lead's bare id
      parent_id: typeof x['parentId'] === 'string' && x['parentId'] !== '' ? x['parentId'].slice(x['parentId'].indexOf(':') + 1) : null,
      title: prompt.split('\n')[0]?.slice(0, 80) ?? 'New task',
      state: 'running',
      agent: typeof x['agent'] === 'string' ? x['agent'] : 'claude',
      archived: false,
      unread: false,
      created_at: at,
      updated_at: at,
      rev: 1,
      summary: {
        status: 'running',
        turnCount: 1,
        queued: 0,
        preview: prompt.slice(0, 80),
        live: 'Starting…',
        startedAt: at,
        cwd: typeof x['cwd'] === 'string' ? x['cwd'] : '~/code/wisp',
        model: 'claude-opus-5-5',
        mode: typeof x['mode'] === 'string' ? x['mode'] : 'auto',
        // runtime's group.rs: the runs of one compare carry their group on the row
        ...((): Record<string, unknown> => {
          const g = ((x['ext'] as Record<string, Record<string, unknown>> | undefined)?.['wisp.runtime'] ?? {})['group'];
          return typeof g === 'string' && g ? { groupId: g } : {};
        })(),
        ...(typeof x['projectId'] === 'string' && { projectId: x['projectId'] }),
        ...(typeof x['color'] === 'string' && { color: x['color'] }),
        ...(typeof x['goal'] === 'string' && x['goal'] !== '' && { goal: { text: x['goal'], status: 'running', round: 0, checks: [] } }),
        // a goal declared by name (ADR-0110): its row names it, as wisp.goal's does (Goal…'s recent first, owner-list #63)
        ...(typeof (x['goal'] as { name?: unknown } | undefined)?.name === 'string' && { goal: { text: goalText((x['goal'] as { name: string }).name), name: (x['goal'] as { name: string }).name, setAt: ctx.now(), status: 'running', round: 0, checks: [] } }),
        ...(typeof x['at'] === 'number' && { startsAt: x['at'] }),
      },
      // runtime's Session.dirs: the other folders it works in, on the row's body as the peer keeps them
      body: Array.isArray(x['dirs']) ? { dirs: x['dirs'].filter((d): d is string => typeof d === 'string') } : {},
    };
    ctx.later(10, () => {
      ctx.stream(id);
      return [];
    });
    return {
      ops: [
        { topic: 'list', e: 'session', id, op: 'upsert', v: row },
        { topic: own(id), e: 'session', id, op: 'upsert', v: row },
      ],
      result: { id },
    };
  },
  // the answer to what a task asks (shell-task's AskCard, the crew's story): the question goes, the task runs on
  'runtime.answer': (a, ctx) => {
    const x = obj(a);
    const id = taskKey(ctx, str(x, 'id'));
    str(x, 'text');
    const ext = obj(obj(obj(ctx.row('list', 'session', id))['body'])['ext']);
    return {
      ops: sessionPatch(ctx, id, [
        { op: 'replace', path: '/state', value: 'running' },
        { op: 'replace', path: '/summary/status', value: 'running' },
        { op: 'replace', path: '/summary/question', value: '' },
        ...('wisp.runtime' in ext ? [{ op: 'replace' as const, path: '/body/ext/wisp.runtime/ask', value: null }] : []),
        touch(ctx),
      ]),
    };
  },
  // a job for a crew member (the member's page, the phone's story when it's idle): a task of its own, running, the
  // member's job on its body as the crew host writes it
  'crew.assign': (a, ctx) => {
    const x = obj(a);
    const crewId = str(x, 'id');
    const prompt = str(x, 'prompt');
    if (ctx.row('crew', 'crew_member', crewId) === undefined) refuse('not_found', `no crew member ${crewId}`);
    const made = COMMANDS['runtime.create']?.({ prompt }, ctx) ?? refuse('internal', 'no create');
    const ops = made.ops.map((o): EntityOp => {
      if (o.op !== 'upsert') return o;
      const v = o.v as Record<string, unknown>;
      const body = obj(v['body']);
      return { ...o, v: { ...v, body: { ...body, ext: { ...obj(body['ext']), 'wisp.crew': { id: crewId, job: 'task', prompt } } } } };
    });
    const row = ops.find((o) => o.op === 'upsert');
    return { ops, result: { session: row && row.op === 'upsert' ? row.v : undefined } };
  },
  // Check in now (crew.checkin): a running check-in task for the member, refused when paused or already checking in
  'crew.checkin': (a, ctx) => {
    const crewId = str(obj(a), 'id');
    const member = (ctx.row('crew', 'crew_member', crewId) as { name?: string; paused?: boolean } | undefined) ?? refuse('not_found', `no crew member ${crewId}`);
    const name = member.name || crewId;
    if (member.paused) refuse('conflict', `${name} is paused. Resume them to check in.`);
    const title = `${name} · Check-in`;
    const made = COMMANDS['runtime.create']?.({ prompt: title, title }, ctx) ?? refuse('internal', 'no create');
    const ops = made.ops.map((o): EntityOp => {
      if (o.op !== 'upsert') return o;
      const v = o.v as Record<string, unknown>;
      const body = obj(v['body']);
      return { ...o, v: { ...v, title, body: { ...body, ext: { ...obj(body['ext']), 'wisp.crew': { id: crewId, job: 'checkin' } } } } };
    });
    const row = ops.find((o) => o.op === 'upsert');
    return { ops, result: { session: row && row.op === 'upsert' ? row.v : undefined } };
  },
  // Try it two ways (runtime.trial, ADR-0056): two runs of one task on one harness, linked; run B with its change
  'runtime.trial': (a, ctx) => {
    const x = obj(a);
    const task = obj(x['task']);
    const vary = obj(x['vary']);
    if (!task['agent'] || task['agent'] === 'auto') refuse('invalid', 'Pick a harness first: both runs of Try it two ways go on one harness.');
    if (task['mode'] === 'plan') refuse('invalid', "Try it two ways needs edits to compare, so it doesn't run in Plan.");
    if (!task['cwd']) refuse('invalid', 'Try it two ways needs a project in git: each run keeps its own worktree.');
    const ids = Array.isArray(x['ids']) ? (x['ids'] as unknown[]).filter((i): i is string => typeof i === 'string') : [];
    const group = `g-${ctx.now().toString(36)}`;
    const differs = [
      ...(typeof vary['subagentModel'] === 'string' ? [{ key: 'subagentModel', values: ['', vary['subagentModel']] }] : []),
      ...(vary['skills'] === 'off' ? [{ key: 'skills', values: ['on', 'off'] }] : []),
    ];
    const made = [0, 1].map((run) => {
      const create = COMMANDS['runtime.create'];
      if (!create) return refuse('internal', 'no create');
      return create({ ...task, ...(ids[run] && { id: ids[run] }), ext: { 'wisp.runtime': { group } } }, ctx);
    });
    const runIds = made.map((m) => String(obj(m.result)['id']));
    const ops = made.flatMap((m, run) =>
      m.ops.map((o) => {
        if (o.op !== 'upsert') return o;
        const v = obj(o.v);
        const trial = { group, run, runs: runIds, differs, kept: null };
        return { ...o, v: { ...v, summary: { ...obj(v['summary']), trial, ...(run === 1 && { variant: vary }) } } };
      }),
    );
    return { ops, result: { group, runs: runIds.map((id) => ({ id })), differs } };
  },
  'runtime.trial.keep': (a, ctx) => {
    const id = str(obj(a), 'id');
    const summary = obj(obj(ctx.row('list', 'session', id))['summary']);
    const trial = obj(summary['trial']);
    if (!trial['group']) refuse('invalid', "This task isn't a run of Try it two ways.");
    const runs = Array.isArray(trial['runs']) ? (trial['runs'] as string[]) : [id];
    return {
      ops: runs.flatMap((r) =>
        ctx.row('list', 'session', r) === undefined
          ? []
          : sessionPatch(ctx, r, [
              { op: 'replace', path: '/summary/trial', value: { ...obj(obj(obj(ctx.row('list', 'session', r))['summary'])['trial']), kept: id } },
              { op: 'replace', path: '/archived', value: r !== id },
            ]),
      ),
    };
  },
  // Rerun and Fork: a new task from this one (the client names it, so its row and page show at once)
  'runtime.rerun': (a, ctx) => copyTask(obj(a), ctx, 'rerun'),
  // wisp-git, from the tasks' own changes (mock-git.ts)
  'git.changes': (a, ctx) => ({ ops: [], result: gitChanges(obj(a), gitCtx(ctx)) }),
  // Open file… and the file view (worktrees.files, worktrees.source): the files the task's turns changed, as they read
  'worktrees.files': (a, ctx) => ({ ops: [], result: { files: [...taskFiles(ctx, String(obj(a)['id'] ?? '')).keys()], more: 0, git: true } }),
  'worktrees.source': (a, ctx) => {
    const text = taskFiles(ctx, String(obj(a)['id'] ?? '')).get(String(obj(a)['path'] ?? ''));
    if (text === undefined) throw new Error('no such file in the task’s folder');
    return { ops: [], result: { path: String(obj(a)['path']), text, hash: 'mock', root: '/mock' } };
  },
  'git.stage': (a, ctx) => {
    const result = gitStage(obj(a));
    return { ops: recounted(String(obj(a)['dir'] ?? ''), ctx), result };
  },
  'git.revert': (a, ctx) => {
    const result = gitRevert(obj(a));
    return { ops: recounted(String(obj(a)['dir'] ?? ''), ctx), result };
  },
  'git.commit': (a, ctx) => {
    const result = gitCommit(obj(a));
    return { ops: recounted(String(obj(a)['dir'] ?? ''), ctx), result };
  },
  // read-only answers the app asks for at start and on a task page: nothing to show in the mock
  // the harnesses the picker offers (runtime.agents' AgentOffer): three set up, the rest registered but not on this
  // machine, so the trigger form's runner picker and New task's show and can be measured
  'runtime.agents': () => ({ ops: [], result: agentsNow() }),
  // a one-off harness run (the mic's cleaning, ADR-0209): the words between <said> tags, fillers out, a capital and a stop
  'runtime.quick': (a) => {
    const args = obj(a);
    const said = /<said>([\s\S]*)<\/said>/.exec(str(args, 'prompt'))?.[1] ?? '';
    const words = said.replace(/\b(um|uh)\b,?\s*/gi, '').replace(/\s+/g, ' ').trim();
    const text = words ? `${words[0]?.toUpperCase() ?? ''}${words.slice(1)}${/[.!?]$/.test(words) ? '' : '.'}` : '';
    return { ops: [], result: { text, agent: str(args, 'agent') || 'claude', model: str(args, 'model') || 'haiku' } };
  },
  // Vendor down's Move (ADR-0168): each stuck task on `agent` turns running on the target, its `stuck` gone, as the
  // runtime's one Continue on… follow-up per task does; one not stuck there is skipped with why
  'runtime.moveStuck': (a, ctx) => {
    const x = obj(a);
    const from = str(x, 'agent');
    const to = obj(x['to']);
    const agent = str(to, 'agent');
    const ids = Array.isArray(x['ids']) ? (x['ids'] as unknown[]).map(String) : [];
    const ops: EntityOp[] = [];
    const moved: string[] = [];
    const skipped: { id: string; why: string }[] = [];
    for (const raw of ids) {
      const id = taskKey(ctx, raw);
      const row = obj(ctx.row('list', 'session', id));
      if (row['agent'] !== from || !obj(row['summary'])['stuck']) {
        skipped.push({ id: raw, why: `not stuck on ${from}` });
        continue;
      }
      ops.push(
        ...sessionPatch(ctx, id, [
          touch(ctx),
          { op: 'replace', path: '/agent', value: agent },
          { op: 'replace', path: '/state', value: 'running' },
          { op: 'replace', path: '/summary/status', value: 'running' },
          { op: 'remove', path: '/summary/stuck' },
        ]),
      );
      ctx.stream(id, { prompt: 'Codex stopped answering (its model is at capacity), so this task moved here. Carry on from where it stopped.' });
      moved.push(raw);
    }
    return { ops, result: { moved, skipped } };
  },
  // what a harness's Default runs in a folder (runtime.defaultModel, owner's delegate 2026-11-18): the two-computer seed's
  // project here (/Users/me/code/wisp) pins Sonnet for Claude Code in its .claude/settings.json; elsewhere nothing, so
  // this computer's answer (the harnesses topic) stands
  'runtime.defaultModel': (a) => ({ ops: [], result: str(obj(a), 'agent') === 'claude' && str(obj(a), 'cwd') === '/Users/me/code/wisp' ? 'Sonnet' : null }),
  // New task warms its project's remote while you type (nothing to fetch on the mock)
  'worktrees.warm': () => ({ ops: [], result: null }),
  'accounts.install': () => ({ ops: [], result: {} }),
  'accounts.upgrade': () => ({ ops: [], result: {} }),
  // TRY-13: the task's agent writes its PR (the mock's answer, in the real Draft shape)
  'ship.write': () => ({ ops: [], result: { title: 'fix(login): wait for the session cookie', body: '## What\nThe login test waits for the session cookie.\n\n## Tested\n- npm test' } }),
  'accounts.recheck': () => ({ ops: [], result: {} }),
  // the base branch's rules hold every merge (required checks or reviews), as a protected main does: the refusal
  // the real wisp.ship sends (`merge_blocked`), so Merge opens its bypass confirm; `admin` (Bypass and merge) merges
  'ship.merge': (a, ctx) => {
    const id = str(obj(a), 'session');
    const key = id.includes(':') ? id : `${ctx.peer}:${id}`;
    const pr = obj(obj(obj(ctx.row('list', 'session', key))['summary'])['pr']);
    if (!pr['number']) refuse('invalid', 'No pull request to merge.');
    if (obj(a)['admin'] !== true) {
      throw { code: 'forbidden', reason: 'merge_blocked', message: `PR #${String(pr['number'])} can't merge yet: the base branch's rules (required checks or reviews) aren't met.` };
    }
    const merged = { ...pr, state: 'MERGED' };
    return { ops: [{ topic: 'list', e: 'session', id: key, op: 'patch', ops: [{ op: 'add', path: '/summary/pr', value: merged }] }], result: { pr: merged, sync: { ok: true, text: 'main is up to date.' } } };
  },
  // the side panel's PR pane: the task's PR as wisp.ship's PrPanel (the `ask` seed's #812), none for the rest
  'ship.details': (a, ctx) => {
    const id = str(obj(a), 'session');
    const sum = (r: unknown): Args => obj(obj(r)['summary']);
    // the pane names the task by its bare id (the server's own); the mock's rows are keyed `<peer>:<id>`
    const key = id.includes(':') ? id : `${ctx.peer}:${id}`;
    const pr = obj((sum(ctx.row('list', 'session', key))['pr'] ?? sum(ctx.row(own(key), 'session', key))['pr']) as unknown);
    if (!pr['number']) return { ops: [], result: [] };
    // a PR mid-CI (running, one failed, the rest folded) with more files than the pane shows, so every row kind paints
    const checkList = [
      { name: 'quick / suite (ubuntu-latest, node 22)', workflow: 'quick', state: 'pending', ms: null, url: 'https://github.com/WispAgents/wisp/actions' },
      { name: 'quick / suite (ubuntu-latest, node 24)', workflow: 'quick', state: 'pending', ms: null, url: 'https://github.com/WispAgents/wisp/actions' },
      { name: 'check', workflow: 'check', state: 'fail', ms: 84_000, url: 'https://github.com/WispAgents/wisp/actions' },
      { name: 'affected set (report-only, G14)', workflow: 'monoflow', state: 'pass', ms: 41_000 },
      { name: 'ledger', workflow: 'ledger', state: 'pass', ms: 21_000 },
      { name: 'windows', workflow: 'suite', state: 'skip', ms: null },
    ];
    const files = [
      { path: '.wisp/history/01a21a3cf8bf7107a01f9681771142b5.native.jsonl.zst', additions: 0, deletions: 0 },
      { path: '.wisp/tasks/2026/11/01a21a3cf8bf-push-after-save-to-repo.report.md', additions: 36, deletions: 0 },
      { path: 'apps/web/dev/mock-reads.ts', additions: 1, deletions: 1 },
      { path: 'CHANGELOG.md', additions: 10, deletions: 0 },
      { path: 'crates/wisp/tests/serve_history.rs', additions: 75, deletions: 0 },
      { path: 'docs/adr/0137-a-saved-tasks-history-is-pushed-as-a-pr-without-touching-the-checkout.md', additions: 44, deletions: 0 },
      { path: 'packages/client/src/peers.ts', additions: 12, deletions: 9 },
      { path: 'packages/client/test/peers.test.ts', additions: 31, deletions: 4 },
      { path: 'plugins/ship/host/src/lib.rs', additions: 120, deletions: 3 },
      { path: 'plugins/ship/ui/src/PrStrip.tsx', additions: 8, deletions: 0 },
    ];
    // the PRs its agent attached (`risk` seed's sync-lib #44), each a plain passing PR
    const attached = ((sum(ctx.row('list', 'session', key))['prs'] ?? []) as { repo: string; pr: Args }[]).map((x) => ({ ...x.pr, repo: `WispAgents/${x.repo}`, branch: 'drop-cursor', base: 'main', author: 'you', additions: 40, deletions: 12, changedFiles: 2, review: '', files: [{ path: 'migrations/0042_drop_cursor.sql', additions: 6, deletions: 0 }], checkList: [{ name: 'test', workflow: 'ci', state: 'pass', ms: 30_000 }], reviewers: [], notes: [], threads: [] }));
    return { ops: [], result: [{ ...pr, repo: 'WispAgents/wisp', branch: 'fix/retry-scope', base: 'main', author: 'you', additions: 337, deletions: 17, changedFiles: files.length, checks: { pass: 2, fail: 1, pending: 2 }, review: 'REVIEW_REQUIRED', files, checkList, reviewers: [], notes: [], threads: [] }, ...attached] };
  },
  // merge risk (ADR-0143): Judge again re-judges at once (the mock's judge is instant): the verdicts' time moves on
  'risk.judge': (a, ctx) => {
    const x = obj(a);
    const key = str(x, 'id').includes(':') ? str(x, 'id') : `${ctx.peer}:${str(x, 'id')}`;
    const row = obj(ctx.row('list', 'session', key));
    const summary = obj(row['summary']);
    if (!summary['riskOn']) return { ops: [], result: { started: 0, why: 'Merge risk is off.' } };
    const only = typeof x['url'] === 'string' ? x['url'] : undefined;
    const risk = ((summary['risk'] ?? []) as Args[]).map((v) => (!only || v['url'] === only ? { ...v, status: 'done', current: true, at: ctx.now() } : v));
    const patch = { op: 'add' as const, path: '/summary/risk', value: risk };
    return { ops: [{ topic: 'list', e: 'session', id: key, op: 'patch', ops: [patch] }], result: { started: only ? 1 : risk.length, why: '' } };
  },
  'risk.view': (a, ctx) => {
    const id = str(obj(a), 'id');
    const key = id.includes(':') ? id : `${ctx.peer}:${id}`;
    return { ops: [], result: obj(obj(ctx.row('list', 'session', key))['summary'])['risk'] ?? [] };
  },
  // Find in task (R4-3): the mock sends every turn whole (no stubs), so the client finds everything itself
  'runtime.searchTask': () => ({ ops: [], result: { hits: [] } }),
  // ⌘K past work: words in a task's prompts and answers (the peer's full-text index), a snippet around them
  'runtime.search': (a, ctx) => {
    const q = str(obj(a), 'q').toLowerCase().trim();
    if (q.length < 3) return { ops: [], result: [] };
    const hits: { id: string; title: string; snippet: string; updatedAt: number }[] = [];
    for (const r of ctx.rows('list')) {
      if (r.e !== 'session') continue;
      const s = r.v as { id: string; title: string; updated_at: number };
      const bare = s.id.slice(s.id.indexOf(':') + 1);
      const texts = ctx
        .rows(`session:${bare}` as Topic)
        .filter((x) => x.e === 'turn')
        .flatMap((x) => {
          const v = x.v as { prompt?: string; answer?: string };
          return [v.prompt ?? '', v.answer ?? ''];
        });
      const found = texts.find((t) => t.toLowerCase().includes(q));
      if (!found) continue;
      const at = found.toLowerCase().indexOf(q);
      hits.push({ id: bare, title: s.title, snippet: found.slice(Math.max(0, at - 30), at + q.length + 50), updatedAt: s.updated_at });
    }
    return { ops: [], result: hits.slice(0, Number(obj(a)['limit'] ?? 20)) };
  },
  // Settings → Usage as v1's reference had it: $0.09 over 9 turns, all worked, no questions; a week of days
  'runtime.usage': (a) => {
    const days = Number((obj(a) as { days?: number }).days ?? 7);
    const today = Date.UTC(2026, 10, 12);
    const daily = Array.from({ length: days + 1 }, (_, i) => ({
      date: new Date(today - (days - i) * 86_400_000).toISOString().slice(0, 10),
      cost: i === days ? 0.09 : 0,
      turns: i === days ? 9 : 0,
      tokens: i === days ? 184_000 : 0,
    }));
    const projectRow = {
      cost: 0.09,
      priced: 5,
      turns: 9,
      sessions: 5,
      tokens: 184_000,
      inputTokens: 152_000,
      outputTokens: 32_000,
      cacheTokens: 96_000,
      worked: 100,
      questions: 0,
      avgMs: 36_000,
    };
    const harnesses = [
      { key: 'claude', name: 'claude', agent: 'claude', cost: 0.09, priced: 5, turns: 5, sessions: 3, tokens: 112_000, inputTokens: 94_000, outputTokens: 18_000, cacheTokens: 68_000, worked: 100, questions: 0, avgMs: 41_000 },
      { key: 'codex', name: 'codex', agent: 'codex', cost: 0, priced: 0, turns: 2, sessions: 1, tokens: 44_000, inputTokens: 36_000, outputTokens: 8_000, cacheTokens: 28_000, worked: 100, questions: 0, avgMs: 34_000 },
      { key: 'antigravity', name: 'antigravity', agent: 'antigravity', cost: 0, priced: 0, turns: 1, sessions: 1, tokens: 16_000, inputTokens: 12_000, outputTokens: 4_000, cacheTokens: 0, worked: 100, questions: 0, avgMs: 28_000 },
      { key: 'opencode', name: 'opencode', agent: 'opencode', cost: 0, priced: 0, turns: 1, sessions: 1, tokens: 12_000, inputTokens: 10_000, outputTokens: 2_000, cacheTokens: 0, worked: 100, questions: 0, avgMs: 22_000 },
    ];
    const runners = [
      { key: 'claude claude-opus-4', name: 'claude-opus-4', agent: 'claude', cost: 0.09, priced: 5, turns: 5, sessions: 3, tokens: 112_000, inputTokens: 94_000, outputTokens: 18_000, cacheTokens: 68_000, worked: 100, questions: 0, avgMs: 41_000 },
      { key: 'codex gpt-5.5-codex', name: 'gpt-5.5-codex', agent: 'codex', cost: 0, priced: 0, turns: 2, sessions: 1, tokens: 44_000, inputTokens: 36_000, outputTokens: 8_000, cacheTokens: 28_000, worked: 100, questions: 0, avgMs: 34_000 },
      { key: 'antigravity ', name: '', agent: 'antigravity', cost: 0, priced: 0, turns: 1, sessions: 1, tokens: 16_000, inputTokens: 12_000, outputTokens: 4_000, cacheTokens: 0, worked: 100, questions: 0, avgMs: 28_000 },
      { key: 'opencode anthropic/claude-sonnet-5-5', name: 'anthropic/claude-sonnet-5-5', agent: 'opencode', cost: 0, priced: 0, turns: 1, sessions: 1, tokens: 12_000, inputTokens: 10_000, outputTokens: 2_000, cacheTokens: 0, worked: 100, questions: 0, avgMs: 22_000 },
    ];
    return {
      ops: [],
      result: {
        from: today - days * 86_400_000,
        spend: 0.09,
        turns: 9,
        worked: 100,
        questions: 0,
        priced: 5,
        sessions: 5,
        tokens: 184_000,
        inputTokens: 152_000,
        outputTokens: 32_000,
        cacheTokens: 96_000,
        daily,
        harnesses,
        projects: [{ key: '~/code/wisp', name: 'wisp', ...projectRow }],
        runners,
      },
    };
  },
  'budget.view': (a, ctx) =>
    // ?seed=vendordown: Claude Code with 62% of its 5-hour window left, the target the card picks
    obj(ctx.row('config', 'setting', 'runtime.vendorDown'))['value'] === true && str(obj(a), 'agent') === 'claude'
      ? { ops: [], result: [{ account: 'default', at: null, windows: [{ id: 'five_hour', label: '5h', used: 0.38, resetsAt: Date.now() + 3 * H }, { id: 'seven_day', label: 'Weekly', used: 0.2, resetsAt: Date.now() + 90 * H }] }] }
      :
    // no plan windows reported yet (MOCK_COMPOSER: Claude's; MOCK_HOLD: Claude's weekly at 91%, the harness chip's ring)
    ({ ops: [], result: BURN && str(obj(a), 'agent') === 'antigravity' ? [BURN_VIEW] : HOLD && str(obj(a), 'agent') === 'claude' ? [{ account: 'default', at: null, windows: [{ id: 'five_hour', label: '5h', used: 0.3 }, { id: 'seven_day', label: 'Weekly', used: 0.91 }] }] : COMPOSER && str(obj(a), 'agent') === 'claude' ? [{ account: 'default', at: null, windows: [{ id: 'five_hour', label: '5h', used: 0.42 }, { id: 'seven_day', label: 'Week', used: 0.18 }] }] : [] }),
  // Ask near the limit (budget.ask, ADR-0091): the mock's windows are far from any line, so every send goes; with
  // MOCK_HOLD the box shows the hold row (Claude's weekly window at 91%, past the 90% line, resetting in 2 days)
  'budget.ask': (a) => ({
    ops: [],
    result:
      HOLD && str(obj(a), 'agent') === 'claude'
        ? { agent: 'claude', account: 'default', window: 'seven_day', label: 'Weekly', used: 0.91, line: 0.9, to: [0.91, 0.912], resetsAt: Date.now() + 2 * 86_400_000, why: 'Weekly usage window is at 91%, past your 90% line.' }
        : null,
  }),
  // the side panel's Preview: nothing runs yet, package.json's dev script to start from
  'terminal.run.info': () => ({ ops: [], result: { open: false, port: 41234, dir: '~/code/wisp-repo', guess: 'npm run dev' } }),
  'terminal.run.start': () => ({ ops: [], result: { ok: true, started: true, port: 41234, dir: '~/code/wisp-repo' } }),
  'terminal.close': () => ({ ops: [], result: { ok: true } }),
  // Design mode (ADR-0182): a My Stuff app shown in the task's preview; the mock has no proxy, so no page loads
  'terminal.preview.attach': () => ({ ops: [], result: {} }),
  'terminal.preview.answered': () => ({ ops: [], result: null }),
  'terminal.app.open': () => ({ ops: [], result: { ok: true } }),
  'terminal.shell.info': () => ({ ops: [], result: { supported: true, open: false, app: true, name: 'zsh' } }),
  // the side panel's Shell: a login shell starts (its stream is vite-mock.ts shellStream)
  'terminal.shell.start': () => ({ ops: [], result: { ok: true, started: true, dir: '~/code/wisp' } }),
  'terminal.input': () => ({ ops: [], result: { ok: true } }),
  // a member's track record (F-crew-13): Ada's jobs, the tokens they used, where they went
  'crew.stats': (a) => ({
    ops: [],
    result: [
      { id: 'crew:ada', jobs: 14, done: 12, failed: 1, quiet: 3, before: 9, cost: 4.2, tokens: 84_000, days: Number(obj(a)['days'] ?? 30), byKind: { checkin: { runs: 60, tokens: 60_000, quiet: 3 }, delegated: { runs: 4, tokens: 24_000, quiet: 0 } }, top: [{ id: 's0000', title: 'Review the reconnect fix against the sync spec', job: 'delegated', tokens: 21_000 }], limits: LIMITS.map((l) => ({ ...l, mine: l.window === 'seven_day' ? 0.18 : 0.12 })) },
      { id: 'crew:linus', jobs: 31, done: 30, failed: 0, quiet: 0, tokens: 120_000, limits: LIMITS.slice(0, 1).map((l) => ({ ...l, mine: 0.12 })) },
      { id: 'crew:grace', jobs: 4, done: 4, failed: 0, quiet: 2 },
    ],
  }),
  // Skills and instructions on this computer (F-crew-10's From this computer…)
  'crew.kit': () => ({
    ops: [],
    result: [
      { name: 'release-notes', description: 'Writing release notes or a CHANGELOG entry.', path: '~/.claude/skills/release-notes', from: 'home', body: '1. Read the commits since the last tag.' },
      { name: 'review-sync', description: 'Reviewing a change to the sync protocol against docs/sync.md.', path: '~/.claude/skills/review-sync', from: 'home', body: '1. Read docs/sync.md.\n2. Diff the change.' },
      { name: 'AGENTS.md', description: "this project's instructions", path: '~/code/wisp/AGENTS.md', from: 'project', body: '# AGENTS.md\n\nRules.' },
    ],
  }),
  // Share… (F-crew-12): the bundle, with the host's note
  'crew.export': (a) => {
    const ids = (obj(a)['ids'] as string[] | undefined) ?? [];
    return { ops: [], result: { bundle: { wispCrew: 1, members: ids.map((id) => ({ key: id.replace(/^crew:/, ''), name: id })) }, notes: obj(a)['notebook'] ? ['Their notebook goes along: read it first.'] : [], file: `${(ids[0] ?? 'crew').replace(/^crew:/, '')}.crew.json` } };
  },
  // Settings → Machines → This computer over SSH, as v1's reference showed it (names the same length, not the same)
  'machines.reachable': () => ({
    ops: [],
    result: {
      user: 'dev1',
      hostname: 'studio-macbook-pro-1',
      ssh: { running: true, banner: 'SSH-2.0-OpenSSH_9.9', port: 22 },
      tailscale: { installed: true, running: true, name: 'studio-macbook-pro-1.tail24f2b2.ts.net' },
      keys: 3,
      target: 'dev1@studio-macbook-pro-1.tail24f2b2.ts.net',
      supported: true,
    },
  }),
  // Add to your phone's wisp Grid way (ADR-0161): the mock isn't signed in to a grid, so the pane shows the sign-in first
  'grid-client.phonePair': () => {
    throw new Error('Not signed in to wisp Cloud');
  },
  // Machines → Add to your phone (ADR-0161): the mock has no host key, so the pane shows the address to type
  'machines.phoneCode': () => ({
    ops: [],
    result: { user: 'dev1', hostname: 'studio-macbook-pro-1.local', ssh: { running: true, banner: 'SSH-2.0-OpenSSH_9.9', port: 22 }, supported: true, codes: [] },
  }),
  'runtime.cold': () => ({ ops: [], result: { cache: null, compact: null } }), // a small task: no cache hint, no Compact now
  'stuff.targets': () => ({ ops: [], result: [] }), // no grid to publish to
  // plugins/share/api/bindings/share/GuestOf.ts: no grid signed in here, so a live guest link says sign in first
  'share.guestOf': () => ({ ops: [], result: { requests: [], needs: 'Sign in to wisp Grid first (Settings → Cloud): a guest reaches this task through it.' } }),
  // a read (QA round 13 #1), in the shape a real `wisp serve` answers (plugins/stuff/ui/test/goldens/share-preview.json):
  // no grid signed in here, so Share says sign in first
  'share.preview': () => ({
    ops: [],
    result: {
      bundle: {
        wispTask: 1,
        id: 'share-mock',
        level: 'report',
        title: 'Fix add',
        needs: ['harness:claude'],
        spec: { prompt: 'fix the add bug, <secret>', cwd: '<project>' },
        formula: {},
        report: { answers: [{ prompt: 'fix the add bug, <secret>', status: 'done', blocks: [] }], files: ['math.js'] },
        redacted: { path: 1, secret: 2 },
      },
      redactions: [
        { kind: 'path', at: 'spec/cwd', was: '/Users/dev/proj', now: '<project>' },
        { kind: 'secret', at: 'spec/prompt', was: 'toke…efgh', now: '<secret>' },
        { kind: 'secret', at: 'report/answers/0/prompt', was: 'toke…efgh', now: '<secret>' },
      ],
      shared: null,
      work: { kind: 'files' },
      targets: [],
    },
  }),
  // the panes wisp ships (v1 GET /stuff/starters); Add keeps one in My Stuff
  'stuff.starters': () => ({
    ops: [],
    result: {
      starters: [
        { id: 'prs', name: 'Open pull requests', description: 'Your open PRs by repo, with their checks' },
        { id: 'usage', name: 'Token budget', description: 'What each harness spent this week' },
      ],
    },
  }),
  // a pinned pane: the app served here (the mock's own page), what it may use, and Allow (answered as asked)
  // your saved launch defaults (agent profiles): none saved here, so New task's own defaults apply
  // a computer's projects (`resources.export`, kind project): what Run on checks for a checkout first; the server's
  // shape, the resources themselves
  // (`kinds` given: only those, as the server's ExportArgs; the mock keeps no `goal` defaults, so New task's Judges start empty)
  'resources.export': (a, ctx) => {
    const kinds = Array.isArray(obj(a)['kinds']) ? (obj(a)['kinds'] as unknown[]) : [];
    if (kinds.length && !kinds.includes('project')) return { ops: [], result: [] };
    return {
      ops: [],
      result: ctx
        .rows('config')
        .filter((r) => r.e === 'project')
        .map((r) => ({ kind: 'project', name: String(obj(r.v)['name'] ?? ''), spec: { path: String(obj(r.v)['path'] ?? '') } })),
    };
  },
  // New task's Formula or task file… (`resources.overlay`, ADR-0111): the mock reads no YAML, so a picked file is one
  // agent `critic`; a task file (`task:` in it) also gives its prompt and names that agent; a name it can't know is refused
  // as the server says it
  'resources.overlay': (a) => {
    const text = String(obj(a)['text'] ?? '');
    const name = String(obj(a)['name'] ?? 'formula.yml');
    const overlay = { agents: [{ name: 'critic', harness: 'claude', model: 'opus' }] };
    const asked = /\bagent:\s*([\w-]+)/.exec(text)?.[1];
    if (asked && asked !== 'critic') return { ops: [], result: { overlay, problems: [`${name}: no agent named ${asked}: agents has critic (or claude, codex, auto)`] } };
    const prompt = /\bprompt:\s*([^,}\n]+)/.exec(text)?.[1]?.trim();
    return { ops: [], result: { overlay, agents: ['critic'], ...(/\btask:/.test(text) && { task: { prompt: prompt ?? '', agent: 'critic' } }) } };
  },
  // your GitHub repos (git.githubRepos, wisp-git-api GithubRepo): two to clone, newest pushed first
  'git.githubRepos': () => ({
    ops: [],
    result: [
      { repo: 'octo/api', url: 'https://github.com/octo/api', description: 'The HTTP API', private: true, fork: false, pushedAt: '2026-11-16T10:00:00Z' },
      { repo: 'octo/site', url: 'https://github.com/octo/site', description: '', private: false, fork: true, pushedAt: '2026-11-10T10:00:00Z' },
    ],
  }),
  // a project added on this computer (`resources.apply`, kind project): a Run on checkout joins its projects; its
  // colour as its spec says (Edit project's swatches), none: the UI's colour from its name
  'resources.apply': (a, ctx) => {
    const list = Array.isArray(obj(a)['resources']) ? (obj(a)['resources'] as Args[]) : [];
    keepTriggers(list);
    const ops: EntityOp[] = list
      .filter((r) => r['kind'] === 'project')
      .map((r) => {
        // the mock's project rows are keyed `<peer>:<name>` and the UI sends that id back as the name: the same row
        const raw = String(r['name'] ?? '');
        const name = raw.startsWith(`${ctx.peer}:`) ? raw.slice(ctx.peer.length + 1) : raw;
        const had = ctx.rows('config').find((x) => x.e === 'project' && x.id === `${ctx.peer}:${name}`);
        const path = String(obj(r['spec'])['path'] ?? obj(had?.v)['path'] ?? '');
        const color = obj(r['spec'])['color'];
        return { topic: 'config' as Topic, e: 'project', id: `${ctx.peer}:${name}`, op: 'upsert', v: { id: `${ctx.peer}:${name}`, name, path, ...(typeof color === 'string' && color && { color }) } };
      });
    return { ops, result: { applied: ops.length } };
  },
  // a folder as a project (`runtime.projectAdd`, ADR-0077), named as the server names it: the same folder is the
  // project it is; else the name asked for (or the folder's last part, lower case, spaces as `-`), `-2`, `-3`… if taken
  'runtime.projectAdd': (a, ctx) => {
    const typed = str(obj(a), 'path').trim();
    if (!typed.startsWith('/') && !/^[A-Za-z]:[\\/]/.test(typed)) refuse('invalid', `path: ${typed} isn't a full path to a folder`);
    const tidy = (p: string): string => p.trim().replace(/(?:\/\.?)+$/, '') || '/';
    const path = tidy(typed);
    const rows = ctx.rows('config').filter((r) => r.e === 'project').map((r) => obj(r.v));
    const had = rows.find((v) => tidy(String(v['path'] ?? '')) === path);
    if (had) return { ops: [], result: { name: String(had['name'] ?? ''), path, created: false } };
    const last = (path.split(/[\\/]/).pop() ?? '').replace(/\.git$/, '').toLowerCase().replace(/ /g, '-');
    const asked = obj(a)['name'];
    const base = (typeof asked === 'string' ? asked.trim() : '') || last || 'project';
    const taken = new Set(rows.map((v) => String(v['name'] ?? '')));
    let name = base;
    for (let i = 2; taken.has(name); i++) name = `${base}-${i}`;
    // a colour of its own, as the server gives one (kinds/project.rs new_color): the one the fewest projects have
    const used = (c: string): number => rows.filter((v) => v['color'] === c).length;
    const color = [...AUTO_PROJECT_COLORS].sort((x, y) => used(x) - used(y))[0] ?? 'violet';
    const op: EntityOp = { topic: 'config' as Topic, e: 'project', id: `${ctx.peer}:${name}`, op: 'upsert', v: { id: `${ctx.peer}:${name}`, name, path, color } };
    return { ops: [op], result: { name, path, created: true } };
  },
  // a folder's repo (git.origin): the project's folder is a checkout of wisp's repo; anything else isn't a repo
  'git.origin': (a, ctx) => {
    const path = str(obj(a), 'path');
    const p = ctx
      .rows('config')
      .map((r) => obj(r.v))
      .find((v) => typeof v['path'] === 'string' && v['path'] !== '' && (path === v['path'] || path.startsWith(`${String(v['path'])}/`)));
    return { ops: [], result: p ? { origin: 'git@github.com:WispAgents/wisp.git', root: String(p['path']) } : { origin: '', root: '' } };
  },
  // this computer's checkout of a repo (git.checkout): a known folder with that repo, else a clone where clones go
  'git.checkout': (a, ctx) => {
    const x = obj(a);
    const known = Array.isArray(x['known']) ? (x['known'] as string[]) : [];
    const name = (str(x, 'url').split('/').pop() ?? 'repo').replace(/\.git$/, '');
    return { ops: [], result: known[0] ? { dir: known[0], existed: true } : { dir: `/Users/${ctx.peer}/code/${name}`, existed: false } };
  },
  'stuff.launch': () => ({ ops: [], result: { port: 4593, url: `${globalThis.location?.origin ?? 'http://localhost:4593'}/__mock/app` } }),
  'stuff.grant': () => ({ ops: [], result: { allowed: ['tasks:read', 'tasks:write'], changed: false } }),
  'stuff.allow': (a) => ({ ops: [], result: { id: str(obj(a), 'id'), allowed: obj(a)['uses'] } }),
  'stuff.addStarter': (a) => ({ ops: [], result: { id: `st-${String(obj(a)['id'])}`, kind: 'app', title: String(obj(a)['id']) } }),
  // a member's fields (the editor, Org's links): patched on the crew topic, as the crew host does
  // Add to your crew (crew.create): the member as the form sent it, under the id the form made (refused when the name is
  // taken, as crew core is)
  'crew.create': (a, ctx) => {
    const { checkin: _checkin, ...m } = obj(a);
    const id = typeof m['id'] === 'string' ? m['id'] : `crew:${String(m['name'] ?? 'new').toLowerCase()}`;
    const taken = ctx.rows('crew').filter((r) => r.e === 'crew_member').map((r) => r.v as { name?: string });
    if (taken.some((x) => x.name?.toLowerCase() === String(m['name'] ?? '').toLowerCase())) refuse('invalid', `${String(m['name'])} is taken`);
    const member = { kit: [], team: [], paused: false, notebook: '', wakeAt: null, checkins: 0, lastCheckinAt: null, lastMinute: null, ...m, id, createdAt: Date.now() };
    return { ops: [{ topic: 'crew', e: 'crew_member', id, op: 'upsert', v: member }], result: member };
  },
  'crew.update': (a, ctx) => {
    const { id, ...patch } = obj(a);
    if (typeof id !== 'string' || ctx.row('crew', 'crew_member', id) === undefined) refuse('not_found', `no crew member ${String(id)}`);
    // offers come as settles ({id, state, names}): kept on the offer they settle, as crew core offers::settle does
    const row = ctx.row('crew', 'crew_member', id as string) as { offers?: { id: string }[] } | undefined;
    if (Array.isArray(patch['offers'])) {
      const list = patch['offers'] as { id: string; state: string; names: string[] }[];
      patch['offers'] = (row?.offers ?? []).map((o) => {
        const s = list.find((x) => x.id === o.id);
        return s ? { ...o, state: s.state, names: s.names } : o;
      });
    }
    const ops: PatchOp[] = Object.entries(patch).map(([k, v]) => ({ op: 'add', path: `/${k}`, value: v }));
    return { ops: [{ topic: 'crew', e: 'crew_member', id: id as string, op: 'patch', ops }], result: { ...(ctx.row('crew', 'crew_member', id as string) as object), ...patch } };
  },
  'plugins.ui': () => ({ ops: [], result: [] }),
  // what Auto would run (router.preview, v1 POST /router/preview), as v1's reference shows it: Claude Code's default
  // model, Opus worth a try, three others; Never pick lists go in `blocked`
  'router.preview': (a) => {
    const alt = (agent: string, model: string, effort: string, label: string, chance: number, usd: number) => ({ agent, model, effort, key: `${agent}:${model}:${effort}`, label, chance, usd });
    return {
      ops: [],
      result: {
        pick: { agent: 'claude', model: '', effort: '', key: 'claude::', label: 'Claude Code' },
        why: `your usual pick (4 of yours) · Medium thinking for Balanced`,
        goal: 'balanced',
        type: 'feature',
        chance: 0.83,
        usd: 0.11,
        minutes: 1,
        suggest: { ...alt('claude', 'opus', 'high', 'Claude Code · Opus · High', 0.89, 0.28), trying: false, why: '89% expected from public benchmarks' },
        alternatives: [
          alt('claude', 'opus', 'high', 'Claude Code · Opus · High', 0.89, 0.28),
          alt('codex', 'gpt-5.5-codex', 'high', 'Codex · Codex · High', 0.88, 0.34),
          alt('codex', '', '', 'Codex', 0.85, 0.25),
          alt('claude', 'fable', '', 'Claude Code · Fable', 0.5, 0.3),
        ],
      },
    };
  },
  // a project's GitHub issues (issues.list): the mock's projects have no GitHub remote, so it answers as the peer
  // does then (plugins/issues/core no_remote); Linear and Jira aren't connected
  'issues.list': (a, ctx) => {
    const id = str(obj(a), 'project');
    const name = String((ctx.row('config', 'project', id) as { name?: string } | undefined)?.name ?? (id || 'This project'));
    return {
      ops: [],
      result: { source: str(obj(a), 'source') || 'github', issues: [], linear: false, jira: false, error: `${name} has no GitHub remote, so it has no issues to list.`, fix: 'remote' },
    };
  },
  // what other agents did here (runtime.pastSessions, ADR-0255)
  'runtime.pastSessions': () => ({
    ops: [],
    result: [
      { harness: 'claude', id: 'old-1', cwd: '/Users/me/code/web', root: '/Users/me/code/web', title: 'Fix the checkout total', startedAt: Date.now() - 9e6, updatedAt: Date.now() - 7.2e6, prompts: 1 },
      { harness: 'codex', id: 'old-2', cwd: '/Users/me/code/web', root: '/Users/me/code/web', title: 'Move the cart to server actions', startedAt: Date.now() - 9e7, updatedAt: Date.now() - 8.64e7, prompts: 1 },
    ],
  }),
  // git repos found on this machine (runtime.discover, v1 GET /discover): what v1's reference shows under Projects
  'runtime.discover': () => ({
    ops: [],
    result: [
      { path: '/Users/me/code/kilocode', name: 'kilocode' },
      { path: '/Users/me/Code/kilocode', name: 'kilocode' },
      ...[30, 29, 28, 27, 26, 25, 24, 23, 22, 21, 20, 19, 18].map((n) => ({ path: `/Users/me/code/web-app-${n}`, name: `web-app-${n}` })),
      { path: '/Users/me/Code/web-app-18', name: 'web-app-18' },
      { path: '/Users/me/code/t3code-2', name: 't3code-2' },
      { path: '/Users/me/Code/t3code-2', name: 't3code-2' },
      ...[17, 16, 15].flatMap((n) => [
        { path: `/Users/me/code/web-app-${n}`, name: `web-app-${n}` },
        { path: `/Users/me/Code/web-app-${n}`, name: `web-app-${n}` },
      ]),
    ],
  }),
  // Automations: no recipes or triggers yet (v1's reference shows Recipes 0 · Triggers 0)
  'automations.tasks': () => ({ ops: [], result: COMPOSER ? RECIPES : [] }),
  'automations.task.run': () => ({ ops: [], result: {} }),
  // the MCP server event trigger's pickers (ADR-0146): one remote connector serving events, one serving none
  'connectors.list': () => ({
    ops: [],
    result: {
      connectors: [
        { id: 'pagerduty', name: 'pagerduty', transport: 'remote', url: 'https://mcp.pagerduty.example/mcp', enabled: true },
        { id: 'docs', name: 'docs', transport: 'remote', url: 'https://mcp.docs.example/mcp', enabled: true },
      ],
      found: [],
      hidden: [],
      reach: [],
    },
  }),
  'connectors.events': (a) => ({
    ops: [],
    result:
      (a as { id?: string }).id === 'pagerduty'
        ? {
            served: true,
            events: [
              {
                name: 'incident.created',
                description: 'A new incident',
                delivery: ['webhook', 'push', 'poll'],
                inputSchema: { type: 'object', properties: { severity: { type: 'string', enum: ['P1', 'P2', 'P3'] }, service: { type: 'string', description: 'Any service' }, urgent: { type: 'boolean' } } },
              },
              { name: 'incident.resolved', delivery: ['poll'], inputSchema: { type: 'object', properties: {} } },
            ],
          }
        : { served: false, events: [] },
  }),
  // the switch and Delete (audit H4): the mock has no triggers, so nothing to change
  'automations.trigger.switch': () => ({ ops: [], result: { ok: true } }),
  'automations.trigger.remove': () => ({ ops: [], result: { ok: true } }),
  // Compare runs' Keep this: the other runs' folders (none on the mock)
  'worktrees.clean': () => ({ ops: [], result: { queued: 0 } }),
  // Settings → Secrets (wisp.secrets, ADR-0190): 1Password through its desktop app, two vaults, and a request's
  // answer; the mock never holds a value (a provide is answered with the request's state alone)
  'secrets.status': () => ({ ops: [], result: { enabled: true, providers: [{ id: '1password', label: '1Password', state: 'ok', how: 'desktop', hasToken: false, account: 'my.1password.com', version: '2.31.0', installUrl: 'https://developer.1password.com/docs/cli/get-started/' }] } }),
  'secrets.list': () => ({
    ops: [],
    result: [
      { name: 'LINEAR_API_KEY', kind: 'reference', reference: 'op://Work/Linear/credential', provider: '1password' },
      { name: 'SLACK_BOT_TOKEN', kind: 'value' },
      // wisp's own keys: Settings → Secrets folds them into Kept by wisp
      { name: 'connector:linear:oauth', kind: 'wisp' },
      { name: 'connector:linear:refresh', kind: 'wisp' },
      { name: 'connector:posthog:oauth', kind: 'wisp' },
      { name: 'machines.33dbfa', kind: 'wisp' },
      { name: 'machines.78b181', kind: 'wisp' },
    ],
  }),
  'secrets.vaults': () => ({ ops: [], result: [{ id: 'v1', name: 'Work' }, { id: 'v2', name: 'Private' }] }),
  'secrets.items': (a) => ({ ops: [], result: (a as { vault?: string }).vault === 'Work' ? [{ id: 'i1', title: 'Vercel' }, { id: 'i2', title: 'Linear' }] : [{ id: 'i3', title: 'Router' }] }),
  'secrets.fields': (a) => {
    const { vault = '', item = '' } = a as { vault?: string; item?: string };
    const title = item === 'i1' ? 'Vercel' : item === 'i2' ? 'Linear' : 'Router';
    return { ops: [], result: [{ id: 'credential', label: 'credential', reference: `op://${vault}/${title}/credential`, concealed: true }, { id: 'username', label: 'username', reference: `op://${vault}/${title}/username`, concealed: false }] };
  },
  'secrets.setRef': (a) => ({ ops: [], result: { name: (a as { name: string }).name, kind: 'reference', reference: (a as { reference: string }).reference, provider: '1password' } }),
  'secrets.set': (a) => ({ ops: [], result: { name: (a as { name: string }).name, kind: 'value' } }),
  'secrets.remove': () => ({ ops: [], result: {} }),
  'secrets.token': (a) => ({ ops: [], result: { id: '1password', label: '1Password', state: 'ok', how: (a as { token?: string }).token ? 'service' : 'desktop', hasToken: Boolean((a as { token?: string }).token) } }),
  'secrets.provide': (a) => ({ ops: [], result: { id: (a as { id: string }).id, state: 'provided', source: (a as { reference?: string }).reference ? '1password' : 'typed' } }),
  'secrets.decline': (a) => ({ ops: [], result: { id: (a as { id: string }).id, state: 'declined' } }),
  'channels.status': () => ({ ops: [], result: { cloud: false, channels: mockPhone.value } }),
  'channels.setup': (a, ctx) => {
    const c = setupPhone(obj(a));
    if (c.state === 'checking') ctx.later(1500, () => {
        const next = settle(c.transport);
        return next ? [phoneOp(ctx.peer, next)] : [];
      });
    return { ops: [phoneOp(ctx.peer, c)], result: c };
  },
  // Slack's manifest (its socket-mode one: this mock isn't a cloud computer), Discord's invite
  'channels.extra': (a) => {
    const x = obj(a);
    const what = `${str(x, 'channel')}/${str(x, 'what')}`;
    if (what === 'slack/manifest')
      return {
        ops: [],
        result: {
          display_information: { name: 'wisp', description: 'Start and steer your wisp tasks from Slack.', background_color: '#1a1a1a' },
          features: { app_home: { home_tab_enabled: false, messages_tab_enabled: true, messages_tab_read_only_enabled: false }, bot_user: { display_name: 'wisp', always_online: true } },
          oauth_config: { scopes: { bot: ['app_mentions:read', 'chat:write', 'chat:write.customize', 'im:history'] } },
          settings: { event_subscriptions: { bot_events: ['app_mention', 'message.im'] }, interactivity: { is_enabled: true }, org_deploy_enabled: false, socket_mode_enabled: true, token_rotation_enabled: false },
        },
      };
    if (what === 'discord/invite') return { ops: [], result: { url: 'https://discord.com/oauth2/authorize?client_id=1234567890&scope=bot+applications.commands&permissions=309237713920' } };
    return refuse('not_found', `${what}: none`);
  },
  'channels.rotate': () => ({ ops: [], result: { status: 409, body: { error: 'This cloud computer has no address.' } } }),
  // a test through ntfy and Telegram goes; Slack, Discord and GitHub answer only where they're asked
  'channels.test': (a) => {
    const name = str(obj(a), 'channel');
    const c = mockPhone.value.find((x) => x.transport === name);
    if (!c?.enabled) return { ops: [], result: [{ channel: name, outcome: 'failed', error: `${name} is off: switch it on first.` }] };
    return { ops: [], result: [{ channel: name, outcome: name === 'ntfy' || name === 'telegram' ? 'sent' : 'unprompted' }] };
  },
  'router.view': () => ({ ops: [], result: { settings: { blocked: [] } } }),
  'router.set': () => ({ ops: [], result: {} }),
  // a folder picker's suggestions (runtime.folders, v1 GET /fs?q=): a small home, answered in the form typed
  'runtime.folders': (a) => {
    const q = str(obj(a), 'q');
    const tree = ['~/code', '~/code/api', '~/code/web', '~/code/wisp', '~/Documents', '~/Downloads', '~/notes'];
    const dir = q.endsWith('/') ? q.slice(0, -1) : q.slice(0, q.lastIndexOf('/'));
    const start = q.slice(q.lastIndexOf('/') + 1).toLowerCase();
    return {
      ops: [],
      result: tree.filter(
        (p) =>
          p.slice(0, p.lastIndexOf('/')) === dir &&
          p
            .slice(p.lastIndexOf('/') + 1)
            .toLowerCase()
            .startsWith(start),
      ),
    };
  },
  // the Org chart's layout (v1 /crew-layout): none placed until you move a card; a save answers what it kept
  'crew.layout': () => ({ ops: [], result: mockLayout.value }),
  'crew.set_layout': (a) => ((mockLayout.value = (obj(a)['layout'] ?? {}) as Record<string, unknown>), { ops: [], result: mockLayout.value }),
  'plugins.list': () => ({ ops: [], result: [] }), // Settings → Plugins: nothing of your own, no built-ins listed by the mock
  'plugins.styles': () => ({ ops: [], result: [] }),
  'git.tools': () => ({ ops: [], result: { git: { installed: true }, gh: { installed: true, signedIn: true } } }), // Home's GitHub tip: gh signed in, so no tip // trusted themes' part styles: none in the mock
  'runtime.fork': (a, ctx) => copyTask(obj(a), ctx, 'fork'),
  'runtime.rewindPreview': (a, ctx) => {
    const x = obj(a);
    const gone = turnsFrom(ctx, str(x, 'id'), str(x, 'turnId'));
    const files = { files: ['src/session.ts', 'src/cookie.ts', 'test/session.test.ts', 'README.md'], commits: 1 };
    return { ops: [], result: { messages: gone.length, agent: 'Claude Code', how: 'native', running: false, helpers: [], queued: 0, files } };
  },
  'runtime.rewind': (a, ctx) => {
    const x = obj(a);
    const id = str(x, 'id');
    const gone = turnsFrom(ctx, id, str(x, 'turnId'));
    mockTaken.set(id, gone);
    const v = gone[0]?.v ?? {};
    const attachments = obj(v['body'])['attachments'] ?? [];
    return {
      ops: [...gone.map((r): EntityOp => ({ topic: own(id), e: 'turn', id: r.id, op: 'del' })), ...sessionPatch(ctx, id, [{ op: 'add', path: '/summary/rewound', value: gone.length }, { op: 'replace', path: '/summary/turnCount', value: Number(v['idx']) }])],
      result: { text: v['prompt'], attachments, messages: gone.length, how: 'native', files: x['files'] === true },
    };
  },
  'runtime.rewindUndo': (a, ctx) => {
    const id = str(obj(a), 'id');
    const back = mockTaken.get(id) ?? refuse('conflict', 'There’s nothing to bring back.');
    mockTaken.delete(id);
    return {
      ops: [...back.map((r): EntityOp => ({ topic: own(id), e: 'turn', id: r.id, op: 'upsert', v: r.v as never })), ...sessionPatch(ctx, id, [{ op: 'remove', path: '/summary/rewound' }, { op: 'replace', path: '/summary/turnCount', value: Number(back.at(-1)?.v['idx']) + 1 }])],
      result: { messages: back.length, kept: false },
    };
  },
  'runtime.setMode': (a, ctx) => {
    const x = obj(a);
    const mode = str(x, 'mode');
    if (!['plan', 'edits', 'auto'].includes(mode)) refuse('invalid', 'mode is plan, edits or auto');
    // a capped task (F-chan-10): the user's switch above the cap lifts it, as runtime's mode_asked does
    const id = str(x, 'id');
    const cap = obj(obj(ctx.row('list', 'session', id))['summary'])['capped'];
    const rank: Record<string, number> = { plan: 0, edits: 1, auto: 2 };
    const lift = typeof cap === 'string' && (rank[mode] ?? 2) > (rank[cap] ?? 1);
    return { ops: sessionPatch(ctx, id, [{ op: 'replace', path: '/summary/mode', value: mode }, ...(lift ? [{ op: 'remove' as const, path: '/summary/capped' }] : [])]) };
  },
  'runtime.setAgent': (a, ctx) => {
    const x = obj(a);
    return { ops: sessionPatch(ctx, str(x, 'id'), [{ op: 'replace', path: '/agent', value: str(x, 'agent') }]) };
  },
  'runtime.forLater': (a, ctx) => {
    const x = obj(a);
    return { ops: sessionPatch(ctx, str(x, 'id'), [{ op: 'replace', path: '/summary/forLater', value: x['forLater'] === true }]) };
  },
  // a plugin's slot on a task, as runtime host ops.rs set_ext (More → Ledger mode writes `wisp.view`); null clears it
  'runtime.setExt': (a, ctx) => {
    const x = obj(a);
    const id = str(x, 'id');
    const { [str(x, 'plugin')]: _was, ...rest } = obj(obj(obj(ctx.row('list', 'session', id))['body'])['ext']);
    const value = x['value'] === null || x['value'] === undefined ? rest : { ...rest, [str(x, 'plugin')]: x['value'] };
    return { ops: sessionPatch(ctx, id, [{ op: 'add', path: '/body/ext', value }]) };
  },
  'runtime.pin': (a, ctx) => {
    const x = obj(a);
    return { ops: sessionPatch(ctx, str(x, 'id'), [{ op: 'replace', path: '/summary/pinned', value: x['pinned'] === true }]) };
  },
  'goal.set': (a, ctx) => {
    const x = obj(a);
    // as wisp.goal's goal.set: `name` is optional (a typed Done when has none) and an empty text clears the goal;
    // a new goal is `working` (the status the band and the reply's Goal chip read)
    const text = typeof x['text'] === 'string' ? x['text'].trim() : '';
    const name = typeof x['name'] === 'string' ? x['name'] : '';
    const value = text ? { text, ...(name && { name, setAt: ctx.now() }), status: 'working', round: 0, checks: [] } : null;
    return { ops: sessionPatch(ctx, str(x, 'id'), [{ op: 'replace', path: '/summary/goal', value }]) };
  },
  // the goals a formula declares by name (`goals:`, ADR-0110), as wisp.goal's `goal.declared` answers: each as
  // stored, with its name (a long one shows how Goal…'s menu fits it)
  // `WISP_MOCK_GOALS=30 npx vite`: a formula with many (owner-list #63: Goal…'s filter, its cap and All goals…)
  'goal.declared': () => ({
    ops: [],
    result: [
      { name: 'tests-green', text: 'Every test passes in the Rust and web suites, with no unhandled errors left in the run', maxRounds: 3 },
      { name: 'docs-clean', text: 'the docs build without a warning, every link resolves and each new page is in the sidebar' },
      ...MANY_GOALS.slice(0, Math.max(0, Number((globalThis as { process?: { env: Record<string, string | undefined> } }).process?.env['WISP_MOCK_GOALS'] ?? 0) - 2)),
    ],
  }),
  // Ship it: a pull request, after the push (the pending state shows meanwhile)
  'ship.open': (a, ctx) => {
    const id = str(obj(a), 'id');
    const n = 800 + (Math.floor(ctx.now() / 1000) % 100);
    return { ops: sessionPatch(ctx, id, [{ op: 'add', path: '/summary/pr', value: { number: n, state: 'OPEN', url: `https://github.com/example/repo/pull/${n}` } }]), result: { number: n } };
  },
  // the PR row's Steward switch (ADR-0132): on watches the PR, off drops it
  'ship.steward': (a, ctx) => {
    const id = str(obj(a), 'session');
    const mode = str(obj(a), 'mode');
    const key = id.includes(':') ? id : `${ctx.peer}:${id}`;
    const value = mode === 'off' ? null : { mode, step: 'watching', why: '' };
    return { ops: sessionPatch(ctx, key, [{ op: 'add', path: '/summary/steward', value }]), result: value };
  },
  // the Runs card's Wake switch and stop following (ADR-0176): the row's `runs` as wisp.ship writes them
  'ship.run_wake': (a, ctx) => runsWrite(a, ctx, (r, x) => ({ ...r, wake: x['wake'] !== false })),
  'ship.run_detach': (a, ctx) => runsWrite(a, ctx, () => undefined),
  // wisp.terminal's list for this computer, as a Mac answers it (v1's reference: In wisp first)
  'terminal.apps': () => ({
    ops: [],
    result: {
      terminals: [
        { id: 'wisp', label: 'In wisp' },
        { id: 'terminal', label: 'Terminal' },
        { id: 'iterm', label: 'iTerm' },
        { id: 'custom', label: 'Custom command…' },
      ],
      defaultTerminal: 'wisp',
    },
  }),
  'checkpoint.restore': (a, ctx) => ({ ops: sessionPatch(ctx, str(obj(a), 'id'), [touch(ctx)]), result: { restored: true } }),
  'settings.set': (a, ctx) => {
    const x = obj(a);
    const key = str(x, 'key');
    const prev = obj(ctx.row('config', 'setting', key));
    if (typeof prev['locked_by'] === 'string') refuse('forbidden', `${key} is set by ${prev['locked_by']}`);
    return { ops: [{ topic: 'config', e: 'setting', id: key, op: 'upsert', v: { key, value: x['value'] ?? null, locked_by: null } }] };
  },
  // My Stuff's Remove (wisp.stuff `stuff.remove`): the kept row leaves its topic
  'stuff.remove': (a, ctx) => {
    const id = str(obj(a), 'id');
    if (ctx.row('stuff', 'stuff.item', id) === undefined) refuse('not_found', `nothing saved as ${id}`);
    return { ops: [{ topic: 'stuff', e: 'stuff.item', id, op: 'del' }] };
  },
  'stuff.delete': (a, ctx) => {
    const id = str(obj(a), 'id');
    if (ctx.row('stuff', 'stuff', id) === undefined) refuse('not_found', `nothing saved as ${id}`);
    return { ops: [{ topic: 'stuff', e: 'stuff', id, op: 'del' }] };
  },
};
