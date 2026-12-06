// What the list shows: its rows, the shape of rows while its topic is still coming, or the empty state once the peer
// has said there's nothing (QA round 2 #12: "No tasks yet" flashed before the rows). Pure.

export type ListFace = 'rows' | 'loading' | 'empty';

export const listFace = (items: number, loaded: boolean): ListFace => (items > 0 ? 'rows' : loaded ? 'empty' : 'loading');

/** Whether the computers the list shows have all said what they have (R2-05: *All computers* and one other computer read
 *  "No tasks yet" while their rows weren't loaded). One computer: its list. All: the home's, and each other computer
 *  that's online (one offline or asleep says nothing, and isn't waited for). */
export function shownLoaded(o: {
  readonly computer: string;
  readonly home: string;
  readonly peers: readonly string[];
  readonly online: (peer: string) => boolean;
  readonly loaded: (peer: string) => boolean;
}): boolean {
  if (o.computer !== 'all' && o.peers.includes(o.computer)) return o.loaded(o.computer);
  return o.loaded(o.home) && o.peers.every((p) => p === o.home || !o.online(p) || o.loaded(p));
}
