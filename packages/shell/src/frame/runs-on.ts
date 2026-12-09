// Where an open task runs, in its details (TaskSide.tsx), by the list's words (shell-list row.ts runOf): a row another
// wisp sends has no `machine` of its own, so the machine is found by its peer in wisp.machines' rows, as the list does.

/** A kept machine (`machines_peer`): keyed `<home>:<its own id>`, the peer id the app gives it. */
export interface MachineRowLike {
  readonly id: unknown;
  readonly body?: { readonly peer?: string | null; readonly name?: string; readonly data?: Record<string, unknown> | null } | null;
}

export type Place = { readonly kind: 'sandbox'; readonly name?: string } | { readonly kind: 'remote'; readonly name?: string } | { readonly kind: 'here' };

/** The row's own machine first, then the peer it came from (`peer`, not `home`) by its machine row; else this computer.
 *  A sandbox's own wisp calls itself This computer, so a task in one said it ran here (e2e on sbx, 2026-12-08). */
export function placeOf(own: { readonly name?: string; readonly kind?: string } | null | undefined, peer: string, home: string, machines: readonly MachineRowLike[]): Place {
  if (own?.kind === 'sandbox') return { kind: 'sandbox', ...(own.name && { name: own.name }) };
  if (own) return { kind: 'remote', ...(own.name && { name: own.name }) };
  if (!peer || peer === home) return { kind: 'here' };
  const id = (r: MachineRowLike): string => ((s) => s.slice(s.indexOf(':') + 1))(String(r.id));
  const m = machines.find((r) => r.body?.peer && id(r) === peer);
  return m?.body?.data?.['sandbox'] ? { kind: 'sandbox' } : { kind: 'remote' };
}
