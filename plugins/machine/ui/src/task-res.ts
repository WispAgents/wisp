// A task's own share of This computer (its Resources line and card): the memory and CPU its processes take now, its
// folder on the disk, the processes it runs or left running, and the commands it ran. Read from the same snapshot row
// as This computer (one sample, no second `ps`) and from the task's transcript. DOM-free: everything takes `t`.

import type { FolderUse, Leftover, MachineSnapshot, TaskProc, TaskUse } from './types.ts';
import { pctText, size, type T } from './view.ts';
import './i18n/lazy.ts';

export interface TaskRes {
  /** its run's tree, while it runs */
  readonly running: TaskUse | undefined;
  /** its processes now: the run's tree, heaviest first */
  readonly procs: readonly TaskProc[];
  /** what it left running after its run ended */
  readonly left: readonly Leftover[];
  /** its worktree folder, as last sized */
  readonly folder: FolderUse | undefined;
  /** memory of all of it (running and left behind) */
  readonly rss: number;
  /** percent of one core, all of it */
  readonly cpu: number;
  /** the computer's cores and memory, for the bars */
  readonly cores: number;
  readonly memTotal: number;
  readonly diskTotal: number | null;
}

/** The task's bare id, from the key the details hand ("peer:id"). */
export const bareId = (key: string): string => key.slice(key.indexOf(':') + 1);

/** This task's slice of the snapshot; undefined when it has nothing on this computer (not running, no folder, nothing left). */
export function taskRes(m: MachineSnapshot | undefined, id: string): TaskRes | undefined {
  if (!m) return undefined;
  const running = (m.tasks ?? []).find((x) => x.id === id);
  const left = (m.leftovers ?? []).filter((l) => l.task === id);
  const folder = (m.folders ?? []).find((f) => f.id === id);
  if (!running && left.length === 0 && !folder) return undefined;
  const leftRss = left.reduce((a, l) => a + l.rss, 0);
  const leftCpu = left.reduce((a, l) => a + l.cpu, 0);
  return {
    running,
    procs: running?.list ?? [],
    left,
    folder,
    rss: (running?.rss ?? 0) + leftRss,
    cpu: Math.round(((running?.cpu ?? 0) + leftCpu) * 10) / 10,
    cores: Math.max(1, m.cpu.cores),
    memTotal: m.mem.total,
    diskTotal: m.disk.total,
  };
}

/** The share of the whole computer's CPU (all its cores), 0–1. */
export const cpuShare = (r: TaskRes): number => Math.min(1, r.cpu / (r.cores * 100));

/** Its folder's bytes: the folder as sized, else what the run reported for it. */
export const diskBytes = (r: TaskRes): number | null => r.folder?.bytes ?? r.running?.worktreeBytes ?? null;

/** "1.2 GB · 34% CPU · 2.4 GB disk" (a running task, or one that left processes running), "2.4 GB disk" (a finished one).
 *  What it left running is said in the tooltip and the card: on the line it was cut in a 260 px column. */
export function resLine(r: TaskRes, t: T): string {
  const parts: string[] = [];
  const live = r.running !== undefined || r.left.length > 0;
  if (live) parts.push(t('machine.res.mem', { size: size(r.rss) }), t('machine.res.cpu', { pct: pctText(cpuShare(r) * 100) }));
  const disk = diskBytes(r);
  if (disk !== null) parts.push(t('machine.res.disk', { size: size(disk) }));
  return parts.join(' · ');
}

/** The line's tooltip: what it sums up and that a click opens the rest. */
export function resTip(r: TaskRes, t: T): string {
  const procs = r.procs.length + r.left.length;
  const tip = procs > 0 ? t('machine.res.tip', { count: procs }) : t('machine.res.tipIdle');
  return r.left.length > 0 ? `${t('machine.res.left', { count: r.left.length })}. ${tip}` : tip;
}

/** A step of the task's transcript, as the task's topic sends it (runtime's event log). */
export interface StepRow {
  readonly seq: number;
  readonly turn_id: string;
  readonly t?: number;
  readonly body?: { readonly kind?: string; readonly label?: string; readonly title?: string; readonly detail?: string; readonly outAt?: number; readonly tool?: string };
}

export interface Ran {
  readonly key: string;
  readonly command: string;
  /** what the agent said it does ("Run the tests"), when that isn't the command itself */
  readonly what: string | null;
  readonly at: number | null;
  /** ms it took; null while it runs or when its end wasn't told */
  readonly took: number | null;
  /** no result yet while its turn runs */
  readonly running: boolean;
}

/** At most this many of the commands it ran (newest first): the card's list stays under VirtualList's 200. */
export const RAN_MAX = 150;

/** A shell command step: runtime's `{kind: 'tool', tool: 'run'}`, every harness's command in `detail` and what it does in
 *  `label` (a run step with no command, such as Claude's BashOutput, isn't one). */
const isRun = (b: StepRow['body']): boolean => b?.kind === 'tool' && b.tool === 'run' && !!b.detail?.trim();

/** The shell commands the task ran, newest first: its turns' run steps. `running`: its turn still runs. */
export function commandsRan(steps: readonly (StepRow | readonly StepRow[])[], turns: ReadonlySet<string>, running: ReadonlySet<string>): Ran[] {
  const out: Ran[] = [];
  for (const x of steps.flat()) {
    const b = x.body;
    if (!turns.has(x.turn_id) || !b || !isRun(b)) continue;
    const command = (b.detail ?? '').trim();
    const said = (b.title || b.label || '').trim();
    const at = typeof x.t === 'number' ? x.t : null;
    const end = typeof b.outAt === 'number' ? b.outAt : null;
    out.push({ key: `${x.turn_id}:${x.seq}`, command, what: said && said !== command ? said : null, at, took: at !== null && end !== null ? Math.max(0, end - at) : null, running: end === null && running.has(x.turn_id) });
  }
  out.sort((a, b) => (b.at ?? 0) - (a.at ?? 0));
  return out.slice(0, RAN_MAX);
}

/** 800 ms, 12 s, 3 min */
export function tookText(ms: number): string {
  if (ms < 1000) return `${Math.max(1, Math.round(ms))} ms`;
  if (ms < 60_000) return `${Math.round(ms / 1000)} s`;
  return `${Math.round(ms / 60_000)} min`;
}

/** 3m, 2h, 4d: how long ago, or how old */
export function ageText(since: number, now: number): string {
  const m = Math.max(1, Math.round((now - since) / 60_000));
  if (m < 60) return `${m}m`;
  const h = Math.round(m / 60);
  return h < 48 ? `${h}h` : `${Math.round(h / 24)}d`;
}
