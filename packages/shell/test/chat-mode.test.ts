import { expect, test } from 'vitest';
import { buildChatSteps, turnSteps, type RawTurnEvent } from '../src/frame/chat-steps.ts';
import { parseInlineChatBlocks } from '../src/frame/chat-blocks.ts';
import { asChatMode } from '../src/frame/chat-parse.ts';
import { turnClock } from '../src/frame/turn-clock.ts';
import { replyText } from '../src/frame/TurnTranscript.tsx';

const EVENTS: RawTurnEvent[] = [
  { seq: 1, kind: 'thinking', body: { text: 'Inspect the auth handler first.\nThen check tests.' } },
  { seq: 2, kind: 'tool', body: { tool: 'read', label: 'Reading auth.ts', callId: 'c1' } },
  { seq: 3, kind: 'tool_output', body: { callId: 'c1', text: 'export function login() {}' } },
  { seq: 4, kind: 'text', body: { text: 'Found the timeout issue, patching now.' } },
  { seq: 5, kind: 'tool', body: { tool: 'run', label: 'Running tests', callId: 'c2' } },
  { seq: 6, kind: 'tool_error', body: { name: 'Bash', text: '1 test failed' } },
  { seq: 7, kind: 'text', body: { text: 'Fixed the timeout in auth.ts.' } },
];

test('chat mode toolCallVisibility filters tool calls while keeping errors', () => {
  const showAll = buildChatSteps(EVENTS, [], { chatMode: true, toolCalls: 'showAll', showThinking: true, running: false, finalText: 'Fixed the timeout in auth.ts.' });
  expect(showAll.map((s) => s.kind)).toEqual(['thinking', 'read', 'text', 'run', 'error']);
  expect(showAll[0]?.label).toBe('Inspect the auth handler first.');
  expect(showAll[0]?.out).toContain('Then check tests.');

  // hideSuccessful hides finished tools when not running, keeps errors + thinking + intermediate text
  const hideOkDone = buildChatSteps(EVENTS, [], { chatMode: true, toolCalls: 'hideSuccessful', showThinking: true, running: false, finalText: 'Fixed the timeout in auth.ts.' });
  expect(hideOkDone.map((s) => s.kind)).toEqual(['thinking', 'text', 'error']);

  // hideSuccessful keeps the currently active (unfinished) tool while running
  const hideOkLive = buildChatSteps(EVENTS.slice(0, 5), [], { chatMode: true, toolCalls: 'hideSuccessful', showThinking: false, running: true });
  expect(hideOkLive.map((s) => s.kind)).toEqual(['text', 'run']);

  // hideAll hides every routine tool call even while running, keeping errors + text
  const hideAllLive = buildChatSteps(EVENTS, [], { chatMode: true, toolCalls: 'hideAll', showThinking: false, running: true });
  expect(hideAllLive.map((s) => s.kind)).toEqual(['text', 'error', 'text']);

  // zen hides tools, thinking, and intermediate messages — only errors stay in the stream
  const zen = buildChatSteps(EVENTS, [], { chatMode: true, toolCalls: 'zen', showThinking: true, running: false, finalText: 'Fixed the timeout in auth.ts.' });
  expect(zen.map((s) => s.kind)).toEqual(['error']);
});

test('zen keeps the latest message while a turn runs or when it ended with no answer, so the page never goes blank', () => {
  // running: no answer yet, so the agent's newest message shows (the older one and every tool stay hidden)
  const live = buildChatSteps(EVENTS.slice(0, 5), [], { chatMode: true, toolCalls: 'zen', showThinking: true, running: true });
  expect(live.map((s) => [s.kind, s.label])).toEqual([['text', 'Found the timeout issue, patching now.']]);
  const liveLater = buildChatSteps(EVENTS, [], { chatMode: true, toolCalls: 'zen', showThinking: true, running: true });
  expect(liveLater.map((s) => [s.kind, s.label])).toEqual([['error', '1 test failed'], ['text', 'Fixed the timeout in auth.ts.']]);
  // stopped before any answer: its last message is all there is to read
  const stopped = buildChatSteps(EVENTS.slice(0, 5), [], { chatMode: true, toolCalls: 'zen', showThinking: true, running: false, finalText: [undefined, ''] });
  expect(stopped.map((s) => s.label)).toEqual(['Found the timeout issue, patching now.']);
  // the same from a turn's activity (no events)
  const fallback = buildChatSteps([], [{ kind: 'text', label: 'one' }, { kind: 'run', label: 'npm test' }, { kind: 'text', label: 'two' }], { chatMode: true, toolCalls: 'zen', showThinking: false, running: true });
  expect(fallback.map((s) => s.label)).toEqual(['two']);
  // finished with an answer: the answer alone, as before
  const done = buildChatSteps(EVENTS.slice(0, 5), [], { chatMode: true, toolCalls: 'zen', showThinking: true, running: false, finalText: 'Fixed the timeout in auth.ts.' });
  expect(done).toEqual([]);
});

test('turnClock respects 12-hour and 24-hour timeFormat settings', () => {
  const afternoon = new Date(2026, 10, 22, 15, 7).getTime();
  expect(turnClock(afternoon, 'en-US', '12-hour')).toMatch(/3:07\s*PM/i);
  expect(turnClock(afternoon, 'en-GB', '24-hour')).toBe('15:07');
});

test('parseInlineChatBlocks renders wisp blocks mid-chat while leaving plain messages untouched', () => {
  expect(parseInlineChatBlocks('Just checking login.ts now.')).toBeUndefined();
  const mid = 'Here is the current test run:\n\n```wisp\n{"blocks":[{"type":"tests","command":"npm test","passed":12,"failed":0}]}\n```\n\nNow cleaning up the docs.';
  expect(parseInlineChatBlocks(mid)).toEqual([
    { type: 'markdown', text: 'Here is the current test run:' },
    { type: 'tests', command: 'npm test', passed: 12, failed: 0 },
    { type: 'markdown', text: 'Now cleaning up the docs.' },
  ]);
});

test('a wisp fence that only names the task shows nothing, never its raw JSON', () => {
  const text = 'Merged #1475 as bcf2ae60.\n\n```wisp\n{"topic":"Follow-up scroll jump","blocks":[]}\n```\n';
  expect(parseInlineChatBlocks(text)).toEqual([{ type: 'markdown', text: 'Merged #1475 as bcf2ae60.' }]);
  // with prose after it too
  expect(parseInlineChatBlocks('A.\n```wisp\n{"topic":"T","blocks":[]}\n```\nB.')).toEqual([
    { type: 'markdown', text: 'A.' },
    { type: 'markdown', text: 'B.' },
  ]);
  // one that only says how the answer ended
  expect(parseInlineChatBlocks('Done.\n```wisp\n{"status":"done","blocks":[]}\n```')).toEqual([{ type: 'markdown', text: 'Done.' }]);
  // an empty block list with no topic is still not a block (left as written)
  expect(parseInlineChatBlocks('```wisp\n{"blocks":[]}\n```')).toBeUndefined();
});

test('chat mode is on by default and only an explicit off brings back the cards view', () => {
  expect([undefined, null, 'on', true].map(asChatMode)).toEqual([true, true, true, true]);
  expect(['off', false].map(asChatMode)).toEqual([false, false]);
});

test('chat mode drops the last message when it is the answer, even when the answer carries wisp blocks', () => {
  const answer = 'Fixed the timeout.\n\n```wisp\n{"blocks":[{"type":"hero","title":"Done"}]}\n```\n\nThe test passes now.';
  const events: RawTurnEvent[] = [
    { seq: 1, kind: 'tool', body: { kind: 'tool', tool: 'read', label: 'Read auth.ts', output: 'x' } },
    { seq: 2, kind: 'text', body: { kind: 'text', text: answer } },
  ];
  const opts = { chatMode: true, toolCalls: 'showAll' as const, showThinking: true, running: false };
  // the last markdown block alone ("The test passes now.") never matched: the answer showed twice
  expect(buildChatSteps(events, [], { ...opts, finalText: 'The test passes now.' }).map((s) => s.kind)).toEqual(['read', 'text']);
  expect(buildChatSteps(events, [], { ...opts, finalText: [answer, 'The test passes now.'] }).map((s) => s.kind)).toEqual(['read']);
  // whitespace aside
  expect(buildChatSteps(events, [], { ...opts, finalText: `${answer.replace(/\n\n/g, '\n')}  ` }).map((s) => s.kind)).toEqual(['read']);
  // while it runs, the message stays (the answer isn't there yet)
  expect(buildChatSteps(events, [], { ...opts, running: true, finalText: answer }).map((s) => s.kind)).toEqual(['read', 'text']);
  // pure wisp-block answer (no surrounding prose)
  const blockOnly = '```wisp\n{"blocks":[{"type":"hero","title":"Done"}]}\n```';
  const blockEvents: RawTurnEvent[] = [
    { seq: 1, kind: 'tool', body: { kind: 'tool', tool: 'read', label: 'Read nav.ts', output: 'x' } },
    { seq: 2, kind: 'text', body: { kind: 'text', text: blockOnly } },
  ];
  expect(buildChatSteps(blockEvents, [], { ...opts, finalText: [blockOnly, undefined] }).map((s) => s.kind)).toEqual(['read']);
  // clipped at MAX_TEXT (20,000 UTF-16 code units) while turn.answer holds the full unclipped message
  const longAnswer = `${'a'.repeat(20_050)} end`;
  const clippedEvents: RawTurnEvent[] = [
    { seq: 1, kind: 'tool', body: { kind: 'tool', tool: 'read', label: 'Read big.ts', output: 'x' } },
    { seq: 2, kind: 'text', body: { kind: 'text', text: longAnswer.slice(0, 20_000) } },
  ];
  expect(buildChatSteps(clippedEvents, [], { ...opts, finalText: longAnswer }).map((s) => s.kind)).toEqual(['read']);
  // fallback activity (turns without runtime_event rows) also deduplicates trailing text matching the answer
  expect(
    buildChatSteps([], [{ kind: 'read', label: 'Read nav.ts' }, { kind: 'text', label: blockOnly }], { ...opts, finalText: blockOnly }).map((s) => s.kind),
  ).toEqual(['read']);
});

// audit F3: a failed call's error named its call, but showed as a row of its own after a call that looked fine
test('a tool error that names its call marks that call failed, with the error as its output', () => {
  const events: RawTurnEvent[] = [
    { seq: 1, kind: 'tool', body: { tool: 'run', label: 'Running tests', callId: 'a' } },
    { seq: 2, kind: 'tool_error', body: { name: 'Bash', text: 'assertion failed', callId: 'a' } },
  ];
  for (const toolCalls of ['showAll', 'hideSuccessful', 'hideAll', 'zen'] as const) {
    const rows = buildChatSteps(events, [], { chatMode: true, toolCalls, showThinking: true, running: false });
    expect(rows, toolCalls).toEqual([{ kind: 'run', label: 'Running tests', out: 'assertion failed', seq: 2, at: 1, bad: true }]);
  }
  expect(turnSteps(events, [])).toEqual([{ kind: 'run', label: 'Running tests', out: 'assertion failed', seq: 2, at: 1, bad: true }]);
  // while it runs, the failed call is done: not the active one
  expect(buildChatSteps(events, [], { chatMode: true, toolCalls: 'hideSuccessful', showThinking: true, running: true }).length).toBe(1);
});

// audit F8: the row names the event whose whole output the server keeps
test('a clipped output carries its whole text count on the row it shows on', () => {
  const events: RawTurnEvent[] = [
    { seq: 1, kind: 'tool', body: { tool: 'run', label: 'npm test', callId: 'a' } },
    { seq: 2, kind: 'tool_output', body: { callId: 'a', text: 'head … cut … tail', full: { lines: 900 } } },
    { seq: 3, kind: 'tool', body: { tool: 'run', label: 'make', callId: 'b' } },
    { seq: 4, kind: 'tool_error', body: { name: 'Bash', text: 'head … cut … error', callId: 'b', full: { lines: 40 } } },
  ];
  const rows = buildChatSteps(events, [], { chatMode: true, toolCalls: 'showAll', showThinking: true, running: false });
  expect(rows.map((r) => [r.seq, r.full?.lines])).toEqual([[2, 900], [4, 40]]);
  expect(turnSteps(events, []).map((r) => [r.seq, r.full?.lines])).toEqual([[2, 900], [4, 40]]);
});

test('a tool error naming no call it follows stays a row of its own', () => {
  const events: RawTurnEvent[] = [
    { seq: 1, kind: 'tool', body: { tool: 'run', label: 'Running tests', callId: 'a', output: 'ok' } },
    { seq: 2, kind: 'tool_error', body: { name: 'apply_patch', text: 'The patch did not apply.', callId: 'zz' } },
    { seq: 3, kind: 'tool_error', body: { name: 'Bash', text: 'exit 1' } },
  ];
  const rows = buildChatSteps(events, [], { chatMode: true, toolCalls: 'showAll', showThinking: true, running: false });
  expect(rows.map((r) => [r.kind, r.bad ?? false])).toEqual([['run', false], ['error', true], ['error', true]]);
  expect(turnSteps(events, []).map((r) => [r.kind, r.label, r.bad ?? false])).toEqual([
    ['run', 'Running tests', false],
    ['error', 'The patch did not apply.', true],
    ['error', 'exit 1', true],
  ]);
});

test('a hand-off wisp wrote carries its time and stays in every view, Zen included; a harness subagent call does not', () => {
  const events: RawTurnEvent[] = [
    { seq: 1, t: 5000, kind: 'tool', body: { tool: 'agent', label: 'Delegated to a, b' } },
    { seq: 2, t: 6000, kind: 'tool', body: { tool: 'agent', label: 'Explore the repo', callId: 'k1', output: 'found it' } },
    { seq: 3, t: 7000, kind: 'text', body: { text: 'Done.' } },
  ];
  const all = buildChatSteps(events, [], { chatMode: true, toolCalls: 'showAll', showThinking: false, running: false, finalText: 'Done.' });
  expect(all.map((s) => [s.label, s.t])).toEqual([
    ['Delegated to a, b', 5000],
    ['Explore the repo', undefined],
  ]);
  const zen = buildChatSteps(events, [], { chatMode: true, toolCalls: 'zen', showThinking: false, running: false, finalText: 'Done.' });
  expect(zen.map((s) => s.label)).toEqual(['Delegated to a, b']);
  // the ledger's steps carry it too
  expect(turnSteps(events, []).find((s) => s.kind === 'agent' && s.label === 'Delegated to a, b')?.t).toBe(5000);
});

// ADR-0217: a follow-up that joined the running turn is your reply in it, at the point it joined; the command still under
// way stays the one running (hide successful still shows it), and the reply never counts as a call.
test('a follow-up that joined the turn shows as your reply and the running command stays active_adr_0217', () => {
  const events: RawTurnEvent[] = [
    { seq: 1, kind: 'tool', body: { tool: 'run', label: 'sleep 20', callId: 'c1' } },
    { seq: 2, kind: 'tool', body: { tool: 'answer', label: 'You added: also the tests' } },
  ];
  const live = buildChatSteps(events, [], { chatMode: true, toolCalls: 'hideSuccessful', showThinking: false, running: true });
  expect(live.map((s) => s.kind)).toEqual(['run', 'answer']);
  expect(replyText(live[1]?.label ?? '')).toBe('also the tests');
  expect(replyText('You answered: yes')).toBe('yes');
  const hidden = buildChatSteps(events, [], { chatMode: true, toolCalls: 'hideAll', showThinking: false, running: true });
  expect(hidden.map((s) => s.kind)).toEqual(['answer']);
});
