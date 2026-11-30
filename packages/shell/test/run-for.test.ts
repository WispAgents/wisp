// New task's pill while the text is for someone's own run (v1 launcher.js crewRun, F-comp-16).
import { expect, test } from 'vitest';
import type { PluginClient } from '@wisp/client';
import type { PromptSourceDef } from '../src/contract.ts';
import { runForText, shownRun } from '../src/frame/run-for.ts';

const client = {} as PluginClient;
const src = (over: Partial<PromptSourceDef>): PromptSourceDef => ({ id: 'x', trigger: '@', items: () => [], ...over });

test('the_pill_shows_the_addressed_members_run_and_a_pick_for_them_only_while_theyre_addressed', () => {
  const ada = { key: 'ada', agent: 'codex', model: 'gpt-5' };
  const sources = [
    src({ where: ['reply'], runFor: () => ({ key: 'reply-only', agent: 'x' }) }),
    src({ runFor: (t) => (t.startsWith('@ada') ? ada : undefined) }),
  ];
  expect(runForText(sources, '@ada go', client)).toEqual(ada);
  expect(runForText(sources, 'go', client)).toBeUndefined();
  // a pick made for Ada is hers; for someone else, or nobody addressed, it isn't shown
  const pick = { key: 'ada', agent: 'claude', model: 'opus', modelLabel: 'Opus' };
  expect(shownRun(ada, pick)).toEqual(pick);
  expect(shownRun(ada, { ...pick, key: 'bo' })).toEqual(ada);
  expect(shownRun(undefined, pick)).toBeUndefined();
});
