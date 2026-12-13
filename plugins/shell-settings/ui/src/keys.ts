// The keys Settings → Keyboard shortcuts lists but can't change (v1 ui/kbd.js shortcuts()): the prompt and reply
// boxes' own keys, and the desktop app's ⌃⇥, which its window handles rather than the page. Every other key is a
// plugin's shortcut, listed from the shell and set there (ADR-0218). Chords read as on this OS.

import type { Key } from './i18n.ts';
import './i18n/lazy.ts';

export interface Shortcut {
  readonly keys: readonly string[];
  readonly label: Key;
  /** only in the desktop app (Chrome never hands ⌃Tab to a page) */
  readonly desktopOnly?: boolean;
}

export interface ShortcutGroup {
  readonly title: Key;
  readonly items: readonly Shortcut[];
}

export function fixedGroups(mac: boolean): readonly ShortcutGroup[] {
  return [
    {
      title: 'shell-settings.keys.fixed',
      items: [
        { keys: [mac ? '⌃⇥' : 'Ctrl+Tab'], label: 'shell-settings.keys.last', desktopOnly: true },
        { keys: ['↵'], label: 'shell-settings.keys.send' },
        { keys: ['⇧↵'], label: 'shell-settings.keys.newline' },
        { keys: ['↑', '↓'], label: 'shell-settings.keys.history' },
        { keys: ['/feedback'], label: 'shell-settings.keys.feedback' },
        { keys: ['/bug'], label: 'shell-settings.keys.bug' },
      ],
    },
  ];
}

export const isMac = (platform: string): boolean => /Mac|iPhone|iPad/.test(platform);
