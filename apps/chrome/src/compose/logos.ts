// The harnesses' marks, the same files their plugins draw in wisp (plugins/<id>/ui/src/logo.svg), emitted beside the
// bundle by Vite. A harness with no mark here shows none.

const files = import.meta.glob('../../../../plugins/*/ui/src/logo.svg', { eager: true, query: '?url', import: 'default' }) as Record<string, string>;

const BY_ID: ReadonlyMap<string, string> = new Map(
  Object.entries(files).flatMap(([path, url]) => {
    const id = /plugins\/([^/]+)\/ui\//.exec(path)?.[1];
    return id ? [[id, url] as const] : [];
  }),
);

export const logoOf = (id: string): string | undefined => BY_ID.get(id);
