// The side panel's Shell (v1 features/panel.js startShell / paintShell / endShell): a login shell in the task's
// folder on the computer it runs on, in the kit's <Terminal>. Starting shows what starts where; a computer that
// can't run one says so in one sentence; an ended shell keeps its last screen with Start again (never the dead
// screen reopened); End shell hangs it up. Keys and sizes go through wisp.terminal's commands (`terminal.input`,
// numbered so they go in in order); the output is its event stream (`GET /api/sessions/:id/shell`: hello, data,
// exit, gone), read through the client's `http(peer).events`, so a machine's or the grid's task works the same.
// `kind="takeover"`: a terminal task's CLI (v1 services/tui.js), opened by `runtime.terminal` (on its prompt the
// first time, resumed after) and streamed from `/sessions/:id/term`; ending it leaves the task for review.
import { Show, createEffect, createRoot, createSignal, on, onCleanup, onMount, untrack, type JSX } from 'solid-js';
import { defineCommand, ownerOf, type EntityKey } from '@wisp/client';
import { Button, Dialog, EmptyState, Inline, Screen, Stack, Terminal, Text, afterNextPaint, useShown, type TerminalHandle, slicedWriter } from '@wisp/ui';
import { resizeOnHello } from './shell-size.ts';
import { useShell } from '../shell.ts';
import { useTask } from '../task-context.tsx';
import '../i18n/lazy.ts';

const bare = (k: string): string => k.slice(k.indexOf(':') + 1);
type Info = { supported: boolean; open: boolean; app: boolean; name: string };
const info = defineCommand<{ key: EntityKey; id: string }, Info>({ id: 'terminal.shell.info', owner: (a) => a.key, wire: (a) => ({ id: a.id }), optimistic: 'none', pending: 'the Shell pane' });
const start = defineCommand<{ key: EntityKey; id: string; cols: number; rows: number; restart?: boolean }, { ok: boolean; started: boolean; dir?: string; gone?: boolean }>({
  id: 'terminal.shell.start',
  owner: (a) => a.key,
  wire: (a) => ({ id: a.id, cols: a.cols, rows: a.rows, ...(a.restart && { restart: true }) }),
  optimistic: 'none',
  pending: 'the Shell pane',
});
const tuiStart = defineCommand<{ key: EntityKey; id: string; cols: number; rows: number }, { state?: string }>({
  id: 'runtime.terminal',
  owner: (a) => a.key,
  wire: (a) => ({ id: a.id, cols: a.cols, rows: a.rows }),
  optimistic: 'none',
  pending: 'the Terminal pane',
});
type Kind = 'shell' | 'takeover';
// a phone (UX 2026-11-18 phone #14): the pane says why it can't start, in words, where the terminal goes; no toast with
// a raw path over it (the browser keeps its toast)
const infoHere = defineCommand({ ...info, quiet: true });
const startHere = defineCommand({ ...start, quiet: true });
const tuiStartHere = defineCommand({ ...tuiStart, quiet: true });
const input = defineCommand<{ key: EntityKey; kind: Kind; id: string; data?: string; seq?: number; from?: string; cols?: number; rows?: number }, { ok: boolean }>({
  id: 'terminal.input',
  owner: (a) => a.key,
  wire: ({ key: _k, ...a }) => a,
  optimistic: 'none',
  pending: 'none: keys go in as typed',
});
const inputHere = defineCommand({ ...input, quiet: true });
const close = defineCommand<{ key: EntityKey; kind: Kind; id: string }, { ok: boolean }>({
  id: 'terminal.close',
  owner: (a) => a.key,
  wire: (a) => ({ kind: a.kind, id: a.id }),
  optimistic: 'none',
  pending: 'End shell',
});

/** The Shell was selected by an arrow key (Home, End) walking the strip (audit G tasks #3): the shell starts, but the keys
 * stay on its tab, so the next arrow goes on along the strip; a click, Enter or Space on the tab (or Start again) gives
 * them to the terminal. Read once, by the pane that mounts next. */
const [walked, setWalked] = createRoot(() => createSignal(false));
export const shellWalkedTo = (): void => void setWalked(true);
/** a key that walks a strip of tabs (moves the selection, not the keys' owner) */
export const walksTabs = (key: string): boolean => /^(Arrow(Left|Right|Up|Down)|Home|End)$/.test(key);
/** The page was opened on the Shell (a deep link `?side=shell:…`, a reload) and the user hasn't pressed or typed
 * anything yet (audit G tasks, F #1): the reply box focused itself on load, not by the user, so the shell takes the keys
 * from it. */
const untouched = (): boolean => typeof navigator !== 'undefined' && (navigator as { userActivation?: { hasBeenActive?: boolean } }).userActivation?.hasBeenActive === false;

/** Asks the open Shell for the keys (SidePanel: its tab pressed while it shows). */
const [shellAsked, setShellAsked] = createRoot(() => createSignal(0));
export const askShellFocus = (): void => void setShellAsked((n) => n + 1);

export function ShellPane(props: { readonly kind: Kind }): JSX.Element {
  const shell = useShell();
  const task = useTask();
  const t = shell.t;
  const c = task.client;
  const id = bare(task.key);
  const tui = props.kind === 'takeover';
  const screen = new Screen(100, 30);
  // the replay (up to 1 MB of what the shell printed) is parsed in slices, the page painting between them
  const out = slicedWriter(screen);
  onCleanup(() => out.dispose());
  const sender = (): string => Math.random().toString(36).slice(2, 10);
  let from = sender();
  let seq = 0;
  let es: AbortController | undefined;
  // attached again after a stream that ended without exit or gone (the server dropped this page as it fell behind, or
  // the connection went): soon, then backing off to 5 s; a hello resets it
  let backoff = 250;
  let again: (() => void) | undefined;
  onCleanup(() => again?.());
  const [where, setWhere] = createSignal<Info | undefined>();
  const [error, setError] = createSignal('');
  const phone = shell.platform.phone;
  /** a refusal in words: a gone folder says so on a phone; anything else as the peer said it */
  /** the page opened on a Shell that can't start (none here, its start refused): the reply box has the caret after all
   * (TaskView leaves it to the Shell then, reply-focus.ts), when nothing else has it and the panel is beside the task */
  const caretToReply = (): void => {
    if (typeof document === 'undefined' || shell.nav().layout !== 'split') return;
    const at = document.activeElement;
    if (!at || at === document.body) shell.prompts?.get('reply')?.focus();
  };
  const say = (e: unknown): string =>
    phone && (e as { code?: unknown }).code === 'not_found' ? t('shell-task.shell.gone') : e instanceof Error ? e.message : String(e);
  const [drawn, setDrawn] = createSignal(false);
  const [ended, setEnded] = createSignal<number | null | undefined>(undefined);
  const [size, setSize] = createSignal({ cols: 100, rows: 30 });
  let sized = false; // the terminal has said its size (onResize): until then `size` is only the default
  const [asking, setAsking] = createSignal(false);
  // reached by an arrow key: this pane's first start leaves the keys on the tab
  const walkedHere = untrack(walked);
  let onTab = walkedHere;
  setWalked(false);

  const connect = (): void => {
    again?.();
    es?.abort();
    const ac = new AbortController();
    es = ac;
    let over = false;
    // the task's peer's own route, through its transport (this computer, a machine, the grid)
    void (async () => {
      try {
        for await (const ev of c.http(ownerOf(task.key)).events(`/sessions/${encodeURIComponent(id)}/${tui ? 'term' : 'shell'}`, ac.signal)) {
          if (ev.event === 'hello') {
            backoff = 250;
            const h = JSON.parse(ev.data) as { cols: number; rows: number };
            out.clear();
            screen.reset();
            // a shell started at another width (another window, the panel dragged since) is told the pane's own, so
            // its prompt isn't cut at the pane's edge (audit 2026-11-19)
            const want = resizeOnHello(h, sized ? size() : undefined);
            screen.resize(want?.cols ?? h.cols, want?.rows ?? h.rows);
            if (want) void c.run(phone ? inputHere : input, { key: task.key, kind: props.kind, id, ...want }).catch(() => undefined);
            setEnded(undefined);
          } else if (ev.event === 'data') {
            out.write(JSON.parse(ev.data) as string);
            setDrawn(true);
          } else if (ev.event === 'exit' || ev.event === 'gone') {
            over = true;
            setEnded(ev.event === 'exit' ? ((JSON.parse(ev.data) as { code: number | null }).code ?? 0) : 0);
            ac.abort();
          }
        }
      } catch (e: unknown) {
        if (!ac.signal.aborted) setError(say(e));
        return;
      }
      // ended without saying the shell did: attach again, for the whole screen (the replay) and its end if it ended
      if (over || ac.signal.aborted) return;
      again = c.scope.timeout(backoff, connect);
      backoff = Math.min(backoff * 2, 5000);
    })();
  };
  // the terminal mounts the frame after the panel's first: measuring and painting it in the open put 100 ms of forced
  // layout and paint in the panel's frame at 4× (perf r1 #8: 194 ms to the panel, 285 ms in WebKit). The panel, its tabs
  // and the screen's box show at once; the shell starts once the terminal has measured its box, so it starts at the
  // pane's size, not the 100×30 default
  const [mounted, setMounted] = createSignal(typeof requestAnimationFrame !== 'function');
  let measured: (() => void) | undefined;
  if (!mounted()) {
    let frame = requestAnimationFrame(() => {
      frame = requestAnimationFrame(() => {
        setMounted(true);
        measured?.();
        measured = undefined;
      });
    });
    onCleanup(() => cancelAnimationFrame(frame));
  }
  // the keys go to the shell (v1 panel.js: opening the Shell focuses it, and so does a shell that (re)starts); the tab
  // kept them, and what was typed ran the list's shortcuts: `e` marked the task done (audit F tasks #1)
  let term: TerminalHandle | undefined;
  const inTerm = (): boolean => !!document.activeElement?.closest("[data-part~='side.shell'] [data-kit='term']");
  // never taken from a field the user moved to meanwhile (the reply box, a dialog's input)
  const elsewhere = (): boolean => {
    const at = document.activeElement;
    return at instanceof HTMLElement && at !== document.body && !at.closest("[data-part~='side.panel']") && (at.isContentEditable || /^(INPUT|TEXTAREA|SELECT)$/.test(at.tagName));
  };
  let tries = 0;
  let retry: (() => void) | undefined;
  onCleanup(() => retry?.());
  // a focus the terminal refused for good: its input sits under the "Starting…" screen (hidden) until the shell first
  // draws, which on a slow page (WebKit, a loaded machine) came after the half second of retries (audit H tasks G #3 and
  // F #1: Enter on Shell left the keys on the tab, a deep link let the reply box have them). Kept until the first draw,
  // then asked again; a press or a focus move anywhere else since drops it (the user went elsewhere).
  let pending: boolean | undefined;
  const focusTerm = (opened = false): void => {
    if (typeof document === 'undefined' || !term || (!opened && elsewhere())) return;
    retry?.();
    tries = 0;
    pending = undefined;
    const go = (): void => {
      if (!term || inTerm() || (!opened && elsewhere())) return;
      term.focus();
      // the panel still sliding in (or hidden a frame longer) refuses the focus: again next frame, for half a second
      if (inTerm()) return;
      if ((tries += 1) < 30) retry = afterNextPaint(go);
      else if (!drawn()) pending = opened;
    };
    go();
  };
  createEffect(
    on(
      drawn,
      (d) => {
        if (!d || pending === undefined) return;
        const opened = pending;
        pending = undefined;
        retry = afterNextPaint(() => focusTerm(opened));
      },
      { defer: true },
    ),
  );
  onMount(() => {
    if (typeof document === 'undefined') return;
    // a press, or the keys moved by the user (Tab to the reply box, ⌘K's field), anywhere but the Shell and its tabs
    const away = (e: Event): void => {
      if (!(e.target as Element | null)?.closest?.("[data-part~='side.shell'], [data-part~='panel.tabs']")) pending = undefined;
    };
    document.addEventListener('pointerdown', away, true);
    document.addEventListener('focusin', away, true);
    onCleanup(() => (document.removeEventListener('pointerdown', away, true), document.removeEventListener('focusin', away, true)));
  });
  // kept while another tab shows (SidePanel's Kept): shown again, the keys come back to it as when it was first made
  // (not when an arrow walked onto its tab, nor from a field the user is in); hidden, no ask below reaches it
  const shownNow = useShown();
  createEffect(
    on(
      shownNow,
      (s) => {
        if (!s) return;
        if (untrack(walked)) setWalked(false);
        else afterNextPaint(() => focusTerm(untouched()));
      },
      { defer: true },
    ),
  );
  // the Shell tab pressed while the Shell shows (the panel opened on it; the tabs report no change then): the keys go
  // to it too
  createEffect(on(shellAsked, () => shownNow() && focusTerm(true), { defer: true }));
  onMount(() => {
    if (typeof document === 'undefined') return;
    const pressed = (e: Event): void => {
      const tab = (e.target as Element | null)?.closest?.("[data-part~='panel.tabs'] [data-kit='tab'][data-selected]");
      if (tab && shownNow() && document.querySelector("[data-part~='side.shell'] [data-kit='term']")) focusTerm(true);
    };
    document.addEventListener('click', pressed);
    onCleanup(() => document.removeEventListener('click', pressed));
  });
  const begin = (restart = false): void => {
    // a new shell numbers its keys afresh: a page still counting from the last one had every key held as a gap
    if (restart) {
      from = sender();
      seq = 0;
    }
    setError('');
    setDrawn(false);
    setEnded(undefined);
    const go = tui ? c.run(phone ? tuiStartHere : tuiStart, { key: task.key, id, ...size() }) : c.run(phone ? startHere : start, { key: task.key, id, ...size(), ...(restart && { restart: true }) });
    const keys = !onTab || restart;
    onTab = false;
    go.then(
      () => {
        connect();
        if (keys) focusTerm(untouched());
      },
      (e: unknown) => (setError(say(e)), caretToReply()),
    );
  };
  onMount(() => {
    c.run(phone ? infoHere : info, { key: task.key, id }).then(
      (i) => {
        setWhere(i);
        if (!i.supported) return caretToReply();
        if (mounted()) begin();
        else measured = begin;
      },
      (e: unknown) => (setError(say(e)), caretToReply()),
    );
  });
  onCleanup(() => es?.abort());
  const send = (data: string): void => {
    if (ended() !== undefined) return;
    // numbered from 0 per page (wisp_terminal_core::order): they go in in order whatever order they land in
    const n = seq;
    seq += 1;
    void c.run(phone ? inputHere : input, { key: task.key, kind: props.kind, id, data, seq: n, from }).catch(() => undefined);
  };
  const resize = (cols: number, rows: number): void => {
    sized = true;
    setSize({ cols, rows });
    if (ended() === undefined) void c.run(phone ? inputHere : input, { key: task.key, kind: props.kind, id, cols, rows }).catch(() => undefined);
  };
  const end = (): void => {
    setEnded(0);
    again?.();
    es?.abort();
    void c.run(close, { key: task.key, kind: props.kind, id }).catch(() => undefined);
  };
  const name = (): string => (tui ? (task.task()?.agent ?? '') : (where()?.name ?? ''));
  const peerName = (): string => (ownerOf(task.key) === c.home ? t('shell-task.shell.here') : String(c.peers.name?.(ownerOf(task.key)) ?? ''));

  return (
    <Stack gap="2" part="side.shell" grow>
      <Show
        when={!error() && where()?.supported !== false}
        fallback={
          <EmptyState
            icon={error() ? 'warn' : 'terminal'}
            title={error() || t('shell-task.shell.unsupported')}
            compact
            action={
              <Button size="sm" variant="ghost" onClick={() => (error() ? begin() : undefined)}>
                {t('shell-task.shell.retry')}
              </Button>
            }
          />
        }
      >
        <Stack gap="0" grow part="side.shell.screen">
          <Show when={mounted()}>
          <Terminal
            screen={screen}
            onData={send}
            onResize={resize}
            ended={ended() !== undefined}
            onEndedKey={() => begin(true)}
            ref={(h) => {
              term = h;
              // after the panel's own focus move (its selected tab, SidePanel's refocus): the terminal has it last; not
              // when an arrow walked onto the tab (it keeps them), nor from a field the user moved to since
              if (!walkedHere) afterNextPaint(() => focusTerm(untouched()));
            }}
            {...(!drawn() && { waiting: where() ? t('shell-task.shell.starting', { name: name() || 'a shell', where: peerName() }) : t('shell-task.shell.finding', { where: peerName() }) })}
            labels={{ input: t('shell-task.shell.input'), keys: t('shell-task.shell.keys'), paste: t('shell-task.shell.paste') }}
          />
          </Show>
        </Stack>
        <Inline gap="2" justify="between" part="side.shell.foot">
          <Text size="sm" tone="muted" truncate>
            {ended() !== undefined
              ? ended()
                ? t(tui ? 'shell-task.term.endedCode' : 'shell-task.shell.endedCode', { code: ended() ?? 0 })
                : t(tui ? 'shell-task.term.ended' : 'shell-task.shell.ended')
              : name()}
          </Text>
          <Show
            when={ended() !== undefined}
            fallback={
              <Button size="xs" variant="ghost" icon="x" part="side.shell.end" onClick={() => setAsking(true)}>
                {t(tui ? 'shell-task.term.end' : 'shell-task.shell.end')}
              </Button>
            }
          >
            <Button size="xs" variant="ghost" icon="replay" onClick={() => begin(true)}>
              {t('shell-task.shell.again')}
            </Button>
          </Show>
        </Inline>
      </Show>
      {/* v1 endShell: "End the shell? Whatever runs in it stops with it." (audit 2026-11-19: it ended at once) */}
      <Show when={asking()}>
        <Dialog
          open
          role="alertdialog"
          size="sm"
          title={t(tui ? 'shell-task.term.endAsk.title' : 'shell-task.shell.endAsk.title')}
          description={t('shell-task.shell.endAsk.body')}
          onOpenChange={(o) => !o && setAsking(false)}
          part="side.shell.endAsk"
          footer={
            <Inline gap="4" justify="end">
              <Button variant="ghost" onClick={() => setAsking(false)}>
                {t('shell-task.shell.endAsk.cancel')}
              </Button>
              <Button variant="danger" part="side.shell.endAsk.ok" onClick={() => (setAsking(false), end())}>
                {t(tui ? 'shell-task.term.end' : 'shell-task.shell.end')}
              </Button>
            </Inline>
          }
        />
      </Show>
    </Stack>
  );
}
