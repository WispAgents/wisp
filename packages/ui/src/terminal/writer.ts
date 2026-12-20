// What a terminal page is sent, written to its Screen in slices: a page that attaches to a busy shell is sent up to a
// megabyte of what it printed (wisp_terminal_core::replay KEEP) in one event, and parsing it in one go held the page for
// ~36 ms on a fast laptop (~4x that on a phone or in WebKit). Text past a slice waits for the next task, a few slices per
// task within the budget (xterm.js WriteBuffer: 12 ms); what comes in meanwhile queues behind it, in order. The screen
// is muted while slices are queued (no paint of half a replay; one when it's in). A small write with nothing queued (a
// key's echo, a line of output) goes in at once, as before. At 4x CPU a 1.25 MB replay held the page 110 ms in one task.

/** a slice's length in UTF-16 units: about 1.4 ms of parsing on a fast laptop */
export const SLICE = 16 * 1024;
/** how long one task may parse before it lets the page paint and take input: under the 50 ms of a long task, so a
 *  desktop still takes a megabyte in one go (~36 ms: the screen shows as soon as before) and a slow device splits it.
 *  xterm's 12 ms showed a desktop WebKit's screen 140 ms later. */
export const BUDGET_MS = 40;

export interface SlicedWriter {
  /** writes `text` after what's queued; at once when nothing is and it's one slice or less */
  write(text: string): void;
  /** drops what's queued (the stream starts over: its hello resets the screen) */
  clear(): void;
  /** stops for good */
  dispose(): void;
}

export interface SlicedWriterOptions {
  readonly slice?: number;
  readonly budgetMs?: number;
  /** runs `run` in a later task; returns its cancel (default: a MessageChannel message; none: no yielding) */
  readonly later?: (run: () => void) => () => void;
  readonly now?: () => number;
}

/** the next task, without setTimeout's 4 ms clamp once nested: a MessageChannel's message */
function nextTask(run: () => void): () => void {
  const ch = new MessageChannel();
  let live = true;
  ch.port1.onmessage = () => {
    ch.port1.close();
    if (live) run();
  };
  ch.port2.postMessage(0);
  return () => {
    live = false;
    ch.port1.close();
  };
}

/** where to cut `text` for a slice from `from` to about `at`: never between a surrogate pair's halves, and always past
 *  `from` (a one-unit slice on a pair's first half takes the pair whole, or the writer would never move on) */
export function cutAt(text: string, at: number, from = 0): number {
  if (at >= text.length) return text.length;
  const c = text.charCodeAt(at - 1);
  if (!(c >= 0xd800 && c <= 0xdbff)) return at;
  return at - 1 > from ? at - 1 : Math.min(text.length, at + 1);
}

export function slicedWriter(screen: { write(text: string): void; mute?: () => () => void }, opts: SlicedWriterOptions = {}): SlicedWriter {
  const slice = opts.slice ?? SLICE;
  const budget = opts.budgetMs ?? BUDGET_MS;
  const now = opts.now ?? (() => performance.now());
  // nowhere to yield to (no MessageChannel): written whole, as before
  const later = opts.later ?? (typeof MessageChannel === 'undefined' ? undefined : nextTask);
  const queue: string[] = [];
  let at = 0; // how far into queue[0] is written
  let cancel: (() => void) | undefined;
  let gone = false;
  let unmute: (() => void) | undefined;
  const done = (): void => {
    unmute?.();
    unmute = undefined;
  };
  const drain = (): void => {
    cancel = undefined;
    const start = now();
    while (queue.length > 0) {
      const head = queue[0] as string;
      const end = cutAt(head, at + slice, at);
      screen.write(head.slice(at, end));
      at = end;
      if (at >= head.length) {
        queue.shift();
        at = 0;
      }
      if (later && queue.length > 0 && now() - start >= budget) {
        cancel = later(drain);
        return;
      }
    }
    done();
  };
  return {
    write(text) {
      if (gone || text === '') return;
      if (queue.length === 0 && text.length <= slice) return screen.write(text);
      queue.push(text);
      unmute ??= screen.mute?.();
      if (!cancel) drain();
    },
    clear() {
      cancel?.();
      cancel = undefined;
      queue.length = 0;
      at = 0;
      done();
    },
    dispose() {
      gone = true;
      this.clear();
    },
  };
}
