// @wisp/shell: the extension host and the app frame (plan §4.6, §6.6, §7). A plugin's UI package
// imports definePluginUi and the define* helpers, renders its inputs with <Slot>, and reads the
// shell's state through useShell(). apps/web creates the shell and renders it.

import { lazy } from 'solid-js';
export * from './contract.ts';
export { editorUrl } from './editor.ts';
export { menuEntryOf, taskMenu, type TaskMenuEntry, type TaskMenuInput } from './task-menu.ts';
export { clock24, cronWords, midSentence, type ClockFormat } from './cron-words.ts';
export { toCron } from './schedule.ts';
export { definePluginUi, defineExtension, defineView, defineSettingsPane, defineBlock, definePalette, defineShortcut, namespaceOf, viewIntent } from './define.ts';
export { createShell, type Shell, type ShellOptions, type ShellWindow } from './shell.tsx';
export { ShellProvider, useShell, useT } from './context.tsx';
export { Slot, Area, ExtView, useExtensions, usePluginClient } from './slot.tsx';
export { BUILT_IN_KEYS, allowed, assign, canonical, clashes, comboOf, displayCombo, matches, parseCombo, readOverrides, rebind, refOf, type KeyOverrides, type Owned } from './keys.ts';
export { rank as rankPalette, fuzzy, splitQuery } from './palette/match.ts';
export { commandErrorToast } from './toasts.ts';
export { PREPAINT_THEME, THEME_KEY, THEMES } from './theme.ts';
export { STANDALONE_CHECK, HOME_SCREEN_TAGS, homeScreenTags, addHomeScreenTags, nativeShell, type HomeScreenTag } from './platform/standalone.ts';
export { CORE_TOPICS } from './watch.ts';
export { isStub, keepTurnsWhole, turnTopic, turnsTopic } from './frame/turn-window.ts';
export { useNow } from './clock.ts';
// a delegate's feed inside its lead's (ADR-0221 §4): loaded with import(), never on the first screen
export const SubtaskFeed = lazy(() => import('./frame/SubtaskFeed.tsx'));
// the harness · model picker New task uses, for any plugin that picks a runner (a trigger, a crew member's job)
export { RunnerPicker } from './frame/RunnerPicker.tsx';
export { canPopOut, popOut, undockTask } from './frame/pop-out.ts';
export { canUndock, openTaskWindow } from './frame/task-window.ts';
export { keepWindow, keepWindowFlag, ownWindow } from './frame/solo.ts';
export { dockTask } from './frame/task-window.ts';
export { useRunWords, type RunIds } from './frame/use-run-words.ts';
export type { Runner } from './frame/runner.ts';
export { detectPlatform, nullPlatform, browserPlatform, desktopPlatform, androidPlatform, iosPlatform } from './platform/index.ts';
export { loadPlatform } from './platform/load.ts';
export { platformKind, type PlatformKind } from './platform/kind.ts';
export type * from './platform/types.ts';
export { routeOf, routeTip, type RouteSeen } from './frame/auto.ts';
export { PROJECT_ORDER, movedOrder, projectList, projectOf, type ProjectView } from './frame/rows-view.ts';
export { useHere, type Here } from './frame/use-here.ts';
export { PANEL_MAX, PANEL_W } from './settings-decls.ts';
export { onLoopback, pageAddress } from './frame/page-address.ts';
export { remoteUiDefs, RemoteView, clean as cleanDescriptor, frameDoc, SANDBOX as REMOTE_SANDBOX, CSP as REMOTE_CSP, type RemoteUi } from './remote/index.ts';
export { loadRemoteUiDefs } from './remote/load.ts';
export { COMPUTERS_VIEW, DESTINATIONS, destinationOf, destinationsOf, intentOf, type Destination, type DestinationId } from './frame/destinations.ts';
// Auto's one switch (`runtime.auto`, default off: owner, 2026-11-17): plugins that show Auto ask it
export { AUTO_SETTING, autoEnabled, autoOn } from './frame/launch-pick.ts';
export { titleParts } from './setting-title.ts';
export { partStylesCss, partOk, propertyOk, valueProblem, type PluginStyles } from './theme-styles/part-styles.ts';
export { mountPluginStyles, pluginStyles, STYLE_ID as PLUGIN_STYLE_ID } from './theme-styles/mount.ts';
// Home's chunk (ADR-0105: lazy, the desktop's frame waits for it): a host or a test that starts the app loads it first
export { loadHome, TaskView } from './frame/Panes.tsx';
export { defaultModels } from './frame/default-models.ts';
export { MODES_FOR_HARNESS, harnessDefaults, withHarnessDefaults, type HarnessDefaults } from './frame/harness-defaults.ts';
export { LAUNCH_SETTING } from './frame/launch-pick.ts';
export {
  BROWSER_CAN_UNKNOWN,
  BROWSER_SETTING,
  BROWSERS_SETTING,
  BROWSER_VALUES,
  browserGlobal,
  browserOwn,
  browserRow,
  browserSetting,
  withBrowser,
  type BrowserCan,
  type BrowserValue,
} from './frame/browser-pick.ts';
