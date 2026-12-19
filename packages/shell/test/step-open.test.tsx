// R4-5: a step's open state is the turn's, keyed by the step (frame/step-open.ts): it follows the step when rows move,
// and it outlives the turn's end, when the running feed folds into its Worked line (ADR-0221).
import { afterEach, expect, test } from 'vitest';
import { createRoot, createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import { stepIdOf, stepOpen } from '../src/frame/step-open.ts';
import { Feed, type Ev } from './feed-harness.tsx';

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = '';
});

const mount = (view: () => ReturnType<typeof Feed>): HTMLElement => {
  const host = document.createElement('div');
  document.body.append(host);
  dispose = render(view, host);
  return host;
};
const step = (host: HTMLElement, anchor: string): HTMLElement | null => host.querySelector(`[data-kit="timeline-step"][data-anchor="${anchor}"]`);
const isOpen = (host: HTMLElement, anchor: string): boolean => step(host, anchor)?.getAttribute('data-open') !== null && step(host, anchor)?.querySelector('[data-kit="timeline-detail"]') !== null;
const click = (host: HTMLElement, anchor: string): void => step(host, anchor)?.querySelector<HTMLButtonElement>(':scope > button[data-kit="timeline-row"]')?.click();

const run = (seq: number, label: string): Ev => ({ seq, kind: 'tool', tool: 'run', label, output: `out of ${label}` });

test('a_steps_id_is_its_event_else_its_place', () => {
  expect(stepIdOf({ seq: 7 }, 0)).toBe('step:7');
  expect(stepIdOf({}, 3)).toBe('index:3');
});

test('an_opened_step_stays_open_when_a_row_is_put_before_it_and_the_step_now_in_its_place_stays_closed', () => {
  const [events, setEvents] = createSignal<Ev[]>([run(10, 'a'), run(20, 'b')]);
  const host = mount(() => <Feed events={events} status={() => 'running'} density={() => 'detailed'} />);
  click(host, 'step:20');
  expect(isOpen(host, 'step:20')).toBe(true);
  expect(isOpen(host, 'step:10')).toBe(false);
  // a step that landed late (its seq is earlier): every row after it moves down one place
  setEvents([{ seq: 5, kind: 'tool', tool: 'read', label: 'Reading a.ts', output: 'a' }, run(10, 'a'), run(20, 'b')]);
  expect(isOpen(host, 'step:20')).toBe(true);
  expect(isOpen(host, 'step:10')).toBe(false);
});

test('a_step_opened_while_the_turn_runs_is_still_open_once_it_ends', () => {
  const open = createRoot(() => stepOpen());
  const events: Ev[] = [{ seq: 1, kind: 'text', text: 'Looking around.' }, run(2, 'ls'), { seq: 3, kind: 'tool', tool: 'read', label: 'Reading src/a.ts', file: 'src/a.ts', output: 'a' }, run(4, 'grep'), { seq: 5, kind: 'text', text: 'Found it.' }];
  const [status, setStatus] = createSignal('running');
  const host = mount(() => <Feed events={() => events} status={status} open={open} />);
  host.querySelector<HTMLButtonElement>('[data-group] > button[data-kit="timeline-row"]')?.click();
  click(host, 'step:4');
  expect(isOpen(host, 'step:4')).toBe(true);
  setStatus('done');
  expect(isOpen(host, 'step:4')).toBe(true);
  expect(isOpen(host, 'step:2')).toBe(false);
});
