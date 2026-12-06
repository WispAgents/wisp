// VirtualList's phone half (virtual-phone.ts: how a fling draws, the pull-to-refresh indicator), loaded apart so the
// browser never fetches it. A phone look loads it with its rows' code (platform/styles.ts), and a list waits for that
// before its first rows, so the first pull after a cold start already draws its indicator; a list that mounts first
// asks for it too (VirtualList) and draws the indicator the moment it lands.
import { lazyPart } from '../controls/lazy-part.ts';

export const virtualPhone = lazyPart(() => import('./virtual-phone.ts'), { preload: false });
