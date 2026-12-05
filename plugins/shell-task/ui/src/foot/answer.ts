// runtime.answer, shared by the question in the feed (cards/TurnAsk.tsx) and over the reply box before a first turn
// (foot/TaskFoot.tsx).
import { defineCommand, type EntityKey } from '@wisp/client';
import { KIND } from '../types.ts';

const askPath = '/body/ext/wisp.runtime/ask';

/** runtime.answer: the question's answer (a choice, typed text, allow / always / deny), naming the question it answers:
 * one that's no longer open is refused, and a setup card is answered only so (ADR-0113). */
export const answer = defineCommand<{ key: EntityKey; id: string; text: string; askId: string }>({
  id: 'runtime.answer',
  owner: (a) => a.key,
  wire: (a) => ({ id: a.id, text: a.text, askId: a.askId }),
  optimistic: (_b, a) => [{ e: KIND.session, id: a.key, op: 'patch', ops: [{ op: 'replace', path: askPath, value: null }] }],
});
