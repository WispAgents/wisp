// Add to your phone → wisp Grid: the countdown on the one-time code's pill (ADR-0161).

/** `1:42`: what's left of a code, to the second; `0:00` once it's gone. */
export function left(ms: number): string {
  const s = Math.max(0, Math.ceil(ms / 1000));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
}
