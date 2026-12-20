// The mock's wisp-git (git.changes, git.stage, git.revert, git.commit): a task's diff built from its turns' own
// changes (each one's file before and its edits, as v1's seed has them), so the Changes pane shows what v1's did
// (qa/parity.mjs task.changes). Stage, revert and commit answer as the server does, and change what the next read says.

type Args = Record<string, unknown>;
interface Row {
  op: string;
  text?: string;
  a?: number;
  b?: number;
  count?: number;
}
interface Change {
  file?: string;
  op?: string;
  beforeFile?: string;
  edits?: { before?: string; after?: string }[];
}

const str = (a: Args, k: string): string => (typeof a[k] === 'string' ? (a[k] as string) : '');

/** wisp-git's mask (plugins/git/core/src/mask.rs): `.env`, `.env.*` but not `.example`/`.sample`; KEY=•••• */
export const isEnvFile = (path: string): boolean => {
  const base = path.split(/[\\/]/).pop() ?? path;
  return /^\.env(\.[\w.-]+)?$/.test(base) && !/\.(example|sample)$/i.test(base);
};
export const maskLine = (line: string): string => {
  const t = line.trimStart();
  if (!t || t.startsWith('#')) return line;
  const m = /^(\s*(?:export\s+)?[A-Za-z_][\w.-]*\s*[=:]\s*)(.*)$/.exec(line);
  if (m) return m[2] ? `${m[1]}••••` : line;
  return `${line.slice(0, line.length - t.length)}••••`;
};

/** before → after as git's rows: the common start and end as context, the middle removed then added. */
export function rowsOf(before: string, after: string): Row[] {
  const lines = (t: string): string[] => (t === '' ? [] : t.replace(/\n$/, '').split('\n')); // an empty file has no lines
  const a = lines(before);
  const b = lines(after);
  let s = 0;
  while (s < a.length && s < b.length && a[s] === b[s]) s++;
  let e = 0;
  while (e < a.length - s && e < b.length - s && a[a.length - 1 - e] === b[b.length - 1 - e]) e++;
  const rows: Row[] = [];
  for (let i = 0; i < s; i++) rows.push({ op: ' ', text: a[i] ?? '', a: i + 1, b: i + 1 });
  for (let i = s; i < a.length - e; i++) rows.push({ op: '-', text: a[i] ?? '', a: i + 1 });
  for (let i = s; i < b.length - e; i++) rows.push({ op: '+', text: b[i] ?? '', b: i + 1 });
  for (let i = 0; i < e; i++) rows.push({ op: ' ', text: a[a.length - e + i] ?? '', a: a.length - e + i + 1, b: b.length - e + i + 1 });
  return rows;
}

interface FileState {
  staged: boolean;
  gone: boolean;
}
const state = new Map<string, FileState>(); // `${dir}\n${path}`
const committedAll = new Set<string>(); // dirs whose every change went in one `git.commit {all}`

export interface GitCtx {
  /** every turn row of every task: their bodies carry `changes` */
  turnsOf(dir: string): readonly { changes?: Change[] }[] | undefined;
  base(dir: string): string;
}

/** Each file the turns changed, as it reads after their edits (Open file…'s list, the file view's text). */
export function filesOf(turns: readonly { changes?: Change[] }[]): Map<string, string> {
  const out = new Map<string, string>();
  for (const t of turns)
    for (const c of t.changes ?? []) {
      if (!c.file) continue;
      let text = out.get(c.file) ?? c.beforeFile ?? '';
      for (const e of c.edits ?? []) if (e.before !== undefined && e.after !== undefined) text = text.replace(e.before, e.after);
      out.set(c.file, text);
    }
  return out;
}

export function gitChanges(a: Args, g: GitCtx): unknown {
  const dir = str(a, 'path');
  const turns = g.turnsOf(dir);
  if (!turns) return null;
  if (committedAll.has(dir)) return { base: g.base(dir), at: 'a1b2c3d', stats: [], body: { kind: 'inline', files: [] }, untracked: 0, staged: 0 };
  const files = new Map<string, { before: string; after: string }>();
  for (const t of turns)
    for (const c of t.changes ?? []) {
      if (!c.file) continue;
      const cur = files.get(c.file) ?? { before: c.beforeFile ?? '', after: c.beforeFile ?? '' };
      let after = cur.after;
      for (const e of c.edits ?? []) if (e.before !== undefined && e.after !== undefined) after = after.replace(e.before, e.after);
      files.set(c.file, { before: cur.before, after });
    }
  // `only`: these paths alone (a held file's rows), as wisp-git reads them
  const only = Array.isArray(a['only']) ? new Set((a['only'] as unknown[]).map(String)) : undefined;
  const out = [...files]
    .filter(([path]) => !state.get(`${dir}\n${path}`)?.gone && (!only || only.has(path)))
    .map(([path, f]) => {
      // git.changes masks a .env file unless the page revealed it (`reveal`), and says so (`masked`)
      const masked = a['mask'] !== false && isEnvFile(path) && !(Array.isArray(a['reveal']) && (a['reveal'] as unknown[]).includes(path));
      const rows = rowsOf(f.before, f.after).map((r) => (masked && r.text !== undefined ? { ...r, text: maskLine(r.text) } : r));
      const st = state.get(`${dir}\n${path}`);
      const staged = st?.staged === true;
      return {
        path,
        status: f.before ? 'M' : 'A',
        add: rows.filter((r) => r.op === '+').length,
        del: rows.filter((r) => r.op === '-').length,
        binary: false,
        rows,
        more: 0,
        generated: false,
        staged,
        unstaged: !staged,
        hunkStage: [{ staged, unstaged: !staged }],
        ...(masked && { masked: true }),
      };
    });
  // `rowsMax`: rows past it held back, as wisp-git's hold() (a row weighs one more per 120 characters of its text)
  if (typeof a['rowsMax'] === 'number') {
    let left = a['rowsMax'];
    for (const f of out as { rows: { text?: string }[]; generated: boolean; held?: boolean }[]) {
      if (f.rows.length === 0) continue;
      const w = f.rows.reduce((n, r) => n + 1 + Math.floor((r.text?.length ?? 0) / 120), 0);
      if (!f.generated && w <= left) {
        left -= w;
        continue;
      }
      f.rows = [];
      f.held = true;
    }
  }
  return {
    base: g.base(dir),
    at: '0000000',
    stats: out.map((f) => ({ path: f.path, status: f.status, add: f.add, del: f.del, binary: false, generated: false })),
    body: { kind: 'inline', files: a['statsOnly'] === true ? [] : out },
    untracked: 0,
    staged: a['statsOnly'] === true ? undefined : out.filter((f) => f.staged).length,
  };
}

/** wisp.ship's count on the task's row (`summary.changed`, the head's Changes +n −n): what git.changes says now, summed;
 * none when the worktree holds nothing. */
export function changedFor(dir: string, g: GitCtx): { files: number; plus: number; minus: number } | undefined {
  const r = gitChanges({ path: dir, statsOnly: true }, g) as { stats?: { add: number; del: number }[] } | null;
  const stats = r?.stats ?? [];
  if (stats.length === 0) return undefined;
  return { files: stats.length, plus: stats.reduce((n, f) => n + f.add, 0), minus: stats.reduce((n, f) => n + f.del, 0) };
}

interface SeedRow {
  e: string;
  id: string;
  v: unknown;
}

/** The seed's rows as wisp.ship leaves them: each worktree task's row carries its count (`changedFor`). */
export function withChanged(topics: Map<string, SeedRow[]>): void {
  for (const r of topics.get('list') ?? []) {
    if (r.e !== 'session') continue;
    const v = r.v as { summary?: Record<string, unknown> };
    const wt = v.summary?.['worktree'] as { path?: string; cwd?: string } | null | undefined;
    const dir = wt?.path ?? wt?.cwd;
    if (!dir) continue;
    const own = topics.get(`session:${r.id.slice(r.id.indexOf(':') + 1)}`) ?? [];
    const turns = own
      .filter((x) => x.e === 'turn')
      .map((x) => {
        const body = ((x.v ?? {}) as { body?: { changes?: Change[]; ext?: { 'wisp.runtime'?: { changes?: Change[] } } } }).body ?? {};
        return { changes: body.ext?.['wisp.runtime']?.changes ?? body.changes ?? [] };
      });
    const changed = changedFor(dir, { turnsOf: () => turns, base: () => 'main' });
    if (changed) v.summary = { ...v.summary, changed };
  }
}

export function gitStage(a: Args): unknown {
  state.set(`${str(a, 'dir')}\n${str(a, 'path')}`, { staged: a['unstage'] !== true, gone: false });
  return { ok: true };
}

export function gitRevert(a: Args): unknown {
  state.set(`${str(a, 'dir')}\n${str(a, 'path')}`, { staged: false, gone: true });
  return { ok: true, hash: null };
}

export function gitCommit(a: Args): unknown {
  const dir = str(a, 'dir');
  if (a['all'] === true) committedAll.add(dir);
  for (const [k, v] of state) if (k.startsWith(`${dir}\n`) && (v.staged || a['all'] === true)) state.set(k, { staged: false, gone: true });
  return { ok: true, sha: 'a1b2c3d' };
}

/** The mock starts over (POST /__mock/reset). */
export function resetGit(): void {
  state.clear();
  committedAll.clear();
}
