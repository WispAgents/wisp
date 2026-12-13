// Check-ins the agent scheduled for itself, as the task page draws them (check-ins.ts, the owner's pick C).
import { describe, expect, it } from 'vitest';
import { checkInOf, checkInRuns, nextCheckIn, runView, withoutNote, type RunTurn } from '../src/frame/check-ins.ts';

const NOTE = '(wisp: this is the follow-up you scheduled at 01:11 for 01:26. Carry on from where this conversation left off.)';
const LATE =
  "(wisp: this is the follow-up you scheduled at 01:26 for 01:41. Carry on from where this conversation left off. It was due at 01:41 but wisp wasn't running then, so it's 34 min late: check the current state before you act on anything you saw before.)";
const MIN = 60_000;
const T0 = 1_800_000_000_000;

const t = (k: string, v?: Readonly<Record<string, string | number>>): string => `${k}${v ? JSON.stringify(v) : ''}`;
const clock = (at: number): string => `@${Math.round((at - T0) / MIN)}`;

function turn(id: string, prompt: string, o: Partial<RunTurn> & { by?: string; ext?: unknown } = {}): RunTurn {
  return { id, prompt, started_at: o.started_at ?? T0, status: o.status ?? 'done', body: { by: o.by, ext: o.ext, ...(o.body ?? {}) } };
}

describe('checkInOf', () => {
  it('reads the stamp later puts on the turn, its words without the note', () => {
    const ext = { 'wisp.later': { checkIn: { by: 'agent', setAt: T0, at: T0 + 15 * MIN, text: 'Check CI on #1502' } } };
    expect(checkInOf(`${NOTE}\n\nCheck CI on #1502`, 'later', ext)).toEqual({ by: 'agent', setAt: T0, at: T0 + 15 * MIN, late: false, text: 'Check CI on #1502' });
  });
  it("reads an older turn's note: who, the times as said, late", () => {
    expect(checkInOf(`${NOTE}\n\nCheck CI`, 'later', undefined)).toMatchObject({ by: 'agent', setClock: '01:11', atClock: '01:26', late: false, text: 'Check CI' });
    expect(checkInOf(`${LATE}\n\nAgain`, 'later', undefined)).toMatchObject({ by: 'agent', late: true, text: 'Again' });
    expect(checkInOf('(wisp: this is the follow-up the user scheduled at 9:00 for 9:30. Carry on from where this conversation left off.) Ship it', 'later', undefined)).toMatchObject({ by: 'user', text: 'Ship it' });
  });
  it("is nothing on a turn later didn't send, even with the same words", () => {
    expect(checkInOf(`${NOTE} hi`, undefined, undefined)).toBeUndefined();
    expect(checkInOf(`${NOTE} hi`, 'wisp', undefined)).toBeUndefined();
    expect(withoutNote('plain words')).toBe('plain words');
  });
});

describe('checkInRuns', () => {
  it("groups back-to-back agent check-ins; the user's words and a user-scheduled follow-up end a run", () => {
    const runs = checkInRuns([
      turn('a', 'Fix the login'),
      turn('b', `${NOTE} one`, { by: 'later' }),
      turn('c', `${NOTE} two`, { by: 'later' }),
      turn('d', 'Merge it'),
      turn('e', `${NOTE} three`, { by: 'later' }),
      turn('f', '(wisp: this is the follow-up the user scheduled at 9:00 for 9:30. Carry on from where this conversation left off.) Ship', { by: 'later' }),
    ]);
    expect([...runs.keys()]).toEqual(['b', 'c', 'e']);
    expect(runs.get('c')).toEqual({ ids: ['b', 'c'], i: 1 });
    expect(runs.get('e')).toEqual({ ids: ['e'], i: 0 });
  });
});

describe('runView', () => {
  const turns = [
    turn('b', `${NOTE}\n\nCheck CI on #1502; merge on green.`, { by: 'later', started_at: T0 + 15 * MIN, body: { endedAt: T0 + 16 * MIN, presentation: { blocks: [{ type: 'hero', title: '2 of 3 green' }] } } }),
    turn('c', `${LATE}\n\nCheck CI again.`, { by: 'later', started_at: T0 + 64 * MIN, status: 'running' }),
  ];
  const opened = new Set<string>();
  const toggled: string[] = [];
  const slotted: [string, unknown][] = [];
  const v = runView(['b', 'c'], (id) => turns.find((x) => x.id === id), {
    t,
    clock,
    now: T0 + 70 * MIN,
    open: (id) => opened.has(id),
    toggle: (id) => toggled.push(id),
    slot: (id, el) => slotted.push([id, el]),
    next: { at: T0 + 80 * MIN, text: 'Merge if green' },
  });
  it('titles the run by its count and spans it from the first to now while one runs', () => {
    expect(v.title).toBe('shell.checkin.title.other{"n":2}');
    expect(v.meta).toBe('shell.checkin.spanNow{"from":"@15","mins":55}');
  });
  it('rows: time, own words, what came of it; the running one is now; the next is dashed', () => {
    expect(v.rows.map((r) => [r.time, r.text, r.result, r.tone])).toEqual([
      ['@15', 'Check CI on #1502; merge on green.', '2 of 3 green', 'done'],
      ['@64', 'Check CI again.', 'shell.checkin.now', 'now'],
      ['@80', 'Merge if green', 'shell.checkin.nextResult', 'next'],
    ]);
    expect(v.rows[1]?.late).toBe(true);
  });
  it("opens an earlier one's answer from its row; the last one's always shows", () => {
    expect(v.rows[0]?.onToggle).toBeTypeOf('function');
    v.rows[0]?.onToggle?.();
    expect(toggled).toEqual(['b']);
    expect(v.rows[1]?.onToggle).toBeUndefined();
  });
  it("gives an earlier one's row the place its answer opens in, inside the box (the last one has none)", () => {
    v.rows[0]?.slot?.(undefined);
    expect(slotted).toEqual([['b', undefined]]);
    expect(v.rows[1]?.slot).toBeUndefined();
  });
});

describe('nextCheckIn', () => {
  it("is the agent's earliest scheduled follow-up, not a reminder or one the user set", () => {
    const body = { ext: { 'wisp.later': { later: [{ at: 5, text: 'mine', by: 'user' }, { at: 9, text: 'late', by: 'agent' }, { at: 7, text: 'soon', by: 'agent' }, { at: 1, text: 'r', by: 'agent', remind: true }] } } };
    expect(nextCheckIn(body)).toEqual({ at: 7, text: 'soon' });
    expect(nextCheckIn({})).toBeUndefined();
  });
});

describe('the strip titled by what the agent waits on', () => {
  const stamp = (waitingOn?: string): unknown => ({ 'wisp.later': { checkIn: { by: 'agent', setAt: T0, at: T0 + 15 * MIN, text: 'Check CI', ...(waitingOn && { waitingOn }) } } });
  const opts = { t, clock, now: T0 + 40 * MIN, open: () => false, toggle: () => undefined, slot: () => undefined };
  it('reads waitingOn off the stamp and the mirror', () => {
    expect(checkInOf(`${NOTE} Check CI`, 'later', stamp(' CI on #1502 '))?.waitingOn).toBe('CI on #1502');
    expect(nextCheckIn({ ext: { 'wisp.later': { later: [{ at: 9, text: 'x', by: 'agent', waitingOn: 'the deploy' }] } } })?.waitingOn).toBe('the deploy');
  });
  it('is "Waiting on …" with the count on the line after, the latest said winning; the count alone when none said', () => {
    const turns = [turn('a', `${NOTE} one`, { by: 'later', ext: stamp('CI on #1502'), started_at: T0 + 15 * MIN }), turn('b', `${NOTE} two`, { by: 'later', ext: stamp('the merge'), started_at: T0 + 30 * MIN })];
    const v = runView(['a', 'b'], (id) => turns.find((x) => x.id === id), opts);
    expect(v.title).toBe('shell.checkin.waiting{"what":"the merge"}');
    expect(v.meta).toBe('shell.checkin.countSpan{"count":"shell.checkin.count.other{\\"n\\":2}","span":"shell.checkin.span{\\"from\\":\\"@0\\",\\"to\\":\\"@30\\",\\"mins\\":30}"}');
    const next = runView(['a', 'b'], (id) => turns.find((x) => x.id === id), { ...opts, next: { at: T0 + 50 * MIN, text: 'Deploy', waitingOn: 'the deploy' } });
    expect(next.title).toBe('shell.checkin.waiting{"what":"the deploy"}');
    const plain = [turn('c', `${NOTE} three`, { by: 'later', ext: stamp(), started_at: T0 + 15 * MIN })];
    expect(runView(['c'], () => plain[0], opts).title).toBe('shell.checkin.title.one{"n":1}');
  });
});
