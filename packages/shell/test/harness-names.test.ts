import { describe, expect, it } from 'vitest';
import { harnessOf, withRuntimeNames } from '../src/frame/harness.ts';

const row = (id: string, name: string, ord: number) => ({ id, ord, agent: { name } });

describe('withRuntimeNames', () => {
  it("names an agent no plugin describes by the runtime's name, after the plugins' own", () => {
    const known = [{ id: 'claude', name: 'Claude Code', logo: 'x.svg', default: true }];
    const all = withRuntimeNames(known, [row('claude', 'claude', 0), row('gemini', 'Gemini CLI', 9), row('claude-acp', 'Claude Agent (ACP)', 8)]);
    expect(all.map((h) => h.id)).toEqual(['claude', 'claude-acp', 'gemini']);
    // a plugin's own def wins: its name and logo stay
    expect(harnessOf(all, 'claude')).toEqual({ name: 'Claude Code', logo: 'x.svg' });
    expect(harnessOf(all, 'claude-acp').name).toBe('Claude Agent (ACP)');
    // still unknown: its id, as before
    expect(harnessOf(all, 'gone').name).toBe('gone');
  });

  it('keeps the same list when the runtime adds nothing, and skips a row with no name', () => {
    const known = [{ id: 'codex', name: 'Codex' }];
    expect(withRuntimeNames(known, [row('codex', 'Codex', 0)])).toBe(known);
    expect(withRuntimeNames(known, [row('x', '', 1)])).toBe(known);
  });
});
