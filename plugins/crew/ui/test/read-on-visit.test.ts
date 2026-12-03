// Going into a member's page reads its new reports (owner, 2026-12-03: the "new report" ring stayed after you'd been
// in): once per visit, once its jobs are there, and the ones that were new stay marked for that visit.
import { afterEach, expect, test } from 'vitest';
import { batch, createRoot, createSignal } from 'solid-js';
import type { PluginClient } from '@wisp/client';
import { unreadReports, useReadOnVisit } from '../src/read-on-visit.ts';
import type { SessionRow } from '../src/types.ts';

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
});

const job = (id: string, state: SessionRow['state'], unread: boolean): SessionRow => ({ id, state, unread }) as SessionRow;
const tick = (): Promise<void> => new Promise((r) => setTimeout(r, 0));

test('only finished, unread jobs are new reports', () => {
  expect(unreadReports([job('a', 'review', true), job('b', 'review', false), job('c', 'running', true), job('d', 'waiting', true)])).toEqual(['a']);
});

test('a visit reads its new reports once, after the jobs arrive, and keeps them marked new for the visit', async () => {
  const ran: string[] = [];
  const c = { run: (_def: unknown, a: { id: string }) => (ran.push(a.id), Promise.resolve()) } as unknown as PluginClient;
  const data = { sessionKey: (id: string) => `p:${id}` as never };
  const [who, setWho] = createSignal<string | undefined>('ada');
  const [jobs, setJobs] = createSignal<readonly SessionRow[]>([]);
  let wasNew!: (id: string) => boolean;
  createRoot((d) => {
    dispose = d;
    wasNew = useReadOnVisit(c, data, who, jobs);
  });
  await tick();
  expect(ran).toEqual([]); // the list isn't there yet (a cold start)
  setJobs([job('a', 'review', true), job('b', 'review', false)]);
  await tick();
  expect(ran).toEqual(['a']);
  expect(wasNew('a')).toBe(true);
  expect(wasNew('b')).toBe(false);
  // read, and a new report lands while you're on the page: not read behind your back, nothing re-sent
  setJobs([job('a', 'review', false), job('c', 'review', true)]);
  await tick();
  expect(ran).toEqual(['a']);
  expect(wasNew('a')).toBe(true);
  // another member: a new visit (the page reads the jobs off the member, so both change at once)
  batch(() => {
    setWho('bob');
    setJobs([job('x', 'review', true)]);
  });
  await tick();
  expect(ran).toEqual(['a', 'x']);
  expect(wasNew('a')).toBe(false);
  expect(wasNew('x')).toBe(true);
});
