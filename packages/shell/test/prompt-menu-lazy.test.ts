// ADR-0216: a prompt box's @ and / menus load after the first screen. Before they're here the box still sends, resets
// and puts back its draft's mentions (doc25a), and once they land the same box opens its menus.
import { expect, test } from 'vitest';
import { createRoot, createSignal } from 'solid-js';
import { loadPromptMenu, usePromptMenu } from '../src/frame/prompt-menu-lazy.ts';

function shellWith(store: Map<string, unknown>) {
  const cell = (e: string, f: string): string => `${e}|${f}`;
  const drafts = {
    get: (e: string, f: string) => () => store.get(cell(e, f)),
    set: (e: string, f: string, v: unknown) => void (v === undefined ? store.delete(cell(e, f)) : store.set(cell(e, f), v)),
  };
  const src = { id: 'x.at', trigger: '@', items: () => [{ value: 'a1', label: 'Fix login', insert: '@Fix login ', mention: { scheme: 'wisp', id: 'a1', title: 'Fix login' } }] };
  return { promptSources: () => () => [src], t: (k: string) => k, client: { plugin: () => ({ home: 'local' }), drafts, entities: { peek: () => undefined } } };
}

test('before_the_menus_land_the_box_sends_resets_and_puts_back_its_draft_s_mentions', () => {
  const store = new Map<string, unknown>([['local:t1|reply.mentions', [{ scheme: 'wisp', id: 'a1', title: 'Fix login' }]]]);
  createRoot((dispose) => {
    const [text, setText] = createSignal('ask @Fix login ');
    const menu = usePromptMenu({ shell: shellWith(store) as never, where: 'reply', task: 'local:t1', draft: ['local:t1', 'reply'], text, setText, input: () => undefined, id: 'x' });
    // a reload's draft: sent with its mention though the menu isn't here
    expect(menu.encode(text())).toBe('ask @[Fix login](wisp:a1) ');
    // no menu yet: typing is just typing, a paste is the browser's
    expect(menu.typed('ask @F')).toBe('ask @F');
    expect(menu.suggest()).toBeUndefined();
    menu.reset();
    expect(menu.encode('ask @Fix login ')).toBe('ask @Fix login ');
    // a refused send put back: titles shown, mentions kept for the next send
    expect(menu.restore('ask @[Ada](crew:ada) ')).toBe('ask @Ada ');
    expect(text()).toBe('ask @Ada ');
    expect(menu.encode(text())).toBe('ask @[Ada](crew:ada) ');
    dispose();
  });
});

test('once_the_menus_land_the_same_box_opens_them_and_keeps_its_mentions', async () => {
  const store = new Map<string, unknown>();
  const el = document.createElement('textarea');
  document.body.append(el);
  await createRoot(async (dispose) => {
    const [text, setText] = createSignal('');
    const menu = usePromptMenu({ shell: shellWith(store) as never, where: 'reply', task: 'local:t1', draft: ['local:t1', 'reply'], text, setText, input: () => el, id: 'x' });
    menu.restore('see @[Ada](crew:ada) ');
    // nothing fires "after the first screen" here: the box's first keystroke asks for the menus
    expect(menu.typed('see @Ada ')).toBe('see @Ada ');
    await loadPromptMenu();
    await Promise.resolve();
    el.value = 'see @Ada @F';
    el.setSelectionRange(el.value.length, el.value.length);
    setText(menu.typed(el.value));
    expect(menu.suggest()?.items.map((i) => i.label)).toEqual(['Fix login']);
    menu.suggest()?.onPick('a1');
    expect(menu.encode(text())).toBe('see @[Ada](crew:ada) @[Fix login](wisp:a1) ');
    dispose();
  });
  el.remove();
});
