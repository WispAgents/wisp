// docs/ux/2026-11-18-desktop.md #4: the task's actions are one bar in the head (Changes +n −n, Ship ▾, Done, ⋯ before
// the panel toggle and ×), the same with and without the side panel; the details column keeps only facts.
import { expect, test } from 'vitest';
import { TaskDetails, TaskHead, type HeadAction } from '../src/index.ts';
import { foldHead } from '../src/app/TaskHead.tsx';
import { HeadButton } from '../src/app/HeadButton.tsx';
import { createSignal } from 'solid-js';
import { mount } from './helpers.tsx';

const head0 = { title: 'Fix the login', color: 'blue', renameLabel: 'Rename', panelLabel: 'Panel', closeLabel: 'Close' } as const;
const bar: HeadAction[] = [
  { id: 'changes', key: 'D', icon: 'file', label: 'Changes', title: 'Changes (D)', figures: { plus: '+12', minus: '−3' }, act: { onClick: () => {} } },
  { id: 'ship', key: 'S', icon: 'send', label: 'Ship', title: 'Ship (S)', act: { menu: { items: [{ value: 'ship', label: 'Ship it…' }], onSelect: () => {} } } },
  { id: 'done', key: 'E', icon: 'done', label: 'Done', title: 'Mark done (E)', tone: 'good', act: { onClick: () => {} } },
  { id: 'more', icon: 'dots', label: 'More', title: 'More', bare: true, act: { onClick: () => {} } },
];

test('the_head_holds_the_actions_in_one_bar_before_panel_and_close_ux_4', () => {
  for (const panelOn of [false, true]) {
    const host = mount(() => <TaskHead {...head0} bar={bar} panelOn={panelOn} />);
    const acts = [...host.querySelectorAll('[data-kit="sh-acts"] > button')].map((b) => (b as HTMLElement).dataset['a'] ?? b.getAttribute('aria-label'));
    expect(acts).toEqual(['changes', 'ship', 'done', 'more', 'Panel', 'Close']);
    const changes = host.querySelector('[data-a="changes"]');
    expect(changes?.textContent).toContain('+12');
    expect(changes?.textContent).toContain('−3');
    // keys in the tooltip, never a keycap; ⋯ says its words only to the screen reader and tooltip
    expect(host.querySelector('[data-a="done"]')?.getAttribute('title')).toBe('Mark done (E)');
    expect(host.querySelector('[data-a="more"] [data-text="control"]')).toBeNull();
    expect(host.querySelector('[data-a="more"]')?.getAttribute('aria-label')).toBe('More');
  }
});

test('the_details_keep_only_facts_no_actions_row_ux_4', () => {
  const host = mount(() => <TaskDetails harness="Claude Code · Opus" project="wisp" color="blue" actions={[]} />);
  expect(host.querySelector('[data-kit="it-actions"]')).toBeNull();
  expect(host.querySelector('[data-kit="ml-name"]')?.textContent).toBe('Claude Code · Opus');
});

// owner 2026-11-28: the wide column reads as one sentence: the harness, 📁 in wisp, on This computer, the branch, then
// the usage (it was harness, project, usage, then computer and branch)
test('the_details_read_harness_in_project_on_computer_then_branch_then_usage', () => {
  const host = mount(() => (
    <TaskDetails
      harness="Claude Code · Opus"
      project="wisp"
      color="blue"
      machine={{ name: 'This computer', icon: 'laptop' }}
      branch={{ head: 'wisp/task', tail: '-33bfeb', title: 'wisp/task-33bfeb' }}
      usage={{ context: { text: '8% context', title: '8%', share: 0.08, hi: false }, sections: () => [], label: 'Task usage', more: { label: 'Usage', onClick: () => {} } }}
      leads={{ project: 'in', machine: 'on' }}
      actions={[]}
    />
  ));
  const bar = host.querySelector('[data-kit="it-bar"]');
  const order = [...(bar?.querySelectorAll('[data-kit="ml-name"], [data-kit="q-proj"], [data-kit="m-where"], [data-kit="m-branch"], [data-kit="plan-used"]') ?? [])].map((e) => (e as HTMLElement).dataset['kit']);
  expect(order).toEqual(['ml-name', 'q-proj', 'm-where', 'm-branch', 'plan-used']);
  const inProject = host.querySelector('[data-kit="it-in"]');
  expect(inProject?.querySelector('[data-kit="icon"]')).not.toBeNull();
  expect(inProject?.textContent).toBe('inwisp');
  expect(host.querySelector('[data-kit="m-where"]')?.textContent).toBe('onThis computer');
});

// a task started with no folder picked: no "📁 in" with nothing after it, the computer still reads "on This computer"
test('the_details_of_a_task_in_no_folder_show_no_project_line', () => {
  const host = mount(() => (
    <TaskDetails harness="Claude Code · Opus" project="" color="slate" places={[]} machine={{ name: 'This computer', icon: 'laptop' }} leads={{ project: 'in', machine: 'on' }} actions={[]} />
  ));
  expect(host.querySelector('[data-kit="it-in"]')).toBeNull();
  expect(host.querySelector('[data-kit="m-where"]')?.textContent).toBe('onThis computer');
  const bare = mount(() => <TaskDetails harness="Claude Code · Opus" project="" color="slate" leads={{ project: 'in', machine: 'on' }} actions={[]} />);
  expect(bare.querySelector('[data-kit="it-in"]')).toBeNull();
});

test('the_details_without_leads_add_no_words_or_folder_icon', () => {
  const host = mount(() => <TaskDetails harness="Claude Code · Opus" project="wisp" color="blue" machine={{ name: 'This computer', icon: 'laptop' }} actions={[]} />);
  expect(host.querySelector('[data-kit="it-lead"]')).toBeNull();
  expect(host.querySelector('[data-kit="it-in"] > [data-kit="icon"]')).toBeNull();
  expect(host.querySelector('[data-kit="m-where"]')?.textContent).toBe('This computer');
});

// Design mode's chat beside its stage, under the Mac titlebar's buttons (the owner's report, 2026-12-08): no room for the
// actions beside the title, so they fold into ⋯ first, Ship's choices as a submenu, and each still does what it did
test('a_narrow_head_folds_its_actions_into_more_and_each_still_works', () => {
  const did: string[] = [];
  const items: HeadAction[] = [
    { id: 'ship', key: 'S', icon: 'send', label: 'Ship', title: 'Ship', act: { menu: { items: [{ value: 'pr', label: 'Open a PR' }, { value: 'merge', label: 'Merge' }], onSelect: (v) => did.push(`ship:${v}`) } } },
    { id: 'done', key: 'E', icon: 'done', label: 'Done', title: 'Done', tone: 'good', act: { onClick: () => did.push('done') } },
    { id: 'more', icon: 'dots', label: 'More', title: 'More', bare: true, act: { menu: { items: [{ value: 'rename', label: 'Rename' }], onSelect: (v) => did.push(`more:${v}`) } } },
  ];
  expect(foldHead(items, false)).toBe(items);
  const folded = foldHead(items, true);
  expect(folded.map((a) => a.id)).toEqual(['more']);
  const menu = folded[0]?.act?.menu;
  expect(menu?.items.map((e) => ('value' in e ? e.value : e.kind))).toEqual(['fold:ship', 'fold:done', 'separator', 'rename']);
  const ship = menu?.items[0];
  expect(ship && 'items' in ship ? ship.items.map((e) => ('value' in e ? e.value : e.kind)) : []).toEqual(['fold:ship:pr', 'fold:ship:merge']);
  expect(menu?.items[1]).toMatchObject({ label: 'Done', keys: 'E' });
  menu?.onSelect('fold:done');
  menu?.onSelect('fold:ship:merge');
  menu?.onSelect('rename');
  expect(did).toEqual(['done', 'ship:merge', 'more:rename']);
});

test('a_head_with_no_more_menu_keeps_its_actions_when_narrow', () => {
  // the fixture's ⋯ is a press, not a menu: nothing to fold into
  expect(foldHead(bar, true)).toBe(bar);
});

test('a_pressed_plugin_button_marks_the_head_so_a_folded_one_drops_its_panel_toggle', () => {
  const [on, setOn] = createSignal(true);
  const host = mount(() => <TaskHead {...head0} bar={bar} actions={<HeadButton icon="design" text="Design" label="Design" pressed={on()} onClick={() => {}} />} />);
  const h = host.querySelector('[data-kit="split-head"]') as HTMLElement;
  expect(h.hasAttribute('data-ext-on')).toBe(true);
  expect(host.querySelector('[data-kit="head-act"][data-ext]')?.hasAttribute('data-boxed')).toBe(false);
  setOn(false);
  expect(h.hasAttribute('data-ext-on')).toBe(false);
  expect(host.querySelector('[data-side-toggle]')).not.toBeNull();
});

// owner 2026-12-09: Changes left the head (it crowded Design) for the details, under the branch and before the usage
test('changes_sit_in_the_details_after_the_branch_and_open_their_pane', () => {
  let opened = 0;
  const host = mount(() => (
    <TaskDetails
      harness="Claude Code"
      project="wisp"
      color="blue"
      actions={[]}
      branch={{ head: 'wisp/fix', tail: '', title: 'wisp/fix' }}
      changes={{ label: 'Changes', title: 'Changes (D)', figures: { plus: '+12', minus: '−3' }, onOpen: () => opened++ }}
    />
  ));
  const meta = [...(host.querySelector('[data-kit="it-meta"]')?.children ?? [])].map((e) => (e as HTMLElement).dataset['part'] ?? (e as HTMLElement).dataset['kit']);
  expect(meta.indexOf('split.changes')).toBe(meta.length - 1);
  const c = host.querySelector('[data-part="split.changes"]') as HTMLButtonElement;
  expect(c.textContent?.replace(/\s+/g, ' ')).toBe('Changes+12 −3');
  c.click();
  expect(opened).toBe(1);
  // the head no longer has it
  const head = mount(() => <TaskHead {...head0} bar={bar.filter((a) => a.id !== 'changes')} />);
  expect(head.querySelector('[data-a="changes"]')).toBeNull();
});
