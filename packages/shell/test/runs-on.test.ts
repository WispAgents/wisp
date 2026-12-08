import { describe, expect, it } from 'vitest';
import { placeOf } from '../src/frame/runs-on.ts';

const box = { id: 'mac:384139', body: { peer: 'this computer', name: 'Run uname', data: { sandbox: '9be6b709', provider: 'sbx' } } };
const studio = { id: 'mac:studio', body: { peer: 'studio', name: 'Studio', data: {} } };

describe('placeOf', () => {
  it('a task from a sandbox says Sandbox, though the box calls itself This computer', () => {
    expect(placeOf(null, '384139', 'mac', [studio, box])).toEqual({ kind: 'sandbox' });
  });
  it('a task from another computer is remote; one from this wisp is here', () => {
    expect(placeOf(undefined, 'studio', 'mac', [studio, box])).toEqual({ kind: 'remote' });
    expect(placeOf(undefined, 'mac', 'mac', [studio, box])).toEqual({ kind: 'here' });
    expect(placeOf(undefined, '', 'mac', [])).toEqual({ kind: 'here' });
  });
  it("the row's own machine wins, by name", () => {
    expect(placeOf({ kind: 'sandbox', name: 'aws-work' }, 'mac', 'mac', [])).toEqual({ kind: 'sandbox', name: 'aws-work' });
    expect(placeOf({ name: 'Studio' }, 'mac', 'mac', [box])).toEqual({ kind: 'remote', name: 'Studio' });
  });
  it('a machine row not yet connected (no peer) is not matched', () => {
    expect(placeOf(null, '384139', 'mac', [{ id: 'mac:384139', body: { peer: null, data: { sandbox: 'x' } } }])).toEqual({ kind: 'remote' });
  });
});
