import { expect, test } from 'vitest';
import { buildChatSteps, type RawTurnEvent } from '../src/frame/chat-steps.ts';
import { shownAnswers, type TurnBody } from '../src/frame/task-rows.ts';

// A follow-up that interrupts a run ends its turn `stopped` with an "Interrupted" hero, while the row keeps the agent's
// last message as `answer`. Chat mode dropped that message as a repeat of the answer, so it vanished on the interrupt.
const EVENTS: RawTurnEvent[] = [
  { seq: 1, kind: 'tool', body: { tool: 'run', label: 'Running tests', callId: 'c1' } },
  { seq: 2, kind: 'text', body: { text: 'Good, the tests pass. Committing and opening a PR.' } },
];
const last = 'Good, the tests pass. Committing and opening a PR.';
const interrupted = { blocks: [{ type: 'hero', title: 'Interrupted', summary: 'You sent a follow-up while this was running, so it picked that up instead.' }] };
const steps = (status: string, presentation: TurnBody['presentation'], toolCalls: 'hideAll' | 'zen' = 'hideAll') =>
  buildChatSteps(EVENTS, [], { chatMode: true, toolCalls, showThinking: false, running: false, finalText: shownAnswers({ status, answer: last }, { presentation } as TurnBody) });

test('an interrupted turn keeps its last message in Chat mode', () => {
  expect(steps('stopped', interrupted).map((s) => s.label)).toEqual([last]);
  expect(steps('stopped', interrupted, 'zen').map((s) => s.label)).toEqual([last]);
  expect(steps('error', { blocks: [{ type: 'hero', title: 'Claude failed' }] }).map((s) => s.label)).toEqual([last]);
});

test('a done turn still shows its answer once, not again as its last message', () => {
  const done = { blocks: [{ type: 'markdown', text: last }] } as unknown as TurnBody['presentation'];
  expect(steps('done', done)).toEqual([]);
});
