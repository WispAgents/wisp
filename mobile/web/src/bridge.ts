// The Android app's native side, as the bundle sees it: the WispSsh Capacitor plugin
// (mobile/android/.../WispSshPlugin.java). Computers are kept on the device (Computers.java), each
// reached by id: an SSH one through its own sshj tunnel (Reach.java), a grid one straight over
// HTTPS with its device token. Tokens (device tokens, computer tokens) and keys live in the Android
// Keystore (ADR-0065 §2): a saved Computer never carries one; save() hands a new grid computer's token
// down once, and only connect's Reached brings a token back, per connect, never to web storage.
// Typed structurally against the global Capacitor injects into the
// WebView, so this package has no @capacitor/core dependency.

/** A computer saved on this phone. `peer` is its wisp's peer id once learnt from a welcome. */
export type Computer = SshComputer | GridComputer;

interface Saved {
  readonly id: string;
  readonly name: string;
  readonly peer?: string;
  /** a push channel is paired for it: the foreground service isn't needed for its alerts (ADR-0065 §3.6) */
  readonly push?: boolean;
}
export interface SshComputer extends Saved {
  readonly kind: 'ssh';
  /** `you@host` or `you@host:2222` */
  readonly target: string;
  readonly sshPort?: number;
  /** wisp's port there; the phone's end may differ (Reach picks a free one) */
  readonly port?: number;
  readonly keyId?: string;
  /** a custom start command; '' runs the wisp binary the bootstrap installs */
  readonly command?: string;
  /** the host key pinned from the desktop's QR code (`SHA256:…`): no other key is accepted, even the first time */
  readonly fingerprint?: string;
}
export interface GridComputer extends Saved {
  readonly kind: 'grid';
  /** its wisp's own address: https://<handle>.<grid>, or <name>--<handle>.<grid> for your computer */
  readonly url: string;
  readonly grid?: string;
  /** set for one of your computers on the grid (it can't be woken from here) */
  readonly computer?: string;
  /** the wisp Cloud account it came with (`<grid>#<handle>`, cloud.ts): its card on the Computers screen */
  readonly account?: string;
}

/**
 * What save() adds: a grid computer comes with the device token from the grid's sign-in (RFC 8628),
 * which goes straight into the Keystore. It is never read back (list() has none).
 */
export type NewComputer = SshComputer | (GridComputer & { readonly token: string });

/** Fields merged into a saved computer. `token` (a renewed device token) is write-only, as above. */
export interface ComputerPatch {
  readonly id: string;
  readonly peer?: string;
  readonly name?: string;
  readonly token?: string;
  readonly push?: boolean;
}

/** How to reach a computer now. A tunnel may come back on another port: ask on every connect. */
export type Reached =
  | { readonly kind: 'ssh'; readonly port: number; readonly token: string; readonly name: string; readonly peer?: string }
  | { readonly kind: 'grid'; readonly base: string; readonly token: string; readonly name: string; readonly peer?: string };

export type TunnelState = 'connecting' | 'ready' | 'failed' | 'idle';
export interface TunnelEvent {
  readonly id: string;
  readonly state: TunnelState;
  /** the `@@wisp …` line that moved it ('' when stopped) */
  readonly line: string;
}

export interface NativeBridge {
  /** whether this app reaches computers over SSH (the Android app's sshj tunnels). false: it has none (the iPhone app,
   *  whose native side lists no `trustHostKey`), so the page offers no SSH computer and no *Stay connected* (IOS-04).
   *  Absent (a fake, the preview): yes. */
  readonly ssh?: boolean;
  /** added 2026-12-06 (additive, ADR-0179 §3): the native side lists `setSshEnabled`, so SSH there is opt-in
   *  (*SSH computers on this phone*, off until turned on; the iPhone app while it's new). Absent: SSH is always on. */
  readonly sshSwitch?: boolean;
  /** that switch, where `sshSwitch` */
  sshEnabled?(): Promise<boolean>;
  /** turns it on or off; answers the switch */
  setSshEnabled?(on: boolean): Promise<boolean>;
  /** added 2026-12-06 (additive, ADR-0179 §1.2): the OpenSSH line of the key this phone signs in to `id` with
   *  (`ssh-ed25519 AAAA… wisp-phone`), for *Copy this phone's key* into `~/.ssh/authorized_keys` there */
  publicKey?(id: string): Promise<string>;
  /** the saved computers, never with a token */
  list(): Promise<readonly Computer[]>;
  /** adds one, or merges the fields given into the saved one (a learnt peer id, a renewed token) */
  save(computer: NewComputer | ComputerPatch): Promise<void>;
  forget(id: string): Promise<void>;
  /** opens (or reuses) the way to it; rejects with why it can't (SSH refused, the script failed) */
  connect(id: string, opts?: { readonly password?: string }): Promise<Reached>;
  disconnect(id: string): Promise<void>;
  /** added 2026-12-09 (additive, ADR-0199): the open SSH tunnel to `id` also forwards `port` there (a My Stuff app);
   *  answers the port on this phone (the same one when it's free, so the app keeps its storage). Absent: an older
   *  native side, which forwards wisp's port only. */
  forward?(id: string, port: number): Promise<number>;
  /**
   * *Trust the new key*, after the page's confirmation: keeps the fingerprint the last refused connect
   * showed (`hostKeyRefused`), and replaces a QR pin. Rejects for any other fingerprint.
   */
  trustHostKey(id: string, fingerprint: string): Promise<void>;
  /** Settings → Phone → *Stay connected* (off by default): the foreground service may hold SSH computers without push. Answers the switch. */
  setStayConnected(on: boolean): Promise<boolean>;
  /** sends the app behind (Back with nothing left to close); its tunnels stay */
  leave(): Promise<void>;
  onTunnel(fn: (e: TunnelEvent) => void): () => void;
  /** the saved list changed (added, forgotten, a peer id learnt) */
  onComputers(fn: () => void): () => void;
  /** Android's Back. While anything listens, the app no longer handles it itself */
  onBack(fn: () => void): () => void;
  /** a notification the bundle posted was tapped: its `extra` (a navigation Target) */
  onOpen(fn: (target: unknown) => void): () => void;
}

type Handle = { remove(): unknown };
/** The part of `window.Capacitor` (its native bridge) used here. */
export interface CapacitorLike {
  isNativePlatform?(): boolean;
  nativePromise?(plugin: string, method: string, args?: object): Promise<unknown>;
  addListener?(plugin: string, event: string, fn: (data: unknown) => void): Handle | Promise<Handle>;
  Plugins?: Record<string, Record<string, ((args?: unknown) => Promise<unknown>) | undefined> | undefined>;
  /** what the native side has (Capacitor's JSExport writes it before any page script): each plugin's methods */
  PluginHeaders?: readonly { readonly name: string; readonly methods?: readonly { readonly name: string }[] }[];
}

export const PLUGIN = 'WispSsh';

// The two refusals HostTrust.java says, in the key exchange before anything is sent.
const CHANGED = 'This computer’s key changed: it is now ';
const NOT_PINNED = 'This computer’s key isn’t the one its QR code showed: it is now ';

/** A refused host key in a connect's rejection (or a tunnel line): the new fingerprint, for *Trust the new key*. */
export function hostKeyRefused(message: string): { readonly fingerprint: string; readonly pinned: boolean } | undefined {
  const m = message.replace(/^@@wisp fail ssh /, '');
  for (const [p, pinned] of [[CHANGED, false], [NOT_PINNED, true]] as const) {
    if (m.startsWith(p) && m.endsWith('.')) return { fingerprint: m.slice(p.length, -1), pinned };
  }
  return undefined;
}

/**
 * Why an SSH connect failed, in the words the row shows (`phone.why.<kind>`), from Tunnel.java's message:
 * `password` (the phone's key was refused and no password was tried: ask for it once), `wrongPassword` (refused with
 * the password too), `noHost`, `refused`, `unreachable` (no route, timed out), `keyChanged` (Trust the new key), or
 * `other` (anything else: its own words are shown).
 */
export type SshFailure = 'password' | 'wrongPassword' | 'noHost' | 'refused' | 'unreachable' | 'keyChanged' | 'other';

export function sshFailure(message: string): SshFailure {
  const m = message.replace(/^@@wisp fail \S+ /, '');
  if (hostKeyRefused(m)) return 'keyChanged';
  if (m.startsWith('Authentication failed:')) return m.includes('and the password') ? 'wrongPassword' : 'password';
  if (m.startsWith('Couldn’t resolve ')) return 'noHost';
  if (m.startsWith('Connection refused by ')) return 'refused';
  if (m.startsWith('Timed out reaching ') || m.endsWith(' is unreachable from this phone.')) return 'unreachable';
  return 'other';
}

const record = (v: unknown): Record<string, unknown> => (v && typeof v === 'object' ? (v as Record<string, unknown>) : {});
const str = (v: unknown): string => (typeof v === 'string' ? v : '');

function computerOf(v: unknown): Computer | undefined {
  const o = record(v);
  const id = str(o['id']);
  if (!id) return undefined;
  // a token is never taken from the list, even if a native side sent one
  const base = { id, name: str(o['name']) || id, ...(str(o['peer']) && { peer: str(o['peer']) }), ...(o['push'] === true && { push: true }) };
  if (o['kind'] === 'grid')
    return { ...base, kind: 'grid', url: str(o['url']), ...(str(o['grid']) && { grid: str(o['grid']) }), ...(str(o['computer']) && { computer: str(o['computer']) }), ...(str(o['account']) && { account: str(o['account']) }) };
  if (o['kind'] !== 'ssh') return undefined; // a kind this app doesn't know: left alone
  const num = (k: string): object => (typeof o[k] === 'number' ? { [k]: o[k] } : {});
  return { ...base, kind: 'ssh', target: str(o['target']), ...num('sshPort'), ...num('port'), ...(str(o['keyId']) && { keyId: str(o['keyId']) }), ...(str(o['command']) && { command: str(o['command']) }), ...(str(o['fingerprint']) && { fingerprint: str(o['fingerprint']) }) };
}

function reachedOf(v: unknown): Reached {
  const o = record(v);
  const common = { token: str(o['token']), name: str(o['name']), ...(str(o['peer']) && { peer: str(o['peer']) }) };
  if (o['kind'] === 'grid') return { kind: 'grid', base: str(o['base']).replace(/\/+$/, ''), ...common };
  const port = o['port'];
  if (typeof port !== 'number' || port <= 0) throw new Error('the tunnel gave no port');
  return { kind: 'ssh', port, ...common };
}

/** The bridge over Capacitor's injected global (window.Capacitor). */
export function capacitorBridge(cap: CapacitorLike | undefined): NativeBridge {
  // what the native side lists (Capacitor's PluginHeaders); none (a preview): every method
  const header = cap?.PluginHeaders?.find((h) => h.name === PLUGIN);
  const has = (method: string): boolean => !cap?.PluginHeaders || (header?.methods ?? []).some((m) => m.name === method);
  const call = async (method: string, args: object = {}): Promise<unknown> => {
    if (!cap?.nativePromise) throw new Error(`${PLUGIN}.${method}: not in the Android app`);
    // a method this app's native side doesn't have: Capacitor iOS never answers such a call, so it's refused here
    // rather than left pending for good (the iPhone app's Stay connected, IOS-04)
    if (!has(method)) throw new Error(`${PLUGIN}.${method}: not in this app`);
    return cap.nativePromise(PLUGIN, method, args);
  };
  const on = (event: string, fn: (data: unknown) => void): (() => void) => {
    const h = cap?.addListener?.(PLUGIN, event, fn);
    return () => void Promise.resolve(h).then((x) => x?.remove());
  };
  return {
    ssh: has('trustHostKey'),
    sshSwitch: has('setSshEnabled') && !!cap?.PluginHeaders,
    sshEnabled: async () => record(await call('getSshEnabled'))['on'] === true,
    setSshEnabled: async (on) => record(await call('setSshEnabled', { on }))['on'] === true,
    publicKey: async (id) => {
      const k = str(record(await call('publicKey', { id }))['publicKey']);
      if (!k) throw new Error('no key');
      return k;
    },
    list: async () => {
      const raw = record(await call('list'))['computers'];
      return (Array.isArray(raw) ? raw : []).map(computerOf).filter((c): c is Computer => c !== undefined);
    },
    save: async (computer) => void (await call('saveComputer', { computer })),
    forget: async (id) => void (await call('forgetComputer', { id })),
    connect: async (id, opts = {}) => reachedOf(await call('connect', { id, ...opts })),
    disconnect: async (id) => void (await call('disconnect', { id })),
    ...(has('forward') && {
      forward: async (id: string, port: number) => {
        const p = Number(record(await call('forward', { id, port }))['port']);
        if (!Number.isInteger(p) || p <= 0) throw new Error('The tunnel didn’t open that port.');
        return p;
      },
    }),
    trustHostKey: async (id, fingerprint) => void (await call('trustHostKey', { id, fingerprint })),
    setStayConnected: async (on) => record(await call('setStayConnected', { on }))['on'] === true,
    leave: async () => void (await call('leave')),
    onTunnel: (fn) =>
      on('tunnel', (d) => {
        const o = record(d);
        fn({ id: str(o['id']), state: str(o['state']) as TunnelState, line: str(o['line']) });
      }),
    onComputers: (fn) => on('computers', () => fn()),
    onBack: (fn) => on('back', () => fn()),
    onOpen: (fn) =>
      on('open', (d) => {
        const t = str(record(d)['target']);
        try {
          fn(JSON.parse(t));
        } catch {
          // not one of ours: nothing to open
        }
      }),
  };
}

/**
 * Fills `Capacitor.Plugins` for the native plugins the shell's androidPlatform calls (WispSsh,
 * LocalNotifications): without @capacitor/core's registerPlugin that map stays empty. Only the methods the native side
 * lists (`PluginHeaders`) are there, so a seam this app's Java lacks reads as absent, never as a call that fails
 * after the button was shown (Scan the code on an app with no scanner); without headers (a preview), every name.
 */
export function exposePlugins(cap: CapacitorLike | undefined, names: readonly string[] = [PLUGIN, 'LocalNotifications']): void {
  const native = cap?.nativePromise;
  if (!cap || !native) return;
  const plugins = (cap.Plugins ??= {});
  for (const name of names) {
    if (plugins[name]) continue;
    const header = cap.PluginHeaders ? cap.PluginHeaders.find((h) => h.name === name) : undefined;
    if (cap.PluginHeaders && !header) continue; // not in this build
    const has = header ? new Set((header.methods ?? []).map((m) => m.name)) : undefined;
    plugins[name] = new Proxy({} as Record<string, (args?: unknown) => Promise<unknown>>, {
      get: (_, method) => (typeof method === 'string' && (!has || has.has(method)) ? (args?: unknown) => native.call(cap, name, method, record(args)) : undefined),
    });
  }
}
