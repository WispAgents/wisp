// Settings → Keyboard shortcuts (v1's "?" dialog, ADR-0218): every plugin's shortcut by group, each key a button that
// records a new one. A key another shortcut already has is a clash, said under the row with Override (it moves here,
// the other is left without) and Discard (nothing changes), as editors' keymaps do. A changed key is marked and the
// row gets Reset; Reset all puts every default back. The boxes' own keys are listed after, as they are: they can't
// change. Labels are content (they wrap on a phone); the keys sit at the end of the line, never cut.
import { For, Show, createMemo, createSignal, type JSX } from 'solid-js';
import type { PluginClient } from '@wisp/client';
import { allowed, assign, clashes, comboOf, displayCombo, rebind, refOf, useShell, type KeyOverrides, type Owned } from '@wisp/shell';
import { Button, Kbd, KeyClash, KeyRecorder, KeyRecorders, SettingsGroup, SettingsRow, useSignal } from '@wisp/ui';
import { t } from '../i18n.ts';
import { fixedGroups, isMac } from '../keys.ts';
import '../i18n/lazy.ts';

/** one shortcut in a row: its ref, its plugin's default and what it is now ('' when its key was taken) */
interface Binding {
  readonly ref: string;
  readonly dflt: Owned;
  readonly keys: string;
}
interface Row {
  readonly label: string;
  readonly bindings: readonly Binding[];
}
interface Clash {
  readonly ref: string;
  readonly label: string;
  readonly combo: string;
  readonly taken: readonly Owned[];
}

export default function Keys(_props: { readonly client: PluginClient }): JSX.Element {
  const shell = useShell();
  const apple = shell.platform.apple;
  const desktop = 'wispDesktop' in globalThis;
  const keymap = shell.keymap;
  const defaults = keymap ? useSignal(keymap.defaults) : (): readonly Owned[] => [];
  const overrides = keymap ? useSignal(keymap.overrides) : (): KeyOverrides => ({});
  const name = (key: string): string => (shell.client.i18n.has(key) ? shell.t(key) : key);
  const groupTitle = (g: string): string => {
    const key = `shell.shortcuts.group.${g}`;
    return shell.client.i18n.has(key) ? shell.t(key) : g === 'general' ? t('shell-settings.keys.other') : g;
  };

  const own = createMemo(() => defaults().filter(allowed));
  const live = createMemo(() => rebind(own(), overrides()));
  const groups = createMemo(() => {
    const o = overrides();
    const out = new Map<string, Map<string, Binding[]>>();
    for (const s of own()) {
      const g = s.group ?? 'general';
      const rows = out.get(g) ?? new Map<string, Binding[]>();
      const ref = refOf(s);
      const list = rows.get(s.label) ?? [];
      list.push({ ref, dflt: s, keys: o[ref] ?? s.keys });
      rows.set(s.label, list);
      out.set(g, rows);
    }
    return [...out].map(([g, rows]) => ({ g, rows: [...rows].map(([label, bindings]): Row => ({ label, bindings })) }));
  });

  const [recording, setRecording] = createSignal<string | undefined>();
  const [clash, setClash] = createSignal<Clash | undefined>();
  const write = (next: KeyOverrides): void => void keymap?.set(next).catch(() => undefined);

  const record = (b: Binding, label: string, e: KeyboardEvent): void => {
    const combo = comboOf(e, apple);
    if (combo === undefined) return;
    setRecording(undefined);
    const taken = clashes(live(), b.ref, combo, apple);
    if (taken.length > 0) setClash({ ref: b.ref, label, combo, taken });
    else write(assign(overrides(), b.ref, combo, b.dflt.keys, [], apple));
  };
  const override = (c: Clash): void => {
    const dflt = own().find((s) => refOf(s) === c.ref);
    write(assign(overrides(), c.ref, c.combo, dflt?.keys, c.taken.map(refOf), apple));
    setClash(undefined);
  };
  // back to its defaults: one that another shortcut has since been given asks first, as a new key would
  const reset = (row: Row): void => {
    const next: Record<string, string> = { ...overrides() };
    for (const b of row.bindings) delete next[b.ref];
    const after = rebind(own(), next);
    for (const b of row.bindings) {
      const taken = clashes(after, b.ref, b.dflt.keys, apple);
      if (taken.length > 0) {
        setClash({ ref: b.ref, label: row.label, combo: b.dflt.keys, taken });
        return;
      }
    }
    write(next);
  };
  const changed = (b: Binding): boolean => overrides()[b.ref] !== undefined;
  const anyChanged = (): boolean => Object.keys(overrides()).length > 0;

  const recorder = (b: Binding, row: Row): JSX.Element => (
    <KeyRecorder
      part="settings.key.record"
      keys={b.keys === '' ? undefined : displayCombo(b.keys, apple)}
      recording={recording() === b.ref}
      changed={changed(b)}
      clash={clash()?.ref === b.ref}
      label={
        b.keys === ''
          ? t('shell-settings.keys.add', { action: name(row.label) })
          : t('shell-settings.keys.change', { action: name(row.label), keys: displayCombo(b.keys, apple).join('') })
      }
      empty={t('shell-settings.keys.empty')}
      prompt={t('shell-settings.keys.prompt')}
      onStart={() => {
        setClash(undefined);
        setRecording(b.ref);
      }}
      onKey={(e) => record(b, row.label, e)}
      onCancel={() => setRecording((r) => (r === b.ref ? undefined : r))}
    />
  );

  const clashLine = (c: Clash): JSX.Element => (
    <KeyClash
      part="settings.key.clash"
      text={t('shell-settings.keys.clash', {
        keys: displayCombo(c.combo, apple).join(''),
        action: [...new Set(c.taken.map((s) => name(s.label)))].join(', '),
      })}
      actions={
        <>
          <Button variant="primary" size="sm" part="settings.key.override" onClick={() => override(c)}>
            {t('shell-settings.keys.override')}
          </Button>
          <Button variant="secondary" size="sm" part="settings.key.discard" onClick={() => setClash(undefined)}>
            {t('shell-settings.keys.discard')}
          </Button>
        </>
      }
    />
  );

  return (
    <>
      <For each={groups()}>
        {(g, i) => (
          <SettingsGroup
            part="settings.keys"
            title={groupTitle(g.g)}
            {...(i() === 0 && { description: t('shell-settings.keys.hint') })}
            {...(i() === 0 && {
              actions: (
                <Show when={anyChanged()}>
                  <Button variant="ghost" size="sm" part="settings.keys.reset-all" onClick={() => (setClash(undefined), write({}))}>
                    {t('shell-settings.keys.resetAll')}
                  </Button>
                </Show>
              ),
            })}
          >
            <For each={g.rows}>
              {(row) => {
                const bound = (): readonly Binding[] => row.bindings.filter((b) => b.keys !== '' || recording() === b.ref || clash()?.ref === b.ref);
                // a row whose keys were all taken shows one "Not set" to record into; a row with some left shows those
                const shown = (): readonly Binding[] => {
                  const b = bound();
                  return b.length > 0 ? b : row.bindings.slice(0, 1);
                };
                const pending = (): Clash | undefined => {
                  const c = clash();
                  return c && row.bindings.some((b) => b.ref === c.ref) ? c : undefined;
                };
                return (
                  <SettingsRow
                    part="settings.key"
                    title={name(row.label)}
                    choices
                    control={
                      <KeyRecorders>
                        <For each={shown()}>{(b) => recorder(b, row)}</For>
                        <Show when={row.bindings.some(changed)}>
                          <Button variant="link" size="xs" part="settings.key.reset" aria-label={t('shell-settings.keys.resetRow', { action: name(row.label) })} onClick={() => reset(row)}>
                            {t('shell-settings.keys.reset')}
                          </Button>
                        </Show>
                      </KeyRecorders>
                    }
                    below={(() => {
                      const c = pending();
                      return c ? clashLine(c) : undefined;
                    })()}
                  />
                );
              }}
            </For>
          </SettingsGroup>
        )}
      </For>
      <For each={fixedGroups(isMac(globalThis.navigator?.platform ?? ''))}>
        {(g) => (
          <SettingsGroup part="settings.keys" title={t(g.title)}>
            <For each={g.items.filter((s) => desktop || !s.desktopOnly)}>
              {(s) => (
                <SettingsRow
                  part="settings.key"
                  title={t(s.label)}
                  control={
                    <KeyRecorders>
                      <For each={s.keys}>{(k) => <Kbd keys={[k]} />}</For>
                    </KeyRecorders>
                  }
                />
              )}
            </For>
          </SettingsGroup>
        )}
      </For>
    </>
  );
}
