// The harness picker on a phone (owner 2026-12-04, docs/ux/2026-12-04-phone-agents.md option A): ONE sheet that
// steps in, never a second sheet over it. Its first page lists every harness top to bottom (logo, name, its state; a
// radio on the one in use) and ends with Set up another agent; under them, For this task, one row per choice of the
// one in use (its Model or Goal, Thinking, Account, Browser, a compare's settings), each saying its value. Picking a
// harness uses it and closes the sheet (owner 2026-12-06, IOS-20; it stayed open before). A row opens
// that choice's page in the same sheet (Back in its head): a radio list, a line under each where there is one. A
// harness that can't run opens its page (how to set it up or sign in). The find box searches every harness and model on
// the first page. The props are HarnessPicker's: the same caller draws the desktop's two panes and this.
import { For, Index, Show, createMemo, createSignal, type JSX } from 'solid-js';
import { flag } from '../core/props.ts';
import { Icon } from '../content/Icon.tsx';
import { Sheet } from '../controls/Dialog.tsx';
import type { HarnessPickerOption, HarnessPickerPane, HarnessPickerProps, HarnessPickerRow } from './HarnessPicker.tsx';
import '../css/platform/android-harness-sheet.css';
import '../css/platform/ios-harness-sheet.css';

/** a page of the sheet: the first, the pane's list, a setting's choices, or a harness that can't run yet */
export type SheetPage = { readonly k: 'root' } | { readonly k: 'list' } | { readonly k: 'think' } | { readonly k: 'acct' } | { readonly k: 'browser' } | { readonly k: 'vary'; readonly id: string } | { readonly k: 'body'; readonly id: string };

interface Choice {
  readonly id: string;
  readonly label: string;
  readonly hint?: string | undefined;
  readonly off?: boolean | undefined;
}

/** a line under a row starts with a capital (the slider's hints are mid-sentence: "quick and light"). Pure. */
export const cap = (s: string | undefined): string | undefined => (s ? s.charAt(0).toUpperCase() + s.slice(1) : s);

/** a choice's value in words: the picked option's label, else nothing. Pure. */
export function valueOf(options: readonly { readonly id: string; readonly label: string }[], value: string): string {
  return options.find((o) => o.id === value)?.label ?? '';
}

/** the pane's picked option's label (a model, a goal), across its groups. Pure. */
export function paneValue(p: HarnessPickerPane): string {
  for (const g of p.groups) for (const o of g.items) if (o.id === p.value) return o.label;
  return '';
}

/** What a tap on a harness row does: open its page (can't run yet, or a row that is a list of its own), else use it.
 *  Pure. */
export function rowTap(r: HarnessPickerRow): 'open' | 'use' {
  return r.off || r.opens ? 'open' : 'use';
}

export function HarnessSheet(props: HarnessPickerProps & { readonly close: () => void }): JSX.Element {
  const [page, setPage] = createSignal<SheetPage>({ k: 'root' });
  const p = (): HarnessPickerPane => props.pane;
  const words = (): NonNullable<HarnessPickerProps['phone']> => props.phone ?? { title: props.label, section: '', back: '' };
  const root = (): void => {
    // back from a harness that can't run or a list of its own: the first page shows the one in use again
    if (props.focused !== props.inUse) props.onPreview(props.inUse);
    setPage({ k: 'root' });
  };
  const finding = (): boolean => (props.find?.value ?? '') !== '';
  const rowOf = (id: string): HarnessPickerRow | undefined => props.rows.find((r) => r.id === id);
  const title = createMemo((): string => {
    const at = page();
    if (at.k === 'root') return words().title;
    if (at.k === 'list') return p().label;
    if (at.k === 'think') return p().thinking?.heading ?? '';
    if (at.k === 'acct') return p().accounts?.label ?? '';
    if (at.k === 'browser') return p().browser?.label ?? '';
    if (at.k === 'vary') return p().vary?.rows.find((r) => r.id === at.id)?.label ?? '';
    return rowOf(at.id)?.name ?? '';
  });
  const tap = (r: HarnessPickerRow): void => {
    if (rowTap(r) === 'open') {
      props.onPreview(r.id);
      // a list of its own (Recent & favourites): its pane is the list; one that can't run: its set-up page
      setPage(r.off ? { k: 'body', id: r.id } : { k: 'list' });
      return;
    }
    // a pick returns, as iOS and M3 pickers do (owner 2026-12-06, IOS-20: replaces option A's stay-open); its Model,
    // Thinking and Account stay a tap away: the title opens this sheet again, For this task under the harnesses
    props.onUse(r.id);
    props.close();
  };
  const choices = (): JSX.Element => {
    const at = page();
    const pick = (fn: (id: string) => void) => (id: string) => {
      fn(id);
      root();
    };
    if (at.k === 'think') {
      const th = p().thinking;
      if (!th) return null;
      return <Radios part="runner.sheet.think" options={th.stops.map((v) => ({ id: v, label: th.label(v), hint: cap(th.hint?.(v)) }))} value={th.value} onPick={pick(th.onChange)} />;
    }
    if (at.k === 'acct' || at.k === 'browser') {
      const s = at.k === 'acct' ? p().accounts : p().browser;
      if (!s) return null;
      return (
        <>
          <Radios part={at.k === 'acct' ? 'runner.sheet.account' : 'runner.sheet.browser'} options={s.options.map((o) => ({ id: o.id, label: o.label, hint: o.title, off: o.off }))} value={s.value} onPick={pick(s.onPick)} />
          <Show when={s.note}>{(n) => <p data-kit="hs-note">{n()}</p>}</Show>
        </>
      );
    }
    if (at.k === 'vary') {
      const r = p().vary?.rows.find((x) => x.id === at.id);
      if (!r) return null;
      return <Radios part="runner.sheet.vary" options={r.options.map((o) => ({ id: o.id, label: o.label, hint: o.title }))} value={r.value} onPick={pick(r.onPick)} />;
    }
    // the harness's own page (its sign-in, how to set it up): inset like the first page's body, never flush to the edge
    if (at.k === 'body') return p().body === undefined ? <List pane={p()} /> : <div data-kit="hs-body">{p().body}</div>;
    return <List pane={p()} search />;
  };
  return (
    <Sheet
      title={title()}
      open
      onOpenChange={(open) => !open && props.close()}
      part="runner.picker.sheet"
      detents={['large']}
      {...(page().k !== 'root' && { back: { label: words().back, onClick: root } })}
    >
      <div data-kit="hs" data-part="runner.sheet" data-page={page().k} role="presentation">
        <Show when={page().k === 'root'} fallback={choices()}>
          <Show when={props.find}>
            {(f) => (
              <label data-kit="hs-search" data-part="runner.find">
                <Icon name="search" />
                <input type="search" spellcheck={false} autocomplete="off" placeholder={f().placeholder} aria-label={f().placeholder} value={f().value} onInput={(e) => f().onInput(e.currentTarget.value)} />
              </label>
            )}
          </Show>
          <Show when={!finding()} fallback={<List pane={p()} />}>
            <div data-kit="hs-list" role="radiogroup" aria-label={props.head} data-part="runner.sheet.harnesses">
              <For each={props.rows}>
                {(r) => (
                  <button
                    type="button"
                    data-kit="hs-row"
                    data-two=""
                    data-id={r.id}
                    data-off={flag(r.off)}
                    role={rowTap(r) === 'use' ? 'radio' : undefined}
                    aria-checked={rowTap(r) === 'use' ? (r.id === props.inUse ? 'true' : 'false') : undefined}
                    data-on={flag(r.id === props.inUse)}
                    title={r.title}
                    onClick={() => tap(r)}
                  >
                    <span data-kit="hs-mark" data-auto={flag(r.auto)}>
                      <Show when={!r.auto && r.logo} fallback={<Icon name={r.auto ? 'spark' : (r.icon ?? 'agent')} />}>
                        {(src) => <img src={src()} alt="" />}
                      </Show>
                    </span>
                    <span data-kit="hs-text">
                      <b data-text="control">{r.name}</b>
                      <small data-warn={flag(r.warn)}>{r.sub}</small>
                    </span>
                    <Show when={rowTap(r) === 'use'} fallback={<Icon name="chevron" />}>
                      <span data-kit="hs-radio" aria-hidden="true" />
                    </Show>
                  </button>
                )}
              </For>
              <Show when={props.setup}>
                {(s) => (
                  <button type="button" data-kit="hs-row" data-add="" data-part="runner.setup" onClick={() => s().onClick()}>
                    <span data-kit="hs-mark">
                      <Icon name="plus" />
                    </span>
                    <span data-kit="hs-text">
                      <b data-text="control">{s().label}</b>
                    </span>
                  </button>
                )}
              </Show>
            </div>
            <Show when={p().body === undefined} fallback={<div data-kit="hs-body">{p().body}</div>}>
              <Show when={words().section}>
                <p data-kit="hs-head">{words().section}</p>
              </Show>
              <div data-kit="hs-list" data-part="runner.sheet.choices">
                <Show when={p().groups.some((g) => g.items.length > 0)}>
                  <Next part="runner.sheet.model" label={p().label} value={paneValue(p())} onClick={() => setPage({ k: 'list' })} />
                </Show>
                <Show when={p().thinking}>{(th) => <Next part="runner.sheet.think" label={th().heading} value={th().label(th().value)} onClick={() => setPage({ k: 'think' })} />}</Show>
                <Show when={p().accounts}>{(a) => <Next part="runner.sheet.account" label={a().label} value={valueOf(a().options, a().value)} onClick={() => setPage({ k: 'acct' })} />}</Show>
                <Show when={p().browser}>{(b) => <Next part="runner.sheet.browser" label={b().label} value={valueOf(b().options, b().value)} onClick={() => setPage({ k: 'browser' })} />}</Show>
                <Show when={p().vary}>
                  {(v) => (
                    <Index each={v().rows}>{(r) => <Next part="runner.sheet.vary" label={r().label} value={valueOf(r().options, r().value)} onClick={() => setPage({ k: 'vary', id: r().id })} />}</Index>
                  )}
                </Show>
              </div>
            </Show>
          </Show>
        </Show>
      </div>
    </Sheet>
  );
}

/** a row that opens a choice's page: its name, its value, a chevron */
function Next(props: { readonly part: string; readonly label: string; readonly value: string; readonly onClick: () => void }): JSX.Element {
  return (
    <button type="button" data-kit="hs-row" data-next="" data-part={props.part} onClick={() => props.onClick()}>
      <span data-kit="hs-text">
        <b data-text="control">{props.label}</b>
      </span>
      <span data-kit="hs-value">{props.value}</span>
      <Icon name="chevron" />
    </button>
  );
}

/** one choice of a few: a radio list, a line under each where there is one */
function Radios(props: { readonly part: string; readonly options: readonly Choice[]; readonly value: string; readonly onPick: (id: string) => void }): JSX.Element {
  return (
    <div data-kit="hs-list" role="radiogroup" data-part={props.part}>
      <For each={props.options}>
        {(o) => (
          <button
            type="button"
            role="radio"
            data-kit="hs-row"
            data-two={flag(o.hint !== undefined && o.hint !== '')}
            data-id={o.id}
            aria-checked={o.id === props.value ? 'true' : 'false'}
            aria-disabled={o.off ? 'true' : undefined}
            data-on={flag(o.id === props.value)}
            data-off={flag(o.off)}
            onClick={() => !o.off && props.onPick(o.id)}
          >
            <span data-kit="hs-text">
              <b data-text="control">{o.label}</b>
              <Show when={o.hint}>{(h) => <small>{h()}</small>}</Show>
            </span>
            <span data-kit="hs-radio" aria-hidden="true" />
          </button>
        )}
      </For>
    </div>
  );
}

/** the pane's list (models, a goal, a factory, Recent & favourites, the find results): its search, its groups, each
 *  option a radio with its hint and, where it has one, its star; a pick is the caller's (it commits and closes) */
function List(props: { readonly pane: HarnessPickerPane; readonly search?: boolean }): JSX.Element {
  const p = (): HarnessPickerPane => props.pane;
  const count = (): number => p().groups.reduce((n, g) => n + g.items.length, 0);
  return (
    <>
      <Show when={props.search && p().search}>
        {(s) => (
          <label data-kit="hs-search">
            <Icon name="search" />
            <input type="search" spellcheck={false} autocomplete="off" placeholder={s().placeholder} aria-label={s().placeholder} value={s().value} onInput={(e) => s().onInput(e.currentTarget.value)} />
          </label>
        )}
      </Show>
      <div data-kit="hs-list" role="radiogroup" aria-label={p().label} data-part="runner.sheet.list">
        <Index each={p().groups}>
          {(g) => (
            <div data-kit="hs-group" role="group" aria-label={g().head}>
              <Show when={g().head}>
                <p data-kit="hs-head">{g().head}</p>
              </Show>
              <Index each={g().items}>{(o) => <Option o={o()} pane={p()} />}</Index>
            </div>
          )}
        </Index>
      </div>
      <Show when={count() === 0}>
        <p data-kit="hs-note">{p().empty}</p>
      </Show>
      <Show when={p().note}>
        {(n) => (
          <p data-kit="hs-note">
            {n().text}{' '}
            <button type="button" data-kit="hs-link" onClick={() => n().onLink()}>
              {n().link}
            </button>
          </p>
        )}
      </Show>
    </>
  );
}

function Option(props: { readonly o: HarnessPickerOption; readonly pane: HarnessPickerPane }): JSX.Element {
  const on = (): boolean => props.o.id === props.pane.value;
  return (
    <div data-kit="hs-opt" data-on={flag(on())}>
      <button type="button" role="radio" data-kit="hs-row" data-two={flag(!!props.o.hint)} data-id={props.o.id} aria-checked={on() ? 'true' : 'false'} data-on={flag(on())} onClick={() => props.pane.onPick(props.o.id)}>
        <Show when={props.o.logo}>
          {(src) => (
            <span data-kit="hs-mark" data-small="">
              <img src={src()} alt="" />
            </span>
          )}
        </Show>
        <span data-kit="hs-text">
          <b data-text="control">{props.o.label}</b>
          <Show when={props.o.hint}>{(h) => <small>{h()}</small>}</Show>
        </span>
        <span data-kit="hs-radio" aria-hidden="true" />
      </button>
      <Show when={props.o.star !== undefined && props.pane.onStar}>
        {(star) => (
          <button type="button" data-kit="hs-star" data-on={flag(props.o.star)} aria-pressed={props.o.star ? 'true' : 'false'} aria-label={props.pane.starLabel} title={props.pane.starLabel} onClick={() => star()(props.o.id)}>
            <Icon name="star" />
          </button>
        )}
      </Show>
    </div>
  );
}
