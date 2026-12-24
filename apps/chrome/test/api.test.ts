import { describe, expect, it } from 'vitest';
import { OFF, OUTDATED, WispError, client, hostOf, isHere, unreachable, wispAddress } from '../src/api.ts';

type Seen = { url: string; init: RequestInit };
function fake(answer: (s: Seen) => Response): { seen: Seen[]; f: (url: string, init: RequestInit) => Promise<Response> } {
  const seen: Seen[] = [];
  return { seen, f: async (url, init) => (seen.push({ url, init }), answer({ url, init })) };
}

describe('talking to wisp', () => {
  it('reads an address however it was typed', () => {
    expect(wispAddress('127.0.0.1:4477/')).toBe('http://127.0.0.1:4477');
    expect(wispAddress('https://box.example.dev')).toBe('https://box.example.dev');
    expect(wispAddress('http://x/some/path')).toBeUndefined();
    expect(wispAddress('  ')).toBeUndefined();
    // Chrome's own URL would make `not%20an%20address` of it
    expect(wispAddress('not an address')).toBeUndefined();
  });

  it('calls a command with its key and a fresh idempotency key each time', async () => {
    const { seen, f } = fake(() => new Response(JSON.stringify({ ok: true, result: { id: 't1', path: '/task/t1' } })));
    const c = client({ wisp: 'http://127.0.0.1:4477', key: 'k1' }, f);
    await c.start({ url: 'u', title: '', prompt: 'p', picks: [], attachments: [] });
    await c.start({ url: 'u', title: '', prompt: 'p', picks: [], attachments: [] });
    expect(seen[0]?.url).toBe('http://127.0.0.1:4477/api/cmd');
    const h = seen.map((s) => s.init.headers as Record<string, string>);
    expect(h[0]?.['x-wisp-key']).toBe('k1');
    expect(h[0]?.['idempotency-key']).not.toBe(h[1]?.['idempotency-key']);
    expect(JSON.parse(String(seen[0]?.init.body))).toEqual({ cmd: 'browser.start', args: { url: 'u', title: '', prompt: 'p', picks: [], attachments: [] } });
  });

  it('says wisp’s own refusal, and when wisp is down', async () => {
    const off = client({ wisp: 'http://w', key: 'k' }, fake(() => new Response(JSON.stringify({ ok: false, error: { message: 'wisp for Chrome is off' } }), { status: 403 })).f);
    await expect(off.compose('u')).rejects.toThrow('wisp for Chrome is off');
    const down = client({ wisp: 'http://w' }, () => Promise.reject(new TypeError('Failed to fetch')));
    await expect(down.compose('u')).rejects.toBeInstanceOf(WispError);
    await expect(down.compose('u')).rejects.toThrow('Can’t reach w. Check the connection, then try again.');
    // on this computer it's the app that isn't open
    expect(unreachable('http://127.0.0.1:4477')).toBe('wisp isn’t running on this computer. Open the app, then try again.');
  });

  it('knows this computer from another, and whether a wisp answers', async () => {
    expect(['http://127.0.0.1:4477', 'http://localhost', 'https://ada.example.dev', 'http://127.0.0.1.evil.dev'].map(isHere)).toEqual([true, true, false, false]);
    expect(hostOf('https://ada.example.dev')).toBe('ada.example.dev');
    // a refusal is an answer
    expect(await client({ wisp: 'http://w' }, fake(() => new Response('', { status: 401 })).f).alive()).toBe(true);
    expect(await client({ wisp: 'http://w' }, () => Promise.reject(new TypeError('Failed to fetch'))).alive()).toBe(false);
  });

  it('pairs with no key and collects it with the request’s secret', async () => {
    const { seen, f } = fake((s) =>
      s.url.endsWith('/api/browser/pair') ? new Response(JSON.stringify({ id: 'p1', code: '0042', secret: 's' })) : new Response(JSON.stringify({ state: 'paired', key: 'K' })),
    );
    const c = client({ wisp: 'http://w' }, f);
    expect(await c.ask('Chrome')).toEqual({ id: 'p1', code: '0042', secret: 's' });
    expect(await c.claim('p1', 's')).toEqual({ state: 'paired', key: 'K' });
    expect(seen[1]?.url).toBe('http://w/api/browser/pair/p1?wait=1');
    expect((seen[1]?.init.headers as Record<string, string>)['x-wisp-pair-secret']).toBe('s');
    expect((seen[0]?.init.headers as Record<string, string>)['x-wisp-key']).toBeUndefined();
  });
});

describe('disconnecting', () => {
  it('says to update a wisp too old for wisp for Chrome (its edge refuses the extension, or it has no pairing route)', async () => {
    const refused = new Response(JSON.stringify({ code: 'forbidden', error: 'forbidden origin', message: 'forbidden origin' }), { status: 403 });
    await expect(client({ wisp: 'http://w' }, fake(() => refused).f).ask('Chrome')).rejects.toThrow(OUTDATED);
    const gone = new Response(JSON.stringify({ code: 'not_found', error: 'not found' }), { status: 404 });
    await expect(client({ wisp: 'http://w' }, fake(() => gone).f).ask('Chrome')).rejects.toThrow(OUTDATED);
    // switched off: where the switch is, in the app's words
    const off = new Response(JSON.stringify({ error: 'wisp for Chrome is off: turn it on in wisp, Settings → Chrome.' }), { status: 403 });
    await expect(client({ wisp: 'http://w' }, fake(() => off).f).ask('Chrome')).rejects.toThrow(OFF);
    // any other refusal stays as wisp said it
    const many = new Response(JSON.stringify({ error: 'Too many browsers are asking' }), { status: 429 });
    await expect(client({ wisp: 'http://w' }, fake(() => many).f).ask('Chrome')).rejects.toThrow('Too many browsers are asking');
  });

  it('asks wisp to forget this browser with its own key', async () => {
    const { seen, f } = fake(() => new Response(JSON.stringify({ ok: true, result: {} })));
    await client({ wisp: 'http://w', key: 'k', pairId: 'p1' }, f).forget('p1');
    expect(JSON.parse(String(seen[0]?.init.body))).toEqual({ cmd: 'browser.revoke', args: { id: 'p1' } });
    expect((seen[0]?.init.headers as Record<string, string>)['x-wisp-key']).toBe('k');
  });
});
