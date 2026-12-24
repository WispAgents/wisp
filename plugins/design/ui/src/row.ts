// What Design mode reads of the task's row: its state and turn count, and wisp.terminal's slot (`ext["wisp.terminal"]`,
// plugins/terminal/api/bindings/terminal/PreviewState.ts): whether its app runs, and the preview as its agent (or a My
// Stuff app) left it. Read defensively: the slot is another plugin's.
import { entityKey, type EntityKey, type PluginClient } from '@wisp/client';

export interface Viewport {
  readonly width: number;
  readonly height: number;
}

/** wisp.terminal's PreviewState, field for field. */
export interface PreviewState {
  readonly seq: number;
  readonly path?: string;
  readonly viewport?: Viewport;
  readonly reload: number;
  /** bumps when the page should go to `path` (the agent's go and open, an attach); `seq` alone: a new size */
  readonly go: number;
  readonly suggest?: { readonly seq: number; readonly path?: string; readonly note?: string };
  readonly attached?: number;
  readonly label?: string;
  readonly stuff?: string;
}

export interface TaskView {
  readonly title: string;
  readonly running: boolean;
  readonly turns: number;
  /** its app runs (wisp.terminal's `run` mark) */
  readonly app: boolean;
  readonly preview: PreviewState;
  /** what wisp.devices keeps on the row (`ext["wisp.devices"]`): the device the stage shows, and the count of shows */
  readonly device?: { readonly id: string; readonly seq: number };
}

const NONE: PreviewState = { seq: 0, reload: 0, go: 0 };
const obj = (v: unknown): Record<string, unknown> | undefined => (v && typeof v === 'object' && !Array.isArray(v) ? (v as Record<string, unknown>) : undefined);
const n = (v: unknown): number => (typeof v === 'number' && Number.isFinite(v) ? v : 0);
const s = (v: unknown): string | undefined => (typeof v === 'string' && v ? v : undefined);

function previewOf(v: unknown): PreviewState {
  const p = obj(v);
  if (!p) return NONE;
  const vp = obj(p['viewport']);
  const sg = obj(p['suggest']);
  const str = (k: string, from: Record<string, unknown> = p): Record<string, string> => (s(from[k]) ? { [k]: s(from[k]) as string } : {});
  return {
    seq: n(p['seq']),
    reload: n(p['reload']),
    go: n(p['go']),
    ...str('path'),
    ...(vp && n(vp['width']) > 0 && n(vp['height']) > 0 && { viewport: { width: n(vp['width']), height: n(vp['height']) } }),
    ...(sg && n(sg['seq']) > 0 && sg['answered'] !== true && { suggest: { seq: n(sg['seq']), ...str('path', sg), ...str('note', sg) } }),
    ...(n(p['attached']) > 0 && { attached: n(p['attached']) }),
    ...str('label'),
    ...str('stuff'),
  };
}

/** The row as Design mode reads it: its fields at the top, in its body or in its summary, as synced rows nest them
 *  (the list's `turnCount` and the plugins' `ext` are in the summary). */
export function taskView(raw: unknown): TaskView | undefined {
  const top = obj(raw);
  if (!top) return undefined;
  const r = { ...(obj(top['summary']) ?? {}), ...(obj(top['body']) ?? {}), ...top };
  const ext = obj(r['ext']) ?? obj(obj(top['summary'])?.['ext']);
  const term = obj(ext?.['wisp.terminal']);
  const dev = obj(ext?.['wisp.devices']);
  return {
    title: s(r['title']) ?? '',
    running: r['state'] === 'running',
    // the list row's turn count (`turnCount`; `turns` where a row carries it so)
    turns: n(r['turnCount'] ?? r['turns']),
    app: obj(term?.['run'])?.['running'] === true,
    preview: previewOf(term?.['preview']),
    ...(dev && n(dev['seq']) > 0 && { device: { id: s(dev['id']) ?? '', seq: n(dev['seq']) } }),
  };
}

/** A bare id is keyed by the home peer (the first in the peer list), as the shell keys tasks. */
export function keyOf(client: PluginClient, id: string): EntityKey | undefined {
  if (id.includes(':')) return id as EntityKey;
  return entityKey(client.home, id);
}

export const bare = (k: string): string => k.slice(k.indexOf(':') + 1);
export const peerOf = (k: string): string => k.slice(0, k.indexOf(':'));
