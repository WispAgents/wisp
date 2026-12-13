// wisp.secrets' view kinds, apart from the dialog's code so the index loads none of it (ADR-0011).
export const VIEW = {
  /** overlay: answer an agent's secret request; params { peer, id, name, reason } */
  answer: 'secrets.answer',
  /** overlay: Settings → Secrets' *Add secret*: a name, then a typed value or a 1Password field; params { peer, op } */
  add: 'secrets.add',
} as const;

export interface AnswerParams {
  readonly peer: string;
  readonly id: string;
  readonly name: string;
  readonly reason: string;
  /** Add secret: no request; the person names the secret */
  readonly add?: boolean;
  /** Add secret: 1Password is ready, so its tab is offered */
  readonly op?: boolean;
}

export function answerParams(p: unknown): AnswerParams {
  const o = p as Partial<AnswerParams> | null;
  if (!o || typeof o.peer !== 'string' || typeof o.id !== 'string' || typeof o.name !== 'string') throw new Error('secrets answer: params');
  return { peer: o.peer, id: o.id, name: o.name, reason: typeof o.reason === 'string' ? o.reason : '' };
}

export function addParams(p: unknown): AnswerParams {
  const o = p as { peer?: unknown; op?: unknown } | null;
  if (!o || typeof o.peer !== 'string') throw new Error('secrets add: params');
  return { peer: o.peer, id: '', name: '', reason: '', add: true, op: o.op === true };
}
