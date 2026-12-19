// Reactive readers & pure parsers for Settings → Chat (`settings.transcript`, `settings.chatFeed`,
// `settings.chatThinking`, `settings.sendShortcut`, `settings.chatWidth`, `settings.timeFormat`).
// Reads through `useSignal` so Solid tracks alien-signals (ARCHITECTURE.md rule 13) and flipping a
// switch in Settings updates every open task immediately without a reload.

import { entityKey, type Client, type PeerId } from '@wisp/client';
import { useSignal, type SendShortcut } from '@wisp/ui';

import { asChatMode, asChatWidth, asSendShortcut, asShowThinking, asTimeFormat, type ChatWidth, type TimeFormat } from './chat-parse.ts';

export * from './chat-parse.ts';

export interface ChatSettings {
  readonly chatMode: () => boolean;
  readonly showThinking: () => boolean;
  readonly sendShortcut: () => SendShortcut;
  readonly chatWidth: () => ChatWidth;
  readonly timeFormat: () => TimeFormat;
  /** how much of the work the new feed shows (`settings.chatFeed`): Quiet unless Detailed */
  readonly feedDensity: () => 'quiet' | 'detailed';
}

export function useChatSettings(client: Pick<Client, 'entities'>, peer: PeerId): ChatSettings {
  const row = (key: string) => useSignal(client.entities.row<{ readonly value?: unknown }>('setting', entityKey(peer, key)));
  const mode = row('settings.transcript');
  const thinking = row('settings.chatThinking');
  const shortcut = row('settings.sendShortcut');
  const width = row('settings.chatWidth');
  const time = row('settings.timeFormat');
  const density = row('settings.chatFeed');
  return {
    chatMode: () => asChatMode(mode()?.value),
    showThinking: () => asShowThinking(thinking()?.value),
    sendShortcut: () => asSendShortcut(shortcut()?.value),
    chatWidth: () => asChatWidth(width()?.value),
    timeFormat: () => asTimeFormat(time()?.value),
    feedDensity: () => (density()?.value === 'detailed' ? 'detailed' : 'quiet'),
  };
}
