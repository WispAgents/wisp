// On a phone a Field's error takes its hint's line (M3 supporting text, iOS's footer): the two never stack and the field
// keeps its height when the error shows (R1-20, R1-23). The browser keeps both, as v1.
import { describe, expect, it } from 'vitest';
import { mount } from './helpers.tsx';
import { Field, Input, PlatformLookProvider, type Look } from '../src/index.ts';

const lines = (look: Look, error?: string): { hint: boolean; error: boolean; describedBy: string } => {
  const root = mount(() => (
    <PlatformLookProvider look={() => look}>
      <Field label="Address" hint="you@host, or you@host:2222" {...(error && { error })}>
        <Input value="" onInput={() => {}} />
      </Field>
    </PlatformLookProvider>
  ));
  return {
    hint: !!root.querySelector('[data-kit="field-hint"]'),
    error: !!root.querySelector('[data-kit="field-error"]'),
    describedBy: root.querySelector('input')?.getAttribute('aria-describedby') ?? '',
  };
};

describe('Field error and hint', () => {
  it('on_a_phone_the_error_replaces_the_hint_r1_23', () => {
    for (const look of ['android', 'ios'] as const) {
      expect(lines(look)).toMatchObject({ hint: true, error: false });
      const bad = lines(look, 'Type its address.');
      expect(bad).toMatchObject({ hint: false, error: true });
      expect(bad.describedBy.split(' ')).toHaveLength(1);
    }
  });
  it('the_browser_shows_both', () => {
    expect(lines('web', 'Type its address.')).toMatchObject({ hint: true, error: true });
  });
});
