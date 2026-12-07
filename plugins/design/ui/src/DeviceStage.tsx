// A device in the Design stage (ADR-0188): what the stage shows when the target menu picks a simulator instead of the
// task's app. wisp.devices does the work through its commands (devices.*); this is its face: the target menu, the
// device's bar (Home, Rotate, More: appearance, location, a test push, a permission, a link), its live screen
// (touches, keys, the wheel), and Pin, Area and Shot on it as notes like the page's. Devices is off by default
// (Settings → General → Devices): off, the target menu isn't there and the stage is the app's alone.
import { createEffect, createMemo, createSignal, onCleanup, Show, untrack, type JSX } from 'solid-js';
import { computed, entityKey, type EntityKey, type PluginClient, type SettingRow } from '@wisp/client';
import { useShell } from '@wisp/shell';
import { Button, DeviceScreen, Dialog, EmptyState, Field, IconButton, Input, Menu, Select, TextArea, useSignal, type DeviceMark, type MenuEntry } from '@wisp/ui';
import {
  deviceApps,
  deviceBoot,
  deviceControl,
  deviceInput,
  deviceList,
  deviceOpen,
  deviceShow,
  deviceUi,
  type AxNode,
  type DeviceApp,
  type DeviceControlArgs,
  type DeviceInfo,
  type DeviceInputArgs,
  type DeviceList,
  type DeviceOpened,
} from './commands.ts';
import { axScreen, deviceMarks, deviceNote, deviceWhere, screenTurnOf, type DeviceNoteSeen } from './device.ts';
import { canDecode, play, type Player } from './h264.ts';
import { t } from './i18n.ts';
import './i18n/lazy.ts';
import { bare } from './row.ts';
import { DEVICES_SETTING } from './device-setting.ts';

export { DEVICES_SETTING };
/** The stage's own app, in the target menu. */
export const APP_TARGET = 'app';

const SERVICES = ['photos', 'location', 'camera', 'microphone', 'contacts', 'calendar', 'reminders', 'media-library', 'motion', 'all'] as const;
/** what the Permissions dialog offers on Android (wisp.devices maps each to its Android permissions) */
const ANDROID_SERVICES = ['camera', 'microphone', 'location', 'contacts', 'photos', 'calendar', 'notifications', 'motion'] as const;
const PUSH_SAMPLE = '{\n  "aps": {\n    "alert": { "title": "Hello", "body": "A test push from wisp" },\n    "sound": "default"\n  }\n}';

/** Devices is on (unset: off, its declared default). */
export const devicesOn = (client: PluginClient) => {
  const row = client.entities.row<SettingRow>('setting', entityKey(client.home, DEVICES_SETTING));
  return computed(() => row()?.value === true);
};

// the target each task's stage last showed, while wisp is open (a device per task, the app by default)
const targets = new Map<string, string>();

export interface DeviceStageApi {
  /** a device is shown (not the app) */
  readonly active: () => boolean;
  readonly target: () => JSX.Element | undefined;
  readonly bar: () => JSX.Element | undefined;
  readonly screen: () => JSX.Element | undefined;
  /** Pin or Area made a mark on the screen, or Shot was pressed: the note's message (model.ts pinOf) and its app */
  readonly shot: () => void;
}

export interface DeviceStageOpts {
  readonly client: PluginClient;
  readonly task: EntityKey;
  /** the stage is on this computer (the devices are its) */
  readonly here: boolean;
  readonly tool: () => 'pin' | 'area' | 'draw' | undefined;
  /** the device the task's row says its stage shows (picked in any window, or by its agent), and the count of picks */
  readonly shown: () => { readonly id: string; readonly seq: number } | undefined;
  /** a note's message for the stage to add, with where it was made */
  readonly onNote: (msg: Record<string, unknown>, app: string) => void;
  /** the task's notes with their state now: the ones made on the device on screen are drawn over it */
  readonly notes: () => readonly DeviceNoteSeen[];
}

export function useDeviceStage(o: DeviceStageOpts): DeviceStageApi {
  const shell = useShell();
  const c = o.client;
  const key = o.task;
  const on = useSignal(devicesOn(c));
  const [list, setList] = createSignal<DeviceList | undefined>();
  const [loading, setLoading] = createSignal(false);
  const [target, setTarget] = createSignal(o.shown()?.id || targets.get(String(key)) || APP_TARGET);
  const [opened, setOpened] = createSignal<DeviceOpened | undefined>();
  const [phase, setPhase] = createSignal<'idle' | 'booting' | 'opening' | 'live' | 'failed'>('idle');
  const [why, setWhy] = createSignal<string | undefined>();
  const [turn, setTurn] = createSignal(0);
  const [dialog, setDialog] = createSignal<'location' | 'push' | 'permission' | 'url' | undefined>();
  // what the screen is drawn on: the stream's image (iOS) or the canvas the decoder paints (Android)
  let img: HTMLImageElement | HTMLCanvasElement | undefined;
  let player: Player | undefined;
  const stopPlayer = (): void => {
    player?.stop();
    player = undefined;
  };
  onCleanup(stopPlayer);
  /** the frame's pixels as it is now (0 until the first frame) */
  const frame = (): { w: number; h: number } =>
    img instanceof HTMLImageElement ? { w: img.naturalWidth, h: img.naturalHeight } : { w: img?.width ?? 0, h: img?.height ?? 0 };

  const device = createMemo((): DeviceInfo | undefined => list()?.devices.find((d) => d.id === target()));
  const active = (): boolean => o.here && on() && target() !== APP_TARGET;
  const err = (e: unknown): string => (e instanceof Error ? e.message : String(e));
  // one toast for a run of failures: dragging on a device that went away failed every move, each with its own toast
  let lastFail = { text: '', at: 0 };
  const fail = (e: unknown): void => {
    const text = err(e);
    const now = Date.now();
    if (text === lastFail.text && now - lastFail.at < 4000) return;
    lastFail = { text, at: now };
    void shell.toast.error(text);
  };

  const load = (): Promise<DeviceList | undefined> => {
    setLoading(true);
    return c.run(deviceList, { key }).then(
      (l) => (setList(l), setLoading(false), l),
      (e: unknown) => (setLoading(false), fail(e), undefined),
    );
  };
  const open = async (id: string): Promise<void> => {
    stopPlayer();
    setOpened(undefined);
    setWhy(undefined);
    const l = list() ?? (await load());
    const d = l?.devices.find((x) => x.id === id);
    try {
      if (d && d.power !== 'booted') {
        setPhase('booting');
        await c.run(deviceBoot, { key, id });
        void load();
      }
      setPhase('opening');
      const r = await c.run(deviceOpen, { key, id });
      if (target() !== id) return;
      if (r.codec === 'h264' && !canDecode()) throw new Error(t('design.device.noDecoder'));
      setOpened(r);
      setTurn(Number.isFinite(r.turn) ? r.turn : 0);
      setPhase('live');
    } catch (e) {
      if (target() !== id) return;
      setWhy(err(e));
      setPhase('failed');
    }
  };
  const show = (id: string): void => {
    if (id === target()) return;
    if (id === APP_TARGET) stopPlayer();
    targets.set(String(key), id);
    setTarget(id);
    if (id !== APP_TARGET) void open(id);
  };
  // a pick here goes on the task's row too: another window, a reload and the agent see it
  const pick = (id: string): void => {
    show(id);
    void c.run(deviceShow, { key, session: bare(String(key)), id: id === APP_TARGET ? '' : id }).catch(() => undefined);
  };
  // a pick made elsewhere (another window, the agent's `wisp_device show`): followed once per new pick
  let seen = `${o.shown()?.id ?? ''}#${o.shown()?.seq ?? 0}`;
  createEffect(() => {
    const s = o.shown();
    const k = `${s?.id ?? ''}#${s?.seq ?? 0}`;
    if (!s || k === seen) return;
    seen = k;
    untrack(() => show(s.id || APP_TARGET));
  });
  // the list is there before the menu opens (Devices on, this computer's stage); the menu reads it again each time
  createEffect(() => o.here && on() && untrack(() => list() === undefined && !loading()) && void load());
  // a device picked before (this task, this run of wisp): shown again
  if (target() !== APP_TARGET && o.here) void open(target());

  const id = (): string => target();
  // inputs go one after another, in the order they were made: a fast typist's keys would otherwise race each other
  let queue: Promise<unknown> = Promise.resolve();
  // typing gathers while the call before it is out: the keys typed meanwhile go in one call, not one each. Any other
  // input closes the batch, so a Backspace between letters stays between them.
  let batch: { value: string } | undefined;
  let moving: { a: DeviceInputArgs } | undefined;
  const input = (a: DeviceInputArgs): void => {
    if (a.kind === 'text') {
      if (batch) return void (batch.value += a.value ?? '');
      const b = { value: a.value ?? '' };
      batch = b;
      queue = queue
        .then(() => {
          if (batch === b) batch = undefined;
          return c.run(deviceInput, { key, id: a.id, kind: 'text', value: b.value });
        })
        .catch(fail);
      return;
    }
    batch = undefined;
    // a drag's moves: one not sent yet takes the newer place instead of queueing behind it
    if (a.kind === 'touch' && a.phase === 'move') {
      if (moving) return void (moving.a = a);
      const m = { a };
      moving = m;
      queue = queue
        .then(() => {
          if (moving === m) moving = undefined;
          return c.run(deviceInput, { key, ...m.a });
        })
        .catch(fail);
      return;
    }
    moving = undefined;
    queue = queue.then(() => c.run(deviceInput, { key, ...a })).catch(fail);
  };
  const control = (a: Omit<DeviceControlArgs, 'id'>): Promise<boolean> =>
    c.run(deviceControl, { key, id: id(), ...a }).then(
      () => true,
      (e: unknown) => (fail(e), false),
    );
  const android = (): boolean => device()?.platform === 'android' || opened()?.codec === 'h264';
  const rotate = (): void => {
    // Android turns itself and streams the turned screen: nothing to turn here
    if (android()) return void control({ action: 'rotate' });
    // the frame turns as soon as it's asked; the device follows a moment later
    const next: Record<number, [string, number]> = { 0: ['landscape_left', 90], 90: ['portrait_upside_down', 180], 180: ['landscape_right', -90], [-90]: ['portrait', 0] };
    const [orientation, deg] = next[turn()] ?? ['portrait', 0];
    setTurn(deg);
    void control({ action: 'rotate', value: orientation });
  };

  // ---- notes on the device ----
  const tree = (): Promise<readonly AxNode[] | undefined> => c.run(deviceUi, { key, id: id() }).catch(() => undefined);
  /** what's on screen now, as seen, with the mark drawn on it: a PNG data URL (≤ 1000 px), or nothing */
  const capture = (mark?: DeviceMark): string | undefined => {
    const { w, h } = frame();
    if (!img || w === 0) return undefined;
    const side = Math.abs(turn()) === 90;
    const sw = side ? h : w;
    const sh = side ? w : h;
    const k = Math.min(1, 1000 / Math.max(sw, sh));
    const cv = document.createElement('canvas');
    cv.width = Math.round(sw * k);
    cv.height = Math.round(sh * k);
    const g = cv.getContext('2d');
    if (!g) return undefined;
    try {
      g.translate(cv.width / 2, cv.height / 2);
      g.rotate((turn() * Math.PI) / 180);
      g.drawImage(img, (-w * k) / 2, (-h * k) / 2, w * k, h * k);
      g.setTransform(1, 0, 0, 1, 0, 0);
      if (mark) {
        const accent = getComputedStyle(document.documentElement).getPropertyValue('--accent').trim() || '#e5484d';
        g.strokeStyle = accent;
        g.fillStyle = accent;
        g.lineWidth = 3;
        if (mark.kind === 'area') g.strokeRect(mark.x * cv.width, mark.y * cv.height, mark.w * cv.width, mark.h * cv.height);
        else {
          g.beginPath();
          g.arc(mark.x * cv.width, mark.y * cv.height, 9, 0, Math.PI * 2);
          g.fill();
        }
      }
      return cv.toDataURL('image/png');
    } catch {
      // a frame the page may not read: the note goes without its picture
      return undefined;
    }
  };
  const app = (): string => {
    const d = device();
    return d ? `${deviceWhere(d)} ${d.kind}` : '';
  };
  // the screen holds still while Pin or Area is on (touches don't go): its tree, read once then, names what's marked at
  // once, so the note is in the moment the mark is made. It's dropped whenever the screen may have changed (the tool
  // off and on again, a turn): a mark made before the new one is in reads the tree then, never an old screen's (a pin
  // made just after a Rotate named the element the upright screen had there)
  const [axTree, setAxTree] = createSignal<readonly AxNode[] | undefined>();
  let reads = 0;
  createEffect(() => {
    const tl = o.tool();
    turn();
    setAxTree(undefined);
    const mine = ++reads;
    if (!active() || phase() !== 'live' || (tl !== 'pin' && tl !== 'area')) return;
    void tree().then((x) => mine === reads && setAxTree(x));
  });
  /** the screen's size as seen when there's no tree: iOS's frame pixels at 3× (points), Android's pixels */
  const seenPoints = (): { width: number; height: number } => {
    const w = frame().w || opened()?.width || 1170;
    const h = frame().h || opened()?.height || 2532;
    const k = android() ? 1 : 3;
    return Math.abs(turn()) === 90 ? { width: h / k, height: w / k } : { width: w / k, height: h / k };
  };
  // the notes made on this device, held as it is now, drawn where they were made
  const marks = createMemo(() => {
    const d = device();
    return d && phase() === 'live' ? deviceMarks(o.notes(), deviceWhere(d), turn(), seenPoints()) : [];
  });
  const note = async (kind: 'pin' | 'area' | 'shot', mark: DeviceMark | undefined): Promise<void> => {
    const d = device();
    if (!d) return;
    const shot = capture(mark);
    const ax = kind === 'shot' ? undefined : (axTree() ?? (await tree()));
    const m = mark ?? { kind: 'area' as const, x: 0, y: 0, w: 1, h: 1 };
    const seen = seenPoints();
    const screen = axScreen(ax);
    o.onNote(deviceNote(kind, m, screen ?? seen, ax, d, shot, turn(), kind === 'shot' ? 0 : screenTurnOf(d, turn(), screen, seen)), app());
  };

  const targetMenu = (): JSX.Element | undefined => {
    if (!o.here || !on()) return undefined;
    const l = list();
    const d = device();
    const entry = (x: DeviceInfo): MenuEntry => ({
      value: x.id,
      label: x.name,
      hint: x.power === 'booted' ? x.os : `${x.os} · ${t('design.device.off')}`,
      icon: x.platform === 'ios' ? 'apple' : 'android',
      checked: x.id === target(),
    });
    // the ones that are on first (an emulator that's running was last, under every simulator that's off)
    const on_ = (l?.devices ?? []).filter((x) => x.power !== 'shutdown');
    const off = (l?.devices ?? []).filter((x) => x.power === 'shutdown');
    const items: MenuEntry[] = [
      { value: APP_TARGET, label: t('design.device.app'), icon: 'web', checked: target() === APP_TARGET },
      { kind: 'separator' },
      ...on_.map(entry),
      ...(on_.length > 0 && off.length > 0 ? [{ kind: 'separator' as const }] : []),
      ...off.map(entry),
      ...(l && l.devices.length === 0 ? [{ value: '-hint', label: l.hints[0] ?? t('design.device.none'), icon: 'warn' as const, disabled: true }] : []),
      ...(!l ? [{ value: '-loading', label: t('design.device.loading'), icon: 'clock' as const, disabled: true }] : []),
    ];
    return (
      <Menu
        part="design.stage.target"
        trigger={{ label: target() === APP_TARGET ? t('design.device.app') : (d?.name ?? t('design.device.device')), icon: target() === APP_TARGET ? 'web' : 'phone', variant: 'ghost', size: 'sm' }}
        title={t('design.device.target')}
        items={items}
        onWarm={() => !loading() && void load()}
        onSelect={(v) => !v.startsWith('-') && pick(v)}
        placement="bottom-start"
      />
    );
  };

  const more = (): MenuEntry[] => [
    { value: 'light', label: t('design.device.light'), icon: 'sun' },
    { value: 'dark', label: t('design.device.dark'), icon: 'moon' },
    { kind: 'separator' },
    { value: 'location', label: t('design.device.location'), icon: 'target' },
    { value: 'push', label: t('design.device.push'), icon: 'bell' },
    { value: 'permission', label: t('design.device.permission'), icon: 'settings' },
    { value: 'url', label: t('design.device.url'), icon: 'external' },
  ];
  const bar = (): JSX.Element | undefined =>
    active() ? (
      <>
        <Show when={android()}>
          <IconButton icon="back" size="sm" label={t('design.device.back')} disabled={phase() !== 'live'} onClick={() => void control({ action: 'back' })} />
        </Show>
        <IconButton icon="grid" size="sm" label={t('design.device.home')} disabled={phase() !== 'live'} onClick={() => void control({ action: 'home' })} />
        <IconButton icon="rotate" size="sm" label={t('design.device.rotate')} disabled={phase() !== 'live'} onClick={rotate} />
        <Menu
          part="design.stage.device"
          trigger={{ label: t('design.device.more'), icon: 'menu', variant: 'ghost', size: 'sm' }}
          title={t('design.device.more')}
          items={more()}
          onSelect={(v) => {
            if (v === 'light' || v === 'dark') void control({ action: 'appearance', value: v });
            else setDialog(v as 'location' | 'push' | 'permission' | 'url');
          }}
          placement="bottom-end"
        />
        <Dialogs which={dialog()} onClose={() => setDialog(undefined)} client={c} task={key} id={id()} android={android()} control={control} />
      </>
    ) : undefined;

  const screen = (): JSX.Element | undefined => {
    if (!active()) return undefined;
    const r = opened();
    const d = device();
    return (
      <Show
        when={phase() === 'live' && r}
        fallback={
          <EmptyState
            icon={phase() === 'failed' ? 'warn' : 'phone'}
            title={phase() === 'failed' ? t('design.device.failed') : phase() === 'booting' ? t('design.device.booting') : t('design.device.opening')}
            {...(phase() === 'failed' && why() !== undefined && { description: why() })}
            compact
          />
        }
      >
        {(live) => (
          <DeviceScreen
            src={live().stream}
            surface={live().codec === 'h264' ? 'canvas' : 'image'}
            onCanvas={(cv) => {
              img = cv;
              stopPlayer();
              player = play(
                live().stream,
                cv,
                (w, h) => setOpened((cur) => (cur && (cur.width !== w || cur.height !== h) ? { ...cur, width: w, height: h } : cur)),
                (why) => (setWhy(why), setPhase('failed')),
              );
            }}
            width={live().width}
            height={live().height}
            turn={turn()}
            marks={marks()}
            tool={o.tool() === 'pin' || o.tool() === 'area' ? (o.tool() as 'pin' | 'area') : undefined}
            label={t('design.device.screen', { name: d?.name ?? '' })}
            onImage={(el) => (img = el)}
            onError={() => (setWhy(t('design.device.noStream')), setPhase('failed'))}
            onTouch={(phase, x, y) => input({ id: id(), kind: 'touch', phase, x, y })}
            onScroll={(dx, dy, x, y) => input({ id: id(), kind: 'scroll', dx, dy, x, y })}
            onKey={(k) => input({ id: id(), kind: 'key', value: k })}
            onText={(text) => input({ id: id(), kind: 'text', value: text })}
            onMark={(m) => void note(m.kind, m)}
          />
        )}
      </Show>
    );
  };

  return { active, target: targetMenu, bar, screen, shot: () => void note('shot', undefined) };
}

/** The controls that need words: a place, a push, a permission, a link. */
function Dialogs(p: {
  readonly which: 'location' | 'push' | 'permission' | 'url' | undefined;
  readonly onClose: () => void;
  readonly client: PluginClient;
  readonly task: EntityKey;
  readonly id: string;
  readonly android: boolean;
  readonly control: (a: Omit<DeviceControlArgs, 'id'>) => Promise<boolean>;
}): JSX.Element {
  const [place, setPlace] = createSignal('46.5197, 6.6323');
  const [push, setPush] = createSignal(PUSH_SAMPLE);
  const [url, setUrl] = createSignal('https://');
  const [app, setApp] = createSignal<string | undefined>();
  const [service, setService] = createSignal<string>('photos');
  const [apps, setApps] = createSignal<readonly DeviceApp[] | undefined>();
  const [busy, setBusy] = createSignal(false);
  // an Android test notification comes from the system, so only a permission needs an app there
  const needsApps = (): boolean => (p.which === 'push' && !p.android) || p.which === 'permission';
  // the device's apps, once a dialog needs one picked
  const loadApps = (): void => {
    if (apps() !== undefined) return;
    void p.client.run(deviceApps, { key: p.task, id: p.id }).then(
      (a) => (setApps(a), setApp((cur) => cur ?? a[0]?.id)),
      () => setApps([]),
    );
  };
  const go = (a: Omit<DeviceControlArgs, 'id'>): void => {
    setBusy(true);
    void p.control(a).then((ok) => (setBusy(false), ok && p.onClose()));
  };
  const appItems = () => (apps() ?? []).map((a) => ({ value: a.id, label: a.name, hint: a.id }));
  const title = (): string => (p.which ? t(`design.device.title.${p.which}`) : '');
  return (
    <Dialog
      open={p.which !== undefined}
      onOpenChange={(v) => !v && p.onClose()}
      title={title()}
      size="sm"
      closeOnOutside={false}
      footer={
        <>
          <Button variant="secondary" onClick={() => p.onClose()}>
            {t('design.device.cancel')}
          </Button>
          <Show when={p.which === 'location'}>
            <Button variant="secondary" disabled={busy()} onClick={() => go({ action: 'location', value: '' })}>
              {t('design.device.clear')}
            </Button>
          </Show>
          <Show when={p.which === 'permission'}>
            <Button variant="secondary" disabled={busy() || !app()} onClick={() => go({ action: 'permission', value: 'revoke', service: service(), app: app() ?? '' })}>
              {t('design.device.revoke')}
            </Button>
          </Show>
          <Button
            variant="primary"
            disabled={busy() || (needsApps() && !app())}
            onClick={() => {
              if (p.which === 'location') go({ action: 'location', value: place() });
              else if (p.which === 'push') go({ action: 'push', value: push(), app: app() ?? '' });
              else if (p.which === 'permission') go({ action: 'permission', value: 'grant', service: service(), app: app() ?? '' });
              else if (p.which === 'url') go({ action: 'url', value: url() });
            }}
          >
            {p.which === 'location' ? t('design.device.set') : p.which === 'push' ? t('design.device.send') : p.which === 'permission' ? t('design.device.grant') : t('design.device.openLink')}
          </Button>
        </>
      }
    >
      <Show when={needsApps() && (loadApps(), true)}>
        <Field label={t('design.device.app.pick')}>
          <Select items={appItems()} value={app()} onChange={setApp} placeholder={apps() === undefined ? t('design.device.loading') : t('design.device.app.none')} />
        </Field>
      </Show>
      <Show when={p.which === 'location'}>
        <Field label={t('design.device.place')} hint={t(p.android ? 'design.device.place.android' : 'design.device.place.hint')}>
          <Input value={place()} onInput={setPlace} spellcheck={false} />
        </Field>
      </Show>
      <Show when={p.which === 'push'}>
        <Field label={t('design.device.payload')} hint={t(p.android ? 'design.device.payload.android' : 'design.device.payload.hint')}>
          <TextArea value={push()} onInput={setPush} minRows={8} spellcheck={false} />
        </Field>
      </Show>
      <Show when={p.which === 'permission'}>
        <Field label={t('design.device.service')}>
          <Select items={(p.android ? ANDROID_SERVICES : SERVICES).map((s) => ({ value: s, label: t(`design.device.service.${s}`) }))} value={service()} onChange={setService} />
        </Field>
      </Show>
      <Show when={p.which === 'url'}>
        <Field label={t('design.device.link')} hint={t('design.device.link.hint')}>
          <Input value={url()} onInput={setUrl} spellcheck={false} />
        </Field>
      </Show>
    </Dialog>
  );
}
