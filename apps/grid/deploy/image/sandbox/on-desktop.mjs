// An MCP server that needs the screen (wisp-desktop), without starting the screen until it's used:
//
//   node on-desktop.mjs <server> [args…]
//
// An agent waits for its MCP servers before its first turn, and the screen with its Chromium takes 5 to 30 s of a small
// box, for tasks that mostly never open it. So the server answers the handshake and its tools at once, with no screen; at
// the first tool call the screen starts, and the server again on it, given the same handshake, which takes that call and
// all that follow.
import { execFile, spawn } from 'node:child_process';
import { readFileSync } from 'node:fs';
import { createInterface } from 'node:readline';

const [command, ...args] = process.argv.slice(2);
const DIR = process.env.WISP_DESKTOP_DIR ?? '/tmp/wisp-desktop';
const send = (to, m) => to.write(`${typeof m === 'string' ? m : JSON.stringify(m)}\n`);

let hello; // the client's `initialize`
let server = start(process.env);
let screen = 'off'; // off, starting, on
let held = [];

function start(env, skip) {
  const p = spawn(command, args, { env, stdio: ['pipe', 'pipe', 'inherit'] });
  p.stdin.on('error', () => {});
  p.on('error', (e) => {
    console.error(`${command}: ${e.message}`);
    process.exit(1);
  });
  p.on('exit', (code) => p === server && process.exit(code ?? 1));
  createInterface({ input: p.stdout }).on('line', (line) => {
    if (skip && parse(line)?.id === skip.id) return skip.then();
    if (p === server) send(process.stdout, line);
  });
  return p;
}

function parse(line) {
  try {
    return JSON.parse(line);
  } catch {
    return undefined;
  }
}

/** The screen's and its bus's addresses, as wisp-desktop wrote them. */
function screenEnv() {
  const lines = readFileSync(`${DIR}/env`, 'utf8').split('\n').filter((l) => l.includes('='));
  return Object.fromEntries(lines.map((l) => [l.slice(0, l.indexOf('=')), l.slice(l.indexOf('=') + 1)]));
}

function up() {
  screen = 'starting';
  execFile('wisp-desktop', (err, _out, stderr) => {
    if (err) {
      const text = `The screen didn't start: ${stderr.trim() || err.message}`;
      for (const line of held) {
        const m = parse(line);
        if (m?.method === 'tools/call') send(process.stdout, { jsonrpc: '2.0', id: m.id, result: { content: [{ type: 'text', text }], isError: true } });
        else send(server.stdin, line);
      }
      held = [];
      screen = 'off';
      return;
    }
    const first = server;
    const then = () => {
      send(server.stdin, { jsonrpc: '2.0', method: 'notifications/initialized' });
      for (const line of held) send(server.stdin, line);
      held = [];
      screen = 'on';
    };
    server = start({ ...process.env, ...screenEnv() }, { id: hello?.id, then });
    first.kill();
    send(server.stdin, hello);
  });
}

createInterface({ input: process.stdin })
  .on('line', (line) => {
    const m = parse(line);
    if (m?.method === 'initialize') hello = m;
    if (screen === 'off' && m?.method === 'tools/call') up();
    if (screen === 'starting') held.push(line);
    else send(server.stdin, line);
  })
  .on('close', () => server.stdin.end());
for (const signal of ['SIGTERM', 'SIGINT', 'SIGHUP']) process.on(signal, () => server.kill(signal));
