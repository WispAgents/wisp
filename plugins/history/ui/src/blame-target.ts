// ⌘K's "who changed this": whether a query names something `history.blame` answers (a file or its lines, a PR, a
// commit). Plain and tiny, so ⌘K loads the search (blame-search.ts) only when a query is one.

export type BlameTarget =
  | { readonly kind: 'pr'; readonly target: string; readonly n: number }
  | { readonly kind: 'commit'; readonly target: string }
  | { readonly kind: 'path'; readonly target: string; readonly line?: string };

/** `#1539`, a PR's URL, a 7–40 digit sha, or a path (`src/a.ts`, `a.ts:42`, `src/auth/`): one word only. */
export function blameTarget(q: string): BlameTarget | undefined {
  const w = q.trim();
  if (!w || /\s/.test(w)) return undefined;
  const pr = /^#(\d+)$/.exec(w) ?? /\/pull\/(\d+)\/?$/.exec(w);
  if (pr) return { kind: 'pr', target: `#${pr[1]}`, n: Number(pr[1]) };
  if (/^[0-9a-f]{7,40}$/i.test(w) && /\d/.test(w)) return { kind: 'commit', target: w.toLowerCase() };
  const at = /^(.+?):(\d+(?:-\d+)?)$/.exec(w);
  const path = at?.[1] ?? w;
  // a path has a folder or an extension: `auth` alone is a word, found by the rest of ⌘K
  if (!path.includes('/') && !/\.[A-Za-z0-9]{1,8}$/.test(path)) return undefined;
  if (/^[a-z]+:\/\//i.test(path)) return undefined;
  return at?.[2] ? { kind: 'path', target: w, line: at[2] } : { kind: 'path', target: path };
}
