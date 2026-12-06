// R2-05: the phone syncs only its Current computer, yet *Show tasks from* <Mac> filtered the Current computer's rows to
// the Mac's (none: "No tasks on Mac yet" for good). Picking another computer opens it (Current moves once it connects);
// All and the Current one stay filters; a pick left on another computer reads as the Current one.
import { expect, test } from 'vitest';
import { phoneShown, pickDoes } from '../src/frame/computer-filter.ts';

test('picking_another_computer_opens_it_all_and_the_current_one_filter_r2_05', () => {
  expect(pickDoes('mac', 'cloud', true)).toBe('open');
  expect(pickDoes('cloud', 'cloud', true)).toBe('filter');
  expect(pickDoes('all', 'cloud', true)).toBe('filter');
  // the browser (every computer syncs): a filter, as before
  expect(pickDoes('mac', 'cloud', false)).toBe('filter');
});

test('a_pick_left_on_another_computer_shows_the_current_ones_tasks_r2_04_r2_05', () => {
  expect(phoneShown('all', 'cloud')).toBe('all');
  expect(phoneShown('cloud', 'cloud')).toBe('cloud');
  // the unreachable SSH computer tapped before this fix, or one removed since
  expect(phoneShown('ssh-10.255.255.1', 'cloud')).toBe('cloud');
});
