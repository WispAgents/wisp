// wisp.secrets' view kinds, apart from the dialog's code so the index loads none of it (ADR-0011).
export const VIEW = {
  /** overlay: answer an agent's secret request; params { peer, id, name, reason } */
  answer: 'secrets.answer',
} as const;

export interface AnswerParams {
  readonly peer: string;
  readonly id: string;
  readonly name: string;
  readonly reason: string;
}

export function answerParams(p: unknown): AnswerParams {
  const o = p as Partial<AnswerParams> | null;
  if (!o || typeof o.peer !== 'string' || typeof o.id !== 'string' || typeof o.name !== 'string') throw new Error('secrets answer: params');
  return { peer: o.peer, id: o.id, name: o.name, reason: typeof o.reason === 'string' ? o.reason : '' };
}
