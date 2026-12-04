// A transcript step whose label the harness had to cut (frame/TurnTranscript.tsx, v1 #779/#780).
import { afterEach, expect, test } from 'vitest';
import { createSignal } from 'solid-js';
import { render } from 'solid-js/web';
import { TurnTranscript, type TranscriptStepRow } from '../src/frame/TurnTranscript.tsx';

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  document.body.innerHTML = '';
});

test('an_opened_step_shows_its_whole_title_not_the_label_cut_for_the_row', () => {
  const host = document.createElement('div');
  document.body.append(host);
  const whole = 'Searching for “a-very-long-pattern-a-very-long-pattern-a-very-long-pattern” in src';
  dispose = render(
    () => (
      <TurnTranscript
        steps={[
          { kind: 'run', label: 'Searching for “a-very-long-pattern-a-very-long…” in src', title: whole },
          { kind: 'read', label: 'Reading src/a.ts' },
        ]}
        changes={[]}
        here={(s) => s}
        status="done"
        t={(k) => k}
      />
    ),
    host,
  );
  const labels = (): string[] => [...host.querySelectorAll('[data-kit="timeline-label"]')].map((e) => e.textContent ?? '');
  expect(labels()[0]).toContain('…');
  // a step with no more to it is a plain row; the cut one opens
  expect(host.querySelectorAll('button[data-kit="timeline-row"]').length).toBe(1);
  host.querySelector<HTMLButtonElement>('button[data-kit="timeline-row"]')?.click();
  expect(labels()[0]).toBe(whole);
});

test('an_opened_run_step_moves_its_command_from_the_row_into_the_output_box_v1_tx_cmdline', () => {
  const host = document.createElement('div');
  document.body.append(host);
  dispose = render(
    () => <TurnTranscript steps={[{ kind: 'run', label: 'Read CI triggers and recent runs', detail: 'sed -n 1,30p suite.yml', out: 'on: push' }]} changes={[]} here={(s) => s} status="done" t={(k) => k} />,
    host,
  );
  // closed: one line, the command after the label
  expect(host.querySelector('[data-kit="timeline-cmd"]')?.textContent).toBe('sed -n 1,30p suite.yml');
  host.querySelector<HTMLButtonElement>('button[data-kit="timeline-row"]')?.click();
  // opened: the row keeps only the label, so it never wraps under the command; the box starts with `$ command`
  expect(host.querySelector('[data-kit="timeline-cmd"]')).toBeNull();
  expect(host.querySelector('[data-kit="timeline-cmdline"]')?.textContent).toBe('$ sed -n 1,30p suite.yml');
  expect(host.querySelector('[data-kit="timeline-res"]')?.textContent).toBe('on: push');
});

test('a_finished_turn_collapses_long_exploration_runs_and_keeps_edits_visible', () => {
  const host = document.createElement('div');
  document.body.append(host);
  // chat mode says what the agent did (#1243): its own keys, lowercase parts, the line capitalised
  const tMap: Record<string, string> = {
    'shell.task.chatGroup.reads.other': 'read {n} files',
    'shell.task.chatGroup.searches.one': 'searched once',
  };
  const t = (k: string, v?: Record<string, string | number>): string => {
    let s = tMap[k] ?? k;
    for (const [a, b] of Object.entries(v ?? {})) s = s.replace(`{${a}}`, String(b));
    return s;
  };
  dispose = render(
    () => (
      <TurnTranscript
        chat
        steps={[
          { kind: 'read', label: 'Reading src/a.ts', file: 'src/a.ts' },
          { kind: 'read', label: 'Reading src/b.ts', file: 'src/b.ts' },
          { kind: 'search', label: 'Searching for “foo”' },
          { kind: 'read', label: 'Reading src/c.ts', file: 'src/c.ts' },
          { kind: 'edit', label: 'Editing src/a.ts', file: 'src/a.ts' },
        ]}
        changes={[]}
        here={(s) => s}
        status="done"
        t={t}
      />
    ),
    host,
  );
  // Collapsed by default: 1 group row + 1 visible edit row (2 rows instead of 5)
  const topSteps = host.querySelectorAll('[data-kit="timeline-list"] > [data-kit="timeline-step"]');
  expect(topSteps.length).toBe(2);
  const groupBtn = host.querySelector<HTMLButtonElement>('[data-part="turn.transcript.group"] > button[data-kit="timeline-row"]');
  expect(groupBtn?.textContent).toContain('Read 3 files, searched once');
  expect(host.querySelector('[data-part="turn.transcript.group.body"]')).toBeNull();

  // Clicking expands compact file chips + the search row in place
  groupBtn?.click();
  expect(host.querySelectorAll('[data-kit="timeline-file"]').length).toBe(3);
  expect(host.querySelector('[data-kit="timeline-sublist"]')?.textContent).toContain('Searching for “foo”');
});

test('streaming_more_steps_keeps_earlier_mid_turn_markdown_dom_nodes_intact', () => {
  const host = document.createElement('div');
  document.body.append(host);
  const [steps, setSteps] = createSignal<TranscriptStepRow[]>([
    { kind: 'text', label: 'Checking the diff first.', seq: 1 },
    { kind: 'read', label: 'Reading src/a.ts', seq: 2 },
  ]);
  dispose = render(() => <TurnTranscript chat steps={steps()} changes={[]} here={(s) => s} status="running" t={(k) => k} />, host);
  const msgBefore = host.querySelector('[data-kit="markdown"] p');
  expect(msgBefore?.textContent).toBe('Checking the diff first.');
  setSteps([
    { kind: 'text', label: 'Checking the diff first.', seq: 1 },
    { kind: 'read', label: 'Reading src/a.ts', seq: 2 },
    { kind: 'run', label: 'Running tests', seq: 3 },
  ]);
  expect(host.querySelector('[data-kit="markdown"] p')).toBe(msgBefore);
});

// audit F8: a step kept only its output's start and end, and what the clip cut was gone for good
test('a_clipped_step_offers_its_whole_output_and_fetches_it_only_when_asked', async () => {
  const host = document.createElement('div');
  document.body.append(host);
  const asked: number[] = [];
  const whole = (seq: number): Promise<string> => {
    asked.push(seq);
    return Promise.resolve('HEAD\nthe middle the clip cut\nTAIL');
  };
  dispose = render(
    () => (
      <TurnTranscript
        steps={[
          { kind: 'run', label: 'npm test', out: 'HEAD\n… 1 lines cut …\nTAIL', seq: 7, full: { lines: 3 } },
          { kind: 'run', label: 'npm run lint', out: 'ok', seq: 8 },
        ]}
        changes={[]}
        here={(s) => s}
        status="done"
        whole={whole}
        t={(k, v) => (k === 'shell.task.showAllLines' ? `Show all ${String(v?.['n'])} lines` : k)}
      />
    ),
    host,
  );
  const rows = (): HTMLButtonElement[] => [...host.querySelectorAll<HTMLButtonElement>('button[data-kit="timeline-row"]')];
  const showAll = (): HTMLButtonElement | null => host.querySelector('[data-part="turn.transcript.showAll"]');
  rows()[1]?.click();
  expect(showAll(), 'a step that kept all of it offers nothing').toBeNull();
  rows()[0]?.click();
  expect(showAll()?.textContent).toContain('Show all 3 lines');
  expect(asked, 'nothing is fetched until it is asked for').toEqual([]);
  showAll()?.click();
  expect(asked).toEqual([7]);
  await Promise.resolve();
  await Promise.resolve();
  expect(host.textContent).toContain('the middle the clip cut');
  expect(showAll(), 'shown whole: nothing more to offer').toBeNull();
});

test('your_answer_to_the_agent_is_a_bubble_of_your_words_and_the_question_stays_out_of_the_fold', () => {
  const host = document.createElement('div');
  document.body.append(host);
  dispose = render(
    () => (
      <TurnTranscript
        chat
        quiet
        steps={[
          { kind: 'read', label: 'Reading src/a.ts', file: 'src/a.ts' },
          { kind: 'ask', label: 'Asked you: Which branch?' },
          { kind: 'answer', label: 'You answered: dev' },
          { kind: 'answer', label: 'You allowed: run npm test' },
          { kind: 'text', label: 'Going with dev.' },
        ]}
        changes={[]}
        here={(s) => s}
        status="done"
        t={(k) => k}
      />
    ),
    host,
  );
  const replies = [...host.querySelectorAll('[data-kit="timeline-reply"]')].map((e) => e.textContent);
  // what you said, without the row's "You answered: "; an approval says which way you went
  expect(replies).toEqual(['dev', 'You allowed: run npm test']);
  // the question is its own row on the feed, not folded into the read's pill
  const labels = [...host.querySelectorAll('[data-kit="timeline-label"]')].map((e) => e.textContent ?? '');
  expect(labels.some((l) => l.includes('Asked you: Which branch?'))).toBe(true);
});
