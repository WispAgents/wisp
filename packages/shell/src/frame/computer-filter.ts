// The Tasks list's computer filter in the phone apps (ADR-0065 step 13, design/mobile.md §A.1, §A.2): the list holds
// the rows of every saved computer (the client's peers, merged), and the top app bar's title narrows it to one: *All*
// or a computer's name. The pick is the device setting `shell.computerFilter` ('all' or a peer id), as the project
// filter is `shell.projectFilter`; a computer that's gone (forgotten, re-keyed) reads as All. A row is a computer's
// when its key is `<peer>:…` (@wisp/client entityKey). Pure.

export const ALL_COMPUTERS = 'all';

export interface ComputerOption {
  /** 'all' or a peer id */
  readonly id: string;
  readonly label: string;
  readonly on: boolean;
}

/** The pick, or All when it names a computer the phone no longer has. */
export function knownComputer(filter: string | undefined, peers: readonly string[]): string {
  return filter && filter !== ALL_COMPUTERS && peers.includes(filter) ? filter : ALL_COMPUTERS;
}

/** A computer's name as a label: sentence case (the local one is named "this computer" in running text). */
const label = (s: string): string => (s ? s.charAt(0).toUpperCase() + s.slice(1) : s);

/** Whether there's anything to narrow: one computer (or none yet) has no filter, the bar says Tasks (QA round 2 #10). */
export const hasComputerFilter = (peers: readonly string[]): boolean => peers.length > 1;

/** The bar's title: *All*, or the picked computer's name. */
export function computerTitle(filter: string | undefined, peers: readonly string[], name: (peer: string) => string, allLabel: string): string {
  const on = knownComputer(filter, peers);
  return on === ALL_COMPUTERS ? allLabel : label(name(on) || on);
}

/** What the title's sheet offers: All first, then each computer in the client's order, the pick marked. */
export function computerOptions(filter: string | undefined, peers: readonly string[], name: (peer: string) => string, allLabel: string): ComputerOption[] {
  const on = knownComputer(filter, peers);
  return [{ id: ALL_COMPUTERS, label: allLabel, on: on === ALL_COMPUTERS }, ...peers.map((p) => ({ id: p, label: label(name(p) || p), on: on === p }))];
}

/** Whether a row (by its entity key) shows under the pick. */
export function inComputer(filter: string, key: string): boolean {
  return filter === ALL_COMPUTERS || key.startsWith(`${filter}:`);
}

export interface ComputerSection {
  /** the group's name (an account, Over SSH); none for All's own section */
  readonly title?: string;
  readonly options: readonly ComputerOption[];
}

/**
 * The title's sheet in sections: All alone, then one per group the phone app gives (a wisp Cloud account's computers,
 * Over SSH), each computer once. With groups, a peer in none is left out (v1's copy of an account's computer: it showed
 * twice), unless it's the pick. Without groups: every peer in one section, as computerOptions.
 */
export function computerSections(
  filter: string | undefined,
  peers: readonly string[],
  name: (peer: string) => string,
  allLabel: string,
  groups: readonly { readonly title: string; readonly peers: readonly string[] }[] | undefined,
): ComputerSection[] {
  const opts = computerOptions(filter, peers, name, allLabel);
  const [all, ...rest] = opts;
  const head: ComputerSection[] = all ? [{ options: [all] }] : [];
  if (!groups?.length) return [...head, ...(rest.length ? [{ options: rest }] : [])];
  const seen = new Set<string>();
  const out: ComputerSection[] = [];
  for (const g of groups) {
    const options = g.peers.flatMap((p) => {
      const o = rest.find((x) => x.id === p);
      if (!o || seen.has(p)) return [];
      seen.add(p);
      return [o];
    });
    if (options.length) out.push({ title: g.title, options });
  }
  const picked = rest.find((o) => o.on && !seen.has(o.id));
  if (picked) out.push({ options: [picked] });
  return [...head, ...out];
}

/** The phone app's list computer (only the Current one syncs, R2-05): All, or the Current one; a pick left on another
 *  computer (its rows never come) reads as the Current one. */
export const phoneShown = (picked: string, home: string): string => (picked === ALL_COMPUTERS || picked === home ? picked : home);

/** What picking `id` in *Show tasks from* does: All and the Current one filter; another computer opens, where the app
 *  can open one (the phone app, R2-05), else filters. */
export const pickDoes = (id: string, home: string, canOpen: boolean): 'open' | 'filter' => (canOpen && id !== ALL_COMPUTERS && id !== home ? 'open' : 'filter');
