// The composer (ADR-0191 §1, ADR-0235): the app's prompt box beside what was picked, with its project, its agent and its mode,
// then the corner card that follows the task. A frame of the extension's own over the page; its page is the whole window,
// transparent, so the box sits where the picks are and its lists open around it.

import { For, Show, createEffect, createMemo, createResource, createSignal, onCleanup, onMount, type JSX } from 'solid-js';
import { DEFAULT_WISP, client, hostOf, isHere, type Kept } from '../api.ts';
import { ext } from '../chrome.ts';
import { composerAt, composerWidth, thumb } from '../geometry.ts';
import { t } from '../i18n.ts';
import { AtWork, Button, Icon, IconButton } from '../ui.tsx';
import type { Compose, Draft, FrameMsg, PagePick, ToWorker } from '../wire.ts';
import { CardView, type Sent } from './Card.tsx';
import { Agents, Mark, Modes, Projects, type Run } from './lists.tsx';
import { asMode, chipOf, fits, nextMode, projectOf, runnerWords, whyLine, type Mode } from './model.ts';

const chrome = ext();
const send = <T,>(m: ToWorker): Promise<T> => chrome.runtime.sendMessage<T>(m);
const frame = (f: FrameMsg): Promise<unknown> => send({ t: 'frame', frame: f });

const NO_PROJECT = '';

/** What the box offers here: the worker asked for it as you started pointing. */
async function warm(url: string): Promise<Compose> {
  const got = await send<Compose | { error: string }>({ t: 'warm', url });
  if ('error' in got) throw new Error(got.error);
  return got;
}

async function kept(): Promise<Kept> {
  const v = await chrome.storage.local.get(['wisp', 'key']);
  return { wisp: typeof v['wisp'] === 'string' && v['wisp'] ? v['wisp'] : DEFAULT_WISP, ...(typeof v['key'] === 'string' && { key: v['key'] }) };
}

export function App(): JSX.Element {
  const k = decodeURIComponent(location.hash.slice(1));
  const [draft] = createResource(async () => (k ? await send<Draft | null>({ t: 'draft', k }) : null));
  const [conn] = createResource(async () => {
    const c = await kept();
    return { c, api: client(c) };
  });
  const [sent, setSent] = createSignal<Sent | undefined>();
  // a draft already used (the frame reloaded) or never made: nothing to compose
  createEffect(() => draft.state === 'ready' && !draft() && void frame({ t: 'close' }));

  // Esc anywhere: the composer goes (the draft with it); the card stays until closed
  const onKey = (e: KeyboardEvent): void => {
    if (e.key === 'Escape' && !sent() && !e.defaultPrevented) void frame({ t: 'close' });
  };
  onMount(() => window.addEventListener('keydown', onKey));
  onCleanup(() => window.removeEventListener('keydown', onKey));

  return (
    <Show when={conn()} keyed>
      {(cn) => (
        <Show when={sent()} keyed fallback={<Show when={draft()} keyed>{(d) => <Composer k={k} draft={d} conn={cn} onSent={setSent} />}</Show>}>
          {(s) => <CardView sent={s} base={cn.c.wisp} api={cn.api} />}
        </Show>
      )}
    </Show>
  );
}

type List = 'project' | 'agent' | 'mode';

/** What went wrong, and the one thing that may help. */
interface Wrong {
  readonly says: string;
  readonly act?: { readonly name: string; readonly go: () => void };
}

function Composer(props: { readonly k: string; readonly draft: Draft; readonly conn: { c: Kept; api: ReturnType<typeof client> }; readonly onSent: (s: Sent) => void }): JSX.Element {
  const { api, base } = { api: props.conn.api, base: props.conn.c.wisp };
  const [c, setC] = createSignal<Compose | undefined>();
  const [wrong, setWrong] = createSignal<Wrong | undefined>();
  const [text, setText] = createSignal('');
  const [picks, setPicks] = createSignal<readonly PagePick[]>(props.draft.picks);
  // the screenshots come after the box: until then each pick holds its place
  const shot = props.draft.picks.filter((p) => p.shot);
  const [images, setImages] = createSignal<ReadonlyMap<string, string> | undefined>(shot.length ? undefined : new Map());
  const pictured = (shot.length ? send<string[] | { error: string }>({ t: 'images', k: props.k }).catch(() => []) : Promise.resolve([])).then((got) => {
    const by = new Map(shot.flatMap((p, i) => (Array.isArray(got) && got[i] ? [[p.id, got[i]] as const] : [])));
    setImages(by);
    return by;
  });
  const [cwd, setCwd] = createSignal(NO_PROJECT);
  const [moved, setMoved] = createSignal(false);
  const [run, setRun] = createSignal<Run>({ agent: '', model: '', effort: '' });
  const [mode, setMode] = createSignal<Mode>('auto');
  const [sending, setSending] = createSignal(false);
  const [gone, setGone] = createSignal(false);
  const [list, setList] = createSignal<List | undefined>();
  const [height, setHeight] = createSignal(180);
  const by: Partial<Record<List, HTMLButtonElement>> = {};
  let input!: HTMLTextAreaElement;
  let box!: HTMLDivElement;

  const settings = (): void => void chrome.tabs.create({ url: `${base}/settings/agents` });
  const load = (): void => {
    setWrong(undefined);
    warm(props.draft.url).then(
      (got) => {
        setC(got);
        void chrome.storage.local.set({ theme: got.theme ?? '' });
        setCwd(got.matched?.path ?? got.projects[0]?.path ?? NO_PROJECT);
        setRun({ agent: got.pick.agent, model: got.pick.model, effort: got.pick.effort });
        setMode(asMode(got.pick.mode));
        if (!got.harnesses.length) setWrong({ says: t('compose.noAgent'), act: { name: t('compose.getAgent'), go: settings } });
      },
      (e: unknown) => setWrong({ says: said(e), act: { name: t('compose.again'), go: load } }),
    );
  };
  onMount(() => {
    if (props.conn.c.key) load();
    else setWrong({ says: t('compose.unpaired') });
    const ro = new ResizeObserver(() => setHeight(box.offsetHeight));
    ro.observe(box);
    onCleanup(() => ro.disconnect());
    requestAnimationFrame(() => input.focus());
  });

  const [view, setView] = createSignal<readonly [number, number]>([innerWidth, innerHeight]);
  const onSize = (): void => void setView([innerWidth, innerHeight]);
  window.addEventListener('resize', onSize);
  onCleanup(() => window.removeEventListener('resize', onSize));
  const width = (): number => composerWidth(view()[0]);
  const at = createMemo(() => composerAt(props.draft.near, width(), height(), view()[0], view()[1]));
  const harness = createMemo(() => c()?.harnesses.find((h) => h.id === run().agent));
  const project = createMemo(() => ((x) => x && projectOf(x, cwd()))(c()));
  // said while it's wisp's own guess: once you pick, there's nothing to explain
  const why = createMemo(() => ((x) => (x && !moved() ? whyLine(x, props.draft.url) : undefined))(c()));
  const empty = (): boolean => text().trim() === '' && picks().length === 0;
  const ready = (): boolean => !empty() && (c()?.harnesses.length ?? 0) > 0;

  const back = (): void => {
    setList(undefined);
    input.focus();
  };
  const toggle = (l: List): void => void setList((x) => (x === l ? undefined : l));

  async function start(): Promise<void> {
    if (sending() || !ready()) return;
    setSending(true);
    setWrong(undefined);
    setList(undefined);
    try {
      const attachments = [];
      const got = await pictured;
      for (const p of picks()) {
        const image = got.get(p.id);
        if (!image) continue;
        const blob = await (await fetch(image)).blob();
        attachments.push(await api.upload(p.shot, blob));
      }
      const r = run();
      const s = await api.start({
        url: props.draft.url,
        title: props.draft.title,
        prompt: text(),
        picks: picks().map(({ id, ...p }) => ({ ...p, shot: got.has(id) ? p.shot : '' })),
        ...(cwd() && { cwd: cwd() }),
        ...(r.agent && { agent: r.agent }),
        ...(r.model && { model: r.model }),
        ...(r.effort && { effort: r.effort }),
        mode: mode(),
        attachments,
      });
      // out of sight while the frame shrinks to the corner
      setGone(true);
      await frame({ t: 'card' });
      props.onSent({ id: s.id, names: new Map((c()?.harnesses ?? []).map((h) => [h.id, h.name])) });
    } catch (e) {
      setWrong({ says: said(e) });
      setSending(false);
      input.focus();
    }
  }

  const grow = (): void => {
    input.style.height = 'auto';
    input.style.height = `${input.scrollHeight}px`;
  };
  const onKey = (e: KeyboardEvent): void => {
    if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) {
      e.preventDefault();
      void start();
    } else if (e.key === 'Tab' && e.shiftKey) {
      e.preventDefault();
      setMode(nextMode);
    }
  };

  const opens = (l: List) => ({ by: () => by[l], box: () => box, onClose: () => list() === l && back() });
  const agentWords = (): string => fits(runnerWords(harness(), run().model, run().effort), t(`mode.${mode()}`), width() - 48);

  return (
    <>
      <div ref={box} data-ui="box" data-gone={gone() ? '' : undefined} role="dialog" aria-label="wisp" style={{ '--x': `${at()[0]}px`, '--y': `${at()[1]}px`, '--w': `${width()}px` }}>
        <div data-ui="line">
          <button ref={(el) => (by.project = el)} type="button" data-ui="pick" aria-haspopup="menu" aria-expanded={list() === 'project'} aria-label={`${t('home.project')}: ${project()?.name ?? t('home.noProject')}`} disabled={!c() || sending()} onClick={() => toggle('project')}>
            <Icon name="folder" />
            <Loaded when={c() !== undefined || wrong() !== undefined}>{c() ? (project()?.name ?? t('home.noProject')) : t('home.project')}</Loaded>
          </button>
          <span data-ui="pick" title={hostOf(base)}>
            <Icon name={isHere(base) ? 'pc' : 'cloud'} />
            <span data-ui="cut">{isHere(base) ? t('home.here') : hostOf(base)}</span>
          </span>
          <Show when={why()}>
            {(w) => (
              <span data-ui="small" data-why="" title={w().whole}>
                {w().short}
              </span>
            )}
          </Show>
          <span data-ui="grow" />
          <IconButton name="x" small label={t('home.close')} onPress={() => void frame({ t: 'close' })} />
        </div>
        <textarea
          ref={input}
          data-ui="words"
          rows={2}
          aria-label={t('home.placeholder')}
          placeholder={t('home.placeholder')}
          value={text()}
          readOnly={sending()}
          onInput={(e) => {
            setText(e.currentTarget.value);
            grow();
          }}
          onKeyDown={onKey}
        />
        <Show when={picks().length > 0}>
          <div data-ui="shots" role="list" aria-label={t('home.picked')}>
            <For each={picks()}>
              {(p) => {
                const chip = chipOf(p);
                const size = thumb(p.rect);
                const n = props.draft.picks.indexOf(p) + 1;
                return (
                  <div data-ui="shot" role="listitem" title={p.selector || chip.label}>
                    <Show when={p.shot && (!images() || images()?.has(p.id))} fallback={<Icon name={chip.icon} />}>
                      <span data-ui="thumb" data-cut={size.cut ? '' : undefined} style={{ '--w': `${size.w}px` }}>
                        <Show when={images()?.get(p.id)}>{(src) => <img src={src()} alt="" />}</Show>
                      </span>
                    </Show>
                    <Show when={props.draft.picks.length > 1}>
                      <b>{n}</b>
                    </Show>
                    <span data-ui="cut">{chip.label}</span>
                    <IconButton
                      name="x"
                      small
                      label={t('home.remove', { what: chip.label })}
                      onPress={() => {
                        setPicks((ps) => ps.filter((x) => x.id !== p.id));
                        input.focus();
                      }}
                    />
                  </div>
                );
              }}
            </For>
          </div>
        </Show>
        <Show when={wrong()}>
          {(w) => (
            <div data-ui="wrong">
              <p data-ui="alert" role="alert">
                {w().says}
              </p>
              <Show when={w().act}>{(a) => <Button onPress={a().go}>{a().name}</Button>}</Show>
            </div>
          )}
        </Show>
        <div data-ui="line" data-bar="">
          <button ref={(el) => (by.agent = el)} type="button" data-ui="pick" title={t('runner.title')} aria-haspopup="menu" aria-expanded={list() === 'agent'} disabled={!c()?.harnesses.length || sending()} onClick={() => toggle('agent')}>
            <Mark agent={run().agent} />
            <Loaded when={c() !== undefined || wrong() !== undefined}>{agentWords()}</Loaded>
          </button>
          <button ref={(el) => (by.mode = el)} type="button" data-ui="pick" title={`${t('mode.sheet')}. ${t('mode.next')}`} aria-haspopup="menu" aria-expanded={list() === 'mode'} disabled={sending()} onClick={() => toggle('mode')}>
            <Icon name="shield" />
            <span data-ui="cut">{t(`mode.${mode()}`)}</span>
          </button>
          <button type="button" data-ui="send" data-off={ready() ? undefined : ''} aria-label={sending() ? t('home.sending') : t('home.send')} title={sending() ? t('home.sending') : t('home.send')} aria-busy={sending()} onClick={() => void start()}>
            <Show when={sending()} fallback={<Icon name="up" />}>
              <AtWork />
            </Show>
          </button>
        </div>
      </div>
      <Show when={c()} keyed>
        {(x) => (
          <>
            <Show when={list() === 'project'}>
              <Projects
                {...opens('project')}
                compose={x}
                value={cwd()}
                onPick={(p) => {
                  setCwd(p);
                  setMoved(true);
                  back();
                }}
              />
            </Show>
            <Show when={list() === 'agent'}>
              <Agents {...opens('agent')} compose={x} run={run()} onRun={setRun} onDone={back} onSettings={settings} />
            </Show>
          </>
        )}
      </Show>
      <Show when={list() === 'mode'}>
        <Modes
          {...opens('mode')}
          value={mode()}
          onPick={(m) => {
            setMode(m);
            back();
          }}
        />
      </Show>
    </>
  );
}

const said = (e: unknown): string => (e instanceof Error ? e.message : String(e));

/** A word, or while wisp is asked for it a line as long as one: nothing moves when it comes. */
function Loaded(props: { readonly when: boolean; readonly children: JSX.Element }): JSX.Element {
  return (
    <Show when={props.when} fallback={<span data-ui="bone" />}>
      <span data-ui="cut">{props.children}</span>
    </Show>
  );
}
