// wisp.design's UI (ADR-0180): Design mode, the owner's pick B "Review pins" (design/design-mode.md). A Design button
// in the task's head opens the stage beside the chat (the list hides, the chat narrows: a `focus` side view), or in a
// window of its own (Undock). Pin, Area, Draw and Shot make numbered notes on the running app; they go to the agent
// with the next message (or Send notes), each with its screenshot, selector, markup and styles, and turn green once
// the agent has answered. The agent drives the same preview with `wisp_preview` (wisp.terminal). Off by default
// (Settings → General → Design mode). Only the views are in the entry (a link or the last place finds them at
// start); the buttons, the tray and the settings row come with the later part (later.ts), after the first screen.
import { lazy } from 'solid-js';
import { defineView, type PluginUiDef } from '@wisp/shell';
import { DESIGN_VIEW, EDIT_ID } from './ids.ts';
// the catalogue itself, not i18n.ts's t(): the entry only names its views (the lazy parts carry the lookup)
import catalogue from './i18n/en.json' with { type: 'json' };

// the views' code comes through later.ts (loaded just after the first screen anyway): what each one loads is listed
// there, not in the first page's bundle (a lazy import's preload list goes where the import is written)
const ui: PluginUiDef = {
  id: 'wisp.design',
  catalogue,
  views: [
    defineView({ kind: DESIGN_VIEW, slot: 'side', focus: true, parse: () => null, component: lazy(() => import('./later.ts').then((m) => ({ default: m.Stage }))) as never }),
    // Edit in Design mode on a My Stuff app (its card in an answer, its menu on My Stuff): opened by id with the item's key
    defineView({ kind: EDIT_ID, slot: 'overlay', overlay: 'dialog', parse: (p) => p, // its words come with the later part (every way to this dialog loads it first; a page reloaded on it: none yet)
      title: () => (catalogue as Record<string, string | undefined>)['design.toggle'] ?? '', component: lazy(() => import('./later.ts').then((m) => ({ default: m.EditStuff }))) as never }),
  ],
  later: () => import('./later.ts'),
};
export default ui;
