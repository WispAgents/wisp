// QA round 2 desktop #12: the list's code arrived before its rows and drew "No tasks yet" until they did. An empty list
// says it's empty only once the peer's list topic has landed (entities.loaded); until then, rows' shapes.
import { expect, test } from 'vitest';
import { listFace, shownLoaded } from '../src/model/list-face.ts';

test('an_empty_list_is_loading_until_its_topic_has_landed', () => {
  expect(listFace(0, false)).toBe('loading');
  expect(listFace(0, true)).toBe('empty');
  expect(listFace(3, false)).toBe('rows');
  expect(listFace(3, true)).toBe('rows');
});

// R2-05: the phone syncs only its Current computer; *All computers* showed only its tasks and another one read "No tasks
// on <Mac> yet" (660 tasks) for good. Until every computer shown has said what it has, the list is loading.
test('all_computers_is_loading_until_each_online_computer_has_said_what_it_has_r2_05', () => {
  const peers = ['cloud', 'mac', 'laptop'];
  const on = new Set(['cloud', 'mac']); // the laptop is asleep: never waited for
  const loaded = new Set(['cloud']);
  const ask = (computer: string): boolean => shownLoaded({ computer, home: 'cloud', peers, online: (p) => on.has(p), loaded: (p) => loaded.has(p) });
  expect(ask('all')).toBe(false);
  expect(ask('mac')).toBe(false);
  expect(ask('cloud')).toBe(true);
  loaded.add('mac');
  expect(ask('all')).toBe(true);
  expect(ask('mac')).toBe(true);
  // a pick that names no computer any more is All
  expect(ask('gone')).toBe(true);
  loaded.delete('cloud');
  expect(ask('all')).toBe(false);
});
