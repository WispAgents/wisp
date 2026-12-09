// What My Stuff's page opens over itself (v1 openItem, launchApp, appFrame): the media viewer, the reader, an app's
// window; and Edit details… One at a time; Escape, × or a click beside it closes it.
import { Show, type JSX } from 'solid-js';
import type { PluginClient } from '@wisp/client';
import { useShell } from '@wisp/shell';
import { AnchoredCard, AppWindow, Button, DocReader, docStats, Field, Inline, Input, MediaViewer, TextArea } from '@wisp/ui';
import { bare, behind } from './model.ts';
import type { Entry } from './items.ts';
import type { Shown } from './page-run.ts';
import type { ActionId } from './actions.ts';
import { previewSandbox } from './preview/spec.ts';
import { useAppBridge, useTasks, type AppBridge } from './panes/use-bridge.ts';
import './i18n/lazy.ts';

export interface WindowsProps {
  readonly client: PluginClient;
  readonly shown: Shown | undefined;
  readonly close: () => void;
  /** the item as it is now (Publish's label follows it) */
  readonly live: (key: string) => Entry | undefined;
  readonly run: (e: Entry, id: ActionId) => void;
  readonly publishTo: () => string | undefined;
}

export function Windows(props: WindowsProps): JSX.Element {
  const c = props.client;
  const shell = useShell();
  const t = (k: string, v?: Readonly<Record<string, string | number>>): string => c.t(k, v);
  const media = () => (props.shown?.kind === 'media' ? props.shown : undefined);
  const doc = () => (props.shown?.kind === 'doc' ? props.shown : undefined);
  const app = () => (props.shown?.kind === 'app' ? props.shown : undefined);
  // Publish, Update link or Copy link, kept current while the window is open (v1 paintPub)
  const pub = (e: Entry) => {
    const now = props.live(e.key) ?? e;
    const it = now.it;
    if (it.kind !== 'app' || (!it.published && !props.publishTo())) return undefined;
    const [label, title] = it.publishing
      ? [t('stuff.app.publishing'), t('stuff.app.publishingTitle')]
      : !it.published
        ? [t('stuff.app.publish'), t('stuff.app.publishTitle', { host: props.publishTo() ?? '' })]
        : behind(it)
          ? [t('stuff.app.update'), t('stuff.app.updateTitle')]
          : [t('stuff.app.copyLink'), t('stuff.app.copyLinkTitle', { at: bare(it.published.url) })];
    return { label, title, icon: 'web' as const, disabled: !!it.publishing, onClick: () => props.run(now, it.published && !behind(it) ? 'pubcopy' : 'publish') };
  };
  return (
    <>
      <Show when={media()}>{(m) => <MediaViewer list={m().list} at={m().at} onClose={() => props.close()} />}</Show>
      <Show when={doc()}>
        {(d) => (
          <DocReader
            open
            onClose={() => props.close()}
            title={d().e.it.title}
            path={d().e.it.name}
            minutes={t('stuff.reader.minutes', { n: docStats(d().text).minutes })}
            markdown={d().text}
            contents={t('stuff.reader.contents')}
            closeLabel={t('stuff.reader.close')}
            copy={{ label: t('stuff.reader.copy'), title: t('stuff.reader.copyTitle'), icon: 'copy', done: t('stuff.reader.copied'), onClick: () => void shell.platform.copy(d().text) }}
          />
        )}
      </Show>
      <Show when={app()}>
        {(a) => (
          <BridgedWindow client={c} entry={() => props.live(a().e.key) ?? a().e}>
            {(bridge) => (
              <AppWindow
                open
                onClose={() => props.close()}
                title={a().e.it.title}
                version={(a().e.it.rev ?? 1) > 1 ? `v${a().e.it.rev}` : undefined}
                url={a().url}
                src={a().src}
                sandbox={a().url ? `${previewSandbox(a().url ?? '', new URL(document.URL).origin)} allow-modals allow-downloads allow-pointer-lock` : ''}
                origin={originOf(a().src ?? a().url)}
                onMessage={bridge.onMessage}
                controller={bridge.controller}
                starting={t('stuff.app.starting')}
                waiting={t('stuff.app.waiting', { title: a().e.it.title })}
                reload={{ label: t('stuff.app.reload'), title: t('stuff.app.reloadTitle'), icon: 'rerun', onClick: () => {} }}
                tab={shell.platform.phone ? undefined : { label: t('stuff.app.tab'), title: t('stuff.app.tabTitle') }}
                publish={pub(a().e)}
                stop={{
                  label: t('stuff.app.stop'),
                  title: t('stuff.app.stopTitle'),
                  icon: 'stop',
                  onClick: () => {
                    const e = a().e;
                    props.close();
                    props.run(props.live(e.key) ?? e, 'stop');
                  },
                }}
                closeLabel={t('stuff.app.close')}
              />
            )}
          </BridgedWindow>
        )}
      </Show>
    </>
  );
}

/** An app open in its window (or on the phone's app screen) answers its wisp.* calls as a pinned pane does
 *  (panes/use-bridge.ts): the same grants and cards, the Allow card on its first call you haven't allowed. Mounted with
 *  the window only, so the task rows are mapped only while an app is open. */
export function BridgedWindow(props: { readonly client: PluginClient; readonly entry: () => Entry; readonly children: (b: AppBridge) => JSX.Element }): JSX.Element {
  const bridge = useAppBridge({ client: props.client, entry: props.entry, where: 'window', tasks: useTasks(props.client), live: () => true });
  return props.children(bridge);
}

/** The page's origin (its messages count only from there), or none while it has no address yet. */
export const originOf = (u: string | undefined): string | undefined => {
  try {
    return u ? new URL(u).origin : undefined;
  } catch {
    return undefined;
  }
};

/** Edit details… (v1 editItem): rename, note and tags in one small form by the card (left edges together). */
export function EditDetails(props: {
  readonly client: PluginClient;
  readonly e: Entry | undefined;
  readonly anchor: HTMLElement | undefined;
  readonly close: () => void;
  readonly save: (e: Entry, f: { title: string; note: string; tags: string[] }) => void;
}): JSX.Element {
  const t = (k: string): string => props.client.t(k);
  const submit = (ev: SubmitEvent): void => {
    const e = props.e;
    if (!e) return;
    const f = new FormData(ev.currentTarget as HTMLFormElement);
    const tags = String(f.get('tags') ?? '')
      .split(',')
      .map((x) => x.trim())
      .filter(Boolean);
    props.close();
    props.save(e, { title: String(f.get('title') ?? '').trim() || e.it.title, note: String(f.get('note') ?? ''), tags });
  };
  return (
    <Show when={props.e}>
      {(e) => (
        <AnchoredCard anchor={props.anchor} align="start" size="form" label={t('stuff.edit.title')} part="stuff.edit" onClose={() => props.close()} onSubmit={submit} focus="input">
          <Field label={t('stuff.edit.name')}>
            <Input name="title" value={e().it.title} maxLength={140} />
          </Field>
          <Field label={t('stuff.edit.note')}>
            <TextArea name="note" value={e().it.note ?? ''} minRows={3} maxLength={2000} placeholder={t('stuff.edit.notePlaceholder')} />
          </Field>
          <Field label={t('stuff.edit.tags')}>
            <Input name="tags" value={(e().it.tags ?? []).join(', ')} placeholder={t('stuff.edit.tagsPlaceholder')} />
          </Field>
          <Inline gap="3" justify="end">
            <Button variant="ghost" size="sm" onClick={() => props.close()}>
              {t('stuff.edit.cancel')}
            </Button>
            <Button variant="primary" size="sm" type="submit">
              {t('stuff.edit.save')}
            </Button>
          </Inline>
        </AnchoredCard>
      )}
    </Show>
  );
}
