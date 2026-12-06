// R2-07 + R2-10 (= R1-16): the Add crew member sheet on Android opened scrolled to its foot with a gap, its actions under
// the keyboard while typing the name, and after the keyboard closed it lost its top and handle. The editor sized itself
// to 86vh of the window (its desktop modal height), more than the sheet's body: the body scrolled as well as the
// editor's pane. In a phone's bare sheet the body is a column that never scrolls, edge to edge, and the editor fills it,
// so only the pane scrolls and the foot stays in view as the keyboard shrinks the window. Checked on the emulator; the
// looks' stylesheets say so here (the test DOM draws no layout).
import { expect, test } from 'vitest';

const strip = (raw: string): string => raw.replace(/\/\*[^]*?\*\//g, '');
const platform = Object.entries(import.meta.glob<string>('../src/css/platform/*.css', { query: '?raw', import: 'default', eager: true })).map(([p, raw]) => ({ look: p.replace(/^.*\/|\.css$/g, ''), css: strip(raw) }));
const editor = strip(Object.values(import.meta.glob<string>('../src/css/crew-editor.css', { query: '?raw', import: 'default', eager: true }))[0] ?? '');

for (const look of ['android', 'ios']) {
  test(`a_bare_${look}_sheet_body_is_a_column_that_never_scrolls_itself_r2_07`, () => {
    const css = platform.find((s) => s.look === look)?.css ?? '';
    const body = new RegExp(`:root\\[data-platform='${look}'\\] \\[data-kit='sheet'\\]\\[data-bare\\] > \\[data-kit='dialog-body'\\] \\{([^}]*)\\}`).exec(css)?.[1] ?? '';
    expect(body).toMatch(/display: flex;/);
    expect(body).toMatch(/flex-direction: column;/);
    expect(body).toMatch(/overflow: hidden;/);
    expect(body).toMatch(/padding: var\(--space-0\);/);
  });
}

test('a_bare_android_sheet_is_the_sheets_full_height_so_its_view_can_fill_it_r2_07', () => {
  const css = platform.find((s) => s.look === 'android')?.css ?? '';
  expect(css).toMatch(/:root\[data-platform='android'\] \[data-kit='sheet'\]\[data-bare\] \{ height: calc\(100dvh - var\(--sheet-top-gap\)\); \}/);
});

test('the_crew_editor_fills_a_bare_sheets_body_not_86vh_of_the_window_r2_10', () => {
  const rule = /\[data-kit='sheet'\]\[data-bare\] > \[data-kit='dialog-body'\] > \[data-kit='ce'\] \{([^}]*)\}/.exec(editor)?.[1] ?? '';
  expect(rule).toMatch(/height: auto;/);
  expect(rule).toMatch(/flex: 1 1 auto;/);
  expect(rule).toMatch(/min-height: 0;/);
});
