// A task of another computer this wisp keeps (a sandbox of any provider, a machine over SSH): its page at
// `localhost:<port>` there opens here at `localhost:<forward>`, a port of this wisp that carries it there over the
// machine's own link (`machines.forward`, ADR-0205). The shell's `previewAddresses` entry: Preview, Design mode and an
// answer's preview block read it, so the page shows as if the task ran on this computer.
import { createSignal, type Accessor } from 'solid-js';
import { defineCommand, ownerOf, type PeerId, type PluginClient } from '@wisp/client';

const forward = defineCommand<{ peer: PeerId; id: string; port: number }, { port: number }>({
  id: 'machines.forward',
  owner: (a) => a.peer,
  wire: (a) => ({ id: a.id, port: a.port }),
  optimistic: 'none',
  pending: 'the page frame stays empty until it opens',
});

const LOOPBACK = /^(localhost|127\.\d+\.\d+\.\d+|\[::1\]|0\.0\.0\.0)$/i;

/** `http://localhost:5173/a?b#c` → 5173, or undefined when it isn't a loopback page */
export function loopbackPort(url: string): number | undefined {
  let u: URL;
  try {
    u = new URL(url);
  } catch {
    return undefined;
  }
  if ((u.protocol !== 'http:' && u.protocol !== 'https:') || !LOOPBACK.test(u.hostname)) return undefined;
  const port = Number(u.port || (u.protocol === 'https:' ? 443 : 80));
  return port > 0 && port <= 65_535 ? port : undefined;
}

/** `url` with its origin swapped for this computer's `localhost:<port>` */
export function onPort(url: string, port: number): string {
  const u = new URL(url);
  return `http://localhost:${port}${u.pathname}${u.search}${u.hash}`;
}

// one forward per machine and port while this page lives (the server keeps it for as long as it runs): every pane
// and block of the task reads the same signal. A refusal (the machine went, a port wisp never forwards) is dropped
// so the next pane that opens asks again.
const opened = new Map<string, Accessor<number | undefined>>();

function forwarded(c: PluginClient, machine: string, port: number): number | undefined {
  const k = `${c.home}|${machine}|${port}`;
  let got = opened.get(k);
  if (!got) {
    const [read, set] = createSignal<number | undefined>();
    got = read;
    opened.set(k, read);
    c.run(forward, { peer: c.home, id: machine, port }).then(
      (r) => set(r.port),
      () => opened.delete(k),
    );
  }
  return got();
}

/** The shell's `previewAddresses` entry: another computer's task, through a forward of this wisp. */
export function pageAddress(ctx: { client: PluginClient; task: string }): (url: string) => string | undefined {
  const c = ctx.client;
  const machine = ownerOf(ctx.task);
  if (machine === c.home) return () => undefined;
  return (url) => {
    const port = loopbackPort(url);
    const at = port === undefined ? undefined : forwarded(c, machine, port);
    return at ? onPort(url, at) : undefined;
  };
}
