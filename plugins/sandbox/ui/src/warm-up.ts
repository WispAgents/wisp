// ADR-0202: typing with Sandbox picked asks for a sandbox made ahead (the server makes one with sandbox.makeAhead on).
// Loaded on the first key, off the first screen.
import type { PeerId, PluginClient } from '@wisp/client';
import { warm } from './commands.ts';
import { namedDestination, warmGate } from './model.ts';
import { destinationFor } from './pick.ts';

const warmDue = warmGate(Date.now);

export const warmUp = (c: PluginClient, prompt: string, launch: { readonly cwd?: string }): void => {
  if (!prompt.trim()) return;
  const destination = namedDestination(prompt) ?? destinationFor(prompt);
  if (!warmDue(`${launch.cwd ?? ''}\u0000${destination ?? ''}`)) return;
  void c.run(warm, { peer: c.home as PeerId, ...(launch.cwd && { cwd: launch.cwd }), ...(destination !== undefined && { destination }) }).catch(() => undefined);
};
