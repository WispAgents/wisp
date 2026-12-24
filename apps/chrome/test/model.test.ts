import { describe, expect, it } from 'vitest';
import { asMode, chipOf, ended, fits, found, modelsOf, nextMode, runnerWords, statusOf, whyLine } from '../src/compose/model.ts';
import type { Compose, HarnessChoice, PagePick, TaskCard } from '../src/wire.ts';

const compose = (matched?: Compose['matched']): Compose => ({
  projects: [{ name: 'acme-web', path: '/src/acme', color: 'violet' }],
  ...(matched && { matched }),
  harnesses: [],
  pick: { agent: 'claude', model: '', effort: '', mode: 'auto' },
});
const pick = (p: Partial<PagePick>): PagePick => ({ id: '1', kind: 'element', tag: 'div.card', text: '', selector: '', html: '', styles: '', shot: '', ...p });
const card = (state: string): TaskCard => ({ id: 't', title: 'x', state, doing: '', agent: 'claude', project: '', key: state });

describe('the composer', () => {
  it('says why it opened on that project, short beside it and whole for who asks', () => {
    expect(whyLine(compose({ path: '/src/acme', why: 'repo' }), 'https://github.com/acme/web/issues/3')).toEqual({ short: 'Its repository', whole: 'github.com is acme-web’s repository' });
    expect(whyLine(compose({ path: '/src/acme', why: 'site' }), 'http://localhost:3000/pricing')?.whole).toBe('You used acme-web on localhost:3000 last time');
    expect(whyLine(compose(), 'https://acme.dev')).toEqual({ short: 'Is it this project?', whole: 'Pick the project this page belongs to' });
    expect(whyLine({ ...compose(), projects: [] }, 'https://acme.dev')).toBeUndefined();
  });

  it('has the app’s three modes, Full auto by default, one after the other', () => {
    expect(asMode('edits')).toBe('edits');
    expect(asMode('yolo')).toBe('auto');
    expect([nextMode('plan'), nextMode('edits'), nextMode('auto')]).toEqual(['edits', 'auto', 'plan']);
  });

  it('names each pick by what it is', () => {
    expect(chipOf(pick({}))).toEqual({ icon: 'pointer', label: 'div.card' });
    expect(chipOf(pick({ kind: 'area', tag: '300×200' })).label).toBe('300×200');
    expect(chipOf(pick({ kind: 'page', tag: '' })).label).toBe('The whole page');
    expect(chipOf(pick({ kind: 'text', text: 'a very long selection that goes on and on' })).label).toBe('“a very long selection that g…”');
  });

  const claude: HarnessChoice = { id: 'claude', name: 'Claude Code', models: [{ id: '', label: 'Default' }, { id: 'opus', label: 'Opus' }], efforts: ['low', 'xhigh'], signedIn: true };

  it('says the agent, its model and how hard it thinks, in fewer words where there’s less room', () => {
    const words = runnerWords(claude, 'opus', 'xhigh');
    expect(words).toEqual(['Claude Code, Opus, very high', 'Claude Code, Opus', 'Opus']);
    expect([500, 330, 200].map((room) => fits(words, 'Full auto', room))).toEqual(words);
    // a default isn't worth a word, and no agent yet is still a button
    expect(fits(runnerWords(claude, '', ''), 'Plan', 500)).toBe('Claude Code');
    expect(runnerWords(undefined, '', '')).toEqual(['Agent']);
  });

  it('lists each agent’s default once, and finds a model by its own words or its agent’s', () => {
    expect(modelsOf(claude).map((m) => m.id)).toEqual(['', 'opus']);
    const c: Compose = { ...compose(), harnesses: [claude, { ...claude, id: 'cursor', name: 'Cursor', signedIn: false }] };
    expect(found(c, 'code op').map((x) => `${x.h.id}/${x.m.id}`)).toEqual(['claude/opus']);
    // one nobody is signed in to can't take a task
    expect(found(c, 'cursor')).toEqual([]);
  });

  it('tones the card by state and knows when it ended', () => {
    expect(statusOf(card('working')).tone).toBe('run');
    expect(statusOf(undefined).label).toBe('Starting');
    expect(statusOf(card('asks'))).toEqual({ label: 'Needs you', tone: 'ask' });
    expect(ended(card('done')) && ended(card('failed')) && !ended(card('asks'))).toBe(true);
  });
});
