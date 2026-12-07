// The landscape rules live in their own sheets (css/platform/<look>-landscape.css), loaded with the look only when the
// phone starts in landscape, else after the first screen: in android.css / ios.css they put a portrait first screen
// 529 B over ADR-0138's phone CSS budget (PR #1318 CI).
import { expect, test } from 'vitest';
import ANDROID from '../src/css/platform/android.css?raw';
import IOS from '../src/css/platform/ios.css?raw';
import ANDROID_LAND from '../src/css/platform/android-landscape.css?raw';
import IOS_LAND from '../src/css/platform/ios-landscape.css?raw';
import { LANDSCAPE_QUERY, loadLandscape } from '../src/platform/phone-sheets.ts';

const compact = /@media\s*\(not \(min-height: 480px\)\)/g;

test('the_first_screen_sheets_carry_no_landscape_rules_and_the_landscape_sheets_carry_them_all', () => {
  expect(ANDROID.match(compact)).toBeNull();
  expect(IOS.match(compact)).toBeNull();
  expect(ANDROID_LAND.match(compact)?.length).toBe(2);
  expect(IOS_LAND.match(compact)?.length).toBe(2);
  // nothing outside a compact-height media query in them: a landscape sheet that leaked a rule would change portrait
  for (const sheet of [ANDROID_LAND, IOS_LAND]) {
    const body = sheet.replace(/\/\*[^]*?\*\//g, '').replace(/@layer[^;{]*;/g, '');
    const layer = /@layer kit \{([^]*)\}\s*$/.exec(body)?.[1] ?? '';
    expect(layer.replace(/@media \(not \(min-height: 480px\)\)[^{]*\{(?:[^{}]*\{[^}]*\})*\s*\}/g, '').trim()).toBe('');
  }
});

test('a_phone_that_starts_in_landscape_loads_the_landscape_sheet_with_the_look', async () => {
  const asked: string[] = [];
  await loadLandscape('android', (q) => (asked.push(q), true));
  expect(asked).toEqual([LANDSCAPE_QUERY]);
});
