// Design mode's stage (ADR-0182, the owner's pick B "Review pins"): the open task's app beside its chat, or in a
// window of its own (Undock). What it shows, in order of what's there:
//   a server attached to the task's preview (a My Stuff app, one the agent started), through the preview's proxy
//   the task's app, running (wisp.terminal's run), through the same proxy
//   else the folder's guessed command, started at once (the start's output in the frame's place until it listens)
//   else the command to type, or the port of a server already running
// The page's script (design.js) makes the notes (Pin, Area, Draw, Shot) and reports the console; the agent's
// `wisp_preview` changes reach here through the task's row (its path, size and reloads: `ext["wisp.terminal"].preview`).
import { Show, createEffect, createMemo, createSignal, on, onCleanup, onMount, type JSX } from 'solid-js';
import { ownerOf, uuidv7, type EntityKey, type PluginClient } from '@wisp/client';
import { canPopOut, onLoopback, pageAddress, popOut, useShell } from '@wisp/shell';
import { DesignStage, DesignStart, EmptyState, Screen, Terminal, slicedWriter, useSignal, type DesignConsoleLine, type DesignSize, type DesignTool } from '@wisp/ui';
import { previewAttach, runInfo, runInput, runStart, type RunInfo } from './commands.ts';
import { addressOf, listening, marksOf, nextN, pinOf, shotOf, sizeOf, stateOf, typedAddress, whereOf, type Pin } from './model.ts';
import { pinsOf } from './pins.ts';
import { whereWords } from './where.ts';
import { keyOf, taskView } from './row.ts';
import { sendNotes } from './send.ts';
import { useDeviceStage } from './DeviceStage.tsx';
import { announceUndocked, dockSide, DESIGN_VIEW } from './dock.ts';
import { t } from './i18n.ts';
import './i18n/lazy.ts';

// the console's lines kept here: a plain list stays under the 200 rows that would need a VirtualList (AGENTS.md)
const KEEP = 200;
const SIZES: readonly DesignSize[] = [
  { id: 'full', label: t('design.size.full'), icon: 'expand', width: 0, height: 0 },
  { id: 'desktop', label: t('design.size.desktop'), icon: 'web', width: 1440, height: 900 },
  { id: 'laptop', label: t('design.size.laptop'), icon: 'laptop', width: 1280, height: 800 },
  { id: 'tablet', label: t('design.size.tablet'), icon: 'tablet', width: 768, height: 1024 },
  { id: 'phone', label: t('design.size.phone'), icon: 'phone', width: 390, height: 844 },
];

// a device's screen takes Pin, Area and Shot (no Draw: there's no page to draw over)
const DEVICE_TOOLS: readonly DesignTool[] = ['pin', 'area'];

export default function Stage(props: { readonly client: PluginClient }): JSX.Element {
  const shell = useShell();
  const nav = useSignal(shell.nav);
  // the open task's (a view beside it carries no task of its own)
  const key = createMemo(() => {
    const m = nav().main;
    return m.kind === 'task' ? keyOf(props.client, m.id) : undefined;
  });
  return (
    <Show when={key()} keyed fallback={<EmptyState icon="design" title={t('design.noFolder')} compact />}>
      {(k) => <TaskStage client={props.client} task={k} />}
    </Show>
  );
}

function TaskStage(props: { readonly client: PluginClient; readonly task: EntityKey }): JSX.Element {
  const shell = useShell();
  const c = props.client;
  const key = props.task;
  const raw = useSignal(c.entities.row<unknown>('session', key));
  const view = createMemo(() => taskView(raw()));
  const preview = createMemo(() => view()?.preview ?? { seq: 0, reload: 0, go: 0 });
  // the proxy's localhost is the task's computer's: the stage needs a window on this computer (off it, a wisp Grid,
  // there's no stage: ADR-0049); another computer's task (a sandbox, a machine) loads through a port of this wisp
  // forwarded there, as if it ran here (ADR-0205)
  const here = onLoopback(document.URL);
  const at = ownerOf(key) !== c.home ? pageAddress(shell, c.home, key) : undefined;
  // in a window of its own: the main window's Design says so, and gets the stage back when this one closes
  if (shell.solo) onCleanup(announceUndocked(String(key)));

  // ---- the app: what runs, where the frame loads it ----
  const [info, setInfo] = createSignal<RunInfo | undefined>();
  const [failed, setFailed] = createSignal<string | undefined>();
  const [phase, setPhase] = createSignal<'loading' | 'idle' | 'starting' | 'live' | 'ended'>('loading');
  const [command, setCommand] = createSignal('');
  const [said, setSaid] = createSignal<string | undefined>();
  const [ended, setEnded] = createSignal<string | undefined>();
  const [portText, setPortText] = createSignal('');
  const [base, setBase] = createSignal(preview().path ?? '/');
  const [path, setPath] = createSignal(preview().path ?? '/');
  const shownPort = (): number | undefined => preview().attached ?? (info()?.port || undefined);
  /** where the proxy's page loads from here: `http://localhost:<proxy>`, or its forward for another computer's task
   *  (undefined while that opens) */
  const origin = (): string | undefined => {
    const p = info()?.proxy;
    if (!p || !here) return undefined;
    const local = `http://localhost:${p}`;
    if (!at) return local;
    const f = at(`${local}/`);
    return f ? new URL(f).origin : undefined;
  };
  const src = (): string | undefined => {
    const o = origin();
    if (!o) return undefined;
    return phase() === 'live' || preview().attached ? `${o}${base()}` : undefined;
  };
  const screen = new Screen(100, 24);
  // a replay of the run's output (up to 1 MB) is parsed in slices, the page painting between them
  const out = slicedWriter(screen);
  onCleanup(() => out.dispose());
  let es: AbortController | undefined;
  let seen = '';
  let soon: (() => void) | undefined;
  onCleanup(() => {
    es?.abort();
    soon?.();
  });
  const refresh = (): Promise<RunInfo | undefined> =>
    c.run(runInfo, { key }).then(
      (i) => (setInfo(i), i),
      (e: unknown) => (setFailed(e instanceof Error ? e.message : String(e)), undefined),
    );
  // the run's output, for the Server tab and to know when it listens
  const watch = (): void => {
    es?.abort();
    const ac = new AbortController();
    es = ac;
    seen = '';
    void (async () => {
      try {
        for await (const ev of c.http(ownerOf(key)).events(`/sessions/${encodeURIComponent(key.slice(key.indexOf(':') + 1))}/run`, ac.signal)) {
          if (ev.event === 'hello') {
            const h = JSON.parse(ev.data) as { cols: number; rows: number };
            out.clear();
            screen.reset();
            screen.resize(h.cols, h.rows);
          } else if (ev.event === 'data') {
            const d = JSON.parse(ev.data) as string;
            out.write(d);
            if (phase() === 'starting') {
              seen = (seen + d).slice(-8192);
              if (listening(seen)) setPhase('live');
              // it printed but says no address: its PORT, a moment later (v1)
              else if (!soon) soon = c.scope.timeout(2500, () => phase() === 'starting' && setPhase('live'));
            }
          } else if (ev.event === 'exit' || ev.event === 'gone') {
            const code = ev.event === 'exit' ? ((JSON.parse(ev.data) as { code: number | null }).code ?? 0) : 0;
            if (!preview().attached) {
              setEnded(code ? t('design.exited', { code }) : t('design.ended'));
              setPhase('ended');
            }
            ac.abort();
          }
        }
      } catch {
        // the stream went (the page is leaving, the server restarted): the row's run mark says the rest
      }
    })();
  };
  const start = (restart = false): void => {
    const cmd = command().trim();
    if (!cmd) return void setSaid(t('design.needCommand'));
    setPhase('starting');
    setEnded(undefined);
    soon?.();
    soon = undefined;
    out.clear();
    screen.reset();
    c.run(runStart, { key, command: cmd, ...(restart && { restart: true }) }).then(
      (r) => {
        setInfo((i) => ({ ...(i ?? { open: true, dir: '' }), open: true, port: r.port, ...(r.proxy !== undefined && { proxy: r.proxy }) }));
        watch();
      },
      (e: unknown) => {
        setEnded(e instanceof Error ? e.message : String(e));
        setPhase('ended');
      },
    );
  };
  onMount(() => {
    void refresh().then((i) => {
      if (!i) return void setPhase('idle');
      if (i.guess) {
        setCommand(i.guess);
        setSaid(t('design.guessed', { command: i.guess }));
      }
      if (i.open) {
        setPhase('live');
        watch();
      } else if (preview().attached && i.proxy) setPhase('live');
      // nothing runs: the folder's own command, at once (owner 2026-12-06: the URL is found, not asked for)
      else if (i.guess) start();
      else setPhase('idle');
    });
  });
  // the app stopped or started elsewhere (Stop in the Preview tab, the agent's `run`): the stage follows the row's mark
  createEffect(
    on(
      () => view()?.app,
      (app, was) => {
        if (was === undefined || app === was) return;
        if (app && phase() !== 'starting') void refresh().then(() => (setPhase('live'), watch()));
      },
    ),
  );
  // a server attached or let go (the agent's `attach`, a My Stuff app): the proxy points elsewhere, its port may be new
  createEffect(
    on(
      () => preview().attached,
      (now, was) => {
        if (now === was) return;
        void refresh().then((i) => {
          if (now) setPhase('live');
          // let go and nothing of the task's own runs (the server it showed is gone): offer to run the app
          else if (!i?.open && phase() === 'live') setPhase('idle');
          frame?.contentWindow && frame.src && (frame.src = frame.src);
        });
      },
      { defer: true },
    ),
  );

  // ---- the frame and its script ----
  let frame: HTMLIFrameElement | undefined;
  const [ready, setReady] = createSignal(false);
  const [tool, setTool] = createSignal<DesignTool | undefined>();
  const [capturing, setCapturing] = createSignal(false);
  // the notes whose screenshot the page is still drawing, by the page's number for them
  const shooting = new Map<number, string>();
  // to the app's page only (the proxy's origin): nothing goes to a page that navigated off it
  const post = (m: Record<string, unknown>): void => {
    const o = origin();
    if (o) frame?.contentWindow?.postMessage({ wisp: 'design', ...m }, o);
  };
  const accent = (): string => {
    const v = getComputedStyle(document.documentElement).getPropertyValue('--accent').trim();
    return /^#[0-9a-f]{6}$/i.test(v) ? v : '#2f5bea';
  };
  const go = (p: string): void => {
    const o = origin();
    if (p === base() && frame && o) frame.src = `${o}${p}`;
    setBase(p);
    setPath(p);
  };
  // the agent's `go`, `open` and an attach (a new go): the page it named; its `size` (a new seq alone): only the size,
  // the page stays where the user took it
  createEffect(on(() => preview().go, () => preview().path && go(preview().path as string), { defer: true }));
  createEffect(
    on(
      () => preview().seq,
      () => {
        const vp = preview().viewport;
        if (vp && (vp.width !== width() || vp.height !== height())) applySize(vp.width, vp.height);
      },
      { defer: true },
    ),
  );
  createEffect(on(() => preview().reload, () => (ready() ? post({ type: 'reload' }) : frame && (frame.src = frame.src)), { defer: true }));

  // ---- the page's size ----
  const [size, setSize] = createSignal(preview().viewport ? 'custom' : 'full');
  const [width, setWidth] = createSignal(preview().viewport?.width ?? 0);
  const [height, setHeight] = createSignal(preview().viewport?.height ?? 0);
  const [custom, setCustom] = createSignal(false);
  const [customError, setCustomError] = createSignal<string | undefined>();
  const applySize = (w: number, h: number): void => {
    const named = SIZES.find((s) => s.width === w && s.height === h);
    setSize(named?.id ?? 'custom');
    setWidth(w);
    setHeight(h);
  };

  // ---- the console ----
  const [lines, setLines] = createSignal<readonly DesignConsoleLine[]>([]);
  const [consoleOpen, setConsoleOpen] = createSignal(false);
  const [consoleTab, setConsoleTab] = createSignal<'console' | 'server'>('console');
  const [errorsOnly, setErrorsOnly] = createSignal(false);
  const serious = createMemo(() => lines().filter((l) => l.level === 'error' || l.level === 'net').length);

  // ---- the notes ----
  const pins = pinsOf(c);
  const all = useSignal(pins.store.value);
  const list = createMemo((): readonly Pin[] => ((all() as unknown as Record<string, readonly Pin[]>)[key] ?? []) as readonly Pin[]);
  const [notesOpen, setNotesOpen] = createSignal(list().length > 0);
  const [focusNote, setFocusNote] = createSignal<string | undefined>();
  const [sending, setSending] = createSignal(false);
  // memos: the row changes on every streamed event, these only when a turn starts or ends
  const turns = createMemo((): number => view()?.turns ?? 0);
  const running = createMemo((): boolean => view()?.running ?? false);
  createEffect(() => {
    if (ready()) post({ type: 'pins', pins: marksOf(list(), turns(), running()) });
  });
  const send = (): void => {
    setSending(true);
    sendNotes(c, key).then(
      () => setSending(false),
      () => {
        setSending(false);
        shell.toast.error(t('design.notes.sendFailed'));
      },
    );
  };

  const onMessage = (e: MessageEvent): void => {
    const d = e.data as { wisp?: unknown; type?: unknown } & Record<string, unknown>;
    if (!frame || e.source !== frame.contentWindow || d?.wisp !== 'design') return;
    switch (d.type) {
      case 'ready':
        setReady(true);
        if (typeof d['path'] === 'string') setPath(d['path']);
        post({ type: 'pins', pins: marksOf(list(), turns(), running()), color: accent() });
        if (tool()) post({ type: 'tool', tool: tool() });
        return;
      case 'page':
        if (typeof d['path'] === 'string') setPath(d['path']);
        return;
      case 'console': {
        // the page loads through the proxy: its own address in the lines, as the address bar shows it
        const o = origin();
        const port = shownPort();
        const own = (t: string): string => (o && port ? t.replaceAll(new URL(o).host, `localhost:${port}`) : t);
        if (Array.isArray(d['lines']))
          setLines((cur) => [
            ...cur,
            ...(d['lines'] as unknown[]).flatMap((x): DesignConsoleLine[] => {
              const l = x as { level?: unknown; text?: unknown; page?: unknown };
              // a page loaded anew: a page line here (this console keeps what came before, the agent's starts again)
              const level = l.level === 'load' ? 'page' : typeof l.level === 'string' ? l.level : 'log';
              return typeof l.text === 'string' ? [{ key: uuidv7(), level, text: own(l.text.slice(0, 2000)), ...(typeof l.page === 'string' && { page: l.page }) }] : [];
            }),
          ].slice(-KEEP));
        return;
      }
      case 'tool':
        if (d['tool'] === null) setTool(undefined);
        return;
      case 'note': {
        // the note comes at once and its screenshot a moment later ('snapped'): its field takes the typing meanwhile
        setTool(undefined);
        post({ type: 'tool', tool: null });
        const pin = pinOf(d, nextN(list()), uuidv7(), Date.now());
        if (!pin) return;
        const port = shownPort();
        if (typeof d['ref'] === 'number' && pin.shot === undefined) {
          shooting.set(d['ref'], pin.id);
          setCapturing(true);
        }
        setFocusNote(pin.id);
        pins.update(key, (cur) => [...cur, { ...pin, ...(port && { app: `localhost:${port}` }) }]);
        setNotesOpen(true);
        return;
      }
      case 'snapped': {
        const id = typeof d['ref'] === 'number' ? shooting.get(d['ref']) : undefined;
        if (id === undefined) return;
        shooting.delete(d['ref'] as number);
        setCapturing(shooting.size > 0);
        const shot = shotOf(d['shot']);
        // a page that can't be drawn: the note goes with its markup and styles alone
        if (shot) pins.update(key, (cur) => cur.map((p) => (p.id === id ? { ...p, shot } : p)));
        return;
      }
      default:
    }
  };
  // Escape while a tool is on ends it, with the focus on wisp's side of the frame
  const onKey = (e: KeyboardEvent): void => {
    if (e.key === 'Escape' && tool()) {
      e.stopPropagation();
      pickTool(undefined);
    }
  };
  onMount(() => {
    window.addEventListener('message', onMessage);
    window.addEventListener('keydown', onKey, true);
  });
  onCleanup(() => {
    window.removeEventListener('message', onMessage);
    window.removeEventListener('keydown', onKey, true);
  });
  const pickTool = (v: DesignTool | undefined): void => {
    setTool(v);
    if (dev.active()) return;
    post({ type: 'tool', tool: v ?? null, color: accent() });
    if (v) frame?.focus();
  };

  // ---- a device in the app's place (wisp.devices, ADR-0188): its notes go in like the page's ----
  const dev = useDeviceStage({
    client: c,
    task: key,
    here,
    shown: () => view()?.device,
    notes: () => list().map((p) => ({ ...p, state: stateOf(p, turns(), running()) })),
    tool: () => {
      const v = tool();
      return v === 'pin' || v === 'area' || v === 'draw' ? v : undefined;
    },
    onNote: (msg, app) => {
      setTool(undefined);
      const pin = pinOf(msg, nextN(list()), uuidv7(), Date.now());
      if (!pin) return;
      setFocusNote(pin.id);
      pins.update(key, (cur) => [...cur, { ...pin, ...(app && { app }) }]);
      setNotesOpen(true);
    },
  });

  // a note's words go to the store (saved, and to the other windows) a moment after typing stops, or at once when the
  // field is left (Enter, a click elsewhere: Send's too): not a whole store written per key
  const typing = new Map<string, { v: string; stop: () => void }>();
  const keepNote = (id: string, v: string): void => pins.update(key, (cur) => cur.map((x) => (x.id === id ? { ...x, note: v.slice(0, 2000) } : x)));
  const typed = (id: string, v: string, done: boolean): void => {
    typing.get(id)?.stop();
    typing.delete(id);
    if (done) return keepNote(id, v);
    typing.set(id, { v, stop: c.scope.timeout(300, () => (typing.delete(id), keepNote(id, v))) });
  };
  onCleanup(() => {
    for (const [id, { v, stop }] of typing) {
      stop();
      keepNote(id, v);
    }
  });
  const notes = createMemo(() =>
    list().map((p) => ({
      key: p.id,
      n: p.n,
      state: stateOf(p, turns(), running()),
      note: p.note,
      where: whereOf(p, whereWords()),
      thumb: p.shot,
      onNote: (v: string, done?: boolean) => typed(p.id, v, done === true),
      onRemove: () => pins.update(key, (cur) => cur.filter((x) => x.id !== p.id)),
      onShow: () => post({ type: 'show', n: p.n }),
    })),
  );
  const drafts = (): number => list().filter((p) => p.state === 'draft').length;
  const doneCount = (): number => notes().filter((n) => n.state === 'done').length;

  const startState = (): 'loading' | 'idle' | 'starting' | 'ended' | 'note' => {
    const p = phase();
    return !here || failed() ? 'note' : p === 'live' ? 'loading' : p;
  };
  const message = (): string => {
    if (!here) return t('design.far');
    const f = failed();
    if (f) return f;
    switch (phase()) {
      case 'starting':
        return t('design.starting', { command: command() });
      case 'ended':
        return ended() ?? t('design.ended');
      case 'idle':
        return t('design.intro');
      default:
        return t('design.waiting');
    }
  };
  const output = (): JSX.Element => <Terminal screen={screen} ended={phase() !== 'live' && phase() !== 'starting'} onData={(data) => void c.run(runInput, { key, data }).catch(() => undefined)} labels={termLabels()} />;
  const empty = (): JSX.Element => (
    <DesignStart
      state={startState()}
      message={message()}
      command={command()}
      placeholder={t('design.start.placeholder')}
      onCommand={(v) => (setCommand(v), setSaid(undefined))}
      onRun={() => start(phase() === 'ended')}
      said={said()}
      port={portText()}
      onPort={setPortText}
      onAttach={attach}
      output={output()}
      labels={{ command: t('design.command'), run: t('design.run'), attachLabel: t('design.attachLabel'), attachPort: t('design.attachPort'), attach: t('design.attach') }}
    />
  );
  const attach = (): void => {
    const p = Number(portText().trim());
    if (!Number.isInteger(p) || p < 1 || p > 65535) return void setSaid(t('design.attachBad'));
    c.run(previewAttach, { key, port: p, path: base() }).then(
      () => void refresh().then(() => setPhase('live')),
      (e: unknown) => setSaid(e instanceof Error ? e.message : String(e)),
    );
  };
  const termLabels = () => ({ input: t('design.term.input'), keys: t('design.term.keys'), paste: t('design.term.paste') });
  const dock = (): { docked: boolean; onClick: () => void } | undefined => {
    if (shell.solo) return { docked: false, onClick: () => dockSide(String(key)) };
    if (!canPopOut(shell.platform)) return undefined;
    return {
      docked: true,
      onClick: () => {
        if (popOut(shell, { kind: 'view', id: DESIGN_VIEW as never })) shell.navigate({ t: 'closeSide' });
        else shell.toast.error(t('design.undockFailed'));
      },
    };
  };

  return (
    <DesignStage
      part="design.stage"
      address={addressOf(shownPort(), path())}
      live={phase() === 'live' && ready()}
      label={preview().label}
      onAddress={(v) => {
        const a = typedAddress(v);
        if (!a) return;
        if (a.port !== undefined && a.port !== shownPort()) {
          // the row's new go takes the page there (the effect above); a refusal says why where you typed
          c.run(previewAttach, { key, port: a.port, path: a.path }).then(
            () => void refresh().then(() => setPhase('live')),
            (e: unknown) => shell.toast.error(e instanceof Error ? e.message : String(e)),
          );
        } else go(a.path);
      }}
      onBack={() => post({ type: 'back' })}
      onForward={() => post({ type: 'forward' })}
      onReload={() => (ready() ? post({ type: 'reload' }) : frame && (frame.src = frame.src))}
      src={src()}
      onFrame={(el) => (frame = el)}
      onFrameLoad={() => {
        // a new page in the frame: its script says ready again; a capture the old page was making never ends
        setReady(false);
        setTool(undefined);
        shooting.clear();
        setCapturing(false);
        post({ type: 'hello', color: accent() });
      }}
      tool={tool()}
      ready={dev.active() || ready()}
      capturing={capturing()}
      onTool={pickTool}
      onShot={() => (dev.active() ? dev.shot() : post({ type: 'shot' }))}
      target={dev.target()}
      bar={dev.bar()}
      screen={dev.screen()}
      tools={dev.active() ? DEVICE_TOOLS : undefined}
      sizes={SIZES}
      size={size()}
      width={width()}
      height={height()}
      onSize={(id) => {
        if (id === 'custom') return void setCustom(true);
        const s = SIZES.find((x) => x.id === id);
        if (s) applySize(s.width, s.height);
      }}
      onRotate={() => applySize(height(), width())}
      customOpen={custom()}
      customError={customError()}
      onCustom={(v) => {
        if (v === undefined) return void (setCustom(false), setCustomError(undefined));
        const s = sizeOf(v);
        if (!s) return void setCustomError(t('design.size.customBad'));
        setCustomError(undefined);
        setCustom(false);
        applySize(s.width, s.height);
      }}
      notes={notes()}
      notesOpen={notesOpen()}
      onNotesOpen={setNotesOpen}
      focusNote={focusNote()}
      onSend={drafts() > 0 ? send : undefined}
      sendLabel={t('design.notes.send', { count: drafts() })}
      sending={sending()}
      onClearDone={doneCount() > 0 ? () => pins.update(key, (cur) => cur.filter((p) => stateOf(p, turns(), running()) !== 'done')) : undefined}
      console={lines()}
      serious={serious()}
      consoleOpen={consoleOpen()}
      onConsoleOpen={setConsoleOpen}
      consoleTab={consoleTab()}
      onConsoleTab={setConsoleTab}
      errorsOnly={errorsOnly()}
      onErrorsOnly={setErrorsOnly}
      onClearConsole={() => setLines([])}
      server={info()?.open || phase() === 'live' || phase() === 'ended' ? output() : undefined}
      onOpen={() => {
        const p = shownPort();
        if (!p) return;
        // another computer's app: its own address forwarded here (the stage's page until that opens)
        const local = `http://localhost:${p}${path()}`;
        const open = at ? (at(local) ?? src()) : local;
        if (open) shell.platform.openExternal(open);
      }}
      dock={dock()}
      // beside its task (not in a window of its own, which its Dock and the window's own close end)
      close={shell.solo ? undefined : { label: t('design.head.close'), onClick: () => shell.navigate({ t: 'closeSide' }) }}
      labels={{
        pin: t('design.tool.pin'),
        area: t('design.tool.area'),
        draw: t('design.tool.draw'),
        shot: t('design.tool.shot'),
        toolWait: t('design.tool.wait'),
        back: t('design.back'),
        forward: t('design.forward'),
        reload: t('design.reload'),
        address: t('design.address'),
        size: t('design.size'),
        rotate: t('design.rotate'),
        custom: t('design.size.custom'),
        customAsk: t('design.size.customAsk'),
        console: t('design.console'),
        server: t('design.server'),
        errorsOnly: t('design.errorsOnly'),
        clear: t('design.clear'),
        quiet: t('design.quiet'),
        notes: t('design.notes'),
        notesEmpty: t('design.notes.empty'),
        notePlaceholder: t('design.notes.placeholder'),
        remove: t('design.notes.remove'),
        send: t('design.tray.send'),
        clearDone: t('design.notes.clearDone'),
        hide: t('design.notes.hide'),
        open: t('design.open'),
        undock: t('design.undock'),
        dock: t('design.dock'),
        frame: t('design.frame'),
        state: { draft: t('design.notes.state.draft'), sent: t('design.notes.state.sent'), done: t('design.notes.state.done') },
      }}
    >
      {empty()}
    </DesignStage>
  );
}
