// The extension looks like the app because it has the app's own values (ADR-0235). They're copies: these hold them to
// apps/native, so a colour, an icon or a word changed there fails here until it's changed here too.
import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { logoOf } from '../src/compose/logos.ts';
import { MODES, levelWord } from '../src/compose/model.ts';
import { t } from '../src/i18n.ts';
import { ICONS } from '../src/icons.ts';
import { CONTROLS, PAGES, TOKENS, tokensOf } from '../src/look.ts';
import { THEMES } from '../src/themes.ts';

const app = (f: string): string => readFileSync(join(import.meta.dirname, '../../native/src', f), 'utf8');

/** `--ink` of the sheet's light half, or its dark one. */
function token(name: string, dark: boolean): string | undefined {
  const all = [...TOKENS.matchAll(new RegExp(`--${name}:\\s*(#[0-9a-f]{6})`, 'g'))].map((m) => m[1]);
  return all[dark ? 1 : 0];
}

describe('the app’s look', () => {
  it('has its colours, light and dark', () => {
    const [darkOnes = '', lightOnes = ''] = app('theme.rs').split('} else {');
    const names = { bg: 'bg', up: 'up', hov: 'hov', line: 'line', ink: 'ink', mut: 'mut_', ask: 'ask', run: 'run', fin: 'fin', bad: 'bad', main: 'main', 'on-main': 'on_main' };
    for (const [ours, theirs] of Object.entries(names)) {
      const of = (s: string): string | undefined => new RegExp(`\\b${theirs}: c\\("(#[0-9a-f]{6})"\\)`).exec(s)?.[1];
      expect(of(lightOnes), theirs).toBeDefined();
      expect([ours, token(ours, false), token(ours, true)]).toEqual([ours, of(lightOnes), of(darkOnes)]);
    }
  });

  it('has its themes, light and dark', () => {
    const rust = app('../../../crates/wisp-view/src/themes.rs');
    const names = ['bg', 'side', 'up', 'hov', 'line', 'ink', 'mut', 'ask', 'run', 'fin', 'bad', 'main', 'on-main'];
    const sheet = (colours: string): string =>
      (colours.match(/#[0-9a-f]{6}/g) ?? []).flatMap((c, i) => (names[i] === 'side' ? [] : [`--${names[i]}:${c}`])).join(';');
    const all = [...rust.matchAll(/id: "([\w-]+)".*?light: p\(\[(.*?)\]\).*?dark: p\(\[(.*?)\]\)/gs)];
    expect(all.length).toBeGreaterThan(4);
    expect(THEMES).toEqual(Object.fromEntries(all.map(([, id, light, dark]) => [id, [sheet(light ?? ''), sheet(dark ?? '')]])));
  });

  it('keeps wisp’s own look for a theme it doesn’t have', () => {
    expect(tokensOf('dracula')).toContain('--bg:#282a36');
    for (const none of ['wisp', '', undefined, 7, 'toString', 'one-a-newer-wisp-has']) expect(tokensOf(none)).toBe(TOKENS);
  });

  it('turns over what’s at work, and nothing else (ADR-0240)', () => {
    const all = TOKENS + CONTROLS + PAGES;
    expect(all.match(/@keyframes [\w-]+/g)).toEqual(['@keyframes half-turn']);
    expect(all.match(/animation: [\w-]+/g)).toEqual(['animation: half-turn', 'animation: none']);
  });

  it('has its icons, and its agents’ marks', () => {
    const icons = app('icons.rs');
    for (const [name, d] of Object.entries(ICONS)) expect(icons, name).toContain(`${name.toUpperCase()} = "${d}";`);
    const logos = app('logos.rs');
    for (const id of ['claude', 'codex', 'opencode', 'cursor', 'copilot', 'grok', 'antigravity']) expect(logos, id).toContain(`r#"${logoOf(id)}"#`);
    expect(logoOf('somebody-new')).toBeUndefined();
  });

  it('says what an agent may do, and how hard it thinks, in its words', () => {
    const prompt = app('ui/prompt.rs');
    for (const m of MODES) expect(prompt).toContain(`("${m}", "${t(`mode.${m}`)}", "${t(`mode.${m}.hint`)}")`);
    for (const e of ['xhigh', 'max']) expect(prompt).toContain(`"${e}" => "${levelWord(e)}"`);
    const picker = app('ui/picker.rs');
    for (const k of ['home.findProject', 'home.noProject', 'home.noProject.hint', 'home.none', 'runner.find', 'runner.none', 'runner.signedOut', 'runner.signIn', 'runner.thinking'] as const) expect(picker).toContain(`"${t(k)}"`);
  });
});
