// The phone app's Settings → Notifications switch read `globalThis.Notification`, which the Android WebView doesn't
// have: it sat disabled at *Not supported here*. The pane asks the platform (the phone's LocalNotifications plugin), and
// turning it on asks the phone first. The switch is the phone's own (`shell.notify.phone`, a device key, on by default):
// it was the computer's `settings.notify`, its desktop's switch, off by default, so no phone posted a note.
import { afterEach, expect, test } from 'vitest';
import { render } from 'solid-js/web';
import { signal, type Json } from '@wisp/client';
import { ShellProvider, type Permission } from '@wisp/shell';
import { KitProvider } from '@wisp/ui';
import Notifications from '../src/panes/Notifications.tsx';

afterEach(() => {
  document.body.innerHTML = '';
});

const tick = (): Promise<void> => new Promise((r) => setTimeout(r, 0));

function mount(o: { now: Permission; asked: Permission; phoneOn?: boolean; push?: boolean }) {
  const wrote: { key: string; value: Json }[] = [];
  const device: { key: string; value: Json }[] = [];
  const phoneNotify = signal<Json | undefined>(o.phoneOn);
  const settings = {
    get: (key: string) => (key === 'shell.notify.phone' ? phoneNotify : () => undefined),
    set: async (key: string, value: Json) => {
      device.push({ key, value });
      if (key === 'shell.notify.phone') phoneNotify(value);
    },
  };
  const asks: string[] = [];
  const rows = new Map<string, ReturnType<typeof signal<{ value: Json } | undefined>>>();
  const row = (_kind: string, key: string) => rows.get(key) ?? rows.set(key, signal<{ value: Json } | undefined>(undefined)).get(key)!;
  const client = {
    home: 'phone',
    entities: { row, list: () => () => [] },
    run: async (_cmd: unknown, a: { key: string; value: Json }) => {
      wrote.push({ key: a.key, value: a.value });
      row('setting', `phone:${a.key}`)({ value: a.value });
      return {};
    },
    navigate: () => undefined,
  };
  const platform = {
    phone: true,
    notifyPermission: async () => o.now,
    requestNotify: async () => {
      asks.push('asked');
      return o.asked;
    },
    ...(o.push !== undefined && { pushReady: () => o.push }),
  };
  const host = document.createElement('div');
  document.body.append(host);
  render(
    () => (
      <KitProvider t={(k) => k}>
        <ShellProvider value={{ platform, client: { settings } } as never}>
          <Notifications client={client as never} />
        </ShellProvider>
      </KitProvider>
    ),
    host,
  );
  const sw = (): HTMLInputElement | HTMLElement | null => host.querySelector('[data-part="settings.notify"] [role="switch"], [data-part="settings.notify"] input');
  return { host, wrote, device, asks, sw };
}

test('the_phones_notifications_switch_asks_the_phone_and_turns_its_own_setting_on', async () => {
  const m = mount({ now: 'prompt', asked: 'granted' });
  await tick();
  const sw = m.sw();
  expect(sw).not.toBeNull();
  expect(sw?.hasAttribute('disabled') || sw?.getAttribute('aria-disabled') === 'true').toBe(false);
  expect(m.host.textContent).toContain('Notifications on this phone');
  expect(m.host.textContent).not.toContain('Not supported here');
  sw?.click();
  await tick();
  expect(m.asks).toEqual(['asked']);
  expect(m.device).toEqual([{ key: 'shell.notify.phone', value: true }]);
  expect(m.wrote).toEqual([]); // the computer's desktop switch is left alone
});

test('a_phone_with_the_permission_shows_the_switch_on_without_anyone_turning_it_on', async () => {
  const m = mount({ now: 'granted', asked: 'granted' });
  await tick();
  expect(m.sw()?.getAttribute('aria-checked') ?? String((m.sw() as HTMLInputElement | null)?.checked)).toBe('true');
  m.sw()?.click();
  await tick();
  expect(m.device).toEqual([{ key: 'shell.notify.phone', value: false }]);
  expect(m.wrote).toEqual([]);
});

test('a_phone_that_refused_says_where_to_allow_it_and_writes_nothing', async () => {
  const m = mount({ now: 'prompt', asked: 'denied' });
  await tick();
  m.sw()?.click();
  await tick();
  expect(m.wrote).toEqual([]);
  expect(m.device).toEqual([]);
  expect(m.host.textContent).toContain("in your phone's Settings");
});

test('the_iphone_says_whether_its_notes_arrive_with_wisp_closed_or_only_while_it_is_open', async () => {
  const pushed = mount({ now: 'granted', asked: 'granted', push: true });
  await tick();
  expect(pushed.host.textContent).toContain('even with wisp closed');
  document.body.innerHTML = '';
  const open = mount({ now: 'granted', asked: 'granted', push: false });
  await tick();
  expect(open.host.textContent).toContain('only while wisp is open');
  document.body.innerHTML = '';
  const blocked = mount({ now: 'denied', asked: 'denied', push: false });
  await tick();
  expect(blocked.host.textContent).toContain("in your phone's Settings");
  document.body.innerHTML = '';
  const android = mount({ now: 'granted', asked: 'granted' });
  await tick();
  expect(android.host.textContent).not.toContain('wisp closed');
  expect(android.host.textContent).not.toContain('while wisp is open');
});
