// ADR-0065 step 8: the phone apps' destinations and the routes under each (design/mobile.md §A.1).
import { expect, test } from 'vitest';
import type { ExtensionId, Json, Main, SessionId } from '@wisp/client';
import { COMPUTERS_VIEW, DESTINATIONS, destinationOf, destinationsOf, intentOf, railNew, waitsFor, type DestinationId } from '../src/frame/destinations.ts';
import { createScope, signal, type Client, type PeerId, type Scope } from '@wisp/client';
import { watchCoreTopics } from '../src/watch.ts';
import { SHELL_STRINGS } from '../src/i18n/en.ts';

const view = (id: string): Main => ({ kind: 'view', id: id as ExtensionId, params: null as Json });

test('the_phone_routes_map_to_their_destinations', () => {
  expect(DESTINATIONS.map((d) => d.id), 'v1’s words, design/mobile.md §A.1’s order').toEqual(['tasks', 'crew', 'stuff', 'computers']);
  expect(destinationOf({ kind: 'home' })).toBe('tasks');
  expect(destinationOf({ kind: 'task', id: 'studio:t1' as SessionId }), 'a task is under Tasks').toBe('tasks');
  expect(destinationOf({ kind: 'crew', id: 'm1' as never }), 'a member’s thread is Crew’s').toBe('crew');
  expect(destinationOf(view('crew.org'))).toBe('crew');
  expect(destinationOf(view('stuff.page'))).toBe('stuff');
  expect(destinationOf(view(COMPUTERS_VIEW))).toBe('computers');
  expect(destinationOf(view('machine.this')), 'another view stays under Tasks').toBe('tasks');
  for (const d of DESTINATIONS) {
    const go = intentOf(d);
    const main: Main = go.t === 'openView' ? view(String(go.id)) : { kind: 'home' };
    expect(destinationOf(main), `${d.id}: selecting it lands on it`).toBe(d.id);
  }
});

test('a_destination_without_its_view_is_not_offered', () => {
  expect(destinationsOf((v) => v === COMPUTERS_VIEW).map((d) => d.id)).toEqual(['tasks', 'computers']);
  expect(destinationsOf(() => false).map((d) => d.id)).toEqual(['tasks']);
});

// R1-04 (phone release QA): with no usable computer, Crew and Stuff opened with another computer's cached rows and their
// Add made what no computer ever got; only Tasks waited.
test('with_no_usable_computer_tasks_crew_and_stuff_wait_and_computers_opens', () => {
  for (const id of ['tasks', 'crew', 'stuff'] as const) {
    const key = waitsFor(id, false);
    expect(key, id).toBeDefined();
    expect(SHELL_STRINGS[key as keyof typeof SHELL_STRINGS], `${id}'s words`).toMatch(/^Open a computer first/);
    expect(waitsFor(id, true)).toBeUndefined();
  }
  expect(waitsFor('computers', false)).toBeUndefined();
});

// R1-05/R1-06: the phone synced every saved computer's shared topics in the background (a Mac never opened: 740 tasks,
// 413 crew jobs) and Crew showed its crew. The phone watches the Current computer's alone, and moves with it.
test('the_phone_watches_only_the_current_computers_shared_topics', () => {
  const list = signal<readonly PeerId[]>(['cloud', 'mac'] as PeerId[]);
  const home = signal<PeerId>('cloud' as PeerId);
  const live = new Map<string, number>();
  const watch = (peer: PeerId, topic: string, scope: Scope): void => {
    const k = `${peer}/${topic}`;
    live.set(k, (live.get(k) ?? 0) + 1);
    scope.add(() => live.set(k, (live.get(k) ?? 1) - 1));
  };
  const client = { peers: { list: () => list, watch } } as unknown as Client;
  const owner = createScope('test');
  watchCoreTopics(client, home, owner, true);
  const watched = (): string[] => [...live].filter(([, n]) => n > 0).map(([k]) => k.split('/')[0] ?? '');
  expect(new Set(watched())).toEqual(new Set(['cloud']));
  home('mac' as PeerId);
  expect(new Set(watched())).toEqual(new Set(['mac']));
  owner.dispose();
  expect(watched()).toEqual([]);
});

// ADR-0192: a `/sandbox` task started from the phone runs on its sandbox's own peer; the Current computer's sandboxes are
// watched with it (their tasks list and open), another computer's aren't, and one whose row goes is let go
test('the_phone_watches_the_sandboxes_its_current_computer_keeps', () => {
  const list = signal<readonly PeerId[]>(['cloud', 'mac', 'box1', 'box2'] as PeerId[]);
  const home = signal<PeerId>('mac' as PeerId);
  const live = new Map<string, number>();
  const watch = (peer: PeerId, topic: string, scope: Scope): void => {
    const k = `${peer}/${topic}`;
    live.set(k, (live.get(k) ?? 0) + 1);
    scope.add(() => live.set(k, (live.get(k) ?? 1) - 1));
  };
  // what the phone says goes with each home (its sandboxesOf): the home's sandboxes, from its machine rows
  const kept = signal<Record<string, readonly string[]>>({ mac: ['box1'], cloud: ['box2'] });
  const client = { peers: { list: () => list, watch } } as unknown as Client;
  const owner = createScope('test');
  watchCoreTopics(client, home, owner, true, undefined, (h) => new Set(kept()[h] ?? []));
  const watched = (): Set<string> => new Set([...live].filter(([, n]) => n > 0).map(([k]) => k.split('/')[0] ?? ''));
  expect(watched()).toEqual(new Set(['mac', 'box1']));
  kept({ cloud: ['box2'] });
  expect(watched()).toEqual(new Set(['mac']));
  home('cloud' as PeerId);
  expect(watched()).toEqual(new Set(['cloud', 'box2']));
  owner.dispose();
});

// R2-05: since only the Current computer syncs, *All computers* showed only its tasks. While All is shown the phone also
// watches each other online computer's task list (passive), and lets them go at once when it isn't.
test('all_computers_watches_the_other_online_computers_lists_while_shown_r2_05', () => {
  const list = signal<readonly PeerId[]>(['cloud', 'mac', 'laptop'] as PeerId[]);
  const home = signal<PeerId>('cloud' as PeerId);
  const all = signal(false);
  const status = new Map([['cloud', signal({ kind: 'online' })], ['mac', signal({ kind: 'online' })], ['laptop', signal({ kind: 'asleep' })]]);
  const live = new Map<string, number>();
  const passive: string[] = [];
  const released: string[] = [];
  const watch = (peer: PeerId, topic: string, scope: Scope, opts?: { passive?: boolean }): void => {
    const k = `${peer}/${topic}`;
    if (opts?.passive) passive.push(k);
    live.set(k, (live.get(k) ?? 0) + 1);
    scope.add(() => live.set(k, (live.get(k) ?? 1) - 1));
  };
  const client = { peers: { list: () => list, watch, status: (p: PeerId) => status.get(p), release: (p: PeerId) => released.push(p) } } as unknown as Client;
  const owner = createScope('test');
  watchCoreTopics(client, home, owner, true, all);
  const watched = (): string[] => [...live].filter(([, n]) => n > 0).map(([k]) => k).filter((k) => !k.startsWith('cloud/'));
  expect(watched()).toEqual([]);
  all(true);
  expect(watched()).toEqual(['mac/list']);
  expect(passive).toContain('mac/list');
  status.get('laptop')?.({ kind: 'online' }); // it woke: joins
  expect(new Set(watched())).toEqual(new Set(['mac/list', 'laptop/list']));
  all(false);
  expect(watched()).toEqual([]);
  expect(new Set(released)).toEqual(new Set(['mac', 'laptop']));
  owner.dispose();
});

// R3-10: in landscape the rail's New task + sat beside Computers' own + (Add a computer): two + doing different things
test('the_rails_new_task_shows_on_tasks_and_my_stuff_not_where_the_tab_has_its_own_plus', () => {
  expect(['tasks', 'crew', 'stuff', 'computers'].filter((d) => railNew(d as DestinationId))).toEqual(['tasks', 'stuff']);
});
