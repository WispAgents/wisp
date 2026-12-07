// The phone app's first screen (Computers, the Tasks list behind it, the bars) is drawn by code split into lazy chunks:
// the frame, then the bars it mounts, then the list they hold, then its icons. Left alone, each is asked for only once
// the one before it has run, a chain of round trips through the WebView's asset handler before anything shows. This
// names them in index.html as `modulepreload`s, so they are fetched and compiled alongside the entry; the import()s
// that run them later find them ready. Nothing changes what runs or when: a preload only loads.
//
// The list names source modules, not chunk files (their names change every build). A module that is no longer the
// head of a chunk of its own fails the build, so the list can't quietly go stale. A dynamic entry's chunk that also
// lends modules to a chunk it imports later (the task list's to its row menu) has no facade; it is still the one its
// import() loads, so it counts as headed by the module when it holds it.
import type { Plugin } from 'vite';

/** each module the first screen imports lazily, from the repo's root; the chunks they import statically come too */
export const FIRST_SCREEN: readonly string[] = [
  'packages/ui/src/app/PhoneStage.tsx',
  'packages/ui/src/gestures/binders.ts',
  'packages/ui/src/shell-list/Swipe.tsx',
  'packages/shell/src/frame/back-gesture-wire.ts',
  'packages/shell/src/frame/PhoneNav.tsx',
  'packages/shell/src/frame/PhoneHead.tsx',
  'plugins/shell-home/ui/src/notify.ts',
  'plugins/shell-list/ui/src/ui/TaskList.tsx',
  'packages/ui/src/content/icons.ts',
];

interface ChunkLike {
  readonly type: 'chunk';
  readonly fileName: string;
  readonly facadeModuleId: string | null;
  readonly imports: readonly string[];
  readonly isEntry: boolean;
  readonly isDynamicEntry?: boolean;
  readonly moduleIds?: readonly string[];
}
type BundleLike = Record<string, ChunkLike | { readonly type: 'asset' }>;

/** the files to preload for `modules` in `bundle` (each one's chunk and its static imports, the entry's left out);
 *  throws naming the modules no chunk heads */
export function preloadsOf(bundle: BundleLike, modules: readonly string[], root: string): string[] {
  const chunks = Object.values(bundle).filter((c): c is ChunkLike => c.type === 'chunk');
  const byFile = new Map(chunks.map((c) => [c.fileName, c]));
  const entry = new Set<string>();
  const walk = (file: string, into: Set<string>): void => {
    if (into.has(file)) return;
    into.add(file);
    for (const i of byFile.get(file)?.imports ?? []) walk(i, into);
  };
  for (const c of chunks) if (c.isEntry) walk(c.fileName, entry);
  const out = new Set<string>();
  const missing: string[] = [];
  for (const m of modules) {
    const id = `${root}/${m}`;
    const head = chunks.find((c) => c.facadeModuleId === id) ?? chunks.find((c) => c.facadeModuleId === null && c.isDynamicEntry === true && c.moduleIds?.includes(id));
    if (head) walk(head.fileName, out);
    else missing.push(m);
  }
  if (missing.length > 0) throw new Error(`first-screen preload: no chunk is headed by ${missing.join(', ')} (mobile/web/first-screen-preload.ts)`);
  return [...out].filter((f) => !entry.has(f));
}

export function firstScreenPreload(root: string, modules: readonly string[] = FIRST_SCREEN): Plugin {
  return {
    name: 'wisp-first-screen-preload',
    apply: 'build',
    transformIndexHtml: {
      order: 'post',
      handler(_html, ctx) {
        if (!ctx.bundle) return [];
        return preloadsOf(ctx.bundle as unknown as BundleLike, modules, root).map((f) => ({
          tag: 'link',
          attrs: { rel: 'modulepreload', crossorigin: true, href: `/${f}` },
          injectTo: 'head' as const,
        }));
      },
    },
  };
}
