// The chip under a task's first message (ADR-0208): the turn's `ext["wisp.runtime"].context` (runtime's
// `wisp_runtime_core::context` shape) and the chip's words. On the first screen: the dialog's panel is in
// context-view.ts, loaded with it.

export interface ContextItem {
  readonly name?: string;
  readonly path?: string;
  readonly kind?: string;
  readonly status?: string;
  readonly source?: string;
  readonly tools?: number;
  readonly tokens?: number | null;
  readonly approx?: boolean;
}

/** The turn's context as runtime keeps it. */
export interface TurnContext {
  readonly total?: number;
  readonly estimate?: number;
  readonly window?: number;
  readonly model?: string;
  readonly version?: string;
  readonly mode?: string;
  readonly deferred?: number;
  readonly categories?: readonly { readonly id: string; readonly label?: string; readonly tokens: number }[];
  readonly files?: readonly ContextItem[];
  readonly mcp?: readonly ContextItem[];
  readonly skills?: readonly ContextItem[];
  readonly agents?: readonly ContextItem[];
  readonly tools?: readonly string[];
}

export type T = (k: string, p?: Record<string, string | number>) => string;

/** The turn's context, when runtime kept one (a first turn with `runtime.contextPeek` on). */
export function contextOf(body: unknown): TurnContext | undefined {
  const c = (body as { ext?: { 'wisp.runtime'?: { context?: unknown } } } | undefined)?.ext?.['wisp.runtime']?.context;
  return c && typeof c === 'object' && !Array.isArray(c) ? (c as TurnContext) : undefined;
}

/** Tokens as the CLI writes them: 823, 3.5k, 25.9k, 400k (a request is never past a window, so no M). */
export function tokens(n: number): string {
  return n < 1000 ? String(Math.round(n)) : `${(n / 1000).toFixed(1).replace(/\.0$/, '')}k`;
}

/** The chip's words: the first request's size as the API counted it ("25.9k in"), the probe's estimate ("~25.9k in")
 *  until then, else just "Context". */
export function chipOf(c: TurnContext, t: T): { text: string; title: string } {
  const title = t('shell.context.title');
  if (c.total) return { text: t('shell.context.chip', { n: tokens(c.total) }), title };
  if (c.estimate) return { text: t('shell.context.chip', { n: `~${tokens(c.estimate)}` }), title };
  return { text: t('shell.context.chipNone'), title };
}
