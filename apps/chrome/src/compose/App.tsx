// The composer (ADR-0191 §1): wisp's own New task box (`Launcher`, the kit's CSS and tokens) beside what was picked,
// with its project selector (the palette's list), its harness pill (the harness picker) and its mode, then the corner
// card that follows the task. A frame of the extension's own over the page; its page is the whole window, transparent,
// so the box sits where the picks are and the pickers open as they do in wisp.

import { Show, createEffect, createMemo, createResource, createSignal, onCleanup, onMount, type JSX } from 'solid-js';
import {
  Button,
  Callout,
  Dialog,
  Float,
  HarnessPicker,
  Inline,
  Launcher,
  PaletteSheet,
  Stack,
  TaskCard,
  Text,
  matchesQuery,
  type HarnessPickerPane,
  type LauncherProps,
  type PaletteRow,
} from '@wisp/ui';
import type { ProjectColor } from '@wisp/tokens';
import { client, type Kept } from '../api.ts';
import { ext } from '../chrome.ts';
import { composerAt } from '../geometry.ts';
import { t } from '../i18n.ts';
import type { Compose, Draft, FrameMsg, PagePick, TaskCard as Card, ToWorker } from '../wire.ts';
import { MODE_ICON, asMode, chipOf, ended, levelWord, modeMenu, projectOf, runnerWords, statusOf, whyLine, type Mode } from './model.ts';
import { logoOf } from './logos.ts';

const chrome = ext();
const send = <T,>(m: ToWorker): Promise<T> => chrome.runtime.sendMessage<T>(m);
const frame = (f: FrameMsg): Promise<unknown> => send({ t: 'frame', frame: f });

const WIDTH = 560;
const NO_FOLDER = '';

async function kept(): Promise<Kept> {
  const v = await chrome.storage.local.get(['wisp', 'key']);
  return { wisp: typeof v['wisp'] === 'string' && v['wisp'] ? v['wisp'] : 'http://127.0.0.1:4477', ...(typeof v['key'] === 'string' && { key: v['key'] }) };
}

export function App(): JSX.Element {
  const k = decodeURIComponent(location.hash.slice(1));
  const [draft] = createResource(async () => (k ? await send<Draft | null>({ t: 'draft', k }) : null));
  const [conn] = createResource(async () => {
    const c = await kept();
    return { c, api: client(c) };
  });
  const [started, setStarted] = createSignal<{ id: string; base: string; names: ReadonlyMap<string, string>; color: string } | undefined>();
  // a draft already used (the frame reloaded) or never made: nothing to compose
  createEffect(() => draft.state === 'ready' && !draft() && void frame({ t: 'close' }));

  // Esc anywhere: the composer goes (the draft with it); the card stays until closed
  const onKey = (e: KeyboardEvent): void => {
    if (e.key === 'Escape' && !started() && !e.defaultPrevented) void frame({ t: 'close' });
  };
  onMount(() => window.addEventListener('keydown', onKey));
  onCleanup(() => window.removeEventListener('keydown', onKey));

  return (
    <Show when={conn()} keyed>
      {(cn) => (
        <Show when={started()} keyed fallback={<Show when={draft()} keyed>{(d) => <Composer draft={d} conn={cn} onStarted={(id, names, color) => setStarted({ id, base: cn.c.wisp, names, color })} />}</Show>}>
          {(s) => <CardView id={s.id} base={s.base} api={cn.api} names={s.names} color={s.color} />}
        </Show>
      )}
    </Show>
  );
}

function Composer(props: { readonly draft: Draft; readonly conn: { c: Kept; api: ReturnType<typeof client> }; readonly onStarted: (id: string, names: ReadonlyMap<string, string>, color: string) => void }): JSX.Element {
  const api = props.conn.api;
  const [c, setC] = createSignal<Compose | undefined>();
  const [error, setError] = createSignal<string | undefined>(props.conn.c.key ? undefined : t('compose.unpaired'));
  const [text, setText] = createSignal('');
  const [picks, setPicks] = createSignal<readonly PagePick[]>(props.draft.picks);
  const [cwd, setCwd] = createSignal(NO_FOLDER);
  const [agent, setAgent] = createSignal('');
  const [model, setModel] = createSignal('');
  const [effort, setEffort] = createSignal('');
  const [mode, setMode] = createSignal<Mode>('auto');
  const [sending, setSending] = createSignal(false);
  const [picker, setPicker] = createSignal(false);
  const [focused, setFocused] = createSignal('');
  const [palette, setPalette] = createSignal(false);
  let pill: Element | undefined;
  let input: HTMLTextAreaElement | undefined;
  let box: HTMLDivElement | undefined;
  const [height, setHeight] = createSignal(200);

  onMount(() => {
    if (!props.conn.c.key) return;
    api.compose(props.draft.url).then(
      (got) => {
        setC(got);
        setCwd(got.matched?.path ?? got.projects[0]?.path ?? NO_FOLDER);
        setAgent(got.pick.agent);
        setModel(got.pick.model);
        setEffort(got.pick.effort);
        setMode(asMode(got.pick.mode));
        if (!got.harnesses.length) setError(t('compose.noHarness'));
      },
      (e: unknown) => setError(e instanceof Error ? e.message : String(e)),
    );
    if (box && typeof ResizeObserver === 'function') {
      const ro = new ResizeObserver(() => setHeight(box?.offsetHeight ?? 200));
      ro.observe(box);
      onCleanup(() => ro.disconnect());
    }
  });

  const width = (): number => Math.min(WIDTH, innerWidth - 24);
  const at = createMemo(() => composerAt(props.draft.near, width(), height(), innerWidth, innerHeight));
  const harness = createMemo(() => c()?.harnesses.find((h) => h.id === agent()));
  const project = createMemo(() => (c() ? projectOf(c() as Compose, cwd()) : undefined));

  async function start(): Promise<void> {
    if (sending() || !c() || (text().trim() === '' && picks().length === 0)) return;
    setSending(true);
    setError(undefined);
    try {
      const attachments = [];
      for (const p of picks()) {
        if (!p.image || !p.shot) continue;
        const blob = await (await fetch(p.image)).blob();
        attachments.push(await api.upload(p.shot, blob));
      }
      const s = await api.start({
        url: props.draft.url,
        title: props.draft.title,
        prompt: text(),
        picks: picks().map(({ id: _id, image: _image, ...p }) => p),
        ...(cwd() && { cwd: cwd() }),
        ...(agent() && { agent: agent() }),
        ...(model() && { model: model() }),
        ...(effort() && { effort: effort() }),
        mode: mode(),
        attachments,
      });
      await frame({ t: 'card' });
      props.onStarted(s.id, new Map((c()?.harnesses ?? []).map((h) => [h.id, h.name])), cwd() ? project()?.color || 'slate' : '');
    } catch (e) {
      setError(e instanceof Error ? e.message : String(e));
      setSending(false);
    }
  }

  const runner = createMemo((): LauncherProps['runner'] => {
    const w = runnerWords(harness(), model(), effort());
    const logo = logoOf(agent());
    return {
      label: w.label,
      title: t('runner.title'),
      auto: false,
      pick: w.pick,
      pickTitle: t('runner.title'),
      compare: '',
      compareInMenu: true,
      ...(logo && { logo }),
      act: { onClick: () => (setFocused(agent()), setPicker(!picker())) },
      open: picker(),
    };
  });

  const pane = createMemo((): HarnessPickerPane => {
    const h = c()?.harnesses.find((x) => x.id === focused());
    const mine = focused() === agent();
    const levels = h?.efforts ?? [];
    return {
      label: t('runner.model'),
      groups: [{ head: t('runner.model'), items: [{ id: '', label: t('runner.default') }, ...(h?.models ?? []).filter((m) => m.id !== '' && m.id !== 'default').map((m) => ({ id: m.id, label: m.label }))] }],
      value: mine ? model() : '',
      onPick: (id) => {
        if (!h) return;
        if (!mine) (setAgent(h.id), setEffort(''));
        setModel(id);
        setPicker(false);
        input?.focus();
      },
      empty: t('runner.none'),
      ...(levels.length > 0 && {
        thinking: {
          heading: t('runner.thinking'),
          stops: ['', ...levels],
          value: mine ? effort() : '',
          onChange: (e: string) => {
            if (!mine && h) (setAgent(h.id), setModel(''));
            setEffort(e);
          },
          label: (e: string) => (e ? levelWord(e) : t('runner.default')),
          hint: (e: string) => (e in HINTS ? t(HINTS[e] ?? 'runner.hint.default') : ''),
          aria: { label: t('runner.thinkingLevel'), valueText: (e: string) => t('runner.thinkingIs', { level: levelWord(e) }) },
        },
      }),
    };
  });

  const extras = createMemo(() =>
    picks().map((p) => {
      const chip = chipOf(p);
      return {
        id: p.id,
        icon: chip.icon,
        label: chip.label,
        removeLabel: t('home.remove', { what: chip.label }),
        onRemove: () => setPicks((ps) => ps.filter((x) => x.id !== p.id)),
      };
    }),
  );

  const why = (): string => (c() ? whyLine(c() as Compose, props.draft.url) : t('compose.loading'));

  return (
    <>
      <Float x={at()[0]} y={at()[1]} width={width()} part="chrome.composer" ref={(el) => (box = el)}>
        <Stack gap="2">
          <Launcher
            inLabel={t('home.in')}
            place={{
              label: project()?.name ?? t('home.noFolder'),
              colors: project() ? [project()?.color || 'slate'] : [],
              ...(!project() && { icon: 'folder' as const }),
              title: t('home.project'),
              onOpen: () => setPalette(true),
            }}
            placeholder={t('home.placeholder')}
            value={text()}
            onInput={(v) => setText(v)}
            onSend={() => void start()}
            onKey={(e) => {
              if (e.key === 'Tab' && e.shiftKey) {
                setMode((m) => MODES_NEXT[m]);
                return true;
              }
              return false;
            }}
            inputRef={(el) => {
              input = el;
              requestAnimationFrame(() => el.focus());
            }}
            mode={{ label: t(`mode.${mode()}`), title: t('mode.title'), icon: MODE_ICON[mode()], act: { menu: { title: t('mode.sheet'), items: modeMenu(mode()), onSelect: (v) => setMode(asMode(v)) } } }}
            runner={runner()}
            lead={[]}
            mid={[]}
            tail={[]}
            sendLabel={t('home.send')}
            {...(sending() && { sendAct: { pending: true } })}
            {...(text().trim() === '' && picks().length === 0 && { sendOff: true })}
            extras={extras()}
            recipes={{ label: '', empty: '', add: '', issue: '', issueTitle: '', inMore: true }}
          />
          <Show when={error()} fallback={<Text size="sm" tone="muted">{why()}</Text>}>
            {(e) => <Callout tone="warn">{e()}</Callout>}
          </Show>
        </Stack>
      </Float>
      <Show when={picker() && c()}>
        <HarnessPicker
          anchor={() => pill ?? document.querySelector('[data-kit="runners"]')}
          label={t('runner.title')}
          head={t('runner.harness')}
          rows={(c()?.harnesses ?? []).map((h) => ({
            id: h.id,
            name: h.name,
            logo: logoOf(h.id),
            sub: h.signedIn ? runnerWords(h, h.id === agent() ? model() : '', h.id === agent() ? effort() : '').pick : t('runner.signedOut'),
            off: !h.signedIn,
          }))}
          inUse={agent()}
          inUseLabel={t('runner.inUse')}
          focused={focused() || agent()}
          onPreview={setFocused}
          onUse={(id) => {
            setFocused(id);
            if (id !== agent()) (setAgent(id), setModel(''), setEffort(''));
          }}
          pane={pane()}
          onClose={() => (setPicker(false), input?.focus())}
        />
      </Show>
      <ProjectPalette open={palette()} compose={c()} value={cwd()} onPick={(p) => (setCwd(p), setPalette(false), input?.focus())} onClose={() => (setPalette(false), input?.focus())} />
    </>
  );
}

/** The card's third line: the harness's mark and name, and the project. */
function runOf(c: Card, name: string): { logo?: string; harness: string; where: string; title: string } {
  const logo = logoOf(c.agent);
  return { harness: name, where: c.project, title: name, ...(logo !== undefined && { logo }) };
}

const MODES_NEXT: Readonly<Record<Mode, Mode>> = { plan: 'edits', edits: 'auto', auto: 'plan' };
const HINTS: Readonly<Record<string, Parameters<typeof t>[0]>> = {
  '': 'runner.hint.default',
  low: 'runner.hint.low',
  medium: 'runner.hint.medium',
  high: 'runner.hint.high',
  xhigh: 'runner.hint.xhigh',
  max: 'runner.hint.max',
};

/** The project list, as ⌘P's: the projects, then No folder; type to narrow, ↑ ↓, Enter. */
function ProjectPalette(props: { readonly open: boolean; readonly compose: Compose | undefined; readonly value: string; readonly onPick: (path: string) => void; readonly onClose: () => void }): JSX.Element {
  const [q, setQ] = createSignal('');
  const [sel, setSel] = createSignal(0);
  const all = createMemo(() => [...(props.compose?.projects ?? []).map((p) => ({ value: p.path, label: p.name, hint: p.path, color: p.color })), { value: NO_FOLDER, label: t('home.noFolder'), hint: '', color: '' }]);
  const shown = createMemo(() => all().filter((r) => matchesQuery(r, q())));
  const rows = createMemo((): PaletteRow[] =>
    shown().map((r, i) => ({
      id: r.value || 'none',
      ...(i === 0 && { head: t('home.projects') }),
      label: [[r.label, false]],
      ...(r.hint && { sub: r.hint }),
      ...(r.value ? { dot: `pc-${r.color || 'slate'}` as ProjectColor, dotName: r.label } : { icon: 'folder' as const }),
    })),
  );
  const pick = (i: number): void => {
    const r = shown()[i];
    if (r) props.onPick(r.value);
  };
  return (
    <Dialog open={props.open} title={t('home.projects')} place="top" bare onOpenChange={(o) => !o && props.onClose()} part="chrome.projects">
      <PaletteSheet
        value={q()}
        placeholder={t('home.findProject')}
        label={t('home.projects')}
        rows={rows()}
        selected={sel()}
        empty={t('home.noProject', { q: q().trim() })}
        foot={{ navigate: t('pick.navigate'), open: t('pick.open'), close: t('pick.close') }}
        onInput={(v) => (setQ(v), setSel(0))}
        onKeyDown={(e) => {
          const n = shown().length;
          if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
            e.preventDefault();
            if (n) setSel((s) => (s + (e.key === 'ArrowDown' ? 1 : n - 1)) % n);
          } else if (e.key === 'Enter' && !e.isComposing) {
            e.preventDefault();
            pick(sel());
          }
        }}
        onPick={pick}
        onHover={setSel}
        inputRef={(el) => requestAnimationFrame(() => el.focus())}
      />
    </Dialog>
  );
}

/** The corner card: the task's title, what it's doing, Open in wisp, Reload when done. One long poll open at a time. */
function CardView(props: { readonly id: string; readonly base: string; readonly api: ReturnType<typeof client>; readonly names: ReadonlyMap<string, string>; readonly color: string }): JSX.Element {
  const [card, setCard] = createSignal<Card | undefined>();
  const [lost, setLost] = createSignal(false);
  const [reload, setReload] = createSignal(false);
  const stop = new AbortController();
  onCleanup(() => stop.abort());
  onMount(() => {
    void (async () => {
      let after: string | undefined;
      let misses = 0;
      while (!stop.signal.aborted) {
        try {
          const c = await props.api.task(props.id, after, stop.signal);
          misses = 0;
          after = c.key;
          setCard(c);
          if (ended(c)) {
            if (reload()) void frame({ t: 'reload' });
            return;
          }
        } catch {
          if (stop.signal.aborted) return;
          misses += 1;
          if (misses > 5) return void setLost(true);
          await new Promise((r) => setTimeout(r, 2000 * misses));
        }
      }
    })();
  });
  const open = (): void => void chrome.tabs.create({ url: `${props.base}/task/${encodeURIComponent(props.id)}` });
  return (
    <Float x={0} y={0} part="chrome.card">
      <Stack gap="2" pad="3" surface="surface" border="line" radius="lg" shadow="2">
        <TaskCard
          id={props.id}
          title={card()?.title ?? t('card.starting')}
          sub={lost() ? t('card.lost') : (card()?.doing ?? '')}
          color={props.color}
          status={card() ? statusOf(card() as Card) : { label: t('card.starting'), tone: 'info' }}
          {...((c) => c && { run: runOf(c, props.names.get(c.agent) ?? c.agent) })(card())}
          time=""
          timeTitle=""
          laterLabel=""
          doneLabel=""
          onOpen={open}
        />
        <Inline gap="2" justify="between">
          <Inline gap="2">
            <Button size="sm" variant="secondary" onClick={open}>
              {t('card.open')}
            </Button>
            <Show when={!card() || !ended(card() as Card)}>
              <Button size="sm" variant="secondary" pressed={reload()} onClick={() => setReload(!reload())}>
                {reload() ? t('card.reloadOn') : t('card.reload')}
              </Button>
            </Show>
          </Inline>
          <Button size="sm" variant="ghost" icon="x" onClick={() => void frame({ t: 'close' })}>
            {t('card.close')}
          </Button>
        </Inline>
      </Stack>
    </Float>
  );
}
