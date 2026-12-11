// The owner (2026-12-11): a task that delegated subagents shows how many on its row, and unfolds them beneath it.
import { expect, test } from 'vitest';
import { flatten, itemKey } from '../src/model/flat.ts';
import { sections, type Keyed } from '../src/model/sections.ts';
import type { EntityKey, SessionRow } from '../src/types.ts';

const row = (id: string, o: Partial<SessionRow> = {}, peer = 'local'): Keyed => ({
  key: `${peer}:${id}` as EntityKey,
  s: { id, title: id, agent: 'claude', state: 'running', createdAt: 1, updatedAt: 1, ...o } as SessionRow,
});

test('a_lead_lists_its_subagents_and_they_leave_the_sections', () => {
  const all = [row('lead'), row('s2', { parentId: 'lead', createdAt: 3 }), row('s1', { parentId: 'lead', createdAt: 2 }), row('gone', { parentId: 'lead', archived: true }), row('solo')];
  const sec = sections(all);
  expect(sec.working.map((e) => e.key)).toEqual(['local:lead', 'local:solo']);
  const lead = sec.working[0];
  expect(lead?.kind === 'task' ? lead.subs?.map((k) => k.key) : undefined).toEqual(['local:s1', 'local:s2']);
  const solo = sec.working[1];
  expect(solo?.kind === 'task' ? solo.subs : 'x').toBeUndefined();
});

test('a_subagent_belongs_to_the_lead_on_its_own_computer', () => {
  const sec = sections([row('lead', {}, 'mac'), row('lead', {}, 'mini'), row('s', { parentId: 'lead' }, 'mini')]);
  const subsOf = (key: string): string[] | undefined => {
    const e = sec.working.find((x) => x.key === key);
    return e?.kind === 'task' ? e.subs?.map((k) => k.key) : undefined;
  };
  expect(subsOf('mac:lead')).toBeUndefined();
  expect(subsOf('mini:lead')).toEqual(['mini:s']);
});

test('the_subagents_show_beneath_their_lead_only_while_it_is_unfolded', () => {
  const sec = sections([row('lead', { createdAt: 5 }), row('s1', { parentId: 'lead', createdAt: 6 }), row('other', { createdAt: 1 })]);
  const keys = (expanded: ReadonlySet<string>): string[] => flatten(sec, { toggled: new Set(), split: false, expanded }).map(itemKey);
  expect(keys(new Set())).toEqual(['h:working', 'local:lead', 'local:other']);
  expect(keys(new Set(['local:lead']))).toEqual(['h:working', 'local:lead', 's:local:s1', 'local:other']);
});

test('subagents_that_ask_come_first_then_working_then_finished', () => {
  const all = [row('lead'), row('done', { parentId: 'lead', state: 'done', createdAt: 1 }), row('run', { parentId: 'lead', createdAt: 3 }), row('ask', { parentId: 'lead', state: 'waiting', createdAt: 4 }), row('run0', { parentId: 'lead', createdAt: 2 })];
  const lead = sections(all).working[0];
  expect(lead?.kind === 'task' ? lead.subs?.map((k) => k.s.id) : undefined).toEqual(['ask', 'run0', 'run', 'done']);
});
