import { expect, test } from 'vitest';
import { nextView, viewOf, withView, type TaskView } from '../src/frame/task-view.ts';
import { matches } from '../src/keys.ts';
import type { ChatSettings } from '../src/frame/chat-settings.ts';

const base = (chat: boolean): ChatSettings => ({
  chatMode: () => chat,
  toolCalls: () => 'showAll',
  showThinking: () => true,
  sendShortcut: () => 'enter' as never,
  chatWidth: () => 'comfortable',
  timeFormat: () => 'locale',
});

test("a task's own view wins over Ledger mode in Settings, both ways; unset follows Settings", () => {
  let v: TaskView | undefined;
  const chat = withView(base(true), () => v);
  expect(chat.chatMode()).toBe(true);
  v = 'ledger';
  expect([chat.chatMode(), chat.toolCalls(), chat.chatWidth()]).toEqual([false, 'showAll', 'comfortable']);
  const ledger = withView(base(false), () => v);
  expect(ledger.chatMode()).toBe(false);
  v = 'chat';
  expect(ledger.chatMode()).toBe(true);
});

test('the switch writes the other view, or clears it when that is what Settings says', () => {
  // Settings: Chat (Ledger mode off, the default)
  expect(nextView(true, true)).toBe('ledger');
  expect(nextView(false, true)).toBe(null);
  // Settings: Ledger mode on
  expect(nextView(false, false)).toBe('chat');
  expect(nextView(true, false)).toBe(null);
});

test('viewOf reads only chat or ledger off the body', () => {
  expect(viewOf({ ext: { 'wisp.view': 'ledger' } })).toBe('ledger');
  expect(viewOf({ ext: { 'wisp.view': 'chat' } })).toBe('chat');
  expect(viewOf({ ext: { 'wisp.view': 'zen' } })).toBeUndefined();
  expect(viewOf({})).toBeUndefined();
  expect(viewOf(undefined)).toBeUndefined();
});

test('ctrl+. is literal Control on a Mac too, not ⌘', () => {
  const ev = { key: '.', metaKey: false, ctrlKey: true, altKey: false, shiftKey: false };
  expect(matches('ctrl+.', ev, true)).toBe(true);
  expect(matches('ctrl+.', ev, false)).toBe(true);
  expect(matches('ctrl+.', { ...ev, ctrlKey: false, metaKey: true }, true)).toBe(false);
});
