// The tablet rules (the iPad sidebar, New task as a dialog, form sheets, My Stuff's grid, the fold) live in their own
// sheets (css/platform/<look>-tablet.css), loaded with the look only on a window 600 wide and 480 tall, else after the
// first screen: in android.css / ios.css they put a phone's first screen over ADR-0138's CSS budget (PR #1390 CI).
import { expect, test } from 'vitest';
import ANDROID from '../src/css/platform/android.css?raw';
import IOS from '../src/css/platform/ios.css?raw';
import ANDROID_TAB from '../src/css/platform/android-tablet.css?raw';
import IOS_TAB from '../src/css/platform/ios-tablet.css?raw';
import { TABLET_QUERY, loadTablet } from '../src/platform/phone-sheets.ts';

test('the_first_screen_sheets_carry_no_tablet_rules_and_every_tablet_rule_needs_a_tablet_window', () => {
  for (const sheet of [ANDROID, IOS]) {
    expect(sheet).not.toMatch(/tablet-dialog|\[data-fold\]|min-width: 900px\) and \(min-height: 480px/);
  }
  for (const sheet of [ANDROID_TAB, IOS_TAB]) {
    const body = sheet.replace(/\/\*[^]*?\*\//g, '').replace(/@layer[^;{]*;/g, '');
    const layer = /@layer kit \{([^]*)\}\s*$/.exec(body)?.[1] ?? '';
    // what's left once every tablet-sized media query and the keyframes are taken out: nothing
    const rest = layer
      .replace(/@keyframes [\w-]+ \{[^{}]*\{[^}]*\}\s*\}/g, '')
      .replace(/@media \(min-width: (600|900)px\) and \(min-height: 480px\)[^{]*\{(?:[^{}]*\{[^}]*\})*\s*\}/g, '');
    expect(rest.trim()).toBe('');
  }
});

test('a_tablet_loads_the_tablet_sheet_with_the_look', async () => {
  const asked: string[] = [];
  await loadTablet('android', (q) => (asked.push(q), true));
  expect(asked).toEqual([TABLET_QUERY]);
});
