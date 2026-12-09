// What Settings → Sandboxes' Destinations group and New task's Sandbox pick show (ADR-0192 §7, mock A of
// design/mockups/sandbox-destinations.html), from `sandbox.dest.list` and `sandbox.providers`: pure, so tested alone.
import type { DestView, FieldSpec, ProviderView } from './dest-commands.ts';
import { GRID } from './dest-choices.ts';

export { GRID, choicesOf, goingTo, markOf, namesDestination, stateOf, type DestChoice, type DestState } from './dest-choices.ts';

/** Where in the account it runs, as the row says it (a region, a location, a project), or nothing. */
export function placeOf(d: DestView): string {
  for (const k of ['region', 'location', 'project', 'resource_group', 'account_id', 'team']) {
    const v = d.config[k];
    if (typeof v === 'string' && v.trim()) return v.trim();
  }
  return '';
}

/** The providers as Add destination offers them: what's found on this computer first, then in the server's order. */
export function orderProviders(list: readonly ProviderView[]): ProviderView[] {
  const found = (p: ProviderView): boolean => !!p.detected;
  return [...list.filter(found), ...list.filter((p) => !found(p))];
}

/** A provider's fields Add destination shows: `refs` (wisp.yml's own references) is never one. */
export const shownFields = (p: ProviderView): readonly FieldSpec[] => p.fields.filter((f) => f.key !== 'refs');

/** What the dialog starts with: the provider's defaults, under what it found on this computer. */
export function startValues(p: ProviderView): Record<string, string> {
  const out: Record<string, string> = {};
  for (const f of shownFields(p)) {
    if (f.secret) continue;
    const found = p.detected?.config[f.key];
    if (found !== undefined && found !== null) out[f.key] = String(found);
    else if (f.default !== undefined) out[f.key] = f.default;
  }
  return out;
}

/** A name for a new destination: the provider's id, then id-2, id-3… past the names taken. */
export function freeName(provider: string, taken: readonly string[]): string {
  const base = provider.toLowerCase().replace(/[^a-z0-9-]/g, '-').replace(/^[^a-z]+/, '') || 'sandbox';
  if (!taken.includes(base) && base !== GRID) return base;
  for (let n = 2; ; n++) if (!taken.includes(`${base}-${n}`)) return `${base}-${n}`;
}

/** Why a destination's name won't do (the server's own rule, `dest::name_ok`), or nothing. */
export function nameProblem(name: string, taken: readonly string[]): 'shape' | 'grid' | 'taken' | undefined {
  if (!/^[a-z][a-z0-9-]{0,31}$/.test(name)) return 'shape';
  if (name === GRID) return 'grid';
  if (taken.includes(name)) return 'taken';
  return undefined;
}

/** The settings a destination is saved with: the non-key fields filled in, numbers and true/false as such (as `wisp
 *  sandbox dest add key=value` reads them). Keys go apart, in `secretsOf`. */
export function configOf(fields: readonly FieldSpec[], values: Readonly<Record<string, string>>): Record<string, unknown> {
  const out: Record<string, unknown> = {};
  for (const f of fields) {
    if (f.secret) continue;
    const v = (values[f.key] ?? '').trim();
    if (!v) continue;
    out[f.key] = v === 'true' ? true : v === 'false' ? false : /^-?\d+$/.test(v) ? Number(v) : v;
  }
  return out;
}

/** The keys typed in, as they were typed (never trimmed: a key's spaces may be its own). */
export function secretsOf(fields: readonly FieldSpec[], values: Readonly<Record<string, string>>): Record<string, string> {
  const out: Record<string, string> = {};
  for (const f of fields) if (f.secret && values[f.key]) out[f.key] = values[f.key] ?? '';
  return out;
}

/** The fields that must be filled and aren't. */
export const missingFields = (fields: readonly FieldSpec[], values: Readonly<Record<string, string>>): FieldSpec[] =>
  fields.filter((f) => !f.optional && !(values[f.key] ?? '').trim());
