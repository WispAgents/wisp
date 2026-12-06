import { describe, expect, it, vi } from 'vitest';
import { createClient, entityKey, memoryPersist, signal, untracked, type PeerId, type PluginClient, type SessionId } from '@wisp/client';
import type { Platform } from '@wisp/shell/platform';
import { answerOf, flatRow, noticeFor, notifyOn, NOTIFY_KEY, PREVIEW_WAIT_MS, startNotifier, watched } from '../src/notify.ts';
import { inFront } from '../src/index.ts';

const t = (k: string, v?: Readonly<Record<string, string | number>>): string => `${k}${v ? JSON.stringify(v) : ''}`;
const row = (state: string, summary: Record<string, unknown> = {}) => ({ id: 's1', title: 'Fix login', state, archived: false, summary: { preview: 'done it', question: '', approval: false, ...summary } });

describe('notify', () => {
  it('a_system_notification_shows_only_with_settings_notifications_switch_on_v1_notify_js', () => {
    expect(NOTIFY_KEY).toBe('settings.notify');
    expect([notifyOn('on'), notifyOn(true)]).toEqual([true, true]);
    expect([notifyOn('off'), notifyOn(false), notifyOn(undefined), notifyOn(null)]).toEqual([false, false, false, false]);
  });
  it('a_task_that_finishes_or_asks_tells_you_once_from_the_stores_row_shape', () => {
    const running = flatRow(row('running'));
    const done = flatRow(row('review'));
    const asking = flatRow(row('review', { question: 'Which branch?' }));
    expect(running?.question).toBeUndefined();
    const fin = noticeFor(running, done!, { siblings: [], t });
    expect(fin?.head).toContain('shell-home.notify.ready');
    expect(fin?.body).toBe('done it');
    const ask = noticeFor(done, asking!, { siblings: [], t });
    expect(ask?.asks).toBe(true);
    expect(ask?.body).toBe('Which branch?');
    expect(noticeFor(asking, asking!, { siblings: [], t })).toBeNull();
    expect(noticeFor(done, done!, { siblings: [], t })).toBeNull();
  });

  // a run that ended with a follow-up scheduled (resume_later) sits in Scheduled, yet its toast said "… is ready"
  it('a_run_that_ends_with_a_follow_up_scheduled_says_when_it_checks_back_not_that_it_is_ready', () => {
    const at = new Date(2026, 11, 7, 14, 5).getTime();
    const now = new Date(2026, 11, 7, 13, 0).getTime();
    const later = (items: unknown[], summary: Record<string, unknown> = {}) => flatRow({ ...row('review', summary), body: { ext: { 'wisp.later': { later: items } } } })!;
    const running = flatRow(row('running'));
    const n = noticeFor(running, later([{ at, text: 'check CI' }]), { siblings: [], t, now });
    expect(n?.head).toBe('shell-home.notify.scheduled{"title":"Fix login","at":"14:05"}');
    expect(n?.body).toBe('done it');
    // the soonest of several
    expect(noticeFor(running, later([{ at: at + 3_600_000 }, { at }]), { siblings: [], t, now })?.head).toContain('"at":"14:05"');
    // a reminder isn't the agent checking back; a report that asks or is blocked still wants you
    expect(noticeFor(running, later([{ at, remind: true }]), { siblings: [], t, now })?.head).toContain('shell-home.notify.ready');
    expect(noticeFor(running, later([{ at }], { status: 'blocked' }), { siblings: [], t, now })?.head).toContain('shell-home.notify.ready');
    expect(noticeFor(running, later([{ at }], { asks: true }), { siblings: [], t, now })?.head).toContain('shell-home.notify.ready');
  });

  it('a_crew_members_finished_job_says_who_reported_read_from_the_rows_crew_note', () => {
    const job = (state: string) => ({ ...row(state), body: { ext: { 'wisp.crew': { id: 'm1', job: 'task' } } } });
    const running = flatRow(job('running'));
    const done = flatRow(job('review'));
    expect(done?.crew).toEqual({ id: 'm1' });
    const n = noticeFor(running, done!, { siblings: [], t, member: (id) => (id === 'm1' ? 'Ada' : undefined) });
    expect(n?.head).toBe('shell-home.notify.member{"name":"Ada","title":"Fix login"}');
    expect(n?.title).toBe('Ada: Fix login');
    // a member who left: the job reads as any task's
    expect(noticeFor(running, done!, { siblings: [], t, member: () => undefined })?.head).toContain('shell-home.notify.ready');
  });

  // ADR-0114 (the owner's delegate, 2026-11-20): a factory's stations post nothing of their own; the run tells you when it
  // waits on you or ends
  // R5-04: stopping a member's check-in job toasted "… Check-in is ready · Open"
  it('a_stopped_run_says_it_stopped_not_that_it_is_ready', () => {
    const running = flatRow(row('running'));
    // the runtime's row (summary.rs): `stopped` among the summary's fields; a partial answer has none
    const top = flatRow(row('review', { preview: 'You stopped this run.', status: 'partial', stopped: true }))!;
    const stopped = flatRow(row('review', { preview: 'Did half of it.', status: 'partial' }));
    expect(noticeFor(running, top, { siblings: [], t })?.head).toBe('shell-home.notify.stopped{"title":"Fix login"}');
    expect(noticeFor(running, top, { siblings: [], t })?.body).toBe('You stopped this run.');
    const job = { ...top, crew: { id: 'm1' } };
    expect(noticeFor(running, job, { siblings: [], t, member: () => 'Ada' })?.head).toBe('shell-home.notify.memberStopped{"name":"Ada","title":"Fix login"}');
    // a partial answer that wasn't stopped is still ready
    expect(noticeFor(running, stopped!, { siblings: [], t })?.head).toContain('shell-home.notify.ready');
  });

  it('a_factory_station_never_notifies_only_its_run_does', () => {
    const station = (state: string) => flatRow(row(state, { factoryStation: { run: 'r1', station: 'build' } }));
    expect(noticeFor(station('running'), station('review')!, { siblings: [], t })).toBeNull();
    const asks = flatRow(row('review', { factoryStation: { run: 'r1', station: 'build' }, question: 'May I?' }));
    // a station's agent asking you is the run waiting on you: that still tells you
    expect(noticeFor(station('running'), asks!, { siblings: [], t })?.asks).toBe(true);
    const run = (state: string, more: Record<string, unknown> = {}) => flatRow(row(state, { factory: { name: 'default', state: 'running', stations: [] }, ...more }));
    expect(noticeFor(run('running'), run('review')!, { siblings: [], t })?.head).toContain('shell-home.notify.ready');
    expect(noticeFor(run('running'), run('review', { question: 'Approve the spec?' })!, { siblings: [], t })?.asks).toBe(true);
  });
});

// A task's system note stayed in the tray after you opened the task (the Android app's, the installed web app's): the
// notifier takes it away (platform.clearNote, by the tag it posted it under: the task's key) when the task opens, and
// when the app comes back with it open
describe('opening a task clears its note', () => {
  it('opening_a_task_calls_the_clear_seam_with_its_tag', () => {
    const client = createClient({ clientId: 'c', build: 't', home: 'p' as PeerId, width: 390, persist: memoryPersist() });
    const cleared: string[] = [];
    const resumes: (() => void)[] = [];
    const platform = {
      onOpen: () => () => {},
      onResume: (fn: () => void) => (resumes.push(fn), () => {}),
      notify: async () => 'shown' as const,
      clearNote: async (tag: string) => void cleared.push(tag),
    } as unknown as Platform;
    const stop = startNotifier({ client: client.plugin('wisp.shell-home'), platform, nav: () => client.nav.nav(), focused: () => true });
    expect(cleared, 'home: nothing').toEqual([]);
    client.nav.navigate({ t: 'openTask', id: 'p:s1' as SessionId });
    expect(cleared).toEqual(['p:s1']);
    // a side opening over it clears nothing again; coming back to the app does
    client.nav.navigate({ t: 'openSide', side: { kind: 'changes', id: 'p:s1' as SessionId } });
    expect(cleared).toEqual(['p:s1']);
    for (const fn of resumes) fn();
    expect(cleared).toEqual(['p:s1', 'p:s1']);
    stop();
    client.nav.navigate({ t: 'openTask', id: 'p:s2' as SessionId });
    expect(cleared).toHaveLength(2);
  });
});

describe('inFront', () => {
  it('a_page_sent_to_the_background_with_focus_still_reported_is_not_in_front_android_webview', () => {
    expect(inFront({ visibilityState: 'visible', hasFocus: () => true })).toBe(true);
    expect(inFront({ visibilityState: 'hidden', hasFocus: () => true }), 'Home on Android: hidden, focus kept').toBe(false);
    expect(inFront({ visibilityState: 'visible', hasFocus: () => false }), 'another window in front').toBe(false);
  });
});

// R2-02 (ADR-0178): the phone keeps itself alive while a task is still to be heard from, and asks for notifications the
// first time you start one. The notifier says how many are watched (running, asking, wanting an approval).
describe('watched tasks', () => {
  function fake(initial: Record<string, unknown>) {
    const rows = new Map(Object.entries(initial).map(([k, v]) => [k, signal<unknown>(v)]));
    const keys = signal<string[]>([...rows.keys()]);
    const client = {
      t,
      home: 'p',
      entities: {
        keys: () => () => keys(),
        row: (_e: string, k: string) => rows.get(k) ?? (() => undefined),
        peek: (_e: string, k: string) => untracked(() => rows.get(k)?.()),
        list: () => () => [...rows.values()].map((r) => r()),
      },
      navigate: () => {},
    } as unknown as PluginClient;
    const set = (k: string, v: unknown): void => {
      const r = rows.get(k);
      if (r) r(v);
      else {
        rows.set(k, signal<unknown>(v));
        keys([...rows.keys()]);
      }
    };
    return { client, set };
  }
  const platform = { onOpen: () => () => {}, onResume: () => () => {}, notify: async () => 'shown' as const } as unknown as Platform;

  // R3-06: a task that finished while wisp was behind got its notification and its toast; the notification opened it,
  // and "… is ready · Open" sat under the task it named. Opening the task takes its toast away.
  it('opening_a_task_takes_away_the_toast_said_for_it', () => {
    const { client, set } = fake({ 'p:a': row('running'), 'p:b': row('running') });
    const nav = signal<{ main: { kind: string; id?: string } }>({ main: { kind: 'home' } });
    const shown: string[] = [];
    const dismissed: string[] = [];
    const toast = { show: (m: string) => (shown.push(m), `toast:${shown.length}`), dismiss: (id: string) => void dismissed.push(id) };
    const stop = startNotifier({ client, platform, focused: () => false, toast: toast as never, nav: nav as never });
    set('p:a', row('review'));
    set('p:b', row('review'));
    expect(shown).toHaveLength(2);
    nav({ main: { kind: 'task', id: 'p:a' } });
    expect(dismissed, 'the opened task\'s toast only').toEqual(['toast:1']);
    nav({ main: { kind: 'home' } });
    nav({ main: { kind: 'task', id: 'p:a' } });
    expect(dismissed, 'once').toEqual(['toast:1']);
    stop();
  });

  // IOS-15: back in the iPhone app, its web view has no focus yet when the task on screen is heard to have finished
  // behind it: that's the task you're looking at, so no note and no toast; another task still gets both
  it('a_task_on_screen_gets_no_note_while_the_phone_web_view_has_no_focus_yet', () => {
    const { client, set } = fake({ 'p:a': row('running'), 'p:b': row('running'), [entityKey('p' as PeerId, NOTIFY_KEY)]: { value: 'on' } });
    const nav = signal<{ main: { kind: string; id?: string } }>({ main: { kind: 'task', id: 'p:a' } });
    const shown: string[] = [];
    const notes: string[] = [];
    const toast = { show: (m: string) => (shown.push(m), `toast:${shown.length}`), dismiss: () => {} };
    const plat = { ...platform, notify: async (n: { tag: string }) => (notes.push(n.tag), 'shown' as const) } as unknown as Platform;
    const stop = startNotifier({ client, platform: plat, focused: () => false, onScreen: () => true, toast: toast as never, nav: nav as never });
    set('p:a', row('review'));
    expect(shown, 'the task on screen: no toast').toHaveLength(0);
    expect(notes, 'and no note').toEqual([]);
    set('p:b', row('review'));
    expect(shown).toHaveLength(1);
    expect(notes, 'another task: its note').toEqual(['p:b']);
    stop();
  });

  it('the_count_of_running_or_asking_tasks_follows_every_row_and_ends_at_zero', () => {
    const { client, set } = fake({ 'p:a': row('running'), 'p:b': row('review') });
    const counts: number[] = [];
    const stop = startNotifier({ client, platform, focused: () => false, onWatching: (n) => counts.push(n) });
    expect(counts).toEqual([1]);
    set('p:b', row('review', { question: 'Which?' })); // asking counts
    set('p:a', row('review'));
    expect(counts).toEqual([1, 2, 1]);
    set('p:b', { ...row('running'), archived: true }); // archived: not watched
    expect(counts).toEqual([1, 2, 1, 0]);
    set('mac:x', row('running')); // another computer's row in the store
    expect(counts, 'only the open computer counts').toEqual([1, 2, 1, 0]);
    expect(watched(flatRow(row('waiting')))).toBe(true);
    expect(watched(flatRow(row('review', { approval: true })))).toBe(true);
    expect(watched(flatRow({ ...row('running'), parent_id: 'lead' })), 'a subagent counts under its lead').toBe(false);
    stop();
  });

  it('none_at_the_start_says_zero_once_and_stopping_while_some_run_says_zero', () => {
    const empty = fake({});
    const c1: number[] = [];
    startNotifier({ client: empty.client, platform, focused: () => true, onWatching: (n) => c1.push(n) })();
    expect(c1).toEqual([0]);
    const busy = fake({ 'p:a': row('running') });
    const c2: number[] = [];
    const stop = startNotifier({ client: busy.client, platform, focused: () => true, onWatching: (n) => c2.push(n) });
    stop();
    expect(c2).toEqual([1, 0]);
  });
});

// R3-10 (MOB-09): the notification said "wisp-2: …" (the folder) where New task says the project "wisp", and "Ready for
// review" where the answer's first words belong: a run's end can come before its preview. It names the project, and
// waits a moment for the answer.
describe('a finished task\'s notification', () => {
  function fake(projects: unknown[], desktopSwitch: string | undefined = 'on') {
    const r = signal<unknown>({ id: 's1', title: 'Fix login', state: 'running', archived: false, summary: { cwd: '/home/me/wisp-2', project: 'wisp-2', question: '', approval: false } });
    const client = {
      t,
      home: 'p',
      entities: {
        keys: () => () => ['p:s1'],
        row: () => r,
        peek: (_e: string) => (_e === 'setting' ? (desktopSwitch === undefined ? undefined : { value: desktopSwitch }) : untracked(r)),
        list: (kind: string) => () => (kind === 'project' ? projects : [untracked(r)]),
      },
      navigate: () => {},
    } as unknown as PluginClient;
    const notes: { title: string; body: string }[] = [];
    const platform = { onOpen: () => () => {}, onResume: () => () => {}, notify: async (n: { title: string; body: string }) => (notes.push(n), 'shown' as const) } as unknown as Platform;
    return { client, platform, notes, set: (summary: Record<string, unknown>, state = 'review') => r({ id: 's1', title: 'Fix login', state, archived: false, summary: { cwd: '/home/me/wisp-2', project: 'wisp-2', question: '', approval: false, ...summary } }) };
  }

  it('names_the_project_and_says_the_answer_that_comes_after_the_runs_end', () => {
    const f = fake([{ id: 'wisp', name: 'wisp', path: '/home/me/wisp-2' }]);
    const stop = startNotifier({ client: f.client, platform: f.platform, focused: () => false });
    f.set({});
    expect(f.notes, 'waits for the answer').toEqual([]);
    f.set({ preview: 'Fixed: the cookie is set before the redirect.' });
    expect(f.notes).toEqual([{ title: 'wisp: Fix login', body: 'Fixed: the cookie is set before the redirect.', tag: 'p:s1', target: expect.anything() }]);
    stop();
  });

  it('says_it_without_the_answer_when_none_comes', () => {
    vi.useFakeTimers();
    try {
      const f = fake([]);
      const stop = startNotifier({ client: f.client, platform: f.platform, focused: () => false });
      f.set({});
      vi.advanceTimersByTime(PREVIEW_WAIT_MS);
      expect(f.notes.map((n) => [n.title, n.body])).toEqual([['wisp-2: Fix login', 'shell-home.notify.bodyReady']]);
      stop();
    } finally {
      vi.useRealTimers();
    }
  });
  // the phone posted only when the computer's desktop switch (`settings.notify`, off by default) was on: the phone app
  // passes its own switch as `enabled`, so a task started anywhere notifies the phone, and that switch alone mutes it
  it('a_phone_notifies_by_its_own_switch_whatever_the_computers_desktop_switch_says', () => {
    const f = fake([], undefined);
    let phoneOn = true;
    const stop = startNotifier({ client: f.client, platform: f.platform, focused: () => false, enabled: () => phoneOn });
    f.set({ preview: 'Done.' });
    expect(f.notes.map((n) => n.body)).toEqual(['Done.']);
    phoneOn = false;
    f.set({ question: 'Which branch?' }, 'waiting');
    expect(f.notes).toHaveLength(1);
    stop();
  });

  it('without_its_own_switch_the_desktop_switch_still_decides', () => {
    const f = fake([], 'off');
    const stop = startNotifier({ client: f.client, platform: f.platform, focused: () => false });
    f.set({ preview: 'Done.' });
    expect(f.notes).toEqual([]);
    stop();
  });
});

// R4-05: the cloud's turn ended with `preview: ""` (a markdown-only answer, alpha.28) and the notice said "Ready for
// review"; the phone held the turn (the task had been open), whose words say the answer.
describe('answerOf', () => {
  const turn = (session_id: string, idx: number, body: unknown): unknown => ({ session_id, idx, body });
  it('says_the_first_line_of_the_latest_turns_answer_of_that_task', () => {
    const turns = [
      turn('t1', 0, { text: 'first answer' }),
      turn('t1', 1, { presentation: { blocks: [{ type: 'markdown', text: '\n## done\n\nThe harness wouldn’t let `sleep 40` run…' }] } }),
      turn('t2', 5, { text: 'another task' }),
    ];
    expect(answerOf(turns, 't1')).toBe('done');
    expect(answerOf(turns, 't2')).toBe('another task');
  });
  it('prefers_the_heros_summary_and_says_nothing_without_words', () => {
    expect(answerOf([turn('t', 0, { presentation: { blocks: [{ type: 'hero', summary: 'Stopped. Follow up to pick it back up.' }, { type: 'markdown', text: 'x' }] } })], 't')).toBe('Stopped. Follow up to pick it back up.');
    expect(answerOf([turn('t', 0, { text: '   \n ' })], 't')).toBeUndefined();
    expect(answerOf([], 't')).toBeUndefined();
    expect(answerOf([turn('t', 0, { text: 'a'.repeat(300) })], 't')).toHaveLength(140);
  });
});
