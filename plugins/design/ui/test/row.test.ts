import { expect, test } from 'vitest';
import { taskView } from '../src/row.ts';

test('the synced row as it comes: fields under summary, the turn count as turnCount, the terminal slot in ext', () => {
  const row = {
    id: 'abc',
    summary: {
      title: 'Acme',
      state: 'review',
      turnCount: 4,
      ext: { 'wisp.terminal': { run: { running: true, port: 41831 }, preview: { seq: 2, reload: 1, path: '/pricing', viewport: { width: 390, height: 844 }, attached: 5173, label: 'x'.repeat(3) } } },
    },
  };
  expect(taskView({ ...row, body: {}, state: 'review' })).toEqual({
    title: 'Acme',
    running: false,
    turns: 4,
    app: true,
    preview: { seq: 2, reload: 1, go: 0, path: '/pricing', viewport: { width: 390, height: 844 }, attached: 5173, label: 'xxx' },
  });
  // a row with nothing of the terminal's: no app, no preview
  expect(taskView({ title: 't', state: 'running' })).toEqual({ title: 't', running: true, turns: 0, app: false, preview: { seq: 0, reload: 0, go: 0 } });
  expect(taskView(null)).toBeUndefined();
});
