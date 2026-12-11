// What went into a task's first request (ADR-0208): the turn's context as the chip under the first message and the
// panel its dialog shows.
import { describe, expect, it } from 'vitest';
import { chipOf, contextOf, tokens, type TurnContext } from '../src/frame/context-chip.ts';
import { panelOf, textOf, tokens as bigTokens } from '../src/frame/context-view.ts';
import { SHELL_STRINGS } from '../src/i18n/en.ts';
import lazy from '../src/i18n/en.lazy.json' with { type: 'json' };

const words: Record<string, string> = { ...SHELL_STRINGS, ...lazy };
const t = (k: string, p?: Record<string, string | number>): string => (words[k] ?? k).replace(/\{(\w+)\}/g, (_, n: string) => String(p?.[n] ?? ''));

/** A real first turn on Claude Code (2.1.345), as runtime merged it: wisp's view, init's lists, `/context`, the usage. */
const real: TurnContext = {
  total: 37_134,
  estimate: 25_900,
  window: 400_000,
  model: 'claude-haiku-5-5',
  version: '2.1.345',
  mode: 'edits',
  deferred: 100_200,
  categories: [
    { id: 'system', label: 'System prompt', tokens: 3500 },
    { id: 'files', label: 'Memory files', tokens: 8800 },
    { id: 'skills', label: 'Skills', tokens: 9900 },
    { id: 'message', label: 'Messages', tokens: 823 },
    { id: 'odd-new-thing', label: 'Odd new thing', tokens: 12 },
  ],
  files: [
    { path: '/Users/me/repo/CLAUDE.md', kind: 'project', tokens: 182 },
    { path: '/Users/me/repo/AGENTS.md', kind: 'project', tokens: 5500 },
    { path: '/Users/me/.claude/projects/x/memory/MEMORY.md', kind: 'memory', tokens: 3100 },
  ],
  mcp: [
    { name: 'wisp', status: 'connected', tools: 24 },
    { name: 'claude.ai Google Drive', status: 'needs-auth' },
    { name: 'posthog', status: 'failed' },
  ],
  skills: [{ name: 'deploy', source: 'user', tokens: 110 }],
  agents: [{ name: 'Explore' }],
  tools: ['Bash', 'Read'],
};

describe('the context chip', () => {
  it('reads the context runtime keeps on the turn, and nothing else', () => {
    expect(contextOf({ ext: { 'wisp.runtime': { context: { total: 1 } } } })).toEqual({ total: 1 });
    expect(contextOf({ ext: { 'wisp.runtime': { changes: [] } } })).toBeUndefined();
    expect(contextOf({ ext: { 'wisp.runtime': { context: [] } } })).toBeUndefined();
    expect(contextOf(undefined)).toBeUndefined();
  });

  it('says the size the API counted, else the estimate, else just Context', () => {
    expect(chipOf(real, t).text).toBe('37.1k in');
    expect(chipOf({ estimate: 25_900 }, t).text).toBe('~25.9k in');
    expect(chipOf({ files: [] }, t).text).toBe('Context');
    expect(chipOf(real, t).title).toBe('What went into this request');
  });

  it('writes tokens as the CLI does', () => {
    expect([tokens(823), tokens(3500), tokens(25_900), tokens(400_000), tokens(1_000_000)]).toEqual(['823', '3.5k', '25.9k', '400k', '1000k']);
    expect(bigTokens(1_000_000)).toBe('1M');
  });
});

describe('the panel', () => {
  const p = panelOf(real, t, { cwd: '/Users/me/repo', home: '', harness: 'Claude Code' });

  it('leads with the total out of the window, and the parts by category', () => {
    expect(p.total).toEqual({ figure: '37.1k', label: 'input tokens of 400k (9%)' });
    expect(p.parts.map((x) => x.label)).toEqual(['System prompt', 'Instructions', 'Skills', 'Your message', 'Odd new thing']);
    expect(p.note).toContain('100.2k');
  });

  it('lists the instruction files from the folder, a user path from ~', () => {
    const files = p.sections.find((s) => s.id === 'files');
    expect(files?.count).toBe('3 files · 8.8k');
    expect(files?.rows.map((r) => [r.name, r.tag, r.value])).toEqual([
      ['CLAUDE.md', 'project', '182'],
      ['AGENTS.md', 'project', '5.5k'],
      ['~/.claude/projects/x/memory/MEMORY.md', 'auto memory', '3.1k'],
    ]);
  });

  it('names a file from the folder whichever way the folder is spelled (/tmp is /private/tmp)', () => {
    const tmp = panelOf({ files: [{ path: '/private/tmp/r/AGENTS.md', tokens: 24 }] }, t, { cwd: '/tmp/r', home: '', harness: 'Claude Code' });
    expect(tmp.sections[0]?.rows[0]?.name).toBe('AGENTS.md');
  });

  it('flags the MCP servers that did not connect, and opens their list', () => {
    const mcp = p.sections.find((s) => s.id === 'mcp');
    expect(mcp?.count).toBe('3 · 2 not connected');
    expect(mcp?.open).toBe(true);
    expect(mcp?.rows.map((r) => [r.tag, !!r.warn, r.value])).toEqual([
      ['connected', false, '24 tools'],
      ['needs sign-in', true, undefined],
      ['failed', true, undefined],
    ]);
  });

  it('says an estimate is one until the first answer counts it', () => {
    const e = panelOf({ estimate: 25_900, window: 400_000 }, t, { cwd: '', home: '', harness: 'Claude Code' });
    expect(e.total?.figure).toBe('~25.9k');
    expect(e.total?.label).toContain('estimated');
  });

  it('works for a harness with only wisp’s view: approximate files, servers from wisp, no bar', () => {
    const codex = panelOf({ files: [{ path: '/r/AGENTS.md', kind: 'project', tokens: 1200, approx: true }], mcp: [{ name: 'wisp', status: 'configured' }] }, t, {
      cwd: '/r',
      home: '',
      harness: 'Codex',
    });
    expect(codex.total).toBeUndefined();
    expect(codex.parts).toEqual([]);
    expect(codex.sections[0]?.rows[0]?.value).toBe('~1.2k');
    expect(codex.sections[1]?.rows[0]).toEqual({ name: 'wisp', tag: 'from wisp', warn: false });
  });

  it('copies as plain text, every list with it', () => {
    const text = textOf(p, 'What went into this request');
    expect(text).toContain('37.1k input tokens of 400k (9%)');
    expect(text).toContain('/Users/me/repo/AGENTS.md · project · 5.5k');
    expect(text).toContain('posthog · failed');
    expect(text.split('\n').at(-1)).toBe('Claude Code 2.1.345 · claude-haiku-5-5 · Edits');
  });
});
