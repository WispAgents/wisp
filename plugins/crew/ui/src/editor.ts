// A member's editor (v1 crew.js crewEditor; ADR-0043 §5 `wakes:`), DOM-free: the form's draft from a member (or a
// new one), what Save sends (only what changed, for crew.update; everything, for crew.create), and the Wakes list:
// each a trigger spec targeting this member (`{ on, match? }`; a hand-off is `crew.reported` matching who reports).
import type { FallbackPick, Member } from './types.ts';
import type { MemberPatch } from './commands.ts';
import { isSpirit, parseSpirit } from '@wisp/ui/pure';

export interface Wake {
  readonly on: string;
  readonly match?: Readonly<Record<string, unknown>>;
}

export interface Draft {
  readonly name: string;
  readonly role: string;
  /** a spirit code or an emoji (a new member rolls one) */
  readonly avatar: string;
  /** the disc's colour: a spirit's glow follows its code (v1 setFace), an emoji keeps the one picked */
  readonly color: string;
  /** what else starts their jobs (v1 EVENTS: finished, done, ci): the form's chips over their event wakes (`EVENT_WAKE`);
   *  never sent as `on` (wakesOut) */
  readonly on: readonly string[];
  /** the task panel's tint: '' their glow, 'none', or a crew colour */
  readonly bg: string;
  readonly brief: string;
  readonly cron: string;
  readonly parallel: number;
  readonly agent: string;
  readonly mode: 'plan' | 'edits' | 'auto';
  readonly cwd: string;
  /** more folders their jobs may work in, beside `cwd` */
  readonly dirs: readonly string[];
  /** where a job carries on, in order, at a usage limit */
  readonly fallbacks: readonly FallbackPick[];
  readonly wakes: readonly Wake[];
  /** who every job of theirs can hand work to (v1 .ce-team, the launcher's Delegate with the member as lead): a
   *  harness's copies (`agent`) or another crew member (`crew`) */
  readonly team: readonly TeamPick[];
}

/** One delegate as the member keeps it (crew core `normalize_team`). */
export interface TeamPick {
  readonly agent: string;
  readonly crew?: string;
  readonly name?: string;
}

/** Delegate's toggle: a harness's copies, or a crew member (`crew:<id>`), in or out of the team. */
export function toggleTeam(team: readonly TeamPick[], value: string, crew: (id: string) => { name: string } | undefined): TeamPick[] {
  const isCrew = value.startsWith('crew:');
  const id = isCrew ? value.slice(5) : value;
  const has = team.some((x) => (isCrew ? x.crew === id : !x.crew && x.agent === id));
  if (has) return team.filter((x) => !(isCrew ? x.crew === id : !x.crew && x.agent === id));
  const m = isCrew ? crew(id) : undefined;
  return [...team, isCrew ? { agent: 'auto', crew: id, ...(m && { name: m.name }) } : { agent: id }];
}

/** Folders' toggle: a folder in or out of their other folders (never their own, which is `cwd`). */
export function toggleDir(dirs: readonly string[], dir: string, cwd: string): string[] {
  if (!dir || dir === cwd) return [...dirs];
  return dirs.includes(dir) ? dirs.filter((x) => x !== dir) : [...dirs, dir];
}

/** Fallbacks' toggle: a harness in (last in the order, its default model) or out (with whatever model it had). */
export function toggleFallback(list: readonly FallbackPick[], agent: string): FallbackPick[] {
  return list.some((f) => f.agent === agent) ? list.filter((f) => f.agent !== agent) : [...list, { agent }];
}

const wakesOf = (m: Partial<Member> & { wakes?: unknown }): Wake[] =>
  Array.isArray(m.wakes)
    ? (m.wakes as unknown[]).filter((w): w is Wake => !!w && typeof w === 'object' && typeof (w as Wake).on === 'string').map((w) => ({ on: w.on, ...(w.match && { match: w.match }) }))
    : [];

/** What else can start their jobs, in v1's order (automations.syncMember kinds). */
export const EVENTS: readonly string[] = ['finished', 'done', 'ci'];

/** The wake each event chip stands for: the peer keeps them only as wakes (automations v1 `on_of`) and its rows say
 * the trigger (`ci.failed`), never v1's word (`ci`). */
export const EVENT_WAKE: Readonly<Record<string, string>> = { finished: 'task.finished', done: 'task.done', ci: 'ci.failed' };

/** A plain event wake (no `match`): the one a chip turns on and off. One with a match was set elsewhere and stays. */
const eventOf = (w: Wake): string | undefined => (w.match && Object.keys(w.match).length > 0 ? undefined : EVENTS.find((k) => EVENT_WAKE[k] === w.on));

/** The chips that are on: their event wakes, or v1's words on a draft brought back as typed (`again`). */
const eventsOf = (m: Partial<Member> & { wakes?: unknown }): string[] => {
  const fromWakes = wakesOf(m).map(eventOf);
  const words = Array.isArray(m.on) ? m.on.map((k) => (EVENTS.includes(k) ? k : EVENTS.find((e) => EVENT_WAKE[e] === k))) : [];
  return EVENTS.filter((k) => fromWakes.includes(k) || words.includes(k));
};

/**
 * The wakes Save sends: the draft's own, with the event chips as wakes (on: the trigger). R5 (owner, 2026-12-06): Save
 * sent the chips as `on` beside `wakes`, and the peer reads `on` only without `wakes` (crew core `normalize`), so a
 * chip picked on an edit (or a new member) was dropped; and the rows say `ci.failed`, so the chips never showed on.
 */
export function wakesOut(d: Draft): Wake[] {
  return [...d.wakes.filter((w) => eventOf(w) === undefined), ...EVENTS.filter((k) => d.on.includes(k)).map((k) => ({ on: EVENT_WAKE[k] ?? k }))];
}

/** What crew.create / crew.adopt take for a new member: the draft, trimmed, its chips as wakes and no `on`. */
export function memberOut(d: Draft): Omit<Draft, 'on'> {
  const { on: _on, ...rest } = d;
  return { ...rest, name: d.name.trim(), role: d.role.trim(), brief: d.brief.trim(), wakes: wakesOut(d) };
}

/** The form's start: the member as it is, or a new one (on call, two jobs at once as v1, Full auto). */
export function draftOf(m: (Partial<Member> & { wakes?: unknown }) | undefined): Draft {
  return {
    name: m?.name ?? '',
    role: m?.role ?? '',
    avatar: m?.avatar ?? '',
    color: m?.color ?? '',
    bg: m?.bg ?? '',
    on: m ? eventsOf(m) : [],
    brief: m?.brief ?? '',
    cron: m?.cron ?? '',
    parallel: Math.min(5, Math.max(1, m?.parallel || 2)),
    agent: m?.agent ?? '',
    mode: m?.mode === 'plan' || m?.mode === 'edits' ? m.mode : 'auto',
    cwd: m?.cwd ?? '',
    dirs: Array.isArray(m?.dirs) ? m.dirs.filter((x) => typeof x === 'string' && x !== m.cwd) : [],
    fallbacks: Array.isArray(m?.fallbacks) ? m.fallbacks.map((f) => ({ ...(f.agent && { agent: f.agent }), ...(f.model && { model: f.model }), ...(f.effort && { effort: f.effort }) })) : [],
    wakes: m ? wakesOf(m) : [],
    team: Array.isArray(m?.team) ? m.team.map((x) => ({ agent: x.agent, ...(x.crew && { crew: x.crew }), ...(x.name && { name: x.name }) })) : [],
  };
}

/** What's wrong with the draft, as an i18n key, or undefined. A name is 1 to 24 letters, digits, spaces, `._-`. */
export function problemOf(d: Draft, taken: readonly string[]): string | undefined {
  const n = d.name.trim();
  if (!n) return 'wisp.crew.editor.need.name';
  if (!/^[\p{L}\p{N}][\p{L}\p{N} ._-]{0,23}$/u.test(n)) return 'wisp.crew.editor.bad.name';
  if (taken.some((x) => x.toLowerCase() === n.toLowerCase())) return 'wisp.crew.editor.taken';
  return undefined;
}

const same = (a: unknown, b: unknown): boolean => JSON.stringify(a) === JSON.stringify(b);

/** Save on an existing member: only the fields that changed (crew.update merges). */
export function patchOf(d: Draft, before: Draft): MemberPatch & { wakes?: readonly Wake[] } {
  const out: Record<string, unknown> = {};
  for (const k of ['name', 'role', 'avatar', 'color', 'bg', 'brief', 'cron', 'parallel', 'agent', 'mode', 'cwd', 'dirs', 'fallbacks', 'team'] as const) {
    const v = typeof d[k] === 'string' ? (d[k] as string).trim() : d[k];
    if (!same(v, before[k])) out[k] = v;
  }
  // the chips and the hand-offs go as one list of wakes (wakesOut), never as `on`
  const wakes = wakesOut(d);
  if (!same(wakes, wakesOut(before))) out['wakes'] = wakes;
  return out as MemberPatch & { wakes?: readonly Wake[] };
}

/** A wake as its row says it: the source's title, and for a hand-off who it follows. */
export function wakeLabel(w: Wake, titleOf: (on: string) => string, t: (k: string, v?: Readonly<Record<string, string | number>>) => string): string {
  const who = typeof w.match?.['member'] === 'string' ? (w.match['member'] as string) : '';
  return w.on === 'crew.reported' && who ? t('wisp.crew.editor.wake.after', { name: who }) : titleOf(w.on);
}

/** Add a wake (the same one twice is one); `member` for a hand-off. */
export function addWake(list: readonly Wake[], on: string, member?: string): Wake[] {
  const w: Wake = on === 'crew.reported' && member ? { on, match: { member } } : { on };
  return list.some((x) => same(x, w)) ? [...list] : [...list, w];
}

/** v1 crew-templates.js: ready-made members (a spirit, a schedule, and a name, role and brief from the catalogue:
 * `wisp.crew.tpl.<key>.name|role|brief`) that already work. */
export interface Template {
  readonly key: string;
  readonly avatar: string;
  readonly cron: string;
  readonly on?: readonly string[];
}

export const TEMPLATES: readonly Template[] = [
  { key: 'verify', avatar: 'bean.teal.visor.smile.halo', cron: '', on: ['finished'] },
  // a CI watcher also starts when CI fails, not only on its check-ins (audit A #22: v1's template left it off)
  { key: 'ci', avatar: 'ghost.sky.visor.flat.antenna', cron: '*/30 * * * *', on: ['ci'] },
  { key: 'review', avatar: 'blob.violet.wide.flat.headphones', cron: '0 * * * *' },
  { key: 'triage', avatar: 'bean.amber.happy.smile.leaf', cron: '0 9 * * 1-5' },
  { key: 'deps', avatar: 'star.lime.dots.grin.beanie', cron: '0 9 * * 1' },
  { key: 'notes', avatar: 'drop.rose.happy.cat.halo', cron: '0 17 * * 5' },
];

/** A template's words, as the catalogue has them. */
export interface TemplateText {
  readonly name: string;
  readonly role: string;
  readonly brief: string;
}

/** A template picked (v1): a name you typed stays (a template's own is a suggestion); the rest is the template's. */
export function fromTemplate(d: Draft, tp: Template, text: TemplateText, names: readonly string[]): Draft {
  const typed = d.name.trim();
  const keep = typed !== '' && !names.includes(typed);
  return { ...d, name: keep ? d.name : text.name, role: text.role, brief: text.brief, cron: tp.cron, on: [...(tp.on ?? [])], ...faceOf(tp.avatar) };
}

/** One event chip pressed: on or off. */
export const toggleOn = (on: readonly string[], k: string): string[] => (on.includes(k) ? on.filter((x) => x !== k) : [...on, k]);

/** A new face (v1 setFace): the avatar, and for a spirit its glow as the member's colour. */
export const faceOf = (avatar: string): { avatar: string; color?: string } => (isSpirit(avatar) ? { avatar, color: parseSpirit(avatar).color } : { avatar });
