// Pins (v1 panes.js pinApp / unpinApp / allowApp): an app from My Stuff pinned on Home or beside tasks is the
// `stuff.panes` setting ("<app>@home,<app>@task"). Pinning shows at once (the setting's own optimistic write) and says
// so with Undo; an app that asks to use wisp gets the Allow card first, from your click, never by itself, and never
// while the task it's for, or the task that made it, runs in Full auto. The cards (Allow, and a pane's write waiting
// on your click) render here, wherever pins are made.
import { createEffect, on, Show, untrack, type JSX } from 'solid-js';
import { entityKey, setSetting, type EntityKey, type PluginClient, type SettingRow } from '@wisp/client';
import { useShell } from '@wisp/shell';
import { AnchoredCard, AskCard, Dialog, PaneCard, useSignal, type PaneSeg } from '@wisp/ui';
import { allowPane } from './commands.ts';
import { PANE_USES, hasInvisible, isUse, showInvisible } from './panes/bridge.ts';
import { missingOf, panesAt, runsFullAuto, withPin } from './panes/grant.ts';
import { stuffState } from './state.ts';
import type { Item, PaneWhere, TaskRow } from './types.ts';
import './i18n/lazy.ts';

/** wisp.stuff's setting (its manifest): "<app>@home,<app>@task" */
export const PANES_KEY = 'stuff.panes';

/** v1 pane-card.js SEND_DELAY_MS: a click or key the pane timed for the moment the card opens can't land on Send */
export const SEND_DELAY_MS = 600;

/** A pane's text cut where a character doesn't print: each such one a chip of its code (`<U+202E>`). */
export const segs = (text: string): PaneSeg[] => {
  const out: PaneSeg[] = [];
  for (const ch of text) {
    if (hasInvisible(ch)) out.push({ text: showInvisible(ch), hidden: true });
    else if (out.length && !out[out.length - 1]?.hidden) out[out.length - 1] = { text: (out[out.length - 1]?.text ?? '') + ch };
    else out.push({ text: ch });
  }
  return out;
};

type Say = (k: string, v?: Readonly<Record<string, string | number>>) => string;

export interface Pins {
  /** the apps pinned at a place, in their order */
  at(where: PaneWhere, items: readonly Item[]): Item[];
  pinned(it: Item, where: PaneWhere, items: readonly Item[]): boolean;
  /** `anchor`: what asked (⋯ on its card): the Allow card sits by it, as in v1 */
  pin(key: EntityKey, it: Item, where: PaneWhere, items: readonly Item[], anchor?: HTMLElement): Promise<boolean>;
  unpin(it: Item, where: PaneWhere, items: readonly Item[]): Promise<void>;
  /** the Allow card from your click (Allow… on a pane's bar); true once it's allowed. `over`: the app asking is open in
   *  a dialog (My Stuff's app window, the phone's app screen), so the card opens as a dialog over that one */
  allow(key: EntityKey, it: Item, task?: TaskRow | null, anchor?: HTMLElement, over?: boolean): Promise<boolean>;
}

/** Call inside a component: the pins follow the setting (a Solid signal over the store's row). */
export function pinsOf(c: PluginClient): Pins {
  const st = stuffState(c);
  const shell = useShell();
  const say: Say = (k, v) => c.t(k, v);
  // the setting as the server keeps it (wisp.stuff's manifest: `stuff.panes`); a refused write rolls back with a toast
  const row = useSignal(c.entities.row<SettingRow>('setting', entityKey(c.home, PANES_KEY)));
  const value = (): string => {
    const v = row()?.value;
    return typeof v === 'string' ? v : '';
  };
  const setValue = (v: string): Promise<void> => c.run(setSetting, { peer: c.home, key: PANES_KEY, value: v }).then(() => undefined);
  const ask = (head: string, lines: readonly string[], risky: boolean, ok: string, alt?: string, anchor?: HTMLElement, over?: boolean): Promise<'ok' | 'alt' | false> =>
    new Promise((done) => st.setModal({ kind: 'allow', head, lines, risky, ok, ...(alt && { alt }), ...(anchor && { anchor }), ...(over && { over }), done: (a) => (st.setModal(undefined), done(a)) }));
  const fullAuto = (it: Item, task: TaskRow | null | undefined): TaskRow | undefined => {
    const from = it.from?.session ? (c.entities.peek<TaskRow>('session', `${c.home}:${it.from.session}` as EntityKey) as TaskRow | undefined) : undefined;
    return [task ?? undefined, from].find((s) => runsFullAuto(s as never));
  };
  const allow = async (key: EntityKey, it: Item, task?: TaskRow | null, pinning?: PaneWhere, anchor?: HTMLElement, over?: boolean): Promise<boolean> => {
    const want = (it.uses ?? []).filter(isUse);
    if (!want.length) return true;
    const run = fullAuto(it, task);
    if (run) {
      shell.toast.error(say('stuff.pane.notWhile', { name: run.title ?? '' }));
      return false;
    }
    const head = pinning ? say(`stuff.pane.allowHead.pin.${pinning}`, { name: it.title }) : say('stuff.pane.allowHead', { name: it.title });
    const answer = await ask(
      head,
      want.map((u) => say(PANE_USES[u])),
      !!it.risky?.includes('webrtc'),
      pinning ? say('stuff.pane.allowAndPin') : say('stuff.pane.allowOk'),
      pinning ? say('stuff.pane.pinWithout') : undefined,
      anchor,
      over,
    );
    if (!answer) return false;
    if (answer === 'alt') return true;
    return c.run(allowPane, { key, id: it.id, uses: want, ...(task && { task: task.id }) } as never).then(
      () => true,
      () => false,
    );
  };
  const pins: Pins = {
    at: (where, items) => panesAt(value(), where, items),
    pinned: (it, where, items) => panesAt(value(), where, items).some((x) => x.id === it.id),
    async pin(key, it, where, items, anchor) {
      if (pins.pinned(it, where, items)) return true;
      if (missingOf(it).length && !(await allow(key, it, null, where, anchor))) return false;
      return setValue(withPin(value(), it, where, true, items)).then(
        () => {
          shell.toast.show(say(`stuff.pane.pinned.${where}`, { name: it.title }), { action: { label: say('stuff.pane.undo'), onClick: () => void pins.unpin(it, where, items) } });
          return true;
        },
        () => false,
      );
    },
    unpin: (it, where, items) =>
      setValue(withPin(value(), it, where, false, items)).then(
        () => void shell.toast.show(say('stuff.pane.unpinnedToast', { name: it.title })),
        () => undefined,
      ),
    allow: (key, it, task, anchor, over) => allow(key, it, task, undefined, anchor, over),
  };
  return pins;
}

/** The Allow card and a pane's write card, as the stuff state holds them (one at a time). */
export function PaneCards(props: { readonly client: PluginClient }): JSX.Element {
  const st = stuffState(props.client);
  const say: Say = (k, v) => props.client.t(k, v);
  const modal = useSignal(st.modal);
  // v1 pane-card.js: a dialog you open over a waiting card (⌘K) replaces it: that's a Cancel, so the pane's call
  // doesn't wait for ever and no other card is held up
  const nav = useSignal(useShell().nav);
  createEffect(
    on(
      () => nav().overlays.length,
      (n, before) => {
        const m = untrack(modal);
        if (before !== undefined && n > before && m?.kind === 'card') m.done(false);
      },
    ),
  );
  return (
    <Show when={modal()}>
      {(m) => {
        const x = m();
        // v1 panes.js allowApp → ask(): the card by what asked (⋯ on the card, Allow… on a pane's bar), near the top
        // when nothing did; Escape or a click elsewhere is Cancel
        if (x.kind === 'allow') {
          const card = (
            <AskCard
              boxed={x.over === true}
              question={x.head}
              more={[...x.lines.map((l) => `• ${l}`), '', `${say('stuff.pane.allowFoot')}${x.risky ? ` ${say('stuff.pane.allowRisk')}` : ''} ${say('stuff.pane.allowBack')}`]}
              actions={[
                { label: say('stuff.pane.cancel'), onClick: () => x.done(false) },
                ...(x.alt ? [{ label: x.alt, onClick: () => x.done('alt') }] : []),
                { label: x.ok, primary: true, onClick: () => x.done('ok') },
              ]}
            />
          );
          // over an app open in a dialog: a dialog of its own on top (a card beside it would be "outside" that dialog,
          // which closes on a press outside and keeps the focus in)
          return x.over ? (
            <Dialog open bare role="alertdialog" size="sm" title={x.head} part="stuff.allow" onOpenChange={(o) => !o && x.done(false)}>
              {card}
            </Dialog>
          ) : (
            <AnchoredCard anchor={x.anchor} align="end" size="ask" role="alertdialog" label={x.head} part="stuff.allow" onClose={() => x.done(false)}>
              {card}
            </AnchoredCard>
          );
        }
        // v1 pane-card.js: what a pane wrote, marked where a character doesn't print; Send waits a moment, Cancel has the focus
        const n = [...x.prompt].length;
        const hidden = [...x.prompt].filter(hasInvisible).length;
        return (
          <PaneCard
            part="stuff.card"
            head={segs(x.head)}
            from={say('stuff.pane.card.from')}
            rows={x.rows.map((r) => ({ label: r[0], value: segs(r[1]), ...(r[2] && { warn: true }) }))}
            promptLabel={say('stuff.pane.card.prompt')}
            hiddenCount={hidden ? say('stuff.pane.card.invisible', { count: hidden }) : undefined}
            length={say('stuff.pane.card.chars', { count: n })}
            prompt={segs(x.prompt)}
            cancel={say('stuff.pane.cancel')}
            send={say('stuff.pane.send')}
            armMs={SEND_DELAY_MS}
            onAnswer={(yes) => x.done(yes)}
          />
        );
      }}
    </Show>
  );
}
