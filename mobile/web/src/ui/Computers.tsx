// The Computers destination (ADR-0065 steps 8 and 13, design/mobile.md §A.2): the saved computers, each with how it's
// reached and its state as a word, the launched one marked *Current*; a tap on a row switches to it: the shell runs on
// it and the Tasks list shows its tasks (the list's computer filter narrows to it, owner 2026-12-03: the computer you
// picked is the one you see and the one New task starts on), in the same frame. Each row's ⋮ has Open, Rename and
// Remove from this phone (a computer from a wisp Cloud account is that account's: it has none). *Add computer* in the bar: *Scan from your
// computer* (the desktop's QR through the native scanner, the key pinned) or the address typed by hand. A computer
// whose key changed says so on its row, with *Trust the new key* behind a confirmation. *Stay connected* (the
// background connection) shows while an SSH computer without push is saved, ON unless turned off. wisp Cloud (step 14,
// Cloud.tsx): sign in with GitHub / Google or your own grid; each account a card with its computers.
// Kit components only, no CSS: each platform's look comes from the kit.
import { createMemo, createSignal, For, onCleanup, Show, type JSX } from 'solid-js';
import type { PeerId, PluginClient } from '@wisp/client';
import type { Scanned } from '@wisp/shell/platform';
import { Button, Dialog, IconButton, EmptyState, Field, Icon, Input, ListRow, Menu, Pill, Scroll, Section, SettingsGroup, SettingsRow, Sheet, Stack, Switch, Text, TopAppBar, useSignal, type IconName, type MenuEntry, type Toaster } from '@wisp/ui';
import type { Tone } from '@wisp/tokens';
import { addSheet, alreadySaved, keyChanged, manualComputer, needsStay, scanOutcome, type AddressError, type NewSsh } from '../add.ts';
import { sshFailure, type Computer, type NativeBridge } from '../bridge.ts';
import { releaseHold } from '../transport.ts';
import { computerRows, rowWhy, stateOf, type ComputerRow, type ComputerState } from '../computers.ts';
import type { Launcher } from '../launch.ts';
import { peerMap } from '../peers.ts';
import type { StayConnected } from '../stay.ts';
import { sshOffered, type SshSwitch } from '../ssh-switch.ts';
import { Cloud, LABEL, type CloudDeps } from './Cloud.tsx';
import { RenameDialog } from './RenameDialog.tsx';
import { createCloudAccounts, type CloudAccounts } from '../cloud-accounts.ts';
import { DEFAULT_GRID, providersFor, shadowed } from '../cloud.ts';

const TONE: Record<ComputerState, Tone> = { online: 'good', connecting: 'info', offline: 'neutral', asleep: 'neutral', update: 'warn' };
/** how it's reached, at a glance before its name */
const VIA_ICON: Record<ComputerRow['via'], IconName> = { ssh: 'terminal', cloud: 'cloud', grid: 'laptop' };

export interface ComputersDeps {
  readonly bridge: Pick<NativeBridge, 'ssh' | 'sshSwitch' | 'publicKey' | 'list' | 'onComputers' | 'save' | 'trustHostKey' | 'forget' | 'connect'>;
  readonly launcher: Launcher;
  /** the native code scanner (platform.scanCode); none: the address is typed */
  readonly scan?: () => Promise<Scanned>;
  readonly stay?: StayConnected;
  /** *SSH computers on this phone*, where the native side makes SSH opt-in (`bridge.sshSwitch`, ADR-0179 §3) */
  readonly sshSwitch?: SshSwitch;
  /** the system clipboard (platform.copy): *Copy this phone's key* */
  readonly copy?: (text: string) => Promise<boolean>;
  readonly toast?: Pick<Toaster, 'error' | 'success'>;
  /** a new saved id (crypto.randomUUID in the app) */
  readonly newId?: () => string;
  /** wisp Cloud sign-in (Cloud.tsx); none: the screen has no cloud section */
  readonly cloud?: CloudDeps;
  /** the Tasks list's computer filter set to this one (or All): what opening a computer shows */
  readonly narrow?: (peer: string) => void;
  /** opened from New task's Add a computer…: the Add sheet comes up at once */
  readonly adding?: boolean;
  /** the phone's computers as the app last listed them (kept current on every change), so the screen is drawn with
   *  them at once instead of empty until its own list answers; none yet: nothing is drawn until it does */
  readonly known?: () => readonly Computer[] | undefined;
}

type T = (k: string, vars?: Record<string, string>) => string;

function Row(props: {
  readonly client: PluginClient;
  readonly row: ComputerRow;
  readonly deps: ComputersDeps;
  readonly t: T;
  /** more than one computer on the phone: opening one narrows the Tasks list to it */
  readonly several: boolean;
  /** this phone's own (not a wisp Cloud account's): it can be renamed and removed here */
  readonly own?: boolean;
}): JSX.Element {
  // the state follows the peer live (a row computed once would keep *Connecting*), and the peer too: the first welcome
  // re-keys a computer to its wisp's own id, and a row still watching the old one read it removed and said Offline
  const peer = createMemo(() => props.row.peer);
  const watched = createMemo(() => useSignal(props.client.peers.status(peer())));
  const status = (): ReturnType<ReturnType<typeof watched>> => watched()();
  // a tap that waits on it to connect: the row pends (Current moves only once it's online, R1-09)
  const pending = useSignal(props.deps.launcher.pending);
  const waiting = (): boolean => pending() === peer();
  const state = (): ComputerState => (waiting() ? 'connecting' : stateOf(status()));
  const changed = (): ReturnType<typeof keyChanged> => keyChanged(status());
  // why it's Offline, in plain words; a refused key asks for the password once (R1-02)
  const why = (): ReturnType<typeof rowWhy> => (waiting() ? undefined : rowWhy(props.row.via, status()));
  const [password, setPassword] = createSignal('');
  const [signingIn, setSigningIn] = createSignal(false);
  const [asked, setAsked] = createSignal(false);
  const [wrong, setWrong] = createSignal<string | undefined>();
  const closePassword = (): void => {
    setAsked(false);
    setPassword(''); // never kept: not even in the closed sheet
    setWrong(undefined);
  };
  const signIn = (): void => {
    const pw = password();
    if (!pw || signingIn()) return;
    setSigningIn(true);
    setWrong(undefined);
    // the password signs in once and adds the phone's key there; the native side drops it, and so does this field
    props.deps.bridge.connect(props.row.id, { password: pw }).then(
      () => {
        setSigningIn(false);
        closePassword();
        open(); // in now, with its own key: open it as the tap meant
      },
      (err: unknown) => {
        setSigningIn(false);
        setPassword('');
        const m = err instanceof Error ? err.message : String(err);
        const k = sshFailure(m);
        setWrong(k === 'wrongPassword' || k === 'password' ? props.t('phone.password.wrong') : props.t(k === 'other' ? 'phone.why.other' : `phone.why.${k}`, { reason: m }));
      },
    );
  };
  const [asking, setAsking] = createSignal(false);
  const [renaming, setRenaming] = createSignal(false);
  const [removing, setRemoving] = createSignal(false);
  const open = (): void => {
    // the filter as it switches, never before (R2-04: a computer that never connected took Tasks and Crew with it): the
    // shell run again on the switch reads it, so its list paints narrowed, never All then one
    props.deps.launcher.launch(props.row, () => props.deps.narrow?.(props.several ? props.row.peer : 'all'));
  };
  const menu = (): MenuEntry[] => [
    { value: 'open', label: props.t(props.row.current ? 'phone.computer.showTasks' : 'phone.open'), icon: 'feed' },
    ...(props.own
      ? [
          { value: 'rename', label: props.t('phone.computer.rename'), icon: 'pen' } as MenuEntry,
          // for a computer that takes no password: its line goes into ~/.ssh/authorized_keys there (ADR-0179 §1.2)
          ...(props.row.via === 'ssh' && props.deps.bridge.publicKey && props.deps.copy ? [{ value: 'copyKey', label: props.t('phone.key.copy'), icon: 'copy' } as MenuEntry] : []),
          { kind: 'separator' } as MenuEntry,
          { value: 'remove', label: props.t('phone.computer.remove'), icon: 'trash', danger: true } as MenuEntry,
        ]
      : []),
  ];
  const act = (v: string): void => {
    if (v === 'open') open();
    else if (v === 'rename') setRenaming(true);
    else if (v === 'remove') setRemoving(true);
    else if (v === 'copyKey') copyKey();
  };
  const copyKey = (): void => {
    const { publicKey } = props.deps.bridge;
    const { copy } = props.deps;
    if (!publicKey || !copy) return;
    publicKey(props.row.id)
      .then((line) => copy(line))
      .then(
        (ok) => (ok ? props.deps.toast?.success(props.t('phone.key.copied')) : props.deps.toast?.error(props.t('phone.key.copyFailed'))),
        () => props.deps.toast?.error(props.t('phone.key.copyFailed')),
      );
  };
  const remove = (): void => {
    setRemoving(false);
    // the native side's list follows (onComputers): the row goes, and a launched one moves the home (followComputers)
    props.deps.bridge.forget(props.row.id).then(
      () => props.deps.toast?.success(props.t('phone.computer.removed', { name: props.row.name })),
      () => props.deps.toast?.error(props.t('phone.computer.removeFailed', { name: props.row.name })),
    );
  };
  const trust = (fp: string): void => {
    setAsking(false); // the dialog goes at once; the row shows Connecting as the peer tries again
    props.deps.bridge.trustHostKey(props.row.id, fp).then(
      () => {
        releaseHold(props.row.id); // the new key is trusted: try it now (R2-08 held it)
        props.client.peers.reconnect(props.row.peer);
      },
      () => props.deps.toast?.error(props.t('phone.key.failed')),
    );
  };
  return (
    <>
      <ListRow
        part="phone.computer"
        title={props.row.name}
        lead={<Icon name={VIA_ICON[props.row.via]} />}
        // the state leads the line under the name, so the name takes the row's width (R1-25: "Mokhless-MacBoo…" beside
        // a pill and the ⋮); one line (R3-10, design/layout.md), the reason cut short last and whole on a long-press
        subTitle={why() && !signingIn() ? props.t(`phone.why.${why()?.kind}`, { reason: why()?.reason ?? '' }) : undefined}
        sub={
          <>
            <Pill tone={changed() ? 'warn' : TONE[state()]} dot live={state() === 'connecting'} variant="plain" part="phone.computer.state">
              {props.t(changed() ? 'phone.state.keyChanged' : `phone.state.${state()}`)}
            </Pill>
            {' · '}
            {changed()
              ? props.t('phone.key.changed')
              : signingIn()
                ? props.t('phone.password.signingIn')
                : why()
                ? props.t(`phone.why.${why()?.kind}`, { reason: why()?.reason ?? '' })
                : props.row.current
                  ? props.t('phone.computer.current', { via: props.t(`phone.via.${props.row.via}`) })
                  : props.t(`phone.via.${props.row.via}`)}
          </>
        }
        {...(changed() || (why() && !signingIn()) ? { subTone: 'warn' as const } : props.row.current ? { subTone: 'accent-ink' as const } : {})}
        current={props.row.current}
        strong={props.row.current}
        actions={
          <Show
            when={changed()}
            // the row opens it: one tap, the same on every row (it was Open on one and Tasks on the launched one); the rest
            // is in its menu, the visible twin of the long-press
            fallback={<Menu trigger={{ icon: 'dots', 'aria-label': props.t('phone.computer.more', { name: props.row.name }), variant: 'ghost', size: 'sm' }} items={menu()} onSelect={act} placement="bottom-end" part="phone.computer.menu" />}
          >
            <Button variant="secondary" size="sm" part="phone.computer.trust" onClick={() => setAsking(true)}>
              {props.t('phone.key.trust')}
            </Button>
          </Show>
        }
        onOpen={() => (changed() ? setAsking(true) : why()?.kind === 'password' || why()?.kind === 'wrongPassword' ? setAsked(true) : open())}
        onContextMenu={(e) => {
          e.preventDefault();
          if (props.own) setRenaming(true);
        }}
      />
      <Dialog
        size="sm"
        part="phone.computer.password"
        title={props.t('phone.password.title', { name: props.row.name })}
        // the tap's answer at once, while the computer is asked (R2-12)
        description={props.t(signingIn() ? 'phone.password.signingIn' : 'phone.password.how')}
        open={asked()}
        // the field, so the keyboard comes up with it (followFocus asks the app): it opened on the dialog (R2-12)
        initialFocus={() => document.querySelector<HTMLElement>("input[data-part='phone.computer.password-input'], [data-part='phone.computer.password-input'] input")}
        onOpenChange={(o) => (o ? setAsked(true) : closePassword())}
        footer={
          <>
            <Button variant="secondary" onClick={closePassword}>
              {props.t('phone.cancel')}
            </Button>
            <Button variant="primary" loading={signingIn()} disabled={!password()} part="phone.computer.password-go" onClick={signIn}>
              {props.t('phone.password.go')}
            </Button>
          </>
        }
      >
        <Field label={props.t('phone.password.label')} {...(wrong() && { error: wrong() as string })}>
          <Input
            type="password"
            value={password()}
            autocomplete="current-password"
            autocapitalize="off"
            autocorrect={false}
            spellcheck={false}
            autofocus
            onInput={(v) => {
              setPassword(v);
              setWrong(undefined);
            }}
            onKeyDown={(e) => e.key === 'Enter' && signIn()}
            part="phone.computer.password-input"
          />
        </Field>
      </Dialog>
      <Show when={props.own}>
        <RenameDialog open={renaming()} onOpenChange={setRenaming} name={props.row.name} t={props.t} onSave={(name) => void props.deps.bridge.save({ id: props.row.id, name }).catch(() => props.deps.toast?.error(props.t('phone.computer.renameFailed')))} />
        <Dialog
          role="alertdialog"
          size="sm"
          part="phone.computer.remove-dialog"
          title={props.t('phone.computer.removeTitle', { name: props.row.name })}
          // only a computer that has answered has tasks and a wisp running there to speak of (R1-23)
          description={props.t(props.row.met ? 'phone.computer.removeHow' : 'phone.computer.removeHowNew')}
          open={removing()}
          onOpenChange={setRemoving}
          footer={
            <>
              <Button variant="secondary" onClick={() => setRemoving(false)}>
                {props.t('phone.cancel')}
              </Button>
              <Button variant="danger" part="phone.computer.remove-confirm" onClick={remove}>
                {props.t('phone.computer.removeOk')}
              </Button>
            </>
          }
        />
      </Show>
      <Show when={changed()}>
        {(c) => (
          <Dialog
            role="alertdialog"
            size="sm"
            part="phone.computer.trust-dialog"
            title={props.t('phone.key.confirmTitle', { name: props.row.name })}
            description={props.t(c().pinned ? 'phone.key.confirmPinned' : 'phone.key.confirmChanged')}
            open={asking()}
            onOpenChange={setAsking}
            footer={
              <>
                <Button variant="secondary" onClick={() => setAsking(false)}>
                  {props.t('phone.cancel')}
                </Button>
                <Button variant="danger" part="phone.computer.trust-confirm" onClick={() => trust(c().fingerprint)}>
                  {props.t('phone.key.trust')}
                </Button>
              </>
            }
          >
            <Text mono size="sm" part="phone.computer.fingerprint">
              {c().fingerprint}
            </Text>
          </Dialog>
        )}
      </Show>
    </>
  );
}

const WHY: Record<'unsupported' | 'denied' | 'notWisp', string> = { unsupported: 'phone.add.noScanner', denied: 'phone.add.denied', notWisp: 'phone.add.notWisp' };

function AddSheet(props: {
  readonly open: boolean;
  readonly onOpenChange: (open: boolean) => void;
  readonly deps: ComputersDeps;
  readonly t: T;
  readonly add: (c: NewSsh) => void;
  /** the desktop's wisp Grid QR (ADR-0161): sign in to that grid with its one-time code */
  readonly pair?: ((grid: string, code: string) => void) | undefined;
}): JSX.Element {
  const [name, setName] = createSignal('');
  const [address, setAddress] = createSignal('');
  const [error, setError] = createSignal<AddressError | undefined>();
  const [note, setNote] = createSignal<string | undefined>();
  const [scanning, setScanning] = createSignal(false);
  const layout = (): ReturnType<typeof addSheet> => addSheet(props.deps.scan);
  const reset = (): void => {
    setName('');
    setAddress('');
    setError(undefined);
    setNote(undefined);
  };
  const close = (): void => {
    props.onOpenChange(false);
    reset();
  };
  const scan = (): void => {
    const s = props.deps.scan;
    if (!s) return;
    setScanning(true); // the button's pending state while the camera opens
    s().then(
      (r) => {
        setScanning(false);
        if (!props.open) return; // the sheet was closed while the camera was up: nothing is added behind it
        const o = scanOutcome(r);
        if (o.kind === 'save') {
          close();
          props.add(o.computer);
        } else if (o.kind === 'grid' && props.pair) {
          close();
          props.pair(o.grid, o.code);
        } else if (o.kind === 'grid') setNote(props.t(WHY.notWisp));
        else if (o.kind === 'manual') setNote(props.t(WHY[o.why]));
      },
      () => {
        setScanning(false);
        setNote(props.t(WHY.unsupported));
      },
    );
  };
  const save = (): void => {
    const r = manualComputer(name(), address());
    if ('error' in r) return void setError(r.error);
    close();
    props.add(r.computer);
  };
  return (
    // a form: it opens large (as a dialog drawn as a sheet does), so Add is on screen on an iPhone SE too (R2-11)
    <Sheet title={props.t('phone.add.title')} open={props.open} onOpenChange={(o) => (o ? props.onOpenChange(true) : close())} part="phone.add" detents={['large']}>
      <Show when={layout().scan}>
        <Section title={props.t('phone.add.scanTitle')} description={props.t('phone.add.scanHow')}>
          <Button variant="primary" icon="camera" loading={scanning()} part="phone.add.scan" onClick={scan}>
            {props.t('phone.add.scan')}
          </Button>
        </Section>
      </Show>
      <Section
        title={props.t(layout().scan ? 'phone.add.manualTitle' : 'phone.add.sshTitle')}
        description={note() ?? props.t('phone.add.manualHow')}
        action={
          <Button variant={layout().primary === 'address' ? 'primary' : 'secondary'} part="phone.add.save" onClick={save}>
            {props.t('phone.add.save')}
          </Button>
        }
      >
        <Field label={props.t('phone.add.address')} hint={props.t('phone.add.addressHint')} {...(error() && { error: props.t(`phone.add.error.${error()}`) })}>
          <Input
            value={address()}
            inputMode="url"
            autocapitalize="off"
            autocorrect={false}
            spellcheck={false}
            autocomplete="off"
            placeholder={props.t('phone.add.addressPlaceholder')}
            onInput={(v) => {
              setAddress(v);
              setError(undefined);
            }}
            part="phone.add.address"
          />
        </Field>
        <Field label={props.t('phone.add.name')} hint={props.t('phone.add.nameHint')}>
          <Input value={name()} onInput={setName} part="phone.add.name" />
        </Field>
      </Section>
    </Sheet>
  );
}

export function Computers(props: { readonly client: PluginClient } & ComputersDeps): JSX.Element {
  const t: T = (k, vars) => props.client.t(k, vars);
  const seen = props.known?.();
  const [list, setList] = createSignal<readonly Computer[]>(seen ?? []);
  // whether a list has answered (or the app's last one was there): until then *No computers yet* would be a guess, and
  // it flashed on every launch before the saved computers replaced it
  const [listed, setListed] = createSignal(seen !== undefined);
  // an app with no SSH (the iPhone's, IOS-04) offers no SSH computer: Add is wisp Cloud's sign-in there
  // the native side has SSH and, where it's opt-in, *SSH computers on this phone* is on (ADR-0179 §3)
  const sshOn = useSignal(props.sshSwitch?.on ?? (() => false));
  const ssh = (): boolean => sshOffered(props.bridge, sshOn());
  const [adding, setAdding] = createSignal(props.adding === true && ssh());
  const load = (): Promise<void> =>
    props.bridge.list().then(
      (l) => void (setList(l), setListed(true)),
      () => void setListed(true),
    );
  const ready = load();
  onCleanup(props.bridge.onComputers(() => void load()));
  // wisp Cloud's accounts: the cards, the sign-in; it saves and forgets the accounts' computers through the bridge
  const cloud = props.cloud
    ? createCloudAccounts({
        cloud: props.cloud,
        bridge: props.bridge,
        list,
        setList: (fn) => setList(fn(list())),
        ready,
        reload: () => void load(),
        toast: props.toast,
        t,
        // the first sign-in on a phone that never opened a computer opens the cloud one: sign in, and it works (R1-03)
        onSignedIn: (c) => {
          const peer = peerMap(list()).get(c.id);
          if (peer) props.launcher.first({ id: c.id, peer }, () => props.narrow?.(list().length > 1 ? peer : 'all'));
        },
      })
    : undefined;
  if (cloud) {
    void cloud.refresh();
    onCleanup(props.cloud?.onResume(() => void cloud.refresh()) ?? (() => {}));
    onCleanup(() => cloud.dispose());
  }
  const known = cloud ? useSignal(() => cloud.known()) : () => new Set<string>();
  const home: PeerId = props.client.home; // the shell is run again on a switch, so this is read fresh
  const rows = (): ComputerRow[] => computerRows(list(), peerMap(list()), () => undefined, home);
  // a signed-in account's computers are in its card; the rest (an account no longer here too) are this phone's own list
  const carded = (c: Computer): boolean => c.kind === 'grid' && !!c.account && known().has(c.account);
  const mine = (): ComputerRow[] => {
    // v1's copies of an account's computers: its card has them (the launched one stays, or the current would vanish)
    const twice = shadowed(list(), known());
    const own = new Set(list().filter((c) => !carded(c)).map((c) => c.id));
    return rows().filter((r) => own.has(r.id) && !(twice.has(r.id) && !r.current));
  };
  const several = (): boolean => list().length > 1;
  const rowOf = (c: Computer): JSX.Element => <Show when={rows().find((r) => r.id === c.id)}>{(r) => <Row client={props.client} row={r()} deps={props} t={t} several={several()} />}</Show>;
  const accounts = (): boolean => known().size > 0;
  // wisp Cloud's sign-in sheet: opened by the list's last tile (signed out) or the Cloud section's Add another account
  const [cloudAdding, setCloudAdding] = createSignal<boolean | 'own'>(props.adding === true && !ssh() && props.cloud !== undefined);
  // the bar's + (and New task's Add a computer…): the SSH sheet, or wisp Cloud's sign-in where there's no SSH
  const addAny = (): void => void (ssh() ? setAdding(true) : setCloudAdding(true));
  const cloudTile = (): JSX.Element => (
    <ListRow
      part="phone.cloud.tile"
      title={t(accounts() ? 'phone.cloud.tileAnother' : 'phone.cloud.tile')}
      sub={t('phone.cloud.tileSub')}
      lead={<Icon name="plus" />}
      adds
      push
      onOpen={() => setCloudAdding(true)}
    />
  );
  const stayOn = useSignal(props.stay?.on ?? (() => false));
  const stayHere = useSignal(props.stay?.offered ?? (() => false));
  // the new computer is in the list at once; the native side's list follows (onComputers), or a refusal takes it back
  const add = (c: NewSsh): void => {
    const had = alreadySaved(list(), c);
    if (had) return void props.toast?.success(t('phone.add.already', { name: had.name }));
    const id = props.newId?.() ?? `ssh-${list().length + 1}`;
    const saved: Computer = { id, ...c };
    const before = list();
    setList([...before, saved]);
    props.bridge.save(saved).then(
      () => props.toast?.success(t('phone.add.added', { name: c.name })),
      () => {
        setList((now) => now.filter((x) => x.id !== id));
        props.toast?.error(t('phone.add.failed', { name: c.name }));
      },
    );
  };
  return (
    <>
      <TopAppBar
        kind="root"
        grouped
        title={t('phone.computers.title')}
        part="phone.computers.bar"
        // an icon in the bar (M3, HIG: `+`), its name for screen readers
        actions={
          ssh() || props.cloud
            ? [
                {
                  id: 'add',
                  label: t('phone.add.title'),
                  icon: 'plus',
                  priority: 'pin',
                  onSelect: addAny,
                  render: () => <IconButton icon="plus" label={t('phone.add.title')} onClick={addAny} part="phone.computers.add-bar" />,
                },
              ]
            : []
        }
      />
      <Scroll grow part="phone.computers" aria-label={t('phone.computers.title')}>
        {/* wisp Cloud's accounts first, each its own section (owner's pick B, 2026-12-03); it also holds the sign-in sheet, so the empty screen's link opens it */}
        <Show when={props.cloud && cloud}>{(deps) => <Cloud t={t} deps={props.cloud as CloudDeps} cloud={deps() as CloudAccounts} list={list} row={rowOf} adding={cloudAdding} setAdding={setCloudAdding} />}</Show>
        {/* R2-15: the cloud tile is wisp Cloud's own section, right under its accounts, whatever else is saved (it sat
            last in Over SSH once an SSH computer was) */}
        <Show when={cloud && (accounts() || mine().length > 0)}>
          <Section segmented title={t('phone.cloud.title')} part="phone.cloud.add">
            {cloudTile()}
          </Section>
        </Show>
        <Show
          when={mine().length > 0 || accounts()}
          fallback={
            <Show when={listed()}>
              <Show
                when={cloud}
                fallback={
                  <EmptyState
                    icon="laptop"
                    title={t('phone.computers.empty')}
                    {...(ssh() && {
                      action: (
                        <Button variant="primary" icon="plus" part="phone.computers.add" onClick={() => setAdding(true)}>
                          {t('phone.add.title')}
                        </Button>
                      ),
                    })}
                  >
                    {t('phone.computers.emptyHow')}
                  </EmptyState>
                }
              >
                {(c) => (
                  // a new phone leads with wisp Cloud, the path that needs nothing else (R1-18): its providers full width,
                  // a computer that already runs wisp second
                  <EmptyState
                    icon="cloud"
                    title={t('phone.computers.start')}
                    wide
                    action={
                      <Stack gap="4" align="stretch" part="phone.computers.empty.acts">
                        <For each={providersFor(props.cloud?.look ?? 'android')}>
                          {(p, i) => (
                            <Button variant={i() === 0 ? 'primary' : 'outline'} fill {...(p !== 'google' && { icon: p })} part={`phone.computers.${p}`} onClick={() => void c().begin(DEFAULT_GRID, p)}>
                              {t('phone.cloud.continue', { provider: LABEL[p] })}
                            </Button>
                          )}
                        </For>
                        {/* your own Grid, as the sign-in sheet offers it: with SSH on, the bar's + opens the SSH sheet, so
                            this was the only way to a grid of your own while signed out */}
                        <Button variant="link" part="phone.computers.own" onClick={() => setCloudAdding('own')}>
                          {t('phone.cloud.own')}
                        </Button>
                        <Show when={ssh()}>
                          <Button variant="link" part="phone.computers.add" onClick={() => setAdding(true)}>
                            {t('phone.computers.addOwn')}
                          </Button>
                        </Show>
                      </Stack>
                    }
                  >
                    {t('phone.computers.startHow')}
                  </EmptyState>
                )}
              </Show>
            </Show>
          }
        >
          {/* the rest: the computers this phone saved itself (SSH; v1's own when signed out) */}
          <Show when={mine().length > 0}>
            <Section segmented title={t(mine().every((r) => r.via === 'ssh') ? 'phone.computers.ssh' : accounts() ? 'phone.computers.saved' : 'phone.computers.onPhone')} part="phone.computers.own">
              <For each={mine()}>{(row) => <Row client={props.client} row={row} deps={props} t={t} several={several()} own />}</For>
            </Section>
          </Show>
        </Show>
        <Show when={props.bridge.sshSwitch && props.sshSwitch}>
          {(sw) => (
            <SettingsGroup title={t('phone.ssh.section')}>
              <SettingsRow
                part="phone.ssh"
                title={t('phone.ssh.title')}
                description={t('phone.ssh.help')}
                control={<Switch aria-label={t('phone.ssh.title')} checked={sshOn()} onChange={(on) => sw().set(on)} part="phone.ssh.switch" />}
              />
            </SettingsGroup>
          )}
        </Show>
        <Show when={ssh() && props.stay && stayHere() && needsStay(list())}>
          {/* a setting, drawn as one: its help wraps under the title (a list row's one-line sub cut it at "so you …") */}
          <SettingsGroup title={t('phone.stay.section')}>
            <SettingsRow
              part="phone.stay"
              title={t('phone.stay.title')}
              description={t('phone.stay.help')}
              control={<Switch aria-label={t('phone.stay.title')} checked={stayOn()} onChange={(on) => props.stay?.set(on)} part="phone.stay.switch" />}
            />
          </SettingsGroup>
        </Show>
      </Scroll>
      <AddSheet open={adding()} onOpenChange={setAdding} deps={props} t={t} add={add} pair={cloud ? (grid, code) => void cloud.pair(grid, code) : undefined} />
    </>
  );
}

export default Computers;
