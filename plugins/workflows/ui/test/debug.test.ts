// ADR-0202's Debug panel on the board: the timeline as bars (a step's wait then its work on the run's axis, the critical
// path flagged, a step that never ran a tick), the line that says what made the run long, reads in one line each, and
// the prompt "Ask an agent" starts with. Numbers from a real rerun: find waited 519.9 s on an approval, then worked 61.3 s.
import { describe, expect, it } from 'vitest';
import { bars, debugPrompt, readLine, secs, short, slowLine, type Timeline } from '../src/debug.ts';

const t0 = 1_796_868_902_412;
const tl: Timeline = {
  startedAt: t0,
  endedAt: t0 + 935_151,
  totalMs: 935_151,
  criticalPath: ['find', 'fix[2]', 'report'],
  slowest: 'report',
  waitedLongest: 'find',
  waitMs: 519_982 + 2 + 2 + 2,
  steps: [
    { id: 'find', step: 'find', state: 'done', readyAt: t0, startedAt: t0 + 519_982, endedAt: t0 + 581_316, waitMs: 519_982, workMs: 61_334, cost: 0.0014, critical: true },
    { id: 'fix[1]', step: 'fix', state: 'done', readyAt: t0 + 581_316, startedAt: t0 + 581_318, endedAt: t0 + 592_407, waitMs: 2, workMs: 11_089, critical: false },
    { id: 'gate', step: 'gate', state: 'skipped', readyAt: t0 + 581_316, startedAt: null, endedAt: null, waitMs: null, workMs: null },
  ],
};

describe('the Debug panel', () => {
  it('draws each step where it was ready, its wait then its work, as shares of the run', () => {
    const [find, fix, gate] = bars(tl, 0);
    expect(find).toMatchObject({ key: 'find', at: 0, critical: true, value: '9m 41s' });
    expect(find?.wait).toBeCloseTo(519_982 / 935_151);
    expect(find?.work).toBeCloseTo(61_334 / 935_151);
    expect(find?.tip).toBe('find: waited 8m 40s · worked 1m 1s · <$0.01');
    expect(fix?.critical).toBeUndefined();
    expect(fix?.at).toBeCloseTo(581_316 / 935_151);
    expect(gate).toMatchObject({ never: true, value: '—', wait: 0, work: 0, tip: 'gate: skipped, never ran' });
  });

  it('a run still going is drawn up to now', () => {
    const going = { ...tl, endedAt: null, totalMs: 100_000 };
    // half way through what has run so far
    expect(bars(going, t0 + 1_162_632)[1]?.at).toBeCloseTo(0.5);
  });

  it('says a run that waited more than it worked waited, and how much of it', () => {
    expect(slowLine(tl)).toBe('find waited 8m 40s before it started and worked 1m 1s; 56% of the run was waiting');
    expect(slowLine({ ...tl, waitedLongest: null, slowest: 'fix[1]' })).toBe('fix[1] took longest: 11s of 15m 35s');
  });

  it('puts a read on one line with why it read nothing', () => {
    const r = {
      field: 'foreach',
      expr: '${{ tasks.find.output.failures }}',
      value: null,
      paths: [{ path: 'tasks.find.output.failures', empty: 'tasks.find.output has no failures (it has text)' }],
    };
    expect(readLine(r)).toBe('foreach ${{ tasks.find.output.failures }} → nothing (tasks.find.output has no failures (it has text))');
    expect(short([])).toBe('nothing');
    expect(short('x'.repeat(100), 10)).toBe('xxxxxxxxx…');
  });

  it('writes seconds short', () => {
    expect([secs(2), secs(11_089), secs(61_334), secs(null)]).toEqual(['0.0s', '11s', '1m 1s', '—']);
  });

  it('asks the agent to read the trace with wisp’s tools and to propose, not apply', () => {
    const p = debugPrompt('01a25db2', 'bugfix', 'fix');
    expect(p).toContain('workflows_why 01a25db2');
    expect(p).toContain('starting with its step fix');
    expect(p).toContain("Don't apply it");
  });
});
