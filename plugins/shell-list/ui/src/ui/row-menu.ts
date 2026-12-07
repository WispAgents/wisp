// The open row's menu, loaded after the first screen (ADR-0185): the list's own entries (model/menu.ts) laid out by
// the shell's taskMenu with what plugins attach to shell.row:menu. The list draws without it.

import type { MenuEntry } from '@wisp/ui';
import type { ResolvedExtension } from '@wisp/shell/contract';
import { menuEntryOf } from '@wisp/shell';
import { rowMenu } from '../model/menu.ts';
import { flatSession } from '../model/wire.ts';
import { KIND, type Session } from '../types.ts';
import type { ListEnv } from './env.ts';

/** The open row's menu: the list's actions, and what plugins attached to shell.row:menu. It reads the row tracked
 *  (built in a useDerived): after Save for later or Archive it says Unsave / Unarchive at once (QA round 1 #7). */
export function menuFor(env: ListEnv, plugins: readonly ResolvedExtension[]): MenuEntry[] {
  const key = env.menuFor();
  const s = key === undefined ? undefined : (env.client.entities.row<Session>(KIND.session, key)() as Session | undefined);
  if (!key || !s) return [];
  // as the list reads it: summary and body flat (branch, toShip, pr…), its key in `id`
  const session = (): { id: string; agent: string } => ({ ...flatSession(s), id: key });
  const shown = plugins.filter((x) => x.def.bar && (x.def.if?.({ client: env.client, config: x.config, session }) ?? true));
  return rowMenu({ s, t: env.shell.t, plugins: shown.map((x) => menuEntryOf(x, { client: env.client, config: x.config, session }, env.shell.t, env.keys)), keys: env.keys });
}

