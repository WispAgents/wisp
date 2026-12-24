// The composer's pure parts (tested in test/model.test.ts): which project it opens on and why, what each pick is called, what
// the agent's button says and in how many words, and the card's state.

import type { IconName } from '../icons.ts';
import { t } from '../i18n.ts';
import type { Compose, HarnessChoice, ModelChoice, PagePick, ProjectChoice, TaskCard } from '../wire.ts';

export const MODES = ['plan', 'edits', 'auto'] as const;
export type Mode = (typeof MODES)[number];

export const asMode = (m: string): Mode => ((MODES as readonly string[]).includes(m) ? (m as Mode) : 'auto');
export const nextMode = (m: Mode): Mode => MODES[(MODES.indexOf(m) + 1) % MODES.length] ?? 'auto';

/** `acme.dev`, `localhost:3000`: the page's site as a person says it. */
export function siteWords(url: string): string {
  try {
    return new URL(url).host;
  } catch {
    return url;
  }
}

/** Why the composer opened on that project: in a few words beside it, and whole for who asks. None: there's nothing to say. */
export function whyLine(c: Compose, url: string): { short: string; whole: string } | undefined {
  const m = c.matched;
  const p = m && c.projects.find((x) => x.path === m.path);
  if (!m || !p) return c.projects.length ? { short: t('why.none'), whole: t('why.none.all') } : undefined;
  return { short: t(`why.${m.why}`), whole: t(`why.${m.why}.all`, { site: siteWords(url), project: p.name }) };
}

/** A pick, short: what it is. */
export function chipOf(p: PagePick): { icon: IconName; label: string } {
  if (p.kind === 'page') return { icon: 'app', label: p.tag || t('home.page') };
  if (p.kind === 'area') return { icon: 'area', label: p.tag };
  if (p.kind === 'text') return { icon: 'answer', label: `“${p.text.length > 28 ? `${p.text.slice(0, 28)}…` : p.text}”` };
  return { icon: 'pointer', label: p.tag };
}

/** An agent's models: its own default first. */
export const modelsOf = (h: HarnessChoice): readonly ModelChoice[] => [{ id: '', label: t('runner.default') }, ...h.models.filter((m) => m.id !== '' && m.id !== 'default')];

/** The levels as people say them. */
export const levelWord = (e: string): string => (e === '' ? t('runner.default') : e === 'xhigh' ? t('runner.xhigh') : e === 'max' ? t('runner.max') : e.charAt(0).toUpperCase() + e.slice(1));

/** What the agent's button may say, the fullest first: `Claude Code, Opus, very high`, then without the level, then the model
 *  alone. A default isn't worth a word. */
export function runnerWords(h: HarnessChoice | undefined, model: string, effort: string): readonly string[] {
  if (!h) return [t('runner.agent')];
  const m = model === '' ? '' : (h.models.find((x) => x.id === model)?.label ?? model);
  const named = m ? `${h.name}, ${m}` : h.name;
  return [effort ? `${named}, ${levelWord(effort).toLowerCase()}` : named, named, m || h.name];
}

/** The fullest that fits beside the mode, as the app reckons it: no name is cut while there are fewer words for it. */
export function fits(words: readonly string[], mode: string, room: number): string {
  const wide = (s: string): number => s.length * 7.6 + 44;
  return words.find((w) => wide(w) + wide(mode) + 40 <= room) ?? words[words.length - 1] ?? '';
}

/** Every agent with a model by these words. */
export function found(c: Compose, q: string): { h: HarnessChoice; m: ModelChoice }[] {
  return c.harnesses.filter((h) => h.signedIn).flatMap((h) => modelsOf(h).filter((m) => has(`${h.name} ${m.label} ${m.id}`, q)).map((m) => ({ h, m })));
}

/** Whether all the words of `q` are in there. */
export function has(words: string, q: string): boolean {
  const w = words.toLowerCase();
  return q.toLowerCase().split(/\s+/).every((x) => w.includes(x));
}

export function projectOf(c: Compose, path: string): ProjectChoice | undefined {
  return c.projects.find((p) => p.path === path);
}

/** How the card's task stands. */
export function statusOf(c: TaskCard | undefined): { label: string; tone: 'run' | 'ask' | 'fin' | 'bad' } {
  switch (c?.state) {
    case 'done':
      return { label: t('card.done'), tone: 'fin' };
    case 'failed':
      return { label: t('card.failed'), tone: 'bad' };
    case 'asks':
      return { label: t('card.asks'), tone: 'ask' };
    case undefined:
    case 'starting':
      return { label: t('card.starting'), tone: 'run' };
    default:
      return { label: t('card.working'), tone: 'run' };
  }
}

/** A finished task: the page reloads if you asked it to. */
export const ended = (c: TaskCard): boolean => c.state === 'done' || c.state === 'failed';
