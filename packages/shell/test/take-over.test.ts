// T follows Settings → General → Take over in: an app opens the conversation there, In wisp keeps the Terminal tab,
// and an app never opens on a computer the page isn't at (a phone, the grid, a linked machine's task).
import { expect, test } from 'vitest';
import { pageIsHere, takeOverIn } from '../src/frame/take-over.ts';

const desk = { kind: 'desktop', origin: 'http://127.0.0.1:4477', mobile: false, phone: false } as const;
const base = { ownTask: true, terminalTask: false, platform: desk };

test('take_over_opens_in_the_app_settings_name_else_in_wisp', () => {
  expect(takeOverIn({ ...base, setting: 'iterm' })).toBe('app');
  expect(takeOverIn({ ...base, setting: 'custom' })).toBe('app');
  expect(takeOverIn({ ...base, setting: 'auto' })).toBe('app');
  expect(takeOverIn({ ...base, setting: 'wisp' })).toBe('wisp');
  expect(takeOverIn({ ...base, setting: '' })).toBe('wisp');
  expect(takeOverIn({ ...base, setting: undefined })).toBe('wisp');
});

test('take_over_keeps_the_terminal_tab_where_no_app_can_open_for_you', () => {
  expect(takeOverIn({ ...base, setting: 'iterm', ownTask: false })).toBe('wisp');
  expect(takeOverIn({ ...base, setting: 'iterm', terminalTask: true })).toBe('wisp');
  expect(takeOverIn({ ...base, setting: 'iterm', platform: { ...desk, kind: 'ios', phone: true, mobile: true } })).toBe('wisp');
  expect(takeOverIn({ ...base, setting: 'iterm', platform: { ...desk, kind: 'browser', origin: 'https://box.grid.trywisp.dev' } })).toBe('wisp');
  expect(takeOverIn({ ...base, setting: 'iterm', platform: { ...desk, kind: 'browser', origin: 'http://localhost:4800' } })).toBe('app');
});

test('a_page_is_here_in_the_desktop_app_or_on_loopback', () => {
  expect(pageIsHere({ kind: 'desktop', origin: 'tauri://localhost' })).toBe(true);
  expect(pageIsHere({ kind: 'browser', origin: 'http://[::1]:4477' })).toBe(true);
  expect(pageIsHere({ kind: 'browser', origin: 'http://192.168.1.4:4477' })).toBe(false);
  expect(pageIsHere({ kind: 'browser', origin: 'not a url' })).toBe(false);
});
