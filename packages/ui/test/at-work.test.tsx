// At work turns over and rests (ADR-0240), and one line has the light (ADR-0236): the same half-full mark wherever a sign says how something stands,
// a pressed button keeps its words, dimmed, and only the live line's light animates. A loader of its own fails here.
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { expect, test } from 'vitest';
import { mount } from './helpers.tsx';
import { Button } from '../src/controls/Button.tsx';
import { Orb } from '../src/transcript/Orb.tsx';
import { WorkingPanel } from '../src/transcript/WorkingPanel.tsx';
import { Steps } from '../src/composites/Steps.tsx';
import { FileChip } from '../src/composer/FileChip.tsx';

const mark = (host: HTMLElement): SVGElement | null => host.querySelector<SVGElement>('[data-kit="at-work"]');
const dir = join(import.meta.dirname, '../src/css');
const css = readdirSync(dir).filter((f) => f.endsWith('.css')).map((f) => [f, readFileSync(join(dir, f), 'utf8')] as const);

test('what_is_at_work_has_the_one_mark', () => {
  const views = [
    () => <Orb live />,
    () => <Steps items={[{ title: 'Build', status: 'current' }]} />,
    () => <FileChip name="a.png" status="uploading" removeLabel="Remove" />,
  ];
  for (const v of views) {
    const host = mount(v);
    expect(mark(host), host.innerHTML).not.toBeNull();
  }
});

test('waiting_is_amber_and_idle_is_empty', () => {
  expect(mark(mount(() => <Orb live waiting />))?.hasAttribute('data-waiting')).toBe(true);
  expect(mark(mount(() => <Orb />))?.hasAttribute('data-still')).toBe(true);
  expect(mark(mount(() => <Orb live />))?.hasAttribute('data-still')).toBe(false);
});

test('the_live_line_has_no_mark_beside_its_words_until_it_waits_on_you', () => {
  expect(mark(mount(() => <WorkingPanel status="Running the tests" />))).toBeNull();
  expect(mark(mount(() => <WorkingPanel waiting status="Needs you" />))?.hasAttribute('data-waiting')).toBe(true);
});

test('a_pressed_button_keeps_its_words_and_says_it_is_busy', () => {
  const b = mount(() => <Button loading>Merge</Button>).querySelector('button');
  expect([b?.textContent, b?.getAttribute('aria-busy')]).toEqual(['Merge', 'true']);
  const controls = css.find(([f]) => f === 'controls.css')?.[1] ?? '';
  expect(controls).toMatch(/\[data-loading\] > \[data-kit='button-content'\] \{\s*opacity: 0\.45;/);
});

test('at_work_turns_over_and_what_waits_or_stopped_holds_still', () => {
  const s = css.find(([f]) => f === 'at-work.css')?.[1] ?? '';
  expect(s).toMatch(/\[data-kit='at-work'\]:not\(\[data-waiting\], \[data-still\]\) \{ animation: kit-half-turn 4\.8s/);
  expect(css.flatMap(([, x]) => x.match(/animation: kit-half-turn/g) ?? []).length).toBe(1);
});

test('no_other_loader_moves', () => {
  // A skeleton is a page on its way, not work; the sandbox's box has its own design (owner, 2026-11-27); pull to refresh
  // (platform css) is the gesture's own.
  const bad = css.filter(([f, s]) => f !== 'motion.css' && /animation:\s*(kit-spin|kit-pulse|kit-liquid|kit-orb|btw-pulse)/.test(s)).map(([f]) => f);
  expect(bad).toEqual([]);
  const lines = css.flatMap(([, s]) => s.match(/animation: kit-shine/g) ?? []);
  expect(lines.length).toBe(1);
});
