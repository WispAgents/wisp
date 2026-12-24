// The lists that open from the prompt box: agents on the left and their models on the right with how hard it thinks under both,
// what it may do, and your projects. The app's own (apps/native/src/ui/picker.rs), in its order and its words.

import { For, Show, createMemo, createSignal, type JSX } from 'solid-js';
import { t } from '../i18n.ts';
import { Button, Find, Icon, Menu, Option } from '../ui.tsx';
import type { Compose, HarnessChoice, ModelChoice } from '../wire.ts';
import { logoOf } from './logos.ts';
import { MODES, found, has, levelWord, modelsOf, type Mode } from './model.ts';

export interface Opens {
  readonly by: () => HTMLElement | undefined;
  readonly box: () => HTMLElement | undefined;
  readonly onClose: () => void;
}

/** What a task runs on. */
export interface Run {
  readonly agent: string;
  readonly model: string;
  readonly effort: string;
}

/** An agent's own mark; the plain one for an agent wisp doesn't draw. */
export function Mark(props: { readonly agent: string }): JSX.Element {
  return (
    <Show
      when={logoOf(props.agent)}
      fallback={
        <span data-ui="mark" data-plain="">
          <Icon name="crew" />
        </span>
      }
    >
      {(body) => (
        <span data-ui="mark" data-agent={props.agent}>
          <svg viewBox="0 0 24 24" aria-hidden="true" innerHTML={body()} />
        </span>
      )}
    </Show>
  );
}

export function Agents(props: Opens & { readonly compose: Compose; readonly run: Run; readonly onRun: (r: Run) => void; readonly onDone: () => void; readonly onSettings: () => void }): JSX.Element {
  const [q, setQ] = createSignal('');
  const [open, setOpen] = createSignal(props.run.agent || (props.compose.harnesses[0]?.id ?? ''));
  const h = createMemo(() => props.compose.harnesses.find((x) => x.id === open()));
  const hits = createMemo(() => found(props.compose, q().trim()).slice(0, 40));
  const choose = (a: HarnessChoice, m: ModelChoice): void => {
    // a level the other agent hasn't got stays behind
    props.onRun({ agent: a.id, model: m.id, effort: a.efforts.includes(props.run.effort) ? props.run.effort : '' });
    props.onDone();
  };
  const picked = (a: HarnessChoice, m: ModelChoice): boolean => props.run.agent === a.id && props.run.model === m.id;
  return (
    <Menu label={t('runner.title')} width={560} by={props.by} box={props.box} onClose={props.onClose}>
      <Find hint={t('runner.find')} value={q()} onInput={setQ} onEnter={() => ((x) => x && choose(x.h, x.m))(hits()[0])} />
      <Show
        when={q().trim() === ''}
        fallback={
          <div data-ui="list" data-tall="">
            <For each={hits()} fallback={<p data-ui="none">{t('runner.none')}</p>}>
              {(x) => <Option name={`${x.h.name}, ${x.m.label}`} picked={picked(x.h, x.m)} lead={<Mark agent={x.h.id} />} onPress={() => choose(x.h, x.m)} />}
            </For>
          </div>
        }
      >
        <div data-ui="both">
          <div data-ui="list">
            <For each={props.compose.harnesses}>
              {(a) => (
                <button type="button" role="menuitem" data-ui="row" data-agent="" data-on={open() === a.id ? '' : undefined} onClick={() => setOpen(a.id)}>
                  <Mark agent={a.id} />
                  <span data-ui="cut">
                    {a.name}
                    <Show when={!a.signedIn}>
                      <small>{t('runner.signedOut')}</small>
                    </Show>
                  </span>
                  <span data-ui="grow" />
                  <Show when={props.run.agent === a.id}>
                    <span data-ui="state" data-tone="fin">
                      <Icon name="check" />
                    </span>
                  </Show>
                </button>
              )}
            </For>
          </div>
          <div data-ui="list">
            <Show when={h()} keyed>
              {(a) => (
                <Show
                  when={a.signedIn}
                  fallback={
                    <div data-ui="none">
                      <p>{t('runner.signedOut.says', { agent: a.name })}</p>
                      <Button onPress={props.onSettings}>{t('runner.signIn')}</Button>
                    </div>
                  }
                >
                  <For each={modelsOf(a)}>
                    {(m) => <Option name={m.label} inline {...(m.id === '' && { says: t('runner.default.hint', { agent: a.name }) })} picked={picked(a, m)} onPress={() => choose(a, m)} />}
                  </For>
                </Show>
              )}
            </Show>
          </div>
        </div>
        <div data-ui="rule" />
        <div data-ui="think">
          <Show when={h()?.efforts.length} fallback={<span data-ui="small">{h()?.signedIn ? t('runner.noLevels', { agent: h()?.name ?? '' }) : ''}</span>}>
            <span data-ui="small">{t('runner.thinking')}</span>
            <div data-ui="levels" role="radiogroup" aria-label={t('runner.thinking')}>
              <For each={['', ...(h()?.efforts ?? [])]}>
                {(e) => (
                  <button
                    type="button"
                    data-ui="level"
                    role="radio"
                    aria-checked={props.run.agent === open() && props.run.effort === e}
                    onClick={() => props.onRun({ agent: open(), model: props.run.agent === open() ? props.run.model : '', effort: e })}
                  >
                    {levelWord(e)}
                  </button>
                )}
              </For>
            </div>
          </Show>
        </div>
      </Show>
    </Menu>
  );
}

export function Modes(props: Opens & { readonly value: Mode; readonly onPick: (m: Mode) => void }): JSX.Element {
  return (
    <Menu label={t('mode.sheet')} width={320} by={props.by} box={props.box} onClose={props.onClose}>
      <div data-ui="list">
        <For each={MODES}>{(m) => <Option name={t(`mode.${m}`)} says={t(`mode.${m}.hint`)} picked={props.value === m} onPress={() => props.onPick(m)} />}</For>
      </div>
    </Menu>
  );
}

export function Projects(props: Opens & { readonly compose: Compose; readonly value: string; readonly onPick: (path: string) => void }): JSX.Element {
  const [q, setQ] = createSignal('');
  const shown = createMemo(() => props.compose.projects.filter((p) => has(`${p.name} ${p.path}`, q().trim())));
  return (
    <Menu label={t('home.project')} width={340} by={props.by} box={props.box} onClose={props.onClose}>
      <Find hint={t('home.findProject')} value={q()} onInput={setQ} onEnter={() => ((p) => p && props.onPick(p.path))(shown()[0])} />
      <div data-ui="list">
        <For each={shown()}>{(p) => <Option name={p.name} says={p.path} picked={props.value === p.path} onPress={() => props.onPick(p.path)} />}</For>
        <Show when={q().trim() === ''} fallback={<Show when={shown().length === 0}>{<p data-ui="none">{t('home.none')}</p>}</Show>}>
          <Option name={t('home.noProject')} says={t('home.noProject.hint')} picked={props.value === ''} onPress={() => props.onPick('')} />
        </Show>
      </div>
    </Menu>
  );
}
