// Design mode's Close on the stage's own bar (the owner's report, 2026-12-11): the head's Design can sit under the
// list's floating bar beside a narrow chat, so leaving Design is always one press on the stage, last on its bar.
import { expect, test } from 'vitest';
import { DesignStage, IconButton, type DesignStageLabels } from '../src/index.ts';
import { mount } from './helpers.tsx';

const labels = new Proxy({ state: { draft: 'Draft', sent: 'Sent', done: 'Done' } }, { get: (o, k) => (k in o ? (o as Record<string | symbol, unknown>)[k] : String(k)) }) as unknown as DesignStageLabels;
const noop = (): void => {};
const stage = (close?: { label: string; onClick: () => void }) => (
  <DesignStage
    address="localhost:3000"
    live
    onAddress={noop}
    onBack={noop}
    onForward={noop}
    onReload={noop}
    ready
    onTool={noop}
    onShot={noop}
    sizes={[]}
    size="fit"
    width={0}
    height={0}
    onSize={noop}
    onRotate={noop}
    notes={[]}
    notesOpen={false}
    onNotesOpen={noop}
    sendLabel="Send"
    console={[]}
    serious={0}
    consoleOpen={false}
    onConsoleOpen={noop}
    consoleTab="console"
    onConsoleTab={noop}
    errorsOnly={false}
    onErrorsOnly={noop}
    onClearConsole={noop}
    onOpen={noop}
    dock={{ docked: true, onClick: noop }}
    close={close}
    labels={labels}
  />
);

test('design_stage_close_is_last_on_its_bar_and_leaves_design', () => {
  let closed = 0;
  const host = mount(() => stage({ label: 'Leave Design (⇧D)', onClick: () => closed++ }));
  const acts = [...host.querySelectorAll('[data-kit="ds-acts"] > *')];
  const last = acts.at(-1) as HTMLButtonElement;
  expect(last.dataset['part']).toBe('design.stage.close');
  expect(last.getAttribute('aria-label')).toBe('Leave Design (⇧D)');
  last.click();
  expect(closed).toBe(1);
});

test('design_stage_without_close_draws_none', () => {
  const host = mount(() => stage());
  expect(host.querySelector('[data-part="design.stage.close"]')).toBeNull();
});

test('icon_button_takes_the_accent_variant_the_update_button', () => {
  const host = mount(() => <IconButton icon="update" label="Update to 2.1.0" variant="accent" />);
  expect(host.querySelector('[data-kit="icon-button"]')?.getAttribute('data-variant')).toBe('accent');
});
