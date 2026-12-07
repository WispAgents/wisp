// The part of Chrome's extension API wisp for Chrome uses, typed by hand (no @types/chrome dependency: ADR-0189).
// Every context reads it from here, so a missing API is one place to look.

export interface Tab {
  readonly id?: number;
  readonly windowId: number;
  readonly url?: string;
  readonly title?: string;
}

export interface Sender {
  readonly tab?: Tab;
  readonly frameId?: number;
  readonly id?: string;
}

interface Event<F> {
  addListener(f: F): void;
  removeListener(f: F): void;
}

interface Area {
  get(keys: string | readonly string[] | null): Promise<Record<string, unknown>>;
  set(items: Record<string, unknown>): Promise<void>;
  remove(keys: string | readonly string[]): Promise<void>;
}

export interface MenuClick {
  readonly menuItemId: string | number;
  readonly selectionText?: string;
  readonly srcUrl?: string;
  readonly linkUrl?: string;
  readonly pageUrl?: string;
  readonly frameId?: number;
}

export interface Chrome {
  readonly runtime: {
    readonly id: string;
    getURL(path: string): string;
    sendMessage<T = unknown>(msg: unknown): Promise<T>;
    readonly onMessage: Event<(msg: unknown, sender: Sender, respond: (answer: unknown) => void) => boolean | undefined>;
    readonly onInstalled: Event<() => void>;
    readonly onStartup: Event<() => void>;
    readonly lastError?: { readonly message?: string };
  };
  readonly tabs: {
    query(q: { active?: boolean; currentWindow?: boolean }): Promise<Tab[]>;
    sendMessage<T = unknown>(tabId: number, msg: unknown, opts?: { frameId?: number }): Promise<T>;
    captureVisibleTab(windowId: number, opts: { format: 'png' | 'jpeg' }): Promise<string>;
    create(p: { url: string }): Promise<Tab>;
    getCurrent(): Promise<Tab | undefined>;
  };
  readonly scripting: {
    executeScript(p: { target: { tabId: number; frameIds?: number[] }; files: string[] }): Promise<unknown>;
  };
  readonly storage: {
    readonly local: Area;
    readonly session: Area;
    readonly onChanged: Event<(changes: Record<string, { newValue?: unknown; oldValue?: unknown }>, area: string) => void>;
  };
  readonly contextMenus: {
    create(p: { id: string; title: string; contexts: readonly string[] }): void;
    removeAll(): Promise<void>;
    readonly onClicked: Event<(info: MenuClick, tab?: Tab) => void>;
  };
  readonly commands: {
    readonly onCommand: Event<(command: string, tab?: Tab) => void>;
  };
  readonly permissions: {
    request(p: { origins: string[] }): Promise<boolean>;
    contains(p: { origins: string[] }): Promise<boolean>;
  };
}

/** The extension API of the context this runs in (none in a test: each test hands in its own fake). */
export const ext = (): Chrome => (globalThis as unknown as { chrome: Chrome }).chrome;
