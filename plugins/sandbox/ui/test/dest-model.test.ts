import { describe, expect, it } from 'vitest';
import type { DestView, ProviderView } from '../src/dest-commands.ts';
import { choicesOf, configOf, freeName, goingTo, missingFields, nameProblem, orderProviders, secretsOf, shownFields, startValues, stateOf } from '../src/dest-model.ts';

const dest = (over: Partial<DestView>): DestView => ({
  name: 'aws-work',
  provider: 'aws',
  label: 'AWS (ECS Fargate)',
  config: { region: 'eu-west-1' },
  secrets: ['access_key_id'],
  bootstrappedAt: 1,
  active: 0,
  maxSandboxes: 5,
  maxLifetimeHours: 24,
  default: false,
  missing: false,
  ...over,
});

const aws: ProviderView = {
  id: 'aws',
  label: 'AWS (ECS Fargate)',
  local: false,
  fields: [
    { key: 'region', label: 'Region', secret: false, optional: false, default: 'us-east-1' },
    { key: 'access_key_id', label: 'Access key ID', secret: true, optional: false },
    { key: 'cpu', label: 'CPU', secret: false, optional: true },
    { key: 'refs', label: 'refs', secret: false, optional: true },
  ],
  detected: { config: { region: 'eu-west-1' }, found: '~/.aws profile "work"' },
};

describe('sandbox destinations, as Settings and New task show them', () => {
  it('a row says what it is: its provider off, not set up, or how many run of its most', () => {
    expect(stateOf(dest({ missing: true }))).toEqual({ kind: 'missing' });
    expect(stateOf(dest({ bootstrappedAt: null }))).toEqual({ kind: 'unset' });
    expect(stateOf(dest({ active: 2 }))).toEqual({ kind: 'ready', active: 2, max: 5 });
  });

  it('Add destination offers what this computer has first, and starts with what it found', () => {
    const docker: ProviderView = { id: 'docker', label: 'Docker', local: true, fields: [] };
    expect(orderProviders([docker, aws]).map((p) => p.id)).toEqual(['aws', 'docker']);
    expect(startValues(aws)).toEqual({ region: 'eu-west-1' });
    expect(startValues({ ...aws, detected: null })).toEqual({ region: 'us-east-1' });
    expect(shownFields(aws).map((f) => f.key)).not.toContain('refs');
  });

  it('a name is the server’s shape, never grid, never one taken; a new one is free', () => {
    expect(nameProblem('aws-work', [])).toBeUndefined();
    expect(nameProblem('AWS', [])).toBe('shape');
    expect(nameProblem('1aws', [])).toBe('shape');
    expect(nameProblem('a'.repeat(33), [])).toBe('shape');
    expect(nameProblem('grid', [])).toBe('grid');
    expect(nameProblem('aws', ['aws'])).toBe('taken');
    expect(freeName('aws', ['aws', 'aws-2'])).toBe('aws-3');
    expect(freeName('grid', [])).toBe('grid-2');
    expect(nameProblem(freeName('sbx', []), [])).toBeUndefined();
  });

  it('keys go apart from the settings, untouched; settings are typed as the CLI types them', () => {
    const v = { region: ' eu-west-1 ', access_key_id: ' AKIA ', cpu: '1024', refs: '' };
    expect(configOf(aws.fields, v)).toEqual({ region: 'eu-west-1', cpu: 1024 });
    expect(secretsOf(aws.fields, v)).toEqual({ access_key_id: ' AKIA ' });
    expect(JSON.stringify(configOf(aws.fields, v))).not.toContain('AKIA');
    expect(missingFields(aws.fields, { region: 'x' }).map((f) => f.key)).toEqual(['access_key_id']);
  });

  it('the pick lists the grid when signed in, then each destination; one that can’t take a sandbox is never where it goes', () => {
    const list = [dest({ name: 'mac', provider: 'sbx', default: true }), dest({ active: 2 }), dest({ name: 'cf', provider: 'cloudflare', bootstrappedAt: null })];
    const c = choicesOf(list, true, 'mac');
    expect(c.map((x) => [x.name, x.hint, x.off])).toEqual([
      ['grid', '', false],
      ['mac', 'default', false],
      ['aws-work', 'count', false],
      ['cf', 'unset', true],
    ]);
    expect(c[2]).toMatchObject({ active: 2, max: 5 });
    expect(choicesOf(list, false, undefined).some((x) => x.name === 'grid')).toBe(false);
    expect(goingTo('aws-work', c, 'mac')).toBe('aws-work');
    expect(goingTo('cf', c, 'mac')).toBe('mac');
    expect(goingTo('gone', c, undefined)).toBeUndefined();
  });
});
