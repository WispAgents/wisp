import { describe, expect, it } from 'vitest';
import { asMode, chipOf, ended, modeMenu, runnerWords, statusOf, whyLine } from '../src/compose/model.ts';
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
  it('says why it opened on that project', () => {
    expect(whyLine(compose({ path: '/src/acme', why: 'repo' }), 'https://github.com/acme/web/issues/3')).toBe('github.com is acme-web’s repository');
    expect(whyLine(compose({ path: '/src/acme', why: 'site' }), 'http://localhost:3000/pricing')).toBe('You used acme-web on localhost:3000 last time');
    expect(whyLine(compose(), 'https://acme.dev')).toBe('Pick the project this page belongs to');
    expect(whyLine({ ...compose(), projects: [] }, 'https://acme.dev')).toBe('');
  });

  it('has New task’s modes, Full auto by default', () => {
    expect(asMode('edits')).toBe('edits');
    expect(asMode('yolo')).toBe('auto');
    expect(modeMenu('plan').map((m) => ('checked' in m ? m.checked : undefined))).toEqual([true, false, false]);
  });

  it('chips each pick by what it is', () => {
    expect(chipOf(pick({}))).toEqual({ icon: 'target', label: 'div.card' });
    expect(chipOf(pick({ kind: 'area', tag: '300×200' })).label).toBe('300×200');
    expect(chipOf(pick({ kind: 'text', text: 'a very long selection that goes on and on' })).label).toBe('“a very long selection that g…”');
  });

  it('says the harness’s pick as the pill does', () => {
    const h: HarnessChoice = { id: 'claude', name: 'Claude Code', models: [{ id: 'opus', label: 'Opus' }], efforts: ['low', 'high'], signedIn: true };
    expect(runnerWords(h, 'opus', 'high')).toEqual({ label: 'Claude Code', pick: 'Opus · High thinking' });
    expect(runnerWords(h, '', '')).toEqual({ label: 'Claude Code', pick: 'Default' });
  });

  it('tones the card by state and knows when it ended', () => {
    expect(statusOf(card('working')).tone).toBe('live');
    expect(statusOf(card('asks'))).toEqual({ label: 'Needs you', tone: 'warn' });
    expect(ended(card('done')) && ended(card('failed')) && !ended(card('asks'))).toBe(true);
  });
});
