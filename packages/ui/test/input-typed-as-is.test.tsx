// R1-08 (phone QA 2026-12-05): an SSH address typed on Android came out as `You@host`; a field for what's typed as is
// says so to the phone's keyboard (no capitalising, no correcting, no spell check).
import { expect, test } from 'vitest';
import { mount, part } from './helpers.tsx';
import { Input, TextArea } from '../src/controls/Input.tsx';

test('input_typed_as_is_turns_off_capitalising_and_correcting', () => {
  mount(() => (
    <>
      <Input value="" inputMode="url" autocapitalize="off" autocorrect={false} spellcheck={false} part="t.address" />
      <TextArea value="" autocapitalize="off" autocorrect={false} part="t.note" />
      <Input value="" part="t.plain" />
    </>
  ));
  const address = part('t.address') as HTMLInputElement;
  expect(address.getAttribute('autocapitalize')).toBe('off');
  expect(address.getAttribute('autocorrect')).toBe('off');
  expect(address.getAttribute('spellcheck')).toBe('false');
  expect(part('t.note')?.getAttribute('autocapitalize')).toBe('off');
  expect(part('t.note')?.getAttribute('autocorrect')).toBe('off');
  const plain = part('t.plain') as HTMLInputElement;
  expect(plain.hasAttribute('autocapitalize')).toBe(false);
  expect(plain.hasAttribute('autocorrect')).toBe(false);
});
