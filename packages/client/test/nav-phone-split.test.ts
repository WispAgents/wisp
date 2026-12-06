// Tablets and foldables (design/mobile.md §A.3): the phone apps put the list and the task side by side from 840 (M3's
// expanded width class), where the browser keeps v1's 900. A phone in landscape (under 480 tall) keeps 900: its side by
// side (option A) is laid out from there.
import assert from 'node:assert/strict';
import { test } from 'node:test';
import { createNavigation, memoryHistory } from '../src/nav-url.ts';
import { PHONE_SPLIT_MIN_WIDTH, SPLIT_MIN_WIDTH, initialNav, layoutFor, navigate, phoneSplitAt } from '../src/nav.ts';
import { createScope } from '../src/scope.ts';

test('a tablet or an unfolded foldable splits from 840; a phone in landscape from 900', () => {
  assert.equal(PHONE_SPLIT_MIN_WIDTH, 840);
  assert.equal(phoneSplitAt(700), 840, 'a foldable held open (841 x 701 dp)');
  assert.equal(phoneSplitAt(1180), 840, 'a tablet in portrait');
  assert.equal(phoneSplitAt(402), SPLIT_MIN_WIDTH, 'an iPhone Pro in landscape (874 x 402 pt)');
  assert.equal(phoneSplitAt(479), SPLIT_MIN_WIDTH);
  assert.equal(phoneSplitAt(480), 840);
});

test('the browser still splits at v1\'s 900 when no splitAt is given', () => {
  assert.equal(layoutFor(860), 'stack');
  assert.equal(layoutFor(900), 'split');
  assert.equal(initialNav(860).layout, 'stack');
});

test('a resize with the phone\'s splitAt lays out 840 to 899 side by side', () => {
  const nav = initialNav(700, 840);
  assert.equal(nav.layout, 'stack');
  assert.equal(navigate(nav, { t: 'resize', width: 841, splitAt: phoneSplitAt(701) }).layout, 'split');
  assert.equal(navigate(nav, { t: 'resize', width: 874, splitAt: phoneSplitAt(402) }).layout, 'stack');
  assert.equal(navigate(nav, { t: 'resize', width: 860 }).layout, 'stack', 'no splitAt: v1\'s 900');
});

test('the first layout and each resize follow the client\'s splitAt', () => {
  const scope = createScope('t');
  let height = 700;
  const phone = createNavigation({ scope, width: 860, splitAt: () => phoneSplitAt(height), history: memoryHistory('/') });
  assert.equal(phone.nav().layout, 'split');
  // turned to landscape on a phone-sized height: v1's 900 again
  height = 402;
  phone.navigate({ t: 'resize', width: 874 });
  assert.equal(phone.nav().layout, 'stack');
  height = 701;
  phone.navigate({ t: 'resize', width: 841 });
  assert.equal(phone.nav().layout, 'split');
  const web = createNavigation({ scope, width: 860, history: memoryHistory('/') });
  assert.equal(web.nav().layout, 'stack');
  scope.dispose();
});
