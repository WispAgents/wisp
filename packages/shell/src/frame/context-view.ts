// What went into a task's first request (ADR-0208): the turn's context as the panel its dialog shows, and as text for
// Copy as text. Pure: the words come from `t`, so it's tested without a page. Loaded with the dialog.
import type { ContextPart, ContextPanelProps, ContextRow, ContextSection } from '@wisp/ui';
import { tokens as small, type ContextItem, type T, type TurnContext } from './context-chip.ts';
import '../i18n/lazy.ts';

export { contextOf } from './context-chip.ts';

/** Tokens with millions too (a 1M window, a large deferred total): the chip's are never that big. */
export const tokens = (n: number): string => (n >= 1_000_000 ? `${(n / 1_000_000).toFixed(1).replace(/\.0$/, '')}M` : small(n));

/** A path as the panel shows it: inside the task's folder, from there; inside home, from `~`. */
function shortPath(p: string, cwd: string, home: string): string {
  // the CLI names files by their real path (macOS's /tmp is /private/tmp)
  for (const dir of cwd ? [cwd, `/private${cwd}`, cwd.replace(/^\/private(?=\/)/, '')] : []) if (p.startsWith(`${dir}/`)) return p.slice(dir.length + 1);
  if (home && p.startsWith(`${home}/`)) return `~/${p.slice(home.length + 1)}`;
  // the computer's home isn't known here: a user folder reads as ~
  return home ? p : p.replace(/^\/(?:Users|home)\/[^/]+(?=\/)/, '~');
}

const sized = (i: ContextItem): string | undefined => (typeof i.tokens === 'number' ? `${i.approx ? '~' : ''}${tokens(i.tokens)}` : undefined);
const sumOf = (list: readonly ContextItem[]): number => list.reduce((n, i) => n + (typeof i.tokens === 'number' ? i.tokens : 0), 0);
/** An MCP server that is up (or that wisp passed and the CLI hasn't said more of). */
const fine = (s: string | undefined): boolean => !s || s === 'connected' || s === 'configured';

/** The ids that have words of their own (`shell.context.<group>.<id>`); any other shows as the harness said it. */
const WORDED: Readonly<Record<string, ReadonlySet<string>>> = {
  cat: new Set(['system', 'tools', 'mcp', 'mcpInstructions', 'files', 'skills', 'agents', 'message']),
  kind: new Set(['project', 'user', 'local', 'memory']),
  status: new Set(['connected', 'configured', 'needs-auth', 'failed', 'pending']),
  mode: new Set(['plan', 'edits', 'auto']),
};

function known(t: T, key: string, fallback: string): string {
  const [, , group = '', ...rest] = key.split('.');
  return WORDED[group]?.has(rest.join('.')) ? t(key) : fallback;
}

/** The dialog's panel. `harness`: the turn's harness name ("Claude Code"). */
export function panelOf(c: TurnContext, t: T, o: { readonly cwd: string; readonly home: string; readonly harness: string }): ContextPanelProps {
  const parts: ContextPart[] = (c.categories ?? [])
    .filter((x) => x.tokens > 0)
    .map((x) => ({ id: x.id, label: known(t, `shell.context.cat.${x.id}`, x.label ?? x.id), tokens: x.tokens, text: tokens(x.tokens) }));
  const sections: ContextSection[] = [];
  const files = c.files ?? [];
  if (files.length) {
    const n = sumOf(files);
    sections.push({
      id: 'files',
      title: t('shell.context.files'),
      count: [t(files.length === 1 ? 'shell.context.nFile' : 'shell.context.nFiles', { n: files.length }), ...(n ? [`${files.some((f) => f.approx) ? '~' : ''}${tokens(n)}`] : [])].join(' · '),
      open: true,
      rows: files.map((f) => {
        const p = f.path ?? f.name ?? '';
        return { name: shortPath(p, o.cwd, o.home), title: p, ...(f.kind && { tag: known(t, `shell.context.kind.${f.kind}`, f.kind) }), ...((v) => (v ? { value: v } : {}))(sized(f)) };
      }),
    });
  }
  const mcp = c.mcp ?? [];
  if (mcp.length) {
    const bad = mcp.filter((s) => !fine(s.status)).length;
    sections.push({
      id: 'mcp',
      title: t('shell.context.mcp'),
      count: [String(mcp.length), ...(bad ? [t('shell.context.notConnected', { n: bad })] : [])].join(' · '),
      open: bad > 0 || mcp.length <= 6,
      rows: mcp.map(
        (s): ContextRow => ({
          name: s.name ?? '',
          ...(s.status && { tag: known(t, `shell.context.status.${s.status}`, s.status), warn: !fine(s.status) }),
          ...(typeof s.tools === 'number' && { value: t(s.tools === 1 ? 'shell.context.nTool' : 'shell.context.nTools', { n: s.tools }) }),
        }),
      ),
    });
  }
  for (const [id, list] of [
    ['skills', c.skills ?? []],
    ['agents', c.agents ?? []],
  ] as const) {
    if (!list.length) continue;
    const n = sumOf(list);
    sections.push({
      id,
      title: t(`shell.context.${id}`),
      count: [String(list.length), ...(n ? [tokens(n)] : [])].join(' · '),
      rows: list.map((i) => ({ name: i.name ?? '', ...(i.source && { tag: i.source }), ...((v) => (v ? { value: v } : {}))(sized(i)) })),
    });
  }
  const tools = c.tools ?? [];
  if (tools.length) sections.push({ id: 'tools', title: t('shell.context.tools'), count: String(tools.length), rows: tools.map((name) => ({ name })) });
  const size = c.total ?? c.estimate;
  const of = c.window && size ? t('shell.context.of', { window: tokens(c.window), pct: Math.max(1, Math.round((size / c.window) * 100)) }) : '';
  const total = size ? { figure: `${c.total ? '' : '~'}${tokens(size)}`, label: [t(c.total ? 'shell.context.inputTokens' : 'shell.context.estimated'), of].filter(Boolean).join(' ') } : undefined;
  const foot = [[o.harness, c.version].filter(Boolean).join(' '), c.model, c.mode && known(t, `shell.context.mode.${c.mode}`, c.mode)].filter(Boolean).join(' · ');
  return {
    total,
    parts,
    sections,
    note: c.deferred ? t('shell.context.deferred', { n: tokens(c.deferred) }) : undefined,
    foot,
    empty: t('shell.context.empty'),
  };
}

/** The whole panel as plain text, for Copy as text (a bug report, a message to a teammate). */
export function textOf(p: ContextPanelProps, title: string): string {
  const lines = [title];
  if (p.total) lines.push(`${p.total.figure} ${p.total.label}`);
  for (const x of p.parts) lines.push(`  ${x.label}: ${x.text}`);
  for (const s of p.sections) {
    lines.push('', `${s.title} (${s.count})`);
    for (const r of s.rows) lines.push(`  ${[r.title ?? r.name, r.tag, r.value].filter(Boolean).join(' · ')}`);
  }
  if (p.note) lines.push('', p.note);
  if (p.foot) lines.push('', p.foot);
  return lines.join('\n');
}
