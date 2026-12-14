import { describe, expect, it } from 'vitest';
import { blameTarget } from '../src/blame-target.ts';
import { didWhat } from '../src/blame-words.ts';

describe('⌘K who changed it', () => {
  it('knows a PR, a commit, a file and its lines; words stay words', () => {
    expect(blameTarget('#1539')).toEqual({ kind: 'pr', target: '#1539', n: 1539 });
    expect(blameTarget('https://github.com/acme/app/pull/7')).toEqual({ kind: 'pr', target: '#7', n: 7 });
    expect(blameTarget('50c27a7a')).toEqual({ kind: 'commit', target: '50c27a7a' });
    expect(blameTarget('src/auth/login.ts')).toEqual({ kind: 'path', target: 'src/auth/login.ts' });
    expect(blameTarget('login.ts:42')).toEqual({ kind: 'path', target: 'login.ts:42', line: '42' });
    expect(blameTarget('src/auth/')).toEqual({ kind: 'path', target: 'src/auth/' });
    for (const w of ['auth', 'fix the login', '#auth', 'deadbeef', 'https://example.com/a.js', '']) expect(blameTarget(w)).toBeUndefined();
  });

  it('says what the task did there', () => {
    const c = { task: 't1', what: { lines: 40, commit: '50c27a7a1234' } };
    expect(didWhat({ kind: 'pr' }, c, { kind: 'pr', target: '#7', n: 7 })).toBe('Created PR #7');
    expect(didWhat({ kind: 'file' }, c, { kind: 'path', target: 'a.ts' })).toBe('Edited this file · 40 lines still there');
    expect(didWhat({ kind: 'lines' }, { task: 't1', what: { lines: 1 } }, { kind: 'path', target: 'a.ts:42', line: '42' })).toBe('Wrote line 42');
    expect(didWhat({ kind: 'commits' }, c, { kind: 'commit', target: '50c27a7a' })).toBe('Made commit 50c27a7');
    expect(didWhat({ kind: 'folder' }, c, { kind: 'path', target: 'src/' })).toBe('Edited files here');
  });
});
