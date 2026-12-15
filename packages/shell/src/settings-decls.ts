// The shell's own settings (its plugin's declarations, plan §6.2), apart from the frame so a test reads them without
// building it. `server` keys are rows on the peer and need a manifest that declares them (wisp-kernel settings.rs
// refuses a write to any other: "no plugin declares the setting"); `device` keys live on this client.

import type { Json } from '@wisp/client';
import { THEMES } from './theme.ts';

/** v1 split.js SIDE_W and clampW's bounds */
export const SIDE_W = 340;
export const SIDE_MIN = 220;
export const SIDE_MAX = 720;
/** v1 panel.js PANEL_W and MIN_W; the most a drag can ask (the window clamps it further) */
export const PANEL_W = 480;
export const PANEL_MIN = 360;
export const PANEL_MAX = 1600;

export const SHELL_SETTINGS = [
  /** light, dark or system: this device's, as the server keeps it (crates/wisp/src/settings_store.rs). No manifest
   *  declares a `shell.*` key, so as a server key every switch was refused and the theme never changed. */
  { key: 'shell.theme', type: 'enum', values: THEMES, default: 'system', scope: 'device', overridable: true },
  /** the task list's width, dragged on its grip (v1 wisp.sideW: 340 by default, 220 to 720, kept on this device) */
  { key: 'shell.sidebar.width', type: 'int', min: SIDE_MIN, max: SIDE_MAX, default: SIDE_W, scope: 'device' },
  /** the task list shown beside the task, or hidden by the sidebar button or [ (v1 wisp.sideHidden) */
  { key: 'shell.sidebar.open', type: 'bool', default: true, scope: 'device' },
  /** the side panel's width (Changes, PR, Shell), dragged on its inner edge (v1 panel.js pref.w: 480, at least 360) */
  { key: 'shell.panel.width', type: 'int', min: PANEL_MIN, max: PANEL_MAX, default: PANEL_W, scope: 'device' },
  /** the room Home's usage row took last time (px), held while it loads so Needs you doesn't move (QA round 1 #13) */
  // the default is the row's one line (10px above it, 33 tall, 8 drawn back: app-home.css), so a first load doesn't
  // jump either; a load where no row shows lets it go (Reserved reports 0)
  { key: 'shell.home.usageHeight', type: 'int', min: 0, max: 400, default: 35, scope: 'device' },
  /** the room Home's cards under Needs you took last time (wisp.budget's Spare allowance), held while they load */
  { key: 'shell.home.cardsHeight', type: 'int', min: 0, max: 800, default: 0, scope: 'device' },
  /** New task's place, picked in its selector: project ids (where it starts first), 'none' (No folder), '' (the list's) */
  { key: 'shell.home.place', type: 'string', default: '', scope: 'device' },
  /** the project the list shows (the top bar's chips): a project's id, or 'all' (v1 wisp.filter) */
  { key: 'shell.projectFilter', type: 'string', default: 'all', scope: 'device' },
  /** the phone apps' computer filter (the Tasks bar's title): a peer id, or 'all' (ADR-0065 step 13) */
  { key: 'shell.computerFilter', type: 'string', default: 'all', scope: 'device' },
  /** the phone apps' motion: page transitions and overlays' exits (ADR-0165, design/mobile-motion.md); off until the owner turns it on (D-0023) */
  { key: 'shell.motion.pages', type: 'bool', default: false, scope: 'device' },
  /** the phone apps' notifications (a task finished, asks, waits on an approval), this phone's own: on until you turn it
   *  off in Settings → Notifications; the phone's permission still decides. The computer's `settings.notify` is its
   *  desktop's: gating the phone on it (off by default) kept every phone silent. */
  { key: 'shell.notify.phone', type: 'bool', default: true, scope: 'device' },
  /** the mic left of Send in every composer, where the page has a speech recognizer (ADR-0209): off until turned on in
   *  Settings → General → Voice (D-0023); the Android app always has it (v1) */
  { key: 'shell.voice', type: 'bool', default: false, scope: 'device' },
  /** who cleans what was said (dictate-run.ts): '' the first signed-in harness on its fastest model, 'off' the words as
   *  heard, 'agent' or 'agent:model' */
  { key: 'shell.voice.cleanBy', type: 'string', default: '', scope: 'device' },
  /** what hears the words (ADR-0220): '' wisp's own voice on the computer (words typed as you speak; the platform's
   *  recognizer where that computer has no engine), 'device' the platform's recognizer */
  { key: 'shell.voice.engine', type: 'string', default: '', scope: 'device' },
  /** the person's own keys (Settings → Keyboard shortcuts, ADR-0218): { 'plugin:id': combo, or '' for a key taken by
   *  Override }; on this device, as the keys it has are its own */
  { key: 'shell.keys', type: 'json', default: {} as Json, scope: 'device' },
  /** other wisps this device connects to: [{ peer, name, base }] */
  { key: 'shell.peers', type: 'json', default: [] as Json[], scope: 'device' },
] as const;
