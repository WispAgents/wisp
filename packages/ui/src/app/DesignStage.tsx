// Design mode's stage (ADR-0182, design/design-mode.md, the owner's pick B "Review pins"): the task's app beside its
// chat, with the review tools over it. One line of bar (it never wraps: the tools fold to their icons, then the address
// narrows), the page at the size picked (scaled down to fit when it's bigger than the stage, never up), the notes
// floating top-right (each pin's number, its words and where it is, folded to a count), and under it all the console
// drawer (the page's console, its failed requests, the dev server's output). The caller owns every state: this draws
// it and says what was pressed. Loads with the stage (a lazy view), so its sheet stays out of the first page.
import { For, Show, createEffect, createSignal, on, onCleanup, onMount, type JSX } from 'solid-js';
import { flag, sub, type KitProps, type PartName } from '../core/props.ts';
import { Icon } from '../content/Icon.tsx';
import { ForKeyed } from '../core/keyed.tsx';
import type { IconName } from '../content/icons.ts';
import { Button, IconButton } from '../controls/Button.tsx';
import { Menu } from '../controls/Menu.tsx';
import { Input } from '../controls/Input.tsx';
import type { MenuEntry } from '../controls/menu-entries.ts';
import '../css/design-stage.css';

export type DesignTool = 'pin' | 'area' | 'draw';
export type DesignPinState = 'draft' | 'sent' | 'done';

export interface DesignNote {
  readonly key: string;
  readonly n: number;
  readonly state: DesignPinState;
  /** what you wrote */
  readonly note: string;
  /** where it is: `h4 "Simple pricing"`, `.s-card:nth(2)`, `area 300×110` */
  readonly where: string;
  /** a small picture of it (a data URL), when the page could be drawn */
  readonly thumb?: string | undefined;
  /** the words as typed; `done`: the field was left (Enter, a click elsewhere), keep them now */
  readonly onNote: (v: string, done?: boolean) => void;
  readonly onRemove: () => void;
  /** shows it on the page (scrolls there, flashes it) */
  readonly onShow: () => void;
}

export interface DesignConsoleLine {
  readonly key: string;
  /** error, warn, info, log, net (a failed request), page (a page loaded) */
  readonly level: string;
  readonly text: string;
  readonly page?: string | undefined;
}

export interface DesignSize {
  readonly id: string;
  readonly label: string;
  readonly icon: IconName;
  /** 0 × 0: as big as the stage */
  readonly width: number;
  readonly height: number;
}

export interface DesignStageLabels {
  readonly pin: string;
  readonly area: string;
  readonly draw: string;
  readonly shot: string;
  readonly toolWait: string;
  readonly back: string;
  readonly forward: string;
  readonly reload: string;
  readonly address: string;
  readonly size: string;
  readonly rotate: string;
  readonly custom: string;
  readonly customAsk: string;
  readonly console: string;
  readonly server: string;
  readonly errorsOnly: string;
  readonly clear: string;
  readonly quiet: string;
  readonly notes: string;
  readonly notesEmpty: string;
  readonly notePlaceholder: string;
  readonly remove: string;
  readonly send: string;
  readonly clearDone: string;
  readonly hide: string;
  readonly open: string;
  readonly undock: string;
  readonly dock: string;
  readonly frame: string;
  readonly state: Readonly<Record<DesignPinState, string>>;
}

export interface DesignStageProps extends KitProps {
  /** the page's address as the bar shows it (`localhost:41664/pricing`) */
  readonly address: string;
  /** what's shown is up (the dot is green), or still coming */
  readonly live: boolean;
  /** what's attached, when it isn't the task's own app ("Standup board") */
  readonly label?: string | undefined;
  readonly onAddress: (v: string) => void;
  readonly onBack: () => void;
  readonly onForward: () => void;
  readonly onReload: () => void;
  /** the frame's page, through the preview's proxy; absent: `children` (starting, the command, how it ended) */
  readonly src?: string | undefined;
  readonly onFrame?: (el: HTMLIFrameElement) => void;
  readonly onFrameLoad?: () => void;
  readonly tool?: DesignTool | undefined;
  /** the page's script answered: the tools work */
  readonly ready: boolean;
  /** a screenshot is being drawn */
  readonly capturing?: boolean;
  readonly onTool: (t: DesignTool | undefined) => void;
  readonly onShot: () => void;
  readonly sizes: readonly DesignSize[];
  /** the size picked (an id of `sizes`, or `custom`) and what it is */
  readonly size: string;
  readonly width: number;
  readonly height: number;
  readonly onSize: (id: string) => void;
  readonly onRotate: () => void;
  /** Custom size… was picked: a field for `390x844` in the size's place until Enter or Escape */
  readonly customOpen?: boolean;
  /** what the custom field said (Enter), or nothing (Escape, or it lost the focus) */
  readonly onCustom?: (v: string | undefined) => void;
  /** the custom field's refusal, under it */
  readonly customError?: string | undefined;
  readonly notes: readonly DesignNote[];
  readonly notesOpen: boolean;
  readonly onNotesOpen: (open: boolean) => void;
  /** the note being written gets the caret (a pin just dropped) */
  readonly focusNote?: string | undefined;
  /** Send n notes: they go as the task's follow-up, alone */
  readonly onSend?: (() => void) | undefined;
  readonly sendLabel: string;
  readonly sending?: boolean;
  readonly onClearDone?: (() => void) | undefined;
  readonly console: readonly DesignConsoleLine[];
  /** how many errors and failed requests: the Console button's badge */
  readonly serious: number;
  readonly consoleOpen: boolean;
  readonly onConsoleOpen: (open: boolean) => void;
  readonly consoleTab: 'console' | 'server';
  readonly onConsoleTab: (t: 'console' | 'server') => void;
  readonly errorsOnly: boolean;
  readonly onErrorsOnly: (on: boolean) => void;
  readonly onClearConsole: () => void;
  /** the dev server's output (a Terminal), for the Server tab; absent: no tab */
  readonly server?: JSX.Element;
  readonly onOpen: () => void;
  /** Undock (the stage in a window of its own) or Dock (back beside the chat); absent: neither */
  readonly dock?: { readonly docked: boolean; readonly onClick: () => void } | undefined;
  /** Leave Design, last on the bar so it's there whatever the chat column beside it has room for (the head's Design
   *  can sit under the list's floating bar: the owner's report, 2026-12-11); absent: none. Additive. */
  readonly close?: { readonly label: string; readonly onClick: () => void } | undefined;
  readonly labels: DesignStageLabels;
  /** what shows in the frame's place until there's a page */
  readonly children?: JSX.Element;
  /** a device's screen (DeviceScreen) in the page's place: it wins over `src` and `children`. Additive (ADR-0188). */
  readonly screen?: JSX.Element | undefined;
  /** what the bar shows in place of the page's back, forward, reload, address and size (a device's Home, Rotate and
   *  controls). Additive (ADR-0188). */
  readonly bar?: JSX.Element | undefined;
  /** before the page's controls: what the stage shows (the app, or a device). Additive (ADR-0188). */
  readonly target?: JSX.Element | undefined;
  /** the tools offered (default all four; a device has no Draw). Additive (ADR-0188). */
  readonly tools?: readonly DesignTool[] | undefined;
}

const TOOLS: readonly { readonly id: DesignTool; readonly icon: IconName; readonly label: (l: DesignStageLabels) => string }[] = [
  { id: 'pin', icon: 'pin', label: (l) => l.pin },
  { id: 'area', icon: 'area', label: (l) => l.area },
  { id: 'draw', icon: 'pen', label: (l) => l.draw },
];

/** How much a page `w`×`h` is shrunk to fit a stage `bw`×`bh` (never grown): 1 fits as is. */
export function fitScale(w: number, h: number, bw: number, bh: number): number {
  if (w <= 0 || h <= 0 || bw <= 0 || bh <= 0) return 1;
  return Math.min(1, bw / w, bh / h);
}

export function DesignStage(props: DesignStageProps): JSX.Element {
  const part = (): PartName => props.part ?? 'design.stage';
  const l = (): DesignStageLabels => props.labels;
  // the stage's box, measured, for the page's scale
  const [box, setBox] = createSignal({ w: 0, h: 0 });
  let stage: HTMLDivElement | undefined;
  onMount(() => {
    if (!stage || typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(([e]) => e && setBox({ w: e.contentRect.width, h: e.contentRect.height }));
    ro.observe(stage);
    onCleanup(() => ro.disconnect());
  });
  // 24px of air around a sized page, so its edge shows
  const scale = (): number => (props.width > 0 && props.height > 0 ? fitScale(props.width, props.height, box().w - 24, box().h - 24) : 1);
  const sized = (): boolean => props.width > 0 && props.height > 0;
  const sizeLabel = (): string => (sized() ? `${props.width}×${props.height}` : (props.sizes.find((s) => s.id === props.size)?.label ?? ''));
  const sizeIcon = (): IconName => props.sizes.find((s) => s.id === props.size)?.icon ?? 'expand';
  const sizeItems = (): MenuEntry[] => [
    ...props.sizes.map((s) => ({ value: s.id, label: s.label, icon: s.icon, ...(s.width > 0 && { hint: `${s.width}×${s.height}` }), checked: s.id === props.size })),
    { kind: 'separator' as const },
    { value: 'custom', label: l().custom, icon: 'pen' as const, checked: props.size === 'custom' },
  ];
  const [typed, setTyped] = createSignal<string | undefined>();
  const shown = (): readonly DesignConsoleLine[] => (props.errorsOnly ? props.console.filter((c) => c.level === 'error' || c.level === 'net' || c.level === 'page') : props.console);
  const drafts = (): number => props.notes.filter((n) => n.state === 'draft').length;
  const dones = (): number => props.notes.filter((n) => n.state === 'done').length;
  let log: HTMLDivElement | undefined;
  // the console follows new lines while you're at its end; scrolled up to read, it stays where you are
  let atEnd = true;
  createEffect(
    on(
      () => shown().length,
      () => {
        if (log && atEnd) log.scrollTop = log.scrollHeight;
      },
    ),
  );
  return (
    <section data-kit="ds" data-part={part()}>
      <div data-kit="ds-bar" data-part={sub(part(), 'bar')} role="toolbar" aria-label={l().frame}>
        <span data-kit="ds-tools">
          <For each={TOOLS.filter((x) => !props.tools || props.tools.includes(x.id))}>
            {(tool) => (
              <button
                type="button"
                data-kit="ds-tool"
                data-part={sub(part(), `tool.${tool.id}`)}
                aria-pressed={props.tool === tool.id}
                disabled={!props.ready}
                title={props.ready ? tool.label(l()) : l().toolWait}
                aria-label={tool.label(l())}
                onClick={() => props.onTool(props.tool === tool.id ? undefined : tool.id)}
              >
                <Icon name={tool.icon} size="sm" />
                <span>{tool.label(l())}</span>
              </button>
            )}
          </For>
          <button
            type="button"
            data-kit="ds-tool"
            data-part={sub(part(), 'tool.shot')}
            disabled={!props.ready || props.capturing === true}
            aria-busy={props.capturing ? 'true' : undefined}
            title={props.ready ? l().shot : l().toolWait}
            aria-label={l().shot}
            onClick={() => props.onShot()}
          >
            <Icon name="camera" size="sm" />
            <span>{l().shot}</span>
          </button>
        </span>
        <Show when={props.target}>{(tg) => <span data-kit="ds-target">{tg()}</span>}</Show>
        <Show when={!props.bar} fallback={<span data-kit="ds-devbar">{props.bar}</span>}>
        <span data-kit="ds-nav">
          <IconButton icon="back" size="sm" label={l().back} onClick={() => props.onBack()} disabled={!props.src} />
          <IconButton icon="arrow" size="sm" label={l().forward} onClick={() => props.onForward()} disabled={!props.src} />
          <IconButton icon="replay" size="sm" label={l().reload} onClick={() => props.onReload()} disabled={!props.src} />
        </span>
        <label data-kit="ds-url" data-part={sub(part(), 'url')}>
          <span data-kit="ds-dot" data-on={flag(props.live)} />
          <Show when={props.label}>{(name) => <b data-kit="ds-label">{name()}</b>}</Show>
          <input
            type="text"
            spellcheck={false}
            autocomplete="off"
            aria-label={l().address}
            value={typed() ?? props.address}
            onFocus={(e) => e.currentTarget.select()}
            onInput={(e) => setTyped(e.currentTarget.value)}
            onBlur={() => setTyped(undefined)}
            onKeyDown={(e) => {
              if (e.key === 'Enter') {
                const v = typed();
                setTyped(undefined);
                if (v !== undefined && v.trim()) props.onAddress(v.trim());
                e.currentTarget.blur();
              } else if (e.key === 'Escape') {
                setTyped(undefined);
                e.currentTarget.blur();
              }
            }}
          />
        </label>
        <span data-kit="ds-size">
          <Show when={props.customOpen}>
            <input
              data-kit="ds-custom"
              data-part={sub(part(), 'custom')}
              type="text"
              inputMode="text"
              spellcheck={false}
              autocomplete="off"
              aria-label={l().customAsk}
              title={props.customError ?? l().customAsk}
              aria-invalid={props.customError ? 'true' : undefined}
              placeholder="390x844"
              value={sized() ? `${props.width}x${props.height}` : ''}
              ref={(el) => queueMicrotask(() => (el.focus(), el.select()))}
              onKeyDown={(e) => {
                if (e.key === 'Enter') props.onCustom?.(e.currentTarget.value);
                else if (e.key === 'Escape') props.onCustom?.(undefined);
              }}
              onBlur={() => props.onCustom?.(undefined)}
            />
          </Show>
          <Menu part={sub(part(), 'size')} trigger={{ label: sizeLabel(), icon: sizeIcon(), variant: 'ghost', size: 'sm' }} title={l().size} items={sizeItems()} onSelect={(v) => props.onSize(v)} placement="bottom-end" />
          <Show when={sized()}>
            <IconButton icon="rotate" size="sm" label={l().rotate} onClick={() => props.onRotate()} />
          </Show>
        </span>
        </Show>
        <span data-kit="ds-acts">
          <button type="button" data-kit="ds-act" data-part={sub(part(), 'console')} aria-pressed={props.consoleOpen} title={l().console} aria-label={l().console} onClick={() => props.onConsoleOpen(!props.consoleOpen)}>
            <Icon name="terminal" size="sm" />
            <Show when={props.serious > 0}>
              <b data-kit="ds-badge" data-tone="bad">
                {props.serious > 99 ? '99+' : props.serious}
              </b>
            </Show>
          </button>
          <button type="button" data-kit="ds-act" data-part={sub(part(), 'notes')} aria-pressed={props.notesOpen} title={l().notes} aria-label={l().notes} onClick={() => props.onNotesOpen(!props.notesOpen)}>
            <Icon name="comment" size="sm" />
            {/* the notes still open: drafts, and sent ones the agent hasn't answered yet */}
            <Show when={props.notes.some((n) => n.state !== 'done')}>
              <b data-kit="ds-badge" data-tone={drafts() > 0 ? 'draft' : 'sent'}>
                {props.notes.filter((n) => n.state !== 'done').length}
              </b>
            </Show>
          </button>
          <IconButton icon="external" size="sm" label={l().open} onClick={() => props.onOpen()} disabled={!props.src} />
          <Show when={props.dock}>
            {(d) => (
              <IconButton part={sub(part(), 'dock')} size="sm" icon={d().docked ? 'undock' : 'panel'} label={d().docked ? l().undock : l().dock} onClick={() => d().onClick()} />
            )}
          </Show>
          <Show when={props.close}>
            {(c) => <IconButton part={sub(part(), 'close')} size="sm" icon="x" label={c().label} onClick={() => c().onClick()} />}
          </Show>
        </span>
      </div>
      <div data-kit="ds-body">
        <div data-kit="ds-stage" data-sized={flag(sized())} ref={(el) => (stage = el)}>
          <Show when={!props.screen} fallback={props.screen}>
          <Show when={props.src} fallback={<div data-kit="ds-empty">{props.children}</div>}>
            {(src) => (
              <div
                data-kit="ds-device"
                data-sized={flag(sized())}
                data-tool={props.tool}
                // the page at its size, shrunk to fit: the frame keeps its own CSS pixels (its media queries see them)
                style={sized() ? { '--ds-w': `${props.width}px`, '--ds-h': `${props.height}px`, '--ds-scale': String(scale()), '--ds-bw': `${Math.round(props.width * scale())}px`, '--ds-bh': `${Math.round(props.height * scale())}px` } : {}}
              >
                <iframe data-kit="ds-frame" src={src()} title={l().frame} ref={(el) => props.onFrame?.(el)} onLoad={() => props.onFrameLoad?.()} />
              </div>
            )}
          </Show>
          </Show>
          <Show when={props.notesOpen}>
            <aside data-kit="ds-notes" data-part={sub(part(), 'notes.panel')} aria-label={l().notes}>
              <header data-kit="ds-notes-head">
                <b>{l().notes}</b>
                <Show when={props.notes.length > 0}>
                  <span data-kit="ds-notes-n">· {props.notes.length}</span>
                </Show>
                <span data-kit="ds-grow" />
                <IconButton icon="x" size="xs" label={l().hide} onClick={() => props.onNotesOpen(false)} />
              </header>
              <Show when={props.notes.length > 0} fallback={<p data-kit="ds-notes-empty">{l().notesEmpty}</p>}>
                <ol data-kit="ds-notes-list">
                  <ForKeyed each={props.notes} by={(x) => x.key}>
                    {(n) => (
                      <li data-kit="ds-note" data-state={n().state}>
                        <button type="button" data-kit="ds-pin" data-state={n().state} title={l().state[n().state]} aria-label={`${n().n} · ${l().state[n().state]}`} onClick={() => n().onShow()}>
                          {n().state === 'done' ? <Icon name="check" size="xs" /> : n().n}
                        </button>
                        <div data-kit="ds-note-body">
                          <Show
                            when={n().state === 'draft'}
                            fallback={<p data-kit="ds-note-text">{n().note || '—'}</p>}
                          >
                            <textarea
                              data-kit="ds-note-input"
                              rows={1}
                              placeholder={l().notePlaceholder}
                              value={n().note}
                              ref={(el) => {
                                // read once the row is in: the stage names the new note right after adding it
                                queueMicrotask(() => props.focusNote === n().key && el.focus());
                              }}
                              onInput={(e) => n().onNote(e.currentTarget.value)}
                              onChange={(e) => n().onNote(e.currentTarget.value, true)}
                              onKeyDown={(e) => {
                                if (e.key === 'Enter' && !e.shiftKey && !e.isComposing) {
                                  e.preventDefault();
                                  e.currentTarget.blur();
                                }
                              }}
                            />
                          </Show>
                          <code data-kit="ds-note-where">{n().where}</code>
                        </div>
                        <Show when={n().thumb}>{(src) => <img data-kit="ds-thumb" src={src()} alt="" />}</Show>
                        <IconButton icon="x" size="xs" label={l().remove} onClick={() => n().onRemove()} />
                      </li>
                    )}
                  </ForKeyed>
                </ol>
              </Show>
              <Show when={props.onSend || (dones() > 0 && props.onClearDone)}>
                <footer data-kit="ds-notes-foot">
                  <Show when={dones() > 0 && props.onClearDone}>{(clear) => <Button size="sm" variant="ghost" onClick={() => clear()()}>{l().clearDone}</Button>}</Show>
                  <span data-kit="ds-grow" />
                  <Show when={props.onSend}>
                    {(send) => (
                      <Button part={sub(part(), 'send')} size="sm" variant="primary" icon="send" loading={props.sending === true} onClick={() => send()()}>
                        {props.sendLabel}
                      </Button>
                    )}
                  </Show>
                </footer>
              </Show>
            </aside>
          </Show>
        </div>
        <Show when={props.consoleOpen}>
          <div data-kit="ds-console" data-part={sub(part(), 'console.panel')}>
            <div data-kit="ds-console-bar" role="tablist">
              <button type="button" role="tab" data-kit="ds-tab" aria-selected={props.consoleTab === 'console'} onClick={() => props.onConsoleTab('console')}>
                {l().console}
                <Show when={props.serious > 0}>
                  <b data-kit="ds-badge" data-tone="bad">
                    {props.serious}
                  </b>
                </Show>
              </button>
              <Show when={props.server !== undefined}>
                <button type="button" role="tab" data-kit="ds-tab" aria-selected={props.consoleTab === 'server'} onClick={() => props.onConsoleTab('server')}>
                  {l().server}
                </button>
              </Show>
              <span data-kit="ds-grow" />
              <Show when={props.consoleTab === 'console'}>
                <button type="button" data-kit="ds-act" data-text="" aria-pressed={props.errorsOnly} onClick={() => props.onErrorsOnly(!props.errorsOnly)}>
                  {l().errorsOnly}
                </button>
                <IconButton icon="trash" size="xs" label={l().clear} onClick={() => props.onClearConsole()} />
              </Show>
              <IconButton icon="x" size="xs" label={l().hide} onClick={() => props.onConsoleOpen(false)} />
            </div>
            <Show
              when={props.consoleTab === 'console' || props.server === undefined}
              fallback={<div data-kit="ds-server">{props.server}</div>}
            >
              <div
                data-kit="ds-log"
                role="log"
                ref={(el) => {
                  log = el;
                  atEnd = true;
                  queueMicrotask(() => log && (log.scrollTop = log.scrollHeight));
                }}
                onScroll={(e) => (atEnd = e.currentTarget.scrollHeight - e.currentTarget.scrollTop - e.currentTarget.clientHeight < 24)}
              >
                <Show when={shown().length > 0} fallback={<p data-kit="ds-quiet">{l().quiet}</p>}>
                  <For each={shown()}>
                    {(c) => (
                      <div data-kit="ds-line" data-level={c.level}>
                        <span data-kit="ds-lvl">{c.level}</span>
                        <span data-kit="ds-text">{c.text}</span>
                        <Show when={c.page}>{(p) => <span data-kit="ds-page">{p()}</span>}</Show>
                      </div>
                    )}
                  </For>
                </Show>
              </div>
            </Show>
          </div>
        </Show>
      </div>
    </section>
  );
}

export interface DesignStartLabels {
  readonly command: string;
  readonly run: string;
  readonly attachLabel: string;
  readonly attachPort: string;
  readonly attach: string;
}

export interface DesignStartProps extends KitProps {
  /** loading: a moment, nothing to do yet · idle, ended: the command and Run, or a port · starting: its output · note:
   *  only the message (another computer, no folder) */
  readonly state: 'loading' | 'idle' | 'starting' | 'ended' | 'note';
  readonly message: string;
  readonly command: string;
  readonly placeholder: string;
  readonly onCommand: (v: string) => void;
  readonly onRun: () => void;
  /** where the command came from, or why Run did nothing */
  readonly said?: string | undefined;
  readonly port: string;
  readonly onPort: (v: string) => void;
  readonly onAttach: () => void;
  /** the start's output (a Terminal) */
  readonly output?: JSX.Element;
  readonly labels: DesignStartLabels;
}

/** What shows in the stage's frame until there's a page: the app starting, or how to start it (v1 .rn-empty). */
export function DesignStart(props: DesignStartProps): JSX.Element {
  const part = (): PartName => props.part ?? 'design.start';
  const form = (): boolean => props.state === 'idle' || props.state === 'ended';
  return (
    <div data-kit="ds-start" data-part={part()} data-state={props.state}>
      <div data-kit="ds-start-head">
        <Icon name={props.state === 'ended' ? 'warn' : props.state === 'starting' || props.state === 'loading' ? 'play' : 'design'} />
        <p>{props.message}</p>
      </div>
      <Show when={props.state === 'starting' && props.output}>
        <div data-kit="ds-start-log">{props.output}</div>
      </Show>
      <Show when={form()}>
        <div data-kit="ds-start-form">
          <span data-kit="ds-start-lbl">{props.labels.command}</span>
          <div data-kit="ds-start-row">
            <Input value={props.command} placeholder={props.placeholder} aria-label={props.labels.command} spellcheck={false} onInput={(v) => props.onCommand(v)} onKeyDown={(e) => e.key === 'Enter' && props.onRun()} />
            <Button variant="primary" icon="play" onClick={() => props.onRun()}>
              {props.labels.run}
            </Button>
          </div>
          <Show when={props.said}>{(w) => <p data-kit="ds-start-said">{w()}</p>}</Show>
          <span data-kit="ds-start-lbl">{props.labels.attachLabel}</span>
          <div data-kit="ds-start-row">
            <Input value={props.port} placeholder="5173" inputMode="numeric" aria-label={props.labels.attachPort} onInput={(v) => props.onPort(v)} onKeyDown={(e) => e.key === 'Enter' && props.onAttach()} />
            <Button variant="secondary" onClick={() => props.onAttach()}>
              {props.labels.attach}
            </Button>
          </div>
        </div>
      </Show>
    </div>
  );
}
