/** An MCP server that needs the box's screen answers before the screen is up, and starts it at its first call. */
import assert from 'node:assert/strict';
import { type ChildProcessWithoutNullStreams, spawn } from 'node:child_process';
import { chmodSync, existsSync, mkdtempSync, readFileSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { createInterface } from 'node:readline';
import { type TestContext, test } from 'node:test';
import { fileURLToPath } from 'node:url';

const RELAY = fileURLToPath(new URL('../../apps/grid/deploy/image/sandbox/on-desktop.mjs', import.meta.url));
/** Answers every request with its method, the screen it sees and whether it was greeted. */
const SERVER = `
let hi = 0;
require('node:readline').createInterface({ input: process.stdin }).on('line', (l) => {
  const m = JSON.parse(l);
  if (m.method === 'initialize') hi += 1;
  if (m.id !== undefined) console.log(JSON.stringify({ id: m.id, result: { method: m.method, screen: process.env.DISPLAY ?? '', hi } }));
});`;

type Answer = { id: number; result: Record<string, unknown> };

function relay(t: TestContext, desktop: string) {
  const dir = mkdtempSync(join(tmpdir(), 'on-desktop-'));
  writeFileSync(join(dir, 'server.cjs'), SERVER);
  writeFileSync(join(dir, 'wisp-desktop'), `#!/bin/sh\necho up >>"${dir}/started"\n${desktop}\n`);
  chmodSync(join(dir, 'wisp-desktop'), 0o755);
  const env: NodeJS.ProcessEnv = { ...process.env, PATH: `${dir}:${process.env['PATH']}`, WISP_DESKTOP_DIR: dir };
  delete env['DISPLAY'];
  const p: ChildProcessWithoutNullStreams = spawn(process.execPath, [RELAY, process.execPath, join(dir, 'server.cjs')], { env });
  t.after(() => p.kill());
  const waiting = new Map<number, (a: Answer) => void>();
  createInterface({ input: p.stdout }).on('line', (l) => {
    const a = JSON.parse(l) as Answer;
    assert.ok(waiting.has(a.id), `an answer nobody waits for: ${l}`);
    waiting.get(a.id)?.(a);
    waiting.delete(a.id);
  });
  let id = 0;
  const ask = (method: string) =>
    new Promise<Answer['result']>((done) => {
      id += 1;
      waiting.set(id, (a) => done(a.result));
      p.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', id, method })}\n`);
    });
  const started = () => (existsSync(join(dir, 'started')) ? readFileSync(join(dir, 'started'), 'utf8').trim().split('\n').length : 0);
  return { p, ask, started };
}

test('the handshake and the tools are answered with no screen; the first call starts it, once', { skip: process.platform === 'win32' }, async (t) => {
  const r = relay(t, 'sleep 0.2; echo "DISPLAY=:99" >"$WISP_DESKTOP_DIR/env"');
  assert.deepEqual(await r.ask('initialize'), { method: 'initialize', screen: '', hi: 1 });
  assert.deepEqual(await r.ask('tools/list'), { method: 'tools/list', screen: '', hi: 1 });
  assert.equal(r.started(), 0);
  // the two calls and what is asked while it starts reach the server on the screen, greeted as the first was
  const answers = await Promise.all([r.ask('tools/call'), r.ask('tools/call'), r.ask('ping')]);
  assert.deepEqual(answers.map((a) => [a['method'], a['screen'], a['hi']]), [
    ['tools/call', ':99', 1],
    ['tools/call', ':99', 1],
    ['ping', ':99', 1],
  ]);
  assert.equal(r.started(), 1);
  r.p.stdin.end();
  await new Promise((done) => r.p.on('exit', done));
});

test('a screen that fails is the call’s own error, and the next call tries again', { skip: process.platform === 'win32' }, async (t) => {
  const r = relay(t, 'echo "no chromium" >&2; exit 1');
  await r.ask('initialize');
  for (const tries of [1, 2]) {
    const out = await r.ask('tools/call');
    assert.equal(out['isError'], true);
    assert.match(JSON.stringify(out['content']), /The screen didn't start: no chromium/);
    assert.equal(r.started(), tries);
  }
  assert.equal((await r.ask('tools/list'))['method'], 'tools/list');
});
