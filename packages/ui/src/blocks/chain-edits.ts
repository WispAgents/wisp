// Its own module, with no diff code: the task list's figures (rows-view.ts) chain edits on the first screen, and the
// line diff (content-diff.ts) loads only with a diff.

/** One file's edits as its diff sees them: an edit whose old text is inside an earlier edit's new text rewrote that
 *  edit's lines (a second Edit rewording the docstring the first added), so the two are one hunk (QA r3/r4: they
 *  read +2 −1 as two hunks where git says +1 −0). */
export function chainEdits(edits: readonly unknown[]): { before: string; after: string }[] {
  const text = (v: unknown): string => (typeof v === 'string' ? v : '');
  const out: { before: string; after: string }[] = [];
  for (const e of edits) {
    if (!e || typeof e !== 'object') continue;
    const r = e as Readonly<Record<string, unknown>>;
    if (typeof r['before'] !== 'string' && typeof r['after'] !== 'string') continue;
    const x = { before: text(r['before']), after: text(r['after']) };
    const into = x.before === '' ? undefined : out.findLast((p) => p.after.includes(x.before));
    if (into) into.after = into.after.replace(x.before, x.after);
    else out.push(x);
  }
  return out;
}
