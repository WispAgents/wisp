// The phone app in a desktop browser (`npm run dev` here): a stand-in for the native side with two saved computers,
// each reached over plain HTTP on the dev server's mock peers (apps/web/dev/vite-mock.ts with MOCK_COMPUTERS=1: this
// one at /api, Studio at /api/peer/studio). `?platform=ios` draws the iPhone app, anything else the Android one.
// `?key=changed`: Studio refuses its host key as the native side does (Trust the new key, step 13) until trusted.
// `?key=password`: Studio refuses the phone's key until it's signed in once with the password `wisp` (R1-02).
// `?computers=none`: a phone with no computer saved yet, a fresh install (R1-04).
import type { Computer, ComputerPatch, NativeBridge, NewComputer, Reached } from '../src/bridge.ts';

export function previewLook(search: string): 'android' | 'ios' {
  return new URLSearchParams(search).get('platform') === 'ios' ? 'ios' : 'android';
}

const NEW_KEY = 'SHA256:47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU';

export function previewBridge(origin: string, search = ''): NativeBridge {
  let refuse = new URLSearchParams(search).get('key') === 'changed';
  let password = new URLSearchParams(search).get('key') === 'password';
  let computers: Computer[] =
    new URLSearchParams(search).get('computers') === 'none'
      ? []
      : [
          { id: 'mac', kind: 'grid', name: 'Mac mini', url: origin },
          { id: 'studio', kind: 'ssh', name: 'Studio', target: 'me@studio' },
        ];
  const listeners = { computers: new Set<() => void>() };
  const base: Record<string, string> = { mac: origin, studio: `${origin}/api/peer/studio` };
  return {
    list: async () => [...computers],
    async save(c: NewComputer | ComputerPatch) {
      const { token: _token, ...rest } = c as { token?: string } & Computer;
      const i = computers.findIndex((x) => x.id === c.id);
      computers = i >= 0 ? computers.map((x, j) => (j === i ? ({ ...x, ...rest } as Computer) : x)) : [...computers, rest as Computer];
      for (const fn of listeners.computers) fn();
    },
    async forget(id) {
      computers = computers.filter((c) => c.id !== id);
      for (const fn of listeners.computers) fn();
    },
    async connect(id, opts = {}): Promise<Reached> {
      const c = computers.find((x) => x.id === id);
      const at = base[id];
      if (!c || !at) throw new Error('no such computer');
      if (refuse && id === 'studio') throw new Error(`This computer’s key changed: it is now ${NEW_KEY}.`);
      // Tunnel.java's words: the key alone, then the key and a wrong password; the right one adds the key for good
      if (password && id === 'studio') {
        if (opts.password === undefined) throw new Error('Authentication failed: the machine refused this phone’s key.');
        if (opts.password !== 'wisp') throw new Error('Authentication failed: the machine refused this phone’s key and the password.');
        password = false;
      }
      return { kind: 'grid', base: at, token: '', name: c.name };
    },
    disconnect: async () => {},
    trustHostKey: async () => {
      refuse = false;
    },
    setStayConnected: async (on) => on,
    leave: async () => {},
    onTunnel: () => () => {},
    onComputers: (fn) => {
      listeners.computers.add(fn);
      return () => listeners.computers.delete(fn);
    },
    onBack: () => () => {},
    onOpen: () => () => {},
  };
}
