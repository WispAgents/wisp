// Owner, 2026-12-06 (a real Android phone): "the crew modal ui is so bad in mobile". Editing Scout: Save cut off at the
// right edge over a sideways scrollbar (Back, Next, Cancel and Save in one foot), a card under a big hero, and Name
// focused as it opened, so the keyboard covered half of it. On a phone the editor is the platform's full-screen dialog:
// its compose bar holds Close and Save, the foot only Back and Next, and an edit opens on the editor, not in Name. The
// browser's editor is as it was (v1's look).
import { expect, test, vi } from 'vitest';
import { mount } from './helpers.tsx';
import { CrewEditorForm, PlatformLookProvider, type CrewEditorFormProps, type Look } from '../src/index.ts';

function props(edit: boolean, onSave: () => void): CrewEditorFormProps {
  const noop = (): void => undefined;
  return {
    face: { avatar: 'ghost.sky', name: 'Scout', title: 'Roll', onRoll: noop },
    name: { label: 'Name', value: 'Scout', placeholder: '', onInput: noop, ...(edit ? {} : { focus: true }) },
    role: { label: 'Role', value: 'CI watcher', placeholder: '', onInput: noop },
    handle: { text: 'Reach them with', code: '@Scout', after: 'in any prompt or follow-up' },
    job: { label: 'Their job', hint: '', value: '', placeholder: '', onInput: noop },
    cadence: { label: 'Checks in', hint: '', chips: [{ value: '', label: 'Only when asked' }], value: '', onPick: noop, custom: undefined },
    events: { label: 'Also starts when', hint: '', chips: [], on: [], onToggle: noop },
    bar: [],
    parallel: { label: '2 at once', title: '', value: 2, less: 'Less', more: 'More', onStep: noop },
    steps: { who: 'Who', job: 'Their job', when: 'When', where: 'Where & how', back: 'Back', next: (s) => `Next: ${s}`, close: 'Close' },
    cancel: { label: 'Cancel', onClick: noop },
    submit: { label: 'Save', onClick: onSave },
  };
}

const draw = (look: Look, edit: boolean, onSave: () => void = () => undefined): HTMLElement =>
  mount(() => (
    <PlatformLookProvider look={() => look}>
      <CrewEditorForm {...props(edit, onSave)} />
    </PlatformLookProvider>
  ));

for (const look of ['android', 'ios'] as const) {
  test(`on_${look}_the_crew_editor_is_a_full_screen_dialog_save_in_its_bar_the_foot_only_back_and_next`, () => {
    const save = vi.fn();
    const root = draw(look, true, save);
    const bar = root.querySelector('[data-part~="crew.editor.bar"]');
    expect(bar, 'the compose bar').not.toBeNull();
    const confirm = [...(bar?.querySelectorAll('button') ?? [])].find((b) => b.textContent?.trim() === 'Save');
    expect(confirm, 'Save in the bar').toBeDefined();
    confirm?.click();
    expect(save).toHaveBeenCalledTimes(1);
    const foot = root.querySelector('[data-kit="ce-foot"]');
    expect(foot?.querySelector('[data-a="cancel"]'), 'Cancel is the bar’s Close').toBeNull();
    expect([...(foot?.querySelectorAll('button:not([hidden])') ?? [])].map((b) => b.getAttribute('data-a')), 'Back shows from step 2').toEqual(['next']);
    // the hero's own × and title are the bar's now
    expect(root.querySelector('[data-kit="ce-hero"] [data-a="close"]')).toBeNull();
    // an edit opens on the editor (no keyboard); a new member's Name still takes the caret
    expect(root.querySelector('[data-kit="ce"]')?.hasAttribute('data-autofocus')).toBe(true);
  });
}

test('in_the_browser_the_crew_editor_keeps_its_hero_close_and_its_foots_cancel_and_save', () => {
  const root = draw('web', false);
  expect(root.querySelector('[data-part~="crew.editor.bar"]')).toBeNull();
  expect(root.querySelector('[data-kit="ce-hero"] [data-a="close"]')).not.toBeNull();
  const foot = root.querySelector('[data-kit="ce-foot"]');
  expect(foot?.querySelector('[data-a="cancel"]')).not.toBeNull();
  expect(foot?.querySelector('button[type="submit"]')?.textContent?.trim()).toBe('Save');
  // a new member: Name is where the caret starts, the editor isn't marked
  expect(root.querySelector('[data-kit="ce"]')?.hasAttribute('data-autofocus')).toBe(false);
});
