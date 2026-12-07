// Edit in Design mode (ADR-0182), for an app an agent made and kept in My Stuff: from its card in an answer
// (`shell.block:stuff`) or its menu on My Stuff (`design.edit`, opened by id: wisp.stuff names no Design code).
// The app runs (stuff.launch), the task that made it shows it in its stage (terminal.preview.attach, with the app's id
// so the notes tell the agent to save it with wisp_save), and the stage opens beside that task. The task gone, a new one
// starts on your New task defaults, asked to read the app first. A small dialog says what's happening meanwhile and
// what went wrong, if anything.
import { Show, createSignal, onMount, type JSX } from 'solid-js';
import { defineCommand, entityKey, ownerOf, type EntityKey, type PeerId, type PluginClient, type SessionId } from '@wisp/client';
import { useShell } from '@wisp/shell';
import { Button, Stack, Text } from '@wisp/ui';
import { previewAttach } from './commands.ts';
import { openDesign } from './open.ts';
import { t } from './i18n.ts';
import './i18n/lazy.ts';

import { EDIT_ID as EDIT_VIEW } from './ids.ts';

const launch = defineCommand<{ key: EntityKey; id: string }, { port: number; url: string }>({ id: 'stuff.launch', owner: (a) => a.key, wire: (a) => ({ id: a.id }), optimistic: 'none', pending: 'the Edit in Design mode dialog' });
const create = defineCommand<{ peer: PeerId; body: Record<string, unknown> }, { id: string }>({ id: 'runtime.create', owner: (a) => a.peer, wire: (a) => a.body, optimistic: 'none', pending: 'the Edit in Design mode dialog' });
const profiles = defineCommand<{ peer: PeerId }, unknown>({ id: 'resources.export', owner: (a) => a.peer, wire: () => ({ kinds: ['agent'] }), optimistic: 'none', pending: 'the Edit in Design mode dialog' });

interface StuffRow {
  readonly id: string;
  readonly title?: string;
  readonly name?: string;
  readonly kind?: string;
  readonly from?: { readonly session?: string };
}

/** The `default` agent profile's run settings, as New task starts on them (v1 launchDefaults: none saved, Full auto). */
export function defaultsOf(rows: unknown, firstHarness: string | undefined): Record<string, string> {
  const list = (Array.isArray(rows) ? rows : (rows as { agent?: unknown } | null)?.agent) as { name?: unknown; spec?: Record<string, unknown> }[] | undefined;
  const spec = (Array.isArray(list) ? list : []).find((r) => r.name === 'default')?.spec ?? {};
  const out: Record<string, string> = { mode: typeof spec['mode'] === 'string' && spec['mode'] ? spec['mode'] : 'auto' };
  const agent = typeof spec['harness'] === 'string' && spec['harness'] ? spec['harness'] : firstHarness;
  if (agent) out['agent'] = agent;
  for (const k of ['model', 'effort', 'account']) if (typeof spec[k] === 'string' && spec[k]) out[k] = spec[k];
  return out;
}

export default function EditStuff(props: { readonly client: PluginClient; readonly params: unknown }): JSX.Element {
  const shell = useShell();
  const c = props.client;
  // the item's key, as the link gave it (the view's parse lets anything through: the check is here, not in the entry);
  // none, or not a string: the item is gone, as said below
  const given = (props.params as { key?: unknown } | null | undefined)?.key;
  const key = (typeof given === 'string' ? given : '') as EntityKey;
  const row = (): StuffRow | undefined => (key ? c.entities.row<StuffRow>('stuff.item', key)() : undefined);
  const [title, setTitle] = createSignal(row()?.title || row()?.name || '');
  const [error, setError] = createSignal<string | undefined>();
  const close = (): void => c.navigate({ t: 'closeOverlay', id: EDIT_VIEW as never });
  onMount(() => {
    void (async () => {
      try {
        const it = row();
        if (!it || it.kind !== 'app') throw new Error(t('design.edit.gone'));
        const name = it.title || it.name || it.id;
        setTitle(name);
        const peer = ownerOf(key);
        // the task that made it, while it's there; else a new one on your defaults, asked to read the app first
        const from = it.from?.session ? entityKey(peer, it.from.session) : undefined;
        let task = from && c.entities.row<unknown>('session', from)() ? from : undefined;
        if (!task) {
          const d = defaultsOf(await c.run(profiles, { peer }).catch(() => undefined), shell.harnesses()()[0]?.id);
          const made = await c.run(create, { peer, body: { prompt: t('design.edit.prompt', { title: name, id: it.id }), scratch: true, ...d } });
          task = entityKey(peer, made.id);
        }
        const l = await c.run(launch, { key, id: it.id });
        let path = '/';
        try {
          const u = new URL(l.url);
          path = `${u.pathname}${u.search}`;
        } catch {
          // the app's root
        }
        await c.run(previewAttach, { key: task, port: l.port, path, label: name, stuff: it.id });
        close();
        openDesign(shell, shell.nav(), task as unknown as SessionId, false);
      } catch (e: unknown) {
        setError(e instanceof Error ? e.message : String(e));
      }
    })();
  });
  return (
    <Stack gap="4" part="design.edit" align="center">
      <Show
        when={error()}
        fallback={
          <>
            <Text tone="muted">{t('design.edit.working', { title: title() })}</Text>
          </>
        }
      >
        {(e) => (
          <>
            <Text>{e()}</Text>
            <Button variant="secondary" onClick={close}>
              {t('design.edit.close')}
            </Button>
          </>
        )}
      </Show>
    </Stack>
  );
}
