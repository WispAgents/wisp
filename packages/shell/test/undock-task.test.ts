// Undock (ADR-0211): a task in a window of its own, the task page alone, and Dock back to the main window.
import { afterEach, describe, expect, test, vi } from 'vitest';
import { decodeNav } from '@wisp/client';
import { taskWindowUrl, undockTask } from '../src/frame/pop-out.ts';
import { keepWindowFlag, soloWindow, taskWindow } from '../src/frame/solo.ts';
import { taskMenu } from '../src/task-menu.ts';
import { dockTask, onTaskDocked, openTaskWindow, toggleTaskWindow } from '../src/frame/task-window.ts';

afterEach(() => vi.unstubAllGlobals());

const web = { phone: false, mobile: false, kind: 'web' } as never;

describe('a task in its own window', () => {
  test('its address is the task, marked as a task window, not a pane window', () => {
    const url = taskWindowUrl({ main: { kind: 'home' }, side: { kind: 'none' } }, 'p1:abc');
    const q = url.slice(url.indexOf('?'));
    expect(taskWindow(q)).toBe(true);
    expect(soloWindow(q)).toBe(false);
    expect(decodeNav(url).main).toEqual({ kind: 'task', id: 'p1:abc' });
    expect(decodeNav(url).side).toEqual({ kind: 'none' });
  });

  test('the side pane open beside that task goes with it; another task\'s stays behind', () => {
    const side = { kind: 'changes', id: 'p1:abc' } as const;
    expect(decodeNav(taskWindowUrl({ main: { kind: 'task', id: 'p1:abc' as never }, side: side as never }, 'p1:abc')).side).toEqual(side);
    expect(decodeNav(taskWindowUrl({ main: { kind: 'task', id: 'p1:xyz' as never }, side: { kind: 'changes', id: 'p1:xyz' } as never }, 'p1:abc')).side).toEqual({ kind: 'none' });
  });

  test('never on a phone; one named window per task, so Undock again brings it forward', () => {
    const open = vi.fn(() => ({}) as Window);
    vi.stubGlobal('open', open);
    const nav = () => ({ main: { kind: 'home' }, side: { kind: 'none' } }) as never;
    expect(undockTask({ platform: { phone: true, mobile: true, kind: 'web' } as never, nav }, 'p1:abc')).toBe(false);
    expect(open).not.toHaveBeenCalled();
    expect(undockTask({ platform: web, nav }, 'p1:abc')).toBe(true);
    expect(undockTask({ platform: web, nav }, 'p1:abc')).toBe(true);
    expect(undockTask({ platform: web, nav }, 'p1:other')).toBe(true);
    const names = open.mock.calls.map((c) => (c as unknown[])[1]);
    expect(names[0]).toBe(names[1]);
    expect(names[2]).not.toBe(names[0]);
  });

  test('a browser that blocks the popup says no; the desktop app makes the window itself', () => {
    vi.stubGlobal('open', vi.fn(() => null));
    const nav = () => ({ main: { kind: 'home' }, side: { kind: 'none' } }) as never;
    expect(undockTask({ platform: web, nav }, 'p1:abc')).toBe(false);
    expect(undockTask({ platform: { phone: false, mobile: false, kind: 'desktop' } as never, nav }, 'p1:abc')).toBe(true);
  });
});

describe('the window keeps being itself', () => {
  test('navigation\'s addresses keep ?window=, so a reload is the same window', () => {
    expect(keepWindowFlag('/task/abc', '?window=task')).toBe('/task/abc?window=task');
    expect(keepWindowFlag('/task/abc?side=changes', '?window=task')).toBe('/task/abc?side=changes&window=task');
    expect(keepWindowFlag('/task/abc?window=task', '?window=task')).toBe('/task/abc?window=task');
    expect(keepWindowFlag('/task/abc?side=x', '?window=side')).toBe('/task/abc?side=x&window=side');
  });
  test('the main window\'s addresses are left alone', () => {
    expect(keepWindowFlag('/task/abc', '')).toBe('/task/abc');
    expect(keepWindowFlag('/task/abc', '?window=evil')).toBe('/task/abc');
  });
});

describe('Dock', () => {
  test('the main window opens the task, and the task window closes', async () => {
    const opened: string[] = [];
    const stop = onTaskDocked((t) => opened.push(t));
    const close = vi.fn();
    vi.stubGlobal('close', close);
    dockTask('p1:abc');
    expect(close).toHaveBeenCalledOnce();
    await vi.waitFor(() => expect(opened).toEqual(['p1:abc']));
    stop();
  });
});

describe('the menu', () => {
  test('New window and Main window sit under Open in ›', () => {
    const item = (value: string) => ({ order: 0, entry: { value, label: value } });
    const menu = taskMenu({ entries: [item('openIn'), item('x:shell.row.window'), item('x:shell.row.dock'), item('rename')], danger: [], t: (k) => k });
    const sub = menu.find((e) => e.kind === 'submenu' && e.value === 'sub:openin') as { items: { value: string }[] } | undefined;
    expect(sub?.items.map((i) => i.value)).toEqual(['openIn', 'x:shell.row.window', 'x:shell.row.dock']);
  });
});

describe('⇧W', () => {
  const ctx = (taskWindow: boolean, open: string) => ({
    platform: web,
    nav: () => ({ main: { kind: 'task', id: open }, side: { kind: 'none' } }) as never,
    navigate: vi.fn(),
    toast: { error: vi.fn() } as never,
    t: (k: string) => k,
    taskWindow,
  });
  test('in the main window it undocks the open task and leaves it for Home', () => {
    const open = vi.fn(() => ({}) as Window);
    vi.stubGlobal('open', open);
    const c = ctx(false, 'p1:abc');
    expect(toggleTaskWindow(c, 'p1:abc')).toBe(true);
    expect(open).toHaveBeenCalledOnce();
    expect(c.navigate).toHaveBeenCalledWith({ t: 'home' });
  });
  test('in the task\'s own window it docks instead', () => {
    const open = vi.fn();
    const close = vi.fn();
    vi.stubGlobal('open', open);
    vi.stubGlobal('close', close);
    expect(toggleTaskWindow(ctx(true, 'p1:abc'), 'p1:abc')).toBe(true);
    expect(open).not.toHaveBeenCalled();
    expect(close).toHaveBeenCalledOnce();
  });
  test('a blocked popup says so, and the main window keeps the task', () => {
    vi.stubGlobal('open', vi.fn(() => null));
    const c = ctx(false, 'p1:abc');
    expect(openTaskWindow(c, 'p1:abc')).toBe(false);
    expect((c.toast as unknown as { error: ReturnType<typeof vi.fn> }).error).toHaveBeenCalledWith('shell.more.newWindowFailed');
    expect(c.navigate).not.toHaveBeenCalled();
  });
});
