// The composer's pure parts (tested in test/model.test.ts): which project it opens on and why, the pick chips, the
// harness pill's words, and the card's tone.

import type { CardStatus, IconName, MenuEntry } from '@wisp/ui';
import { t } from '../i18n.ts';
import type { Compose, HarnessChoice, PagePick, ProjectChoice, TaskCard } from '../wire.ts';

export const MODES = ['plan', 'edits', 'auto'] as const;
export type Mode = (typeof MODES)[number];
export const MODE_ICON: Readonly<Record<Mode, IconName>> = { plan: 'plan', edits: 'pen', auto: 'spark' };

export const asMode = (m: string): Mode => ((MODES as readonly string[]).includes(m) ? (m as Mode) : 'auto');

export const modeMenu = (on: Mode): MenuEntry[] =>
  MODES.map((m) => ({ value: m, label: t(`mode.${m}`), hint: t(`mode.${m}.hint`), icon: MODE_ICON[m], checked: m === on }));

/** `acme.dev`, `localhost:3000`: the page's site as a person says it. */
export function siteWords(url: string): string {
  try {
    return new URL(url).host;
  } catch {
    return url;
  }
}

/** Why the composer opened on that project, in a line under the box; none: it didn't know. */
export function whyLine(c: Compose, url: string): string {
  const m = c.matched;
  const p = m && c.projects.find((x) => x.path === m.path);
  if (!m || !p) return c.projects.length ? t('why.none') : '';
  return t(`why.${m.why}`, { site: siteWords(url), project: p.name });
}

/** The pick's chip: what it is, short. */
export function chipOf(p: PagePick): { icon: IconName; label: string } {
  if (p.kind === 'page') return { icon: 'file', label: p.tag || 'page' };
  if (p.kind === 'area') return { icon: 'expand', label: p.tag };
  if (p.kind === 'text') return { icon: 'comment', label: `“${p.text.length > 28 ? `${p.text.slice(0, 28)}…` : p.text}”` };
  return { icon: 'target', label: p.tag };
}

/** The harness pill: the harness's name, and its pick (model · thinking) when one is set. */
export function runnerWords(h: HarnessChoice | undefined, model: string, effort: string): { label: string; pick: string } {
  const m = h?.models.find((x) => x.id === model);
  const word = m ? m.label : model || t('runner.default');
  return { label: h?.name ?? '', pick: [word, effort ? t('runner.thinkingIs', { level: levelWord(effort) }) : ''].filter(Boolean).join(' · ') };
}

export const levelWord = (e: string): string => (e === 'xhigh' ? 'Extra high' : e ? e[0]?.toUpperCase() + e.slice(1) : t('runner.default'));

export function projectOf(c: Compose, path: string): ProjectChoice | undefined {
  return c.projects.find((p) => p.path === path);
}

/** The card's pill. */
export function statusOf(c: TaskCard): { label: string; tone: CardStatus } {
  switch (c.state) {
    case 'done':
      return { label: t('card.done'), tone: 'done' };
    case 'failed':
      return { label: t('card.failed'), tone: 'bad' };
    case 'asks':
      return { label: t('card.asks'), tone: 'warn' };
    case 'starting':
      return { label: t('card.starting'), tone: 'info' };
    default:
      return { label: t('card.working'), tone: 'live' };
  }
}

/** A finished task: the page reloads if you asked it to. */
export const ended = (c: TaskCard): boolean => c.state === 'done' || c.state === 'failed';
