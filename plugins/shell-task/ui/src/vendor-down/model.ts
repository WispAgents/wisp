// Vendor down on Home (ADR-0168, mock B), DOM-free: the server's list row says why a task's last turn stuck
// (`summary.stuck`: capacity, server, auth); 3 tasks on one harness inside 30 minutes is an outage (the same rule as
// wisp-runtime-core's outage.rs, so the card and the phone's notice agree). The targets are the refused card's
// (another vendor only, its model pinned) ranked like the limit card's (most plan left first, a spent one never).
import { handoffTargets, headroom, type AgentLike, type PlanLike, type Target } from '../cards/vendors.ts';

import { MIN_TASKS } from './gate.ts';

export { MIN_TASKS };
export const WINDOW_MS = 30 * 60_000;

export type Stuck = 'capacity' | 'server' | 'auth';

/** A session row as the card reads it (packages/shell rows.ts SessionRow). */
export interface RowLike {
  readonly id: string;
  readonly title: string;
  readonly agent: string;
  readonly archived?: boolean;
  readonly parent_id?: string | null;
  readonly updated_at: number;
  readonly summary?: { readonly stuck?: unknown; readonly endedAt?: unknown; readonly model?: unknown; readonly [k: string]: unknown };
}

export interface Outage {
  readonly agent: string;
  readonly cls: Stuck;
  /** oldest first */
  readonly tasks: readonly { readonly id: string; readonly title: string }[];
  /** the model most of them ran ('' none), for whose vendor is down */
  readonly model: string;
  readonly since: number;
  readonly last: number;
}

const stuckOf = (v: unknown): Stuck | undefined => (v === 'capacity' || v === 'server' || v === 'auth' ? v : undefined);

/** Every harness with `MIN_TASKS` or more tasks stuck on it inside the window, the most first. */
export function outagesOf(rows: readonly RowLike[], now: number): Outage[] {
  const by = new Map<string, { r: RowLike; cls: Stuck; at: number }[]>();
  for (const r of rows) {
    const cls = stuckOf(r.summary?.stuck);
    if (!cls || r.archived || r.parent_id || !r.agent) continue;
    const at = typeof r.summary?.endedAt === 'number' ? r.summary.endedAt : r.updated_at;
    if (at > now || now - at > WINDOW_MS) continue;
    by.set(r.agent, [...(by.get(r.agent) ?? []), { r, cls, at }]);
  }
  const out: Outage[] = [];
  for (const [agent, list] of by) {
    if (list.length < MIN_TASKS) continue;
    list.sort((a, b) => a.at - b.at || a.r.id.localeCompare(b.r.id));
    const latest = list[list.length - 1]?.cls ?? 'server';
    const count = (c: Stuck): number => list.filter((x) => x.cls === c).length;
    const cls = (['capacity', 'server', 'auth'] as const).reduce((best, c) => (count(c) > count(best) || (count(c) === count(best) && c === latest) ? c : best), latest);
    const models = list.map((x) => String(x.r.summary?.model ?? '')).filter(Boolean);
    const model = models.sort((a, b) => models.filter((m) => m === b).length - models.filter((m) => m === a).length)[0] ?? '';
    out.push({ agent, cls, tasks: list.map((x) => ({ id: x.r.id, title: x.r.title })), model, since: list[0]?.at ?? now, last: list[list.length - 1]?.at ?? now });
  }
  return out.sort((a, b) => b.tasks.length - a.tasks.length || a.agent.localeCompare(b.agent));
}

/** A harness at or past this share left is used up (the limit card's line). */
const SPENT = 0.005;

/** Where an outage's tasks may go: harnesses on another known vendor (the server refuses the rest), most plan left
 * first, the unknown after them in the order they're set up, a spent one never. */
export function moveTargets(o: { from: string; fromModel: string; agents: readonly AgentLike[]; plans?: Readonly<Record<string, readonly PlanLike[]>>; models?: Readonly<Record<string, string>>; now: number }): Target[] {
  const all = handoffTargets({ from: o.from, fromModel: o.fromModel, agents: o.agents, ...(o.models && { models: o.models }), max: 8 }).filter((x) => x.vendor !== '');
  const ranked = all
    .map((x, i) => ({ x, i, left: headroom(o.plans?.[x.agent], o.now) }))
    .filter((y) => y.left === undefined || y.left > SPENT);
  ranked.sort((p, q) => (q.left ?? -1) - (p.left ?? -1) || p.i - q.i);
  return ranked.map(({ x, left }) => ({ ...x, ...(left !== undefined && { left }) }));
}

/** Not now: the card stays hidden for that harness until a task fails on it after you said so (`dismissed`: harness →
 * when). */
export const hidden = (o: Outage, dismissed: Readonly<Record<string, number>>): boolean => (dismissed[o.agent] ?? -1) >= o.last;
