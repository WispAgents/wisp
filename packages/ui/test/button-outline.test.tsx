// R2-20 (MOB-03): the first screen's second sign-in is M3's outlined button on Android. `outline` is drawn as
// `secondary` by the browser and iOS (no web CSS for it), and marked for Android's sheet.
import { expect, it } from 'vitest';
import { Button } from '../src/index.ts';
import { mount } from './helpers.tsx';

it('an_outline_button_is_secondary_marked_outlined_and_others_carry_no_mark', () => {
  const root = mount(() => (
    <>
      <Button variant="outline">Google</Button>
      <Button variant="secondary">Other</Button>
    </>
  ));
  const [outline, secondary] = [...root.querySelectorAll('[data-kit="button"]')];
  expect(outline?.getAttribute('data-variant')).toBe('secondary');
  expect(outline?.hasAttribute('data-outline')).toBe(true);
  expect(secondary?.hasAttribute('data-outline')).toBe(false);
});
