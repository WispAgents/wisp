// The phone app's Settings → Notifications switch read `globalThis.Notification`, which the Android WebView doesn't
// have: it sat disabled at *Not supported here*, `settings.notify` stayed off and the phone never posted a note. The
// pane asks the platform (the phone's LocalNotifications plugin), and turning it on asks the phone first.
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

function mount(o: { now: Permission; asked: Permission; onlyOpen?: boolean }) {
  const wrote: { key: string; value: Json }[] = [];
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
    ...(o.onlyOpen && { notifyOnlyOpen: true }),
    notifyPermission: async () => o.now,
    requestNotify: async () => {
      asks.push('asked');
      return o.asked;
    },
  };
  const host = document.createElement('div');
  document.body.append(host);
  render(
    () => (
      <KitProvider t={(k) => k}>
        <ShellProvider value={{ platform } as never}>
          <Notifications client={client as never} />
        </ShellProvider>
      </KitProvider>
    ),
    host,
  );
  const sw = (): HTMLInputElement | HTMLElement | null => host.querySelector('[data-part="settings.notify"] [role="switch"], [data-part="settings.notify"] input');
  return { host, wrote, asks, sw };
}

test('the_phones_notifications_switch_asks_the_phone_and_turns_settings_notify_on', async () => {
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
  expect(m.wrote).toEqual([{ key: 'settings.notify', value: 'on' }]);
});

test('a_phone_that_refused_says_where_to_allow_it_and_writes_nothing', async () => {
  const m = mount({ now: 'prompt', asked: 'denied' });
  await tick();
  m.sw()?.click();
  await tick();
  expect(m.wrote).toEqual([]);
  expect(m.host.textContent).toContain("in your phone's Settings");
});

// IOS-06, IOS-15: the iPhone app notifies only while wisp is open (no push yet): its hint says so, Android's doesn't
test('the_iphone_says_when_its_notifications_come_and_android_says_nothing_more', async () => {
  const ios = mount({ now: 'granted', asked: 'granted', onlyOpen: true });
  await tick();
  expect(ios.host.textContent).toContain('only while wisp is open; the iPhone app has no push yet');
  document.body.innerHTML = '';
  const android = mount({ now: 'granted', asked: 'granted' });
  await tick();
  expect(android.host.textContent).not.toContain('while wisp is open');
});
