// *SSH computers on this phone* (ADR-0179 §3, `phone.ssh`): where the native side makes SSH opt-in (it lists
// `setSshEnabled`; the iPhone app while its SSH is new), the page offers SSH only once the switch is on. Off, Add
// computer offers wisp Cloud alone. The native side keeps the switch (off by default) and refuses an SSH connect while
// it's off, so the page never decides it alone. Owned by `scope`.
import { signal, type Readable, type Scope } from '@wisp/client';
import type { NativeBridge } from './bridge.ts';

/** Whether the page offers SSH computers: the native side has SSH, and, where SSH is opt-in, the switch is on. */
export function sshOffered(bridge: Pick<NativeBridge, 'ssh' | 'sshSwitch'>, on: boolean): boolean {
  return bridge.ssh !== false && (bridge.sshSwitch !== true || on);
}

export interface SshSwitch {
  /** the switch as the native side last answered (off until it has) */
  readonly on: Readable<boolean>;
  /** the person flips it: shown at once, then the native side's answer */
  set(on: boolean): void;
}

export function followSshSwitch(bridge: Pick<NativeBridge, 'sshEnabled' | 'setSshEnabled'>, scope: Scope): SshSwitch {
  const now = signal(false);
  let asked = 0; // a later flip wins over an earlier answer
  bridge.sshEnabled?.().then(
    (on) => {
      if (scope.alive && asked === 0) now(on);
    },
    () => {},
  );
  return {
    on: () => now(),
    set(on) {
      const mine = ++asked;
      now(on);
      bridge.setSshEnabled?.(on).then(
        (got) => {
          if (scope.alive && mine === asked) now(got);
        },
        () => {
          if (scope.alive && mine === asked) now(!on);
        },
      );
    },
  };
}
