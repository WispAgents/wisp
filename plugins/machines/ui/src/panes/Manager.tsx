// Machines (v1 machines.js openMachines), as a list and the picked one beside it (owner's pick B, 2026-11-27): This
// computer (the grid's part), each machine with its state, and Add a machine; on a phone the list, then the pick with
// Back. Add: the first time the three steps up front, later behind How it works. Computers wisp found here (~/.ssh/config, Tailscale, known_hosts) are one click from a filled-in form. Every write
// shows at once on the card (the row's optimistic state) or on the pressed button; Remove, Stop and a restart that
// stops working agents ask first.
import { createMemo, createResource, createSignal, For, Match, onCleanup, Show, Switch, type JSX } from 'solid-js';
import type { PluginClient } from '@wisp/client';
import { Slot, useExtensions, useShell } from '@wisp/shell';
import { Button, Checkbox, Dialog, Field, Inline, Input, Link, SettingsBlock, SettingsGroup, SettingsMasterDetail, SettingsRow, Stack, Steps, Text, useSignal, Wrap, type SettingsMasterItem } from '@wisp/ui';
import {
  addMachine,
  connect,
  disconnect,
  discover,
  letIn,
  listMachines,
  PEER,
  removeMachine,
  STATUS,
  stopMachine,
  TOPIC,
  updateMachine,
  type MachineForm,
  type PeerBody,
  type PeerView,
  type StatusBody,
} from '../commands.ts';
import { t } from '../i18n.ts';
import { DEFAULT_PORT, foundOf, foundTitle, gridHosts, kindOf, nameFor, portOf, removeAsk, stopAsk, type Found } from '../view.ts';
import { iconOf, listLine, MachineDetail, type CardAct } from './Card.tsx';
import { PhonePane } from './Phone.tsx';
import '../i18n/lazy.ts';

type Doc<T> = { readonly id: string; readonly body: T };
type Ask = { readonly title: string; readonly body: string; readonly ok: string; readonly danger: boolean; readonly run: () => void };
const HERE = 'machines:here';
const ADD = 'machines:add';
const PHONE = 'machines:phone';
// Add a computer's other ways, before Over SSH (wisp.grid-client's Through your grid)
const ADD_WAYS = 'shell.machines:add';
const say = t as (k: string, v?: Readonly<Record<string, string | number>>) => string;
const quiet = (p: Promise<unknown>): void => {
  p.catch(() => {}); // the shell's onError shows the rollback toast
};

/** Add and Edit (v1 form): its address and name, then Advanced (wisp's port there, a start command, connect at start). */
function MachineFormView(props: {
  readonly m?: PeerBody;
  readonly hosts: readonly Found[];
  readonly picked?: Found | undefined;
  readonly defaultCommand: string;
  readonly cancel: boolean;
  readonly onSave: (f: MachineForm) => Promise<unknown>;
  readonly onCancel: () => void;
}): JSX.Element {
  const [target, setTarget] = createSignal(props.picked?.target ?? props.m?.address ?? '');
  const [name, setName] = createSignal(props.picked?.name ?? props.m?.name ?? '');
  const [port, setPort] = createSignal(String(props.m?.port ?? DEFAULT_PORT));
  const [command, setCommand] = createSignal(props.m?.command ?? '');
  const [auto, setAuto] = createSignal(props.m?.autoConnect !== false);
  const [adv, setAdv] = createSignal(!!props.m && (props.m.port !== DEFAULT_PORT || !!props.m.command));
  const [busy, setBusy] = createSignal(false);
  // Escape in a field of a form that can be cancelled cancels it, not the whole Manage dialog (v1 projects.js: "Escape
  // cancels the edit, not the dialog")
  const esc = (): { onEscape?: () => void } => (props.cancel ? { onEscape: props.onCancel } : {});
  const save = (): void => {
    if (!target().trim() || busy()) return;
    setBusy(true);
    const f = { address: target().trim(), name: name().trim() || nameFor(target(), props.hosts), port: portOf(port()), command: command().trim(), autoConnect: auto() };
    void props.onSave(f).finally(() => setBusy(false));
  };
  return (
    <Stack gap="3" part="machines.form">
      <Wrap gap="3" align="start">
        <Field label={t('machines.add.address')} hint={t('machines.add.address.hint')}>
          <Input {...esc()} mono value={target()} onInput={setTarget} placeholder={t('machines.add.address.placeholder')} spellcheck={false} autocomplete="off" autofocus={!!props.m || !!props.picked} />
        </Field>
        <Field label={t('machines.add.name')}>
          <Input {...esc()} value={name()} onInput={setName} placeholder={nameFor(target(), props.hosts)} spellcheck={false} />
        </Field>
      </Wrap>
      <Show
        when={adv()}
        fallback={
          <Inline>
            <Button size="sm" variant="ghost" icon="chevron" onClick={() => setAdv(true)} part="machines.form.advanced">
              {t('machines.advanced')}
            </Button>
          </Inline>
        }
      >
        <Wrap gap="3" align="start">
          <Field label={t('machines.port')}>
            <Input {...esc()} mono type="number" inputMode="numeric" value={port()} onInput={setPort} />
          </Field>
          <Field label={t('machines.command')}>
            <Input {...esc()} mono value={command()} onInput={setCommand} placeholder={props.defaultCommand} spellcheck={false} />
          </Field>
        </Wrap>
        <Checkbox checked={auto()} onChange={setAuto} label={t('machines.autoConnect')} />
      </Show>
      <Text size="sm" tone="muted">
        {props.m ? t('machines.form.editHint') : t('machines.form.hint')}
      </Text>
      <Inline gap="2" justify="end">
        <Show when={props.cancel}>
          <Button size="sm" variant="ghost" onClick={props.onCancel}>
            {t('machines.cancel')}
          </Button>
        </Show>
        <Button size="sm" variant="primary" {...(!props.m && { icon: 'server' as const })} disabled={!target().trim() || busy()} onClick={save} part="machines.form.save">
          {props.m ? t('machines.save') : t('machines.add.go')}
        </Button>
      </Inline>
    </Stack>
  );
}

/** How it works, for someone who has never done this: the phone app's three steps. */
function HowTo(): JSX.Element {
  return (
    <Stack gap="2" part="machines.howto">
      <Steps
        items={[
          { title: t('machines.howto.1'), detail: t('machines.howto.1.text'), status: 'pending' },
          { title: t('machines.howto.2'), detail: t('machines.howto.2.text'), status: 'pending' },
          { title: t('machines.howto.3'), detail: t('machines.howto.3.text'), status: 'pending' },
        ]}
      />
      <Text size="sm" tone="muted">
        {t('machines.howto.ts')}{' '}
        <Link href="https://tailscale.com/download" external>
          Tailscale
        </Link>{' '}
        <Link href="https://trywisp.dev/guides/connect-machines-with-tailscale.html" external>
          {t('machines.guide')}
        </Link>
      </Text>
    </Stack>
  );
}

/** `inOverlay`: drawn inside the shell's overlay (the avatar menu's Machines, `MachinesView`), which brings the dialog,
 *  its title and close; else its own dialog (Settings → Machines' Manage). */
export function MachinesDialog(props: { readonly client: PluginClient; readonly onClose: () => void; readonly withGrid?: boolean; readonly focusAdd?: boolean; readonly focusPhone?: boolean; readonly inOverlay?: boolean }): JSX.Element {
  const c = props.client;
  const peer = c.home;
  const shell = useShell();
  const scope = c.scope.child('machines-manager');
  onCleanup(() => scope.dispose());
  c.watch(peer, TOPIC, scope);
  const peers = useSignal(c.entities.list<Doc<PeerBody>>(PEER));
  const statuses = useSignal(c.entities.list<Doc<StatusBody>>(STATUS));
  const [hosts] = createResource(() => c.run(discover, { peer }).catch((): Found[] => []));
  // what the rows don't carry (Update to X, working tasks, the log): read again when a card's state moves
  const sig = createMemo(() => (statuses() as readonly Doc<StatusBody>[]).map((s) => `${s.id}:${s.body.state}`).join('|'));
  const [views, { refetch }] = createResource(sig, () => c.run(listMachines, { peer }).catch((): PeerView[] => []));
  const [editing, setEditing] = createSignal<string | null>(null);
  const [sel, setSel] = createSignal<string | undefined>(props.focusPhone ? PHONE : props.focusAdd ? ADD : undefined);
  const [want, setWant] = createSignal<string | undefined>();
  const [formKey, setFormKey] = createSignal(1);
  const [picked, setPicked] = createSignal<Found | undefined>();
  const [howto, setHowto] = createSignal(false);
  const ways = useExtensions(ADD_WAYS);
  // Over SSH opens on Set up SSH, or at once when it's the only way (no grid plugin) or a found host was picked
  const [sshOpen, setSshOpen] = createSignal(false);
  const ssh = (): boolean => sshOpen() || ways().length === 0;
  const [ask, setAsk] = createSignal<Ask | undefined>();
  // a sandbox belongs to its owner (ADR-0047): never a machine you manage here
  const list = (): PeerBody[] =>
    (peers() as readonly Doc<PeerBody>[])
      .map((p) => p.body)
      .filter((p) => !p.data?.['sandbox'])
      .sort((a, b) => a.name.localeCompare(b.name));
  const stateOf = (id: string): StatusBody | undefined => (statuses() as readonly Doc<StatusBody>[]).find((s) => s.body.id === id || s.id === id)?.body;
  const viewOf = (id: string): PeerView | undefined => views()?.find((v) => v.id === id);
  const found = (): Found[] => foundOf(hosts() ?? [], list(), gridHosts(list()));
  const sshList = (): PeerBody[] => list().filter((m) => kindOf(m) === 'ssh');
  const accountList = (): PeerBody[] => list().filter((m) => kindOf(m) !== 'ssh');
  const defaultCommand = (): string => views()?.[0]?.defaultCommand ?? 'wisp';
  const copy = (cmd: string): void => void shell.platform.copy(cmd).then((ok) => ok && shell.toast.show(t('machines.copied')));
  const stop = (m: PeerBody, verb: 'restart' | 'update' | 'stop'): void => {
    const v = viewOf(m.id);
    const run = (): void =>
      quiet(
        c.run(stopMachine, { peer, id: m.id, restart: verb !== 'stop' }).then(() => {
          void refetch(); // Update to X goes once it runs this version
          if (verb === 'stop') shell.toast.show(t('machines.stopped', { name: m.name }));
        }),
      );
    const q = stopAsk({ name: m.name, working: v?.working ?? 0, verb, ...(v?.outdated && { version: v.outdated }) }, say);
    if (q) setAsk({ ...q, run });
    else run();
  };
  const act = (m: PeerBody, a: CardAct): void => {
    if (a === 'connect') quiet(c.run(connect, { peer, id: m.id }));
    else if (a === 'disconnect') quiet(c.run(disconnect, { peer, id: m.id }));
    else if (a === 'edit') setEditing(m.id);
    else if (a === 'restart' || a === 'update' || a === 'stop') stop(m, a);
    else if (a === 'remove') setAsk({ ...removeAsk(m, say), danger: true, run: () => quiet(c.run(removeMachine, { peer, id: m.id })) });
  };
  const doLetIn = (m: PeerBody, password: string): Promise<void> =>
    c.run(letIn, { peer, id: m.id, password }).then((r) => {
      if (!r.ok) throw new Error(t('machines.letin.failed'));
      shell.toast.show(t('machines.letin.done'));
    });
  // added: its detail opens as soon as its row syncs in, and the form starts again empty
  const add = (f: MachineForm): Promise<unknown> =>
    c.run(addMachine, { peer, ...f }).then(() => {
      setWant(f.address);
      setPicked(undefined);
      setFormKey((n) => n + 1);
    }, () => undefined);
  const save = (id: string, f: MachineForm): Promise<unknown> =>
    c.run(updateMachine, { peer, id, ...f }).then(
      () => {
        setEditing(null);
        void refetch(); // its command, port and log may change while its state doesn't
      },
      () => undefined,
    );
  const pick = (h: Found): void => {
    setSshOpen(true);
    setPicked(h);
    setFormKey((n) => n + 1); // a fresh form, filled in; connecting still waits for the button
  };
  // what the detail shows: this computer, Add to your phone, a machine (its id) or Add; a pick that went away (removed) falls back
  const ids = (): string[] => [...(props.withGrid ? [HERE] : []), PHONE, ...list().map((m) => m.id), ADD];
  const selected = createMemo((): string => {
    const w = want();
    const added = w ? list().find((m) => m.address === w) : undefined;
    if (added) return added.id;
    const s = sel();
    if (s && ids().includes(s)) return s;
    return list()[0]?.id ?? ADD;
  });
  const choose = (id: string): void => {
    setWant(undefined);
    setSel(id);
    setEditing(null);
  };
  // grouped by how wisp reaches each (owner's pick A): Here, On your account (through a grid), Over SSH; Add last
  const row = (m: PeerBody, group: string): SettingsMasterItem => {
    const l = listLine(m, stateOf(m.id), viewOf(m.id));
    return { id: m.id, label: m.name, icon: iconOf(m), sub: l.sub, dot: l.dot, group };
  };
  const items = (): SettingsMasterItem[] => [
    ...(props.withGrid ? [{ id: HERE, label: t('machines.here'), icon: 'laptop' as const, sub: t('machines.here.sub'), group: t('machines.group.here') }] : []),
    // the phone app's Add computer → Scan from your computer reads this pane's QR (ADR-0161)
    { id: PHONE, label: t('machines.phone'), icon: 'phone' as const, sub: t('machines.phone.sub'), group: t('machines.group.here') },
    ...accountList().map((m) => row(m, t('machines.group.account'))),
    ...sshList().map((m) => row(m, t('machines.group.ssh'))),
    { id: ADD, label: t('machines.add.new'), icon: 'plus' as const },
  ];
  const sshPane = (): JSX.Element => (
    <SettingsBlock part="machines.add.ssh.block" title={t('machines.add.ssh.title')} description={t('machines.add.ssh.lede')}>
      <Stack gap="4">
        <Show
          when={sshList().length === 0 || howto()}
          fallback={
            <Inline>
              <Button size="sm" variant="ghost" icon="info" onClick={() => setHowto(true)} part="machines.howto.open">
                {t('machines.howto')}
              </Button>
            </Inline>
          }
        >
          <HowTo />
        </Show>
        <Show when={found().length > 0}>
          <Stack gap="2" part="machines.found">
            <Text size="sm" tone="muted">
              {t('machines.found')}
            </Text>
            <Wrap gap="2">
              <For each={found()}>
                {(h) => (
                  <Button size="sm" variant="secondary" icon="server" title={foundTitle(h, say)} onClick={() => pick(h)} part="machines.found.host">
                    {h.name}
                  </Button>
                )}
              </For>
            </Wrap>
          </Stack>
        </Show>
        <Show when={formKey()} keyed>
          {(_k) => <MachineFormView hosts={hosts() ?? []} picked={picked()} defaultCommand={defaultCommand()} cancel={false} onSave={add} onCancel={() => setPicked(undefined)} />}
        </Show>
      </Stack>
    </SettingsBlock>
  );
  // Add a computer (owner's pick A, 2026-12-13): the ways a plugin offers (Through your grid) first, then Over SSH
  const addPane = (): JSX.Element => (
    <Stack gap="4" part="machines.add">
      <Stack gap="1">
        <Text weight="semibold">{t('machines.add.new')}</Text>
        <Text size="sm" tone="muted">
          {ways().length ? t('machines.add.lede') : t('machines.add.lede.ssh')}
        </Text>
      </Stack>
      <Slot input={ADD_WAYS} layout="contents" />
      <SettingsGroup part="machines.add.ssh">
        <Show
          when={ssh()}
          fallback={
            <SettingsRow
              part="machines.add.ssh.row"
              title={t('machines.add.ssh.title')}
              description={t('machines.add.ssh.lede')}
              control={
                <Button size="sm" variant="secondary" onClick={() => setSshOpen(true)} part="machines.add.ssh.open">
                  {t('machines.add.ssh.open')}
                </Button>
              }
            />
          }
        >
          {sshPane()}
        </Show>
      </SettingsGroup>
    </Stack>
  );
  const detail = (): JSX.Element => (
    <Switch>
      <Match when={selected() === HERE}>
        <Slot input="shell.settings:machines" layout="contents" />
      </Match>
      <Match when={selected() === PHONE}>
        <PhonePane client={c} />
      </Match>
      <Match when={selected() === ADD}>{addPane()}</Match>
      <Match when={list().find((m) => m.id === selected())} keyed>
        {(m) => (
          <MachineDetail
            m={m}
            s={stateOf(m.id)}
            view={viewOf(m.id)}
            onAct={(a) => act(m, a)}
            onLetIn={(p) => doLetIn(m, p)}
            onCopy={copy}
            editing={editing() === m.id}
            form={() => <MachineFormView m={m} hosts={hosts() ?? []} defaultCommand={defaultCommand()} cancel onSave={(f) => save(m.id, f)} onCancel={() => setEditing(null)} />}
          />
        )}
      </Match>
    </Switch>
  );
  const body = (): JSX.Element => (
    <SettingsMasterDetail
      label={t('machines.title')}
      items={items()}
      selected={selected()}
      onSelect={choose}
      empty=""
      stack={{ back: t('machines.title') }}
      part="machines.md"
    >
      {detail()}
    </SettingsMasterDetail>
  );
  return (
    <>
      <Show
        when={props.inOverlay}
        fallback={
          <Dialog open onOpenChange={(o) => !o && props.onClose()} title={t('machines.title')} size="lg" part="machines.manage.dialog">
            {body()}
          </Dialog>
        }
      >
        {body()}
      </Show>
      <Show when={ask()}>
        {(q) => (
          <Dialog
            open
            role="alertdialog"
            size="sm"
            onOpenChange={(o) => !o && setAsk(undefined)}
            title={q().title}
            description={q().body}
            part="machines.ask"
            footer={
              <Inline gap="2" justify="end">
                <Button size="sm" variant="ghost" onClick={() => setAsk(undefined)}>
                  {t('machines.cancel')}
                </Button>
                <Button
                  size="sm"
                  variant={q().danger ? 'danger' : 'primary'}
                  onClick={() => {
                    const run = q().run;
                    setAsk(undefined);
                    run();
                  }}
                >
                  {q().ok}
                </Button>
              </Inline>
            }
          >
            {null}
          </Dialog>
        )}
      </Show>
    </>
  );
}
