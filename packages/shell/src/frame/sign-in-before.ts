// When a follow-up's harness must sign in first (SignInFirst draws it).

/** The harness a follow-up goes to when it must sign in first; '' when it's in, or when the last turn's own card
 *  (failed signed out, on that harness) already offers it and runs the turn again. */
export function signInBefore(agent: string, out: ReadonlySet<string>, last: { readonly agent?: string; readonly ext?: Readonly<Record<string, unknown>> } | undefined): string {
  const failed = (last?.ext?.['wisp.runtime'] as { readonly authFailed?: boolean } | undefined)?.authFailed === true;
  return !out.has(agent) || (failed && last?.agent === agent) ? '' : agent;
}
