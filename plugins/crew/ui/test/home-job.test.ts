// New task's `@Ada …` (F-comp-16, v1 POST /sessions): Ada's job, not a task of your own; on her own run (the pill's),
// several leading members each get it, and members named further in stay in the words for the crew host to add.
import { expect, test } from 'vitest';
import { createClient, signal, type PluginClient } from '@wisp/client';
import { giveJobs, runFor } from '../src/home-job.ts';
import { addressedOf } from '../src/answers.ts';

const members = [
  { id: 'ada001', name: 'Ada', agent: 'codex', model: 'gpt-5', effort: 'high', createdAt: 1 },
  { id: 'bo0001', name: 'Bo', agent: 'claude', model: '', effort: '', createdAt: 2 },
  { id: 'cy0001', name: 'Cy', agent: '', model: '', effort: '', createdAt: 3 },
];

function client(): { c: PluginClient; ran: { id: string; args: Record<string, unknown> }[]; went: unknown[] } {
  const real = createClient({ clientId: 'c1', build: 'test', home: 'me' as never, width: 1280 }).plugin('wisp.crew');
  const ran: { id: string; args: Record<string, unknown> }[] = [];
  const went: unknown[] = [];
  const rows = signal(members);
  const entities = {
    ...real.entities,
    list: (kind: string) => (kind === 'crew_member' ? rows : real.entities.list(kind)),
    keys: (kind: string) => (kind === 'crew_member' ? () => members.map((m) => `me:${m.id}`) : real.entities.keys(kind as never)),
  };
  const c = {
    ...real,
    entities,
    scope: real.scope,
    run: (cmd: { id: string }, args: Record<string, unknown>) => {
      ran.push({ id: cmd.id, args });
      return Promise.resolve({ session: { id: `job-${String(args['crewId'])}` } });
    },
    navigate: (i: unknown) => void went.push(i),
  } as unknown as PluginClient;
  return { c, ran, went };
}

const tell = (names: string): string => `tell ${names}`;

test('a_new_task_starting_with_a_member_is_their_job_on_the_pills_run_and_opens_it', async () => {
  const { c, ran, went } = client();
  const text = '@[Ada](crew:ada001) fix the login with @[Bo](crew:bo0001)';
  // the pill shows Ada's own run while the text is for her
  expect(runFor(text, c)).toEqual({ key: 'ada001', agent: 'codex', model: 'gpt-5', effort: 'high' });
  expect(giveJobs(text, { client: c, launch: { agent: 'claude', model: 'opus', effort: 'low' } }, tell)).toBe(true);
  expect(ran).toHaveLength(1);
  expect(ran[0]?.id).toBe('crew.assign');
  // Bo stays in the words: the crew host makes him a delegate of Ada's job
  expect(ran[0]?.args).toMatchObject({ crewId: 'ada001', key: 'me:ada001', prompt: 'fix the login with @[Bo](crew:bo0001)', title: 'fix the login with @Bo', run: { agent: 'claude', model: 'opus', effort: 'low' } });
  await Promise.resolve();
  expect(went).toEqual([{ t: 'openTask', id: 'me:job-ada001' }]);
});

test('several_leading_members_each_get_the_job_on_their_own_runs_and_home_stays', async () => {
  const { c, ran, went } = client();
  const text = '@[Ada](crew:ada001), @[Bo](crew:bo0001): check the deploy';
  expect(runFor(text, c)).toBeUndefined();
  expect(giveJobs(text, { client: c, launch: { agent: 'claude' } }, tell)).toBe(true);
  expect(ran.map((r) => [r.args['crewId'], r.args['prompt'], r.args['run']])).toEqual([
    ['ada001', 'check the deploy', undefined],
    ['bo0001', 'check the deploy', undefined],
  ]);
  await Promise.resolve();
  expect(went).toEqual([]);
});

test('what_isnt_a_members_job_goes_on_as_a_task_of_your_own', () => {
  const { c, ran } = client();
  const said: string[] = [];
  // a member in passing, no member, or planned for later (Start later takes it): not taken
  expect(giveJobs('fix it with @[Bo](crew:bo0001)', { client: c }, tell)).toBe(false);
  expect(giveJobs('fix the login', { client: c }, tell)).toBe(false);
  expect(giveJobs('@[Ada](crew:ada001) go', { client: c, launch: { at: 5 } }, tell)).toBe(false);
  // a member who left your crew
  expect(giveJobs('@[Zed](crew:zed001) go', { client: c }, tell)).toBe(false);
  // `@Ada` alone: says what's missing, starts nothing
  expect(giveJobs('@[Ada](crew:ada001)  ', { client: c, say: (s) => void said.push(s) }, tell)).toBe(true);
  expect(said).toEqual(['tell Ada']);
  expect(ran).toEqual([]);
  // a member with no harness of their own: the pill stays New task's, and no run goes with the job
  expect(runFor('@[Cy](crew:cy0001) go', c)).toBeUndefined();
  expect(giveJobs('@[Cy](crew:cy0001) go', { client: c, launch: { agent: 'claude' } }, tell)).toBe(true);
  expect(ran[0]?.args['run']).toBeUndefined();
});

test('auto_on_the_pill_goes_without_a_model', () => {
  const { c, ran } = client();
  giveJobs('@[Ada](crew:ada001) go', { client: c, launch: { agent: 'auto', model: 'cheap', effort: 'high' } }, tell);
  expect(ran[0]?.args['run']).toEqual({ agent: 'auto' });
  expect(addressedOf('@[Ada](crew:ada001)')).toEqual({ ids: ['ada001'], question: '' });
  expect(addressedOf('hi @[Ada](crew:ada001)')).toBeNull();
});
