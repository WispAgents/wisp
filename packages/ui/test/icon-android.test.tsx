// The Android look draws the platform's own glyphs (UI score round 1 #6, #7): overflow is always the vertical ⋮ and a
// send button sends with an arrow, never a keyboard's ↵; iOS and the browser keep theirs.
import { describe, expect, it } from 'vitest';
import { mount } from './helpers.tsx';
import { Icon, PlatformLookProvider, type Look } from '../src/index.ts';

const drawn = (look: Look, name: 'dots' | 'enter' | 'x'): string | undefined => {
  const root = mount(() => (
    <PlatformLookProvider look={() => look}>
      <Icon name={name} />
    </PlatformLookProvider>
  ));
  return root.querySelector<SVGElement>('svg[data-kit="icon"]')?.dataset['icon'];
};

describe('Icon on Android', () => {
  it('android_draws_vertical_overflow_and_a_send_arrow', () => {
    expect(drawn('android', 'dots')).toBe('dots-v');
    expect(drawn('android', 'enter')).toBe('send');
    expect(drawn('android', 'x')).toBe('x');
  });
  it('ios_and_the_browser_keep_their_glyphs', () => {
    for (const look of ['ios', 'web'] as const) {
      expect(drawn(look, 'dots')).toBe('dots');
      expect(drawn(look, 'enter')).toBe('enter');
    }
  });
});
