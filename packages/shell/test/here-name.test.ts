// What the launched computer is called (runon-switch.ts hereName): This computer where the app runs on it (the browser,
// the desktop app), its own name in the phone apps, which run on none of their computers (owner 2026-12-03).
import { expect, test } from 'vitest';
import { computerName, hereName } from '../src/frame/runon-switch.ts';
import { whereItems } from '../src/frame/where.ts';
import type { ShellContext } from '../src/contract.ts';

const t = (k: string): string => (k === 'shell.card.thisComputer' ? 'This computer' : k);
const names: Record<string, string> = { mac: 'Mac mini', studio: 'Studio' };
const ctx = (phone: boolean): ShellContext =>
  ({ t, platform: { phone }, client: { home: () => 'mac', peers: { name: (p: string) => names[p] ?? p } } }) as unknown as ShellContext;

test('the browser and the desktop app call the computer they run on This computer', () => {
  expect(hereName(ctx(false))).toBe('This computer');
  expect(computerName(ctx(false), 'mac')).toBe('This computer');
  expect(computerName(ctx(false), 'studio')).toBe('Studio');
});

test('a phone calls the launched computer by its name, as the Computers tab and the Tasks title do', () => {
  expect(hereName(ctx(true))).toBe('Mac mini');
  expect(computerName(ctx(true), 'mac')).toBe('Mac mini');
  // a task from another computer: that one's name
  expect(hereName(ctx(true), 'studio')).toBe('Studio');
  // no name known yet (peers.name falls back to the id): the words still read
  expect(hereName(ctx(true), 'nameless')).toBe('This computer');
});

test('Run on names the home by the label it is given (a phone: its name), the others by theirs', () => {
  const items = whereItems(['mac', 'studio'], 'mac', 'mac', (p) => names[p] ?? p, t, [], hereName(ctx(true)));
  expect(items.map((i) => (i as { label: string }).label)).toEqual(['Mac mini', 'Studio']);
});
