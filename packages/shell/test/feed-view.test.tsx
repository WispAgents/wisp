// A turn's chat feed as the user sees it (frame/FeedView.tsx, ADR-0221): the cases the old transcript held
// (TurnTranscript, v1 #779/#780, v1 .tx-cmdline, audit F8, R3-09) on the feed that replaced it.
import { afterEach, expect, test } from 'vitest';
import { createRoot, createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import { stepOpen } from '../src/frame/step-open.ts';
import { chatClusterLabel } from '../src/frame/FeedView.tsx';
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
const rows = (host: HTMLElement): HTMLButtonElement[] => [...host.querySelectorAll<HTMLButtonElement>('button[data-kit="timeline-row"]')];
const labels = (host: HTMLElement): string[] => [...host.querySelectorAll('[data-kit="timeline-label"]')].map((e) => e.textContent ?? '');

const T: Record<string, string> = {
  'shell.task.chatGroup.reads.one': 'read 1 file',
  'shell.task.chatGroup.reads.other': 'read {n} files',
  'shell.task.chatGroup.edits.one': 'edited 1 file',
  'shell.task.chatGroup.searches.one': 'searched once',
  'shell.task.chatGroup.commands.one': 'ran 1 command',
  'shell.task.chatGroup.actions.one': 'took 1 action',
  'shell.task.chatGroup.actions.other': 'took {n} actions',
  'shell.task.showAllLines': 'Show all {n} lines',
};
const t = (k: string, v?: Record<string, string | number>): string => {
  let s = T[k] ?? k;
  for (const [a, b] of Object.entries(v ?? {})) s = s.replace(`{${a}}`, String(b));
  return s;
};

test('an_opened_step_shows_its_whole_title_not_the_label_cut_for_the_row', () => {
  const whole = 'Searching for “a-very-long-pattern-a-very-long-pattern-a-very-long-pattern” in src';
  const events: Ev[] = [
    { seq: 1, kind: 'tool', tool: 'run', label: 'Searching for “a-very-long-pattern-a-very-long…” in src', title: whole, callId: 'a' },
    { seq: 2, kind: 'tool', tool: 'read', label: 'Reading src/a.ts', callId: 'b' },
  ];
  const host = mount(() => <Feed events={() => events} density={() => 'detailed'} />);
  expect(labels(host)[0]).toContain('…');
  // a step with no more to it is a plain row; the cut one opens
  expect(rows(host).length).toBe(1);
  rows(host)[0]?.click();
  expect(labels(host)[0]).toBe(whole);
});

test('an_opened_run_step_moves_its_command_from_the_row_into_the_output_box_v1_tx_cmdline', () => {
  const events: Ev[] = [{ seq: 1, kind: 'tool', tool: 'run', label: 'Read CI triggers and recent runs', detail: 'sed -n 1,30p suite.yml', output: 'on: push' }];
  const host = mount(() => <Feed events={() => events} density={() => 'detailed'} />);
  // closed: one line, the command after the label
  expect(host.querySelector('[data-kit="timeline-cmd"]')?.textContent).toBe('sed -n 1,30p suite.yml');
  rows(host)[0]?.click();
  // opened: the row keeps only the label, so it never wraps under the command; the box starts with `$ command`
  expect(host.querySelector('[data-kit="timeline-cmd"]')).toBeNull();
  expect(host.querySelector('[data-kit="timeline-cmdline"]')?.textContent).toBe('$ sed -n 1,30p suite.yml');
  expect(host.querySelector('[data-kit="timeline-res"]')?.textContent).toBe('on: push');
});

test('quiet_folds_a_finished_turn_into_its_worked_line_that_opens_to_its_calls', () => {
  const events: Ev[] = [
    { seq: 1, kind: 'tool', tool: 'read', label: 'Reading src/a.ts', file: 'src/a.ts', output: 'a' },
    { seq: 2, kind: 'tool', tool: 'search', label: 'Searching for “foo”', output: '1 hit' },
    { seq: 3, kind: 'text', text: 'Done.' },
  ];
  const host = mount(() => <Feed events={() => events} t={t} />);
  expect(host.textContent).not.toContain('Reading src/a.ts');
  rows(host)
    .find((b) => b.textContent?.includes('shell.feed.worked'))
    ?.click();
  // a settled call reads in the past (QA #3)
  expect(labels(host)).toContain('Read src/a.ts');
  expect(labels(host)).toContain('Searched for “foo”');
});

test('quiet_folds_a_running_turns_settled_reads_and_searches_into_one_line_that_says_what_it_did', () => {
  const events: Ev[] = [
    { seq: 1, kind: 'tool', tool: 'read', label: 'Reading src/a.ts', file: 'src/a.ts', output: 'a' },
    { seq: 2, kind: 'tool', tool: 'read', label: 'Reading src/b.ts', file: 'src/b.ts', output: 'b' },
    { seq: 3, kind: 'tool', tool: 'search', label: 'Searching for “foo”', output: '1 hit' },
    { seq: 4, kind: 'tool', tool: 'read', label: 'Reading src/c.ts', file: 'src/c.ts', output: 'c' },
    { seq: 5, kind: 'text', text: 'Now the fix.' },
    { seq: 6, kind: 'tool', tool: 'run', label: 'Running tests', callId: 'c' },
  ];
  const host = mount(() => <Feed events={() => events} status={() => 'running'} t={t} />);
  expect(labels(host).some((l) => l.includes('Read 3 files, searched once')), labels(host).join(' | ')).toBe(true);
  expect(host.textContent).not.toContain('Reading src/b.ts');
  rows(host)
    .find((b) => b.textContent?.includes('Read 3 files'))
    ?.click();
  expect(host.textContent).toContain('Read src/b.ts');
});

test('a_group_of_wait_lines_alone_says_its_newest_not_took_n_actions_v1_r3_09', () => {
  const events: Ev[] = [
    { seq: 1, kind: 'tool', tool: 'wait', label: 'Waiting for CI', output: '' },
    { seq: 2, kind: 'tool', tool: 'wait', label: 'Waiting for the deploy', output: '' },
    { seq: 3, kind: 'text', text: 'All green.' },
  ];
  const host = mount(() => <Feed events={() => events} t={t} />);
  expect(host.textContent).not.toContain('took 2 actions');
  expect(host.textContent).not.toContain('Took 2 actions');
  expect(chatClusterLabel({ reads: 2, edits: 1, searches: 0, commands: 0, thoughts: 0, other: 0 }, 3, t)).toBe('Edited 1 file, read 2 files');
});

test('streaming_more_steps_keeps_earlier_mid_turn_markdown_dom_nodes_intact', () => {
  const [events, setEvents] = createSignal<Ev[]>([
    { seq: 1, kind: 'text', text: 'Checking the diff first.' },
    { seq: 2, kind: 'tool', tool: 'read', label: 'Reading src/a.ts', callId: 'r' },
  ]);
  const host = mount(() => <Feed events={events} status={() => 'running'} />);
  const msgBefore = host.querySelector('[data-kit="markdown"] p');
  expect(msgBefore?.textContent).toBe('Checking the diff first.');
  setEvents((e) => [...e, { seq: 3, kind: 'tool_output', callId: 'r', text: 'a' }, { seq: 4, kind: 'tool', tool: 'run', label: 'Running tests', callId: 'c' }]);
  expect(host.querySelector('[data-kit="markdown"] p')).toBe(msgBefore);
});

// audit F8: a step kept only its output's start and end, and what the clip cut was gone for good
test('a_clipped_step_offers_its_whole_output_and_fetches_it_only_when_asked', async () => {
  const asked: number[] = [];
  const whole = (seq: number): Promise<string> => {
    asked.push(seq);
    return Promise.resolve('HEAD\nthe middle the clip cut\nTAIL');
  };
  const events: Ev[] = [
    { seq: 7, kind: 'tool', tool: 'run', label: 'make check', output: 'HEAD\n… 1 lines cut …\nTAIL', full: { lines: 3 } },
    { seq: 8, kind: 'tool', tool: 'run', label: 'npm run lint', output: 'ok' },
  ];
  const host = mount(() => <Feed events={() => events} density={() => 'detailed'} whole={whole} t={t} />);
  const showAll = (): HTMLButtonElement | null => host.querySelector('[data-part="turn.transcript.showAll"]');
  rows(host)[1]?.click();
  expect(showAll(), 'a step that kept all of it offers nothing').toBeNull();
  rows(host)[0]?.click();
  expect(showAll()?.textContent).toContain('Show all 3 lines');
  expect(asked, 'nothing is fetched until it is asked for').toEqual([]);
  showAll()?.click();
  expect(asked).toEqual([7]);
  await Promise.resolve();
  await Promise.resolve();
  expect(host.textContent).toContain('the middle the clip cut');
  expect(showAll(), 'shown whole: nothing more to offer').toBeNull();
});

test('your_answer_to_the_agent_is_a_bubble_of_your_words_and_the_question_stays_its_own_row', () => {
  const events: Ev[] = [
    { seq: 1, kind: 'tool', tool: 'read', label: 'Reading src/a.ts', file: 'src/a.ts', output: 'a' },
    { seq: 2, kind: 'tool', tool: 'ask', label: 'Asked you: Which branch?' },
    { seq: 3, kind: 'tool', tool: 'answer', label: 'You answered: dev' },
    { seq: 4, kind: 'text', text: 'Going with dev.' },
  ];
  const host = mount(() => <Feed events={() => events} />);
  // what you said, without the row's "You answered: "
  expect([...host.querySelectorAll('[data-kit="timeline-reply"]')].map((e) => e.textContent)).toEqual(['dev']);
  expect(labels(host).some((l) => l.includes('Asked you: Which branch?'))).toBe(true);
});

test('reveal_opens_the_step_and_the_folded_group_that_holds_it', () => {
  const open = createRoot(() => stepOpen());
  const events: Ev[] = [
    { seq: 1, kind: 'tool', tool: 'run', label: 'a', output: 'out of a' },
    { seq: 2, kind: 'tool', tool: 'run', label: 'b', output: 'out of b' },
    { seq: 3, kind: 'tool', tool: 'run', label: 'c', output: 'out of c' },
    { seq: 4, kind: 'text', text: 'Done.' },
  ];
  const host = mount(() => <Feed events={() => events} open={open} />);
  // folded twice: the Worked line, and the group of runs under it
  const step = (): Element | null => host.querySelector('[data-kit="timeline-step"][data-anchor="step:2"]');
  expect(step()).toBeNull(); // folded away
  open.reveal('step:2');
  expect(step()?.querySelector('[data-kit="timeline-detail"]')).not.toBeNull();
  expect(host.textContent).toContain('out of b');
  expect(open.wanted()).toBeUndefined();
});
