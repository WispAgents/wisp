export { LOOK_ATTR, documentLook, lookOf, type Look } from './look.ts';
export { PlatformLookProvider, usePlatform } from './PlatformLook.tsx';
export { loadPlatformStyles, platformReady } from './styles.ts';
export { loadPageMotion, motionOn, moves, pageTransition, setMotion, type PageMotion } from '../motion/page-motion.ts';
export { leave, leavesOnClose, leavesOnCleanup, type LeaveKind } from '../motion/leave.ts';
export { zoomClose, zoomOpen } from '../motion/zoom.ts';
export { catchUp, scrubBack, scrubEdgeBack, scrubTime, SCRUB_CANCEL_MS, SCRUB_COMMIT_MS, SCRUB_SPAN, type BackEdge, type BackScrub } from '../motion/back-scrub.ts';
