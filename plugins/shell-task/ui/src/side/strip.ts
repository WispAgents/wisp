// The side panel's strip (owner, 2026-11-19: v1's tabs by default, labelled whether or not they have anything yet, in a
// fixed order so none ever moves; ADR-0225: Changes and PR are one tab, Review): a terminal task's CLI first, Review,
// Shell, Preview, Watch while the task has one, then the tabs other plugins pin (My Stuff apps, Thread). Labels give way
// to icons only when the panel has no room for them (the kit's Tabs `fit`). DOM-free.

/** The panel's tabs, in order: `term` a terminal task's CLI, `watch` the task has a Watch page, `extras` pinned tabs. */
export function sideStrip(i: { readonly term: boolean; readonly watch: boolean; readonly extras: readonly string[] }): string[] {
  return [...(i.term ? ['term'] : []), 'changes', 'shell', 'preview', ...(i.watch ? ['watch'] : []), ...i.extras];
}
