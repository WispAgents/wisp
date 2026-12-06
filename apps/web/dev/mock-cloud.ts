// Settings → Cloud's accounts on the mock (ADR-0061): `grid-client.accounts`, `.accountSwitch` and `.accountRemove`
// answered as wisp.grid-client answers them (plugins/grid-client/api/bindings/grid-client/{Status,AccountInfo}.ts),
// each rewriting the cloud row as the plugin's view.rs does. Signed in with two accounts on ?seed=cloud
// (MOCK_CLOUD=1): ada on grid.trywisp.dev (current) and bo on wisp.acme.dev.

import type { EntityOp, Topic } from '@wisp/protocol';
import type { CommandCtx } from './mock-commands.ts';

export const CLOUD_TOPIC = 'plugin:wisp.grid-client:cloud' as Topic;

export interface MockAccount {
  key: string;
  grid: string;
  handle: string;
  machine: string;
  current: boolean;
}

const account = (grid: string, handle: string, current: boolean): MockAccount => ({ key: `${grid}#${handle}`, grid, handle, machine: '', current });

/** The seeded accounts (seed.ts's cloud row). */
export const SEED_ACCOUNTS: readonly MockAccount[] = [account('https://grid.trywisp.dev', 'ada', true), account('https://wisp.acme.dev', 'bo', false)];

type Row = Record<string, unknown> & { accounts?: MockAccount[] };

const refuse = (code: string, message: string): never => {
  throw { code, message };
};

/** The cloud row as it is now, and the id it's kept under. */
function current(ctx: CommandCtx): { id: string; row: Row } {
  for (const id of ['this', `${ctx.peer}:this`]) {
    const row = ctx.row(CLOUD_TOPIC, 'grid-client.cloud', id) as Row | undefined;
    if (row) return { id, row };
  }
  return { id: 'this', row: { signedIn: false, grid: '', handle: '', machine: '', computer: null, signin: null, accounts: [] } };
}

/** The row with `list` as its accounts, its own fields the current one's (view.rs `row`); the answer is lib.rs `status`
 * (`preview` is "": the mock is never a grid box's wisp, ADR-0064). */
function rewrite(ctx: CommandCtx, list: MockAccount[]): { ops: EntityOp[]; result: unknown } {
  const { id, row } = current(ctx);
  const c = list.find((a) => a.current);
  const v = { ...row, signedIn: !!c, grid: c?.grid ?? '', handle: c?.handle ?? '', machine: c?.machine ?? '', accounts: list };
  const status = { signedIn: v.signedIn, grid: v.grid, handle: v.handle, machine: v.machine, computer: row['computer'] ?? { on: false, state: 'off', label: '', url: '', error: '' }, accounts: list, preview: '', home: '' };
  return { ops: [{ topic: CLOUD_TOPIC, e: 'grid-client.cloud', id, op: 'upsert', v }], result: status };
}

const keyOf = (args: unknown): string => {
  const k = (args as { key?: unknown } | null)?.key;
  return typeof k === 'string' ? k : '';
};

export const CLOUD_COMMANDS: Record<string, (args: unknown, ctx: CommandCtx) => { ops: EntityOp[]; result?: unknown }> = {
  'grid-client.accounts': (_a, ctx) => ({ ops: [], result: current(ctx).row.accounts ?? [] }),
  'grid-client.accountSwitch': (a, ctx) => {
    const list = current(ctx).row.accounts ?? [];
    const key = keyOf(a);
    if (!list.some((x) => x.key === key)) return refuse('not_found', 'Not signed in to that account here.');
    return rewrite(ctx, list.map((x) => ({ ...x, current: x.key === key })));
  },
  'grid-client.accountRemove': (a, ctx) => {
    const list = current(ctx).row.accounts ?? [];
    const key = keyOf(a);
    const gone = list.find((x) => x.key === key);
    if (!gone) return refuse('not_found', 'Not signed in to that account here.');
    const left = list.filter((x) => x.key !== key);
    return rewrite(ctx, gone.current ? left.map((x, i) => ({ ...x, current: i === 0 })) : left);
  },
  // Get wisp on your phone (ADR-0169): answered as wisp.grid-client's phone.rs does (PhoneApp.ts). Signed in, the
  // account's address is offered; each phone is added at once with its link (TestFlight, Play) and its QR code (ADR-0174).
  'grid-client.phoneApp': (_a, ctx) => {
    const { row } = current(ctx);
    const kept = { ...NO_PHONE, ...((row['phone'] as Partial<MockPhone> | null | undefined) ?? {}) };
    return { ops: [], result: { ...kept, suggested: kept.email ? '' : row['signedIn'] ? `${String(row['handle'])}@example.com` : '' } };
  },
  'grid-client.phoneAppJoin': (a, ctx) => {
    const { email = '', platform = '' } = (a ?? {}) as { email?: string; platform?: string };
    if (!/^[^@\s]+@[^@\s]+\.[^@\s]{2,}$/.test(email.trim())) return refuse('invalid', "That doesn't look like an email address.");
    const { id, row } = current(ctx);
    const was = { ...NO_PHONE, ...((row['phone'] as Partial<MockPhone> | null | undefined) ?? {}) };
    const e = email.trim().toLowerCase();
    const base: MockPhone = was.email === e ? was : { ...NO_PHONE, email: e };
    const phone: MockPhone =
      platform === 'ios' ? { ...base, ios: true, iosAccess: 'added', iosLink: TESTFLIGHT_LINK, iosQr: MOCK_QR } : { ...base, android: 'added', link: PLAY_LINK, qr: MOCK_QR };
    return { ops: [{ topic: CLOUD_TOPIC, e: 'grid-client.cloud', id, op: 'upsert', v: { ...row, phone } }], result: phone };
  },
};

/** plugins/grid-client/api/bindings/grid-client/PhoneApp.ts */
interface MockPhone {
  email: string;
  ios: boolean;
  iosAccess: string;
  iosLink: string;
  iosQr: string[];
  android: string;
  link: string;
  qr: string[];
  suggested: string;
}

const NO_PHONE: MockPhone = { email: '', ios: false, iosAccess: '', iosLink: '', iosQr: [], android: '', link: '', qr: [], suggested: '' };
const PLAY_LINK = 'https://play.google.com/apps/internaltest/4700000000000000000';
const TESTFLIGHT_LINK = 'https://testflight.apple.com/join/AbC123xy';
/** a 21×21 pattern shaped like a QR code's (its three finders), enough for the dialog's look */
const MOCK_QR: string[] = Array.from({ length: 21 }, (_, y) =>
  Array.from({ length: 21 }, (_, x) => {
    const finder = (fx: number, fy: number): boolean | undefined => {
      const dx = x - fx;
      const dy = y - fy;
      if (dx < 0 || dy < 0 || dx > 6 || dy > 6) return undefined;
      return dx === 0 || dy === 0 || dx === 6 || dy === 6 || (dx >= 2 && dx <= 4 && dy >= 2 && dy <= 4);
    };
    const f = finder(0, 0) ?? finder(14, 0) ?? finder(0, 14);
    return (f ?? (x * 7 + y * 13) % 3 === 0) ? '1' : '0';
  }).join(''),
);
