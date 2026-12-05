// Add an agent's registry rows and an agent's detail words (ADR-0158), pure.
import { describe, expect, it } from 'vitest';
import { mergeEnv } from '../src/commands.ts';
import { ago, caps, entryState, envKeyOk, keyValues, looksSecret, shownEntries, signInMethods, testSays, wantsSignIn } from '../src/lib.ts';
import type { AuthMethod, RegistryEntry, TestResult } from '../src/types.ts';

const entry = (p: Partial<RegistryEntry>): RegistryEntry => ({
  id: 'x',
  harness: 'x',
  name: 'X',
  description: '',
  version: '1',
  website: '',
  via: 'npx',
  line: 'npx x',
  found: true,
  ...p,
});

describe('a registry row', () => {
  it('says added, runs with npx, on this computer, or not found, with one action each', () => {
    expect(entryState(entry({ added: 'opencode-acp' }))).toEqual({ kind: 'added', harness: 'opencode-acp' });
    expect(entryState(entry({ via: 'uvx' }))).toEqual({ kind: 'runs', via: 'uvx' });
    expect(entryState(entry({ via: 'binary' }))).toEqual({ kind: 'here' });
    expect(entryState(entry({ via: 'binary', found: false }))).toEqual({ kind: 'missing', via: 'binary' });
    expect(entryState(entry({ found: false }))).toEqual({ kind: 'missing', via: 'npx' });
  });

  it('search keeps every word in its name, id or description; added, then runnable, then missing, by name', () => {
    const list = [
      entry({ id: 'kiro', name: 'Kiro CLI', via: 'binary', found: false }),
      entry({ id: 'qwen', name: 'Qwen Code', description: "Alibaba's coding assistant" }),
      entry({ id: 'goose', name: 'goose', via: 'binary', added: 'goose' }),
      entry({ id: 'gemini', name: 'Gemini CLI', description: "Google's CLI" }),
    ];
    expect(shownEntries(list, '').map((e) => e.id)).toEqual(['goose', 'gemini', 'qwen', 'kiro']);
    expect(shownEntries(list, 'cli').map((e) => e.id)).toEqual(['gemini', 'kiro']);
    expect(shownEntries(list, 'alibaba coding').map((e) => e.id)).toEqual(['qwen']);
    expect(shownEntries(list, 'nothing')).toEqual([]);
  });
});

describe("an agent's last test", () => {
  const ok: TestResult = { ok: true, at: 1, agent: 'OpenCode', version: '1.19.6', resume: true, mcp: true, images: false, signedOut: false };
  it('is never, testing, failed, signed out (and how) or ok, with what it can do', () => {
    expect(testSays({ name: 'A', testing: false })).toEqual({ kind: 'never' });
    expect(testSays({ name: 'A', testing: true, test: ok })).toEqual({ kind: 'testing' });
    expect(testSays({ name: 'A', testing: false, test: { ...ok, ok: false, error: 'unknown option --acp' } })).toEqual({ kind: 'failed', error: 'unknown option --acp' });
    expect(testSays({ name: 'A', testing: false, test: { ...ok, signedOut: true, auth: ['Login with opencode'] } })).toEqual({ kind: 'signedOut', who: 'OpenCode 1.19.6', how: 'Login with opencode' });
    expect(testSays({ name: 'Gemini', testing: false, test: { ...ok, agent: '', version: '' } })).toEqual({ kind: 'ok', who: 'Gemini' });
    expect(caps(ok)).toEqual(['resume', 'mcp']);
    expect(caps({ ...ok, ok: false })).toEqual([]);
    expect(caps(undefined)).toEqual([]);
  });

  it('says how long ago in the largest unit', () => {
    expect(ago(0, 30_000)).toEqual({ n: 0, unit: 'now' });
    expect(ago(0, 120_000)).toEqual({ n: 2, unit: 'min' });
    expect(ago(0, 3 * 3_600_000)).toEqual({ n: 3, unit: 'h' });
    expect(ago(0, 2 * 86_400_000)).toEqual({ n: 2, unit: 'd' });
  });
});

describe('env vars', () => {
  it('takes env names only, and turns Secret on for keys and tokens', () => {
    expect(envKeyOk('GEMINI_API_KEY')).toBe(true);
    expect(envKeyOk('1KEY')).toBe(false);
    expect(envKeyOk('MY-KEY')).toBe(false);
    expect(looksSecret('OPENAI_API_KEY') && looksSecret('GH_TOKEN')).toBe(true);
    expect(looksSecret('AWS_REGION')).toBe(false);
  });

  it("shows an edit at once: added, changed, removed; a secret's value never on the row, an empty one keeps it", () => {
    const env = [
      { key: 'GEMINI_API_KEY', secret: true, value: '', set: true },
      { key: 'REGION', secret: false, value: 'eu', set: true },
    ];
    expect(mergeEnv(env, [{ key: 'GEMINI_API_KEY', value: '', secret: true }])).toEqual(env);
    expect(mergeEnv(env, [{ key: 'REGION', value: '', secret: false }])).toEqual([env[0]]);
    expect(mergeEnv(env, [{ key: 'REGION', value: 'us', secret: false }])[1]).toEqual({ key: 'REGION', secret: false, value: 'us', set: true });
    expect(mergeEnv(env, [{ key: 'TOKEN', value: 's3cret', secret: true }])[2]).toEqual({ key: 'TOKEN', secret: true, value: '', set: true });
  });
});

// ADR-0164: signing in from wisp
describe('sign-in', () => {
  const base: TestResult = { ok: true, at: 1, resume: false, mcp: false, images: false, signedOut: true };
  const key: AuthMethod = { id: 'k', name: 'Key', kind: 'key', vars: [{ name: 'API_KEY', label: 'API key', secret: true, optional: false }, { name: 'REGION', secret: false, optional: true }] };
  const page: AuthMethod = { id: 'oauth', name: 'Log in with Google', kind: 'agent' };

  it('shows while signed out, a sign-in is going, or the last one failed', () => {
    expect(wantsSignIn({ test: base })).toBe(true);
    expect(wantsSignIn({ test: { ...base, signedOut: false } })).toBe(false);
    expect(wantsSignIn({ test: { ...base, signedOut: false }, signing: null }), 'a cleared sign-in, as the table sends it').toBe(false);
    expect(wantsSignIn({ test: { ...base, signedOut: false }, signing: { method: 'oauth', at: 1, input: false, live: false, error: 'closed' } })).toBe(true);
  });

  it('lists the ways wisp does by itself before keys', () => {
    expect(signInMethods({ ...base, methods: [key, page] }).map((m) => m.id)).toEqual(['oauth', 'k']);
    expect(signInMethods(undefined)).toEqual([]);
  });

  it('sends a key method only with its required values, trimmed', () => {
    expect(keyValues(key, {})).toEqual({ values: [], missing: 'API key' });
    expect(keyValues(key, { API_KEY: ' sk-1 ' })).toEqual({ values: [{ key: 'API_KEY', value: 'sk-1', secret: true }] });
    expect(keyValues(key, { API_KEY: 'a', REGION: 'eu' }).values).toHaveLength(2);
  });

  it("sends a one-of method only when one of its groups is filled (Vertex AI, ADR-0167)", () => {
    const vertex = {
      id: 'vertex-ai',
      name: 'Vertex AI',
      kind: 'key' as const,
      vars: [
        { name: 'GOOGLE_API_KEY', label: 'API key (express mode)', secret: true, optional: true },
        { name: 'GOOGLE_CLOUD_PROJECT', label: 'Project', secret: false, optional: true },
        { name: 'GOOGLE_CLOUD_LOCATION', label: 'Location', secret: false, optional: true },
      ],
      oneOf: [['GOOGLE_API_KEY'], ['GOOGLE_CLOUD_PROJECT', 'GOOGLE_CLOUD_LOCATION']],
    };
    expect(keyValues(vertex, { GOOGLE_CLOUD_PROJECT: 'p' }).oneOf).toEqual([['API key (express mode)'], ['Project', 'Location']]);
    expect(keyValues(vertex, { GOOGLE_API_KEY: 'k' })).toEqual({ values: [{ key: 'GOOGLE_API_KEY', value: 'k', secret: true }] });
    expect(keyValues(vertex, { GOOGLE_CLOUD_PROJECT: 'p', GOOGLE_CLOUD_LOCATION: ' us-central1 ' }).oneOf).toBeUndefined();
  });

  it("a signed-out test's words no longer send you to a terminal", () => {
    expect(testSays({ name: 'Gemini', testing: false, test: base })).toEqual({ kind: 'signedOut', who: 'Gemini', how: '' });
  });
});
