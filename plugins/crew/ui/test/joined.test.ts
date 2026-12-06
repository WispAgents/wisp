// R5-04: "X joined your crew · Open" showed while X's page was already open (the add lands a second after the dialog
// closes on the cloud, and the member was opened meanwhile), the R3-06 class.
import { expect, test, vi } from 'vitest';
import { HOME, initialNav, signal, type Nav } from '@wisp/client';
import { memberOnScreen, sayJoined } from '../src/joined.ts';

const on = (main: Nav['main']): Nav => ({ ...initialNav(390), main });
const crew = (key: string): Nav => on({ kind: 'crew', id: key as never });

test('no_join_toast_for_the_member_whose_page_is_open', () => {
  const nav = signal(crew('cloud:m1'));
  const show = vi.fn(() => 't1');
  sayJoined({ id: 'm1', nav, show, dismiss: vi.fn() });
  expect(show).not.toHaveBeenCalled();
  expect(memberOnScreen(crew('cloud:m2'), 'm1')).toBe(false);
  expect(memberOnScreen(on(HOME), 'm1')).toBe(false);
});

test('the_join_toast_goes_when_the_member_is_opened_and_stays_for_another_page', async () => {
  const nav = signal(on(HOME));
  const dismiss = vi.fn();
  sayJoined({ id: 'm1', nav, show: () => 't1', dismiss });
  nav(crew('cloud:m1'));
  expect(dismiss).toHaveBeenCalledWith('t1');
  const other = signal(on(HOME));
  const kept = vi.fn();
  sayJoined({ id: 'm1', nav: other, show: () => 't2', dismiss: kept });
  other(crew('cloud:m2'));
  await Promise.resolve();
  // it stopped watching at the first other page: opening the member later (the toast long gone) dismisses nothing
  other(crew('cloud:m1'));
  expect(kept).not.toHaveBeenCalled();
});
