// ADR-0184 (the owner's pick B): a message another task sent is a card on the left headed "Message from" and the
// task's name, which opens it; a prompt of the user's has no such head. The head loads lazily (off the first screen's CSS).
import { expect, test, vi } from 'vitest';
import { mount } from './helpers.tsx';
import { TurnView, type TurnViewProps } from '../src/app/Task.tsx';

const turn = (from?: TurnViewProps['from']): HTMLElement =>
  mount(() => (
    <TurnView
      id="t1"
      prompt="build 214 is up"
      {...(from && { from })}
      harness="Claude Code"
      time="12:00"
      timeTitle="12:00"
      acts={[]}
      actsTitle="Steps"
      stats={[]}
      tools={[]}
    />
  ));

const head = (host: HTMLElement): Promise<Element> =>
  vi.waitFor(() => {
    const h = host.querySelector('[data-kit="ask-from"]');
    if (!h) throw new Error('no head yet');
    return h;
  });

test('a_message_from_another_task_is_headed_by_that_task_and_opens_it_adr_0184', async () => {
  let opened = 0;
  const host = turn({ label: 'Message from', name: 'iPhone TestFlight', title: '01a2480a', onOpen: () => opened++ });
  const ask = host.querySelector('[data-kit="ask"]');
  expect(ask?.hasAttribute('data-from')).toBe(true);
  const h = await head(host);
  expect(h.getAttribute('data-part')).toBe('turn.from');
  expect(h.textContent).toBe('Message fromiPhone TestFlight');
  const link = h.querySelector<HTMLButtonElement>('[data-kit="ask-from-task"]');
  expect([link?.disabled, link?.title]).toEqual([false, '01a2480a']);
  link?.click();
  expect(opened).toBe(1);
  expect(ask?.querySelector('[data-kit="ask-text"]')?.textContent).toBe('build 214 is up');
});

test('a_sender_that_is_gone_reads_as_its_id_and_opens_nothing', async () => {
  const link = (await head(turn({ label: 'Message from', name: '01a2480a' }))).querySelector<HTMLButtonElement>('[data-kit="ask-from-task"]');
  expect([link?.textContent, link?.disabled]).toEqual(['01a2480a', true]);
});

test('the_users_own_prompt_has_no_message_head', () => {
  const host = turn();
  expect(host.querySelector('[data-kit="ask"]')?.hasAttribute('data-from')).toBe(false);
  expect(host.querySelector('[data-kit="ask-from"]')).toBeNull();
});
