// The feed row's time width (B30): the quick actions sit just before the time, so a wide time ("16:24", "Mon 9:00")
// never sits under Mark done. v1 placed them at fixed offsets (right 40px, 68px) that fit only a short time ("2h").
// One ResizeObserver for every row: it reports each time's width after layout (no layout read of ours), and the row
// gets it as `--k-time-w`, which the feed CSS adds to the actions' offsets and the title's room.

const rows = new WeakMap<Element, { readonly row: HTMLElement; readonly floor: number }>();
/** The width last written on each row: a callback that reports the same width (or one under the CSS default `floor`)
 * writes nothing, so the row's style isn't invalidated (perf audit 2026-11-18 #13). */
const written = new WeakMap<HTMLElement, number>();
const observer =
  typeof ResizeObserver === 'undefined'
    ? undefined
    : new ResizeObserver((entries) => {
        for (const e of entries) {
          const entry = rows.get(e.target);
          if (!entry) continue;
          const w = Math.ceil(e.borderBoxSize[0]?.inlineSize ?? e.contentRect.width);
          const eff = w <= entry.floor ? 0 : w;
          const prev = written.get(entry.row) ?? 0;
          if (prev === eff) continue;
          written.set(entry.row, eff);
          if (eff === 0) entry.row.style.removeProperty('--k-time-w');
          else entry.row.style.setProperty('--k-time-w', `${eff}px`);
        }
      });

/** Watch `time`'s width for `row`; `floor` skips writing `--k-time-w` when the width fits within the CSS default. */
export function watchTimeWidth(row: HTMLElement, time: Element, floor = 0): () => void {
  if (!observer) return () => {};
  rows.set(time, { row, floor });
  observer.observe(time);
  return () => {
    observer.unobserve(time);
    rows.delete(time);
    if (written.delete(row)) row.style.removeProperty('--k-time-w');
  };
}
