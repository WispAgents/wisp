// Where T (More → Open in <harness>, v1's Take over) opens a task's conversation: Settings → General → Take over in.
// "In wisp" (the default) is the task's Terminal tab; an app (iTerm, Terminal, cmux, Ghostty, Custom, Auto-detect)
// is a window on this computer, so only where the page sits at that computer: the desktop app, or a browser on its
// loopback address, and only for a task that runs here. A phone, a page through the grid or a tunnel, a linked
// machine's task and a terminal task (its CLI is wisp's own terminal) keep the Terminal tab.
import type { Platform } from '../platform/types.ts';

/** Settings → General → Take over in (wisp.terminal's): a terminal.app id, `custom`, `auto` or `wisp` */
export const TAKE_OVER_SETTING = 'terminal.terminal';

const LOOPBACK = new Set(['localhost', '127.0.0.1', '[::1]', '::1']);

/** the page is on the computer its wisp runs on */
export const pageIsHere = (p: Pick<Platform, 'kind' | 'origin'>): boolean => {
  if (p.kind === 'desktop') return true;
  try {
    return LOOPBACK.has(new URL(p.origin).hostname);
  } catch {
    return false;
  }
};

export function takeOverIn(o: {
  readonly setting: unknown;
  readonly ownTask: boolean;
  readonly terminalTask: boolean;
  readonly platform: Pick<Platform, 'kind' | 'origin' | 'mobile' | 'phone'>;
}): 'wisp' | 'app' {
  const app = typeof o.setting === 'string' && o.setting !== '' && o.setting !== 'wisp';
  return app && o.ownTask && !o.terminalTask && !o.platform.mobile && !o.platform.phone && pageIsHere(o.platform) ? 'app' : 'wisp';
}
