// What wisp.browser answers and takes (ADR-0191), field for field as plugins/browser/api/bindings/browser/*.ts
// (camelCase), plus the messages between the extension's own parts (all through chrome.runtime, never postMessage).

export interface ProjectChoice {
  readonly name: string;
  readonly path: string;
  readonly color: string;
}
export interface ModelChoice {
  readonly id: string;
  readonly label: string;
}
export interface HarnessChoice {
  readonly id: string;
  readonly name: string;
  readonly models: readonly ModelChoice[];
  readonly efforts: readonly string[];
  readonly signedIn: boolean;
}
export interface DefaultPick {
  readonly agent: string;
  readonly model: string;
  readonly effort: string;
  readonly mode: string;
}
export interface Compose {
  readonly projects: readonly ProjectChoice[];
  readonly matched?: { readonly path: string; readonly why: 'repo' | 'site' | 'only' };
  readonly harnesses: readonly HarnessChoice[];
  readonly pick: DefaultPick;
  /** the theme wisp wears; a wisp from before themes says none */
  readonly theme?: string;
}
export interface Pick {
  /** `element`, `area`, `page` or `text` */
  readonly kind: string;
  readonly tag: string;
  readonly text: string;
  readonly selector: string;
  readonly html: string;
  readonly styles: string;
  readonly rect?: readonly [number, number, number, number];
  readonly shot: string;
}
export interface Attachment {
  readonly id: string;
  readonly name: string;
  readonly mime: string;
  readonly size: number;
}
export interface StartArgs {
  readonly url: string;
  readonly title: string;
  readonly prompt: string;
  readonly picks: readonly Pick[];
  readonly cwd?: string;
  readonly agent?: string;
  readonly model?: string;
  readonly effort?: string;
  readonly mode?: string;
  readonly attachments: readonly Attachment[];
}
export interface Started {
  readonly id: string;
  readonly path: string;
}
export interface TaskCard {
  readonly id: string;
  readonly title: string;
  /** starting, working, asks, done, failed */
  readonly state: string;
  readonly doing: string;
  readonly agent: string;
  readonly project: string;
  readonly key: string;
}

/** A pick with what only the extension keeps. */
export interface PagePick extends Pick {
  readonly id: string;
}

/** What the composer opens on: the page and what was picked on it. */
export interface Draft {
  readonly url: string;
  readonly title: string;
  readonly picks: readonly PagePick[];
  /** the picks' box on the page (CSS px, viewport): the composer sits beside it */
  readonly near?: readonly [number, number, number, number];
}

/** How the picker starts: an element at a time, an area dragged, or the whole page at once. */
export type PickMode = 'point' | 'area' | 'page';

/** Pairing as the popup shows it (kept in storage.local `pair`). */
export type PairView =
  | { readonly state: 'none' }
  | { readonly state: 'asking'; readonly id: string; readonly code: string }
  | { readonly state: 'paired'; readonly id: string }
  /** `at`: the same refusal twice is still news (Chrome says nothing of a value that didn't change) */
  | { readonly state: 'refused'; readonly why: string; readonly at?: number };

/** Messages to the service worker. */
export type ToWorker =
  | { readonly t: 'point'; readonly mode: PickMode }
  | { readonly t: 'compose'; readonly draft: Draft }
  | { readonly t: 'draft'; readonly k: string }
  /** the visible tab, now, for the draft `k`; then its boxes cut from it (none: it can't be used) */
  | { readonly t: 'capture'; readonly k: string }
  | { readonly t: 'crop'; readonly k: string; readonly rects: readonly (readonly [number, number, number, number])[]; readonly dpr: number }
  /** the draft's screenshots, once they're cut: one per pick that has a `shot` */
  | { readonly t: 'images'; readonly k: string }
  /** what the prompt box offers on this page, fetched before it opens */
  | { readonly t: 'warm'; readonly url: string }
  | { readonly t: 'frame'; readonly frame: FrameMsg }
  | { readonly t: 'pair'; readonly resume?: boolean }
  | { readonly t: 'unpair' };

/** What the composer's frame asks of the page it sits on. */
export type FrameMsg =
  | { readonly t: 'card' }
  | { readonly t: 'close' }
  | { readonly t: 'reload' };

/** Messages to the page (the content script). */
export type ToPage = { readonly t: 'pick'; readonly mode: PickMode } | { readonly t: 'open'; readonly k: string } | ({ readonly t: 'frame' } & { readonly frame: FrameMsg });
