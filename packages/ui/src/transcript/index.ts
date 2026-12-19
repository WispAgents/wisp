// The transcript's kit pieces (plugins/shell-task): the prompt bubble, a folded exchange, the
// timeline of a turn, the live orb and the working panel.
export { Bubble, type BubbleProps } from './Bubble.tsx';
export { ChatFeed, type ChatFeedProps, type FeedEntry, type FeedGroupEntry, type FeedMessageEntry, type FeedStepEntry, type FeedViewEntry } from './Feed.tsx';
export { FindBar, type FindBarProps } from './FindBar.tsx';
export { findRanges, markFind } from './find-mark.ts';
export { Orb, type OrbProps } from './Orb.tsx';
export { StepSummary } from './StepSummary.tsx';
export {
  Timeline,
  TimelineEnd,
  TimelineFold,
  TimelineGroup,
  TimelineMessage,
  TimelineReply,
  TimelineStep,
  TimelineMore,
  TimelineOutput,
  type StepTone,
  type TimelineFileChip,
  type TimelineGroupProps,
  type TimelineProps,
  type TimelineStepProps,
  type TimelineOutputProps,
} from './Timeline.tsx';
export { TurnFold, type TurnFoldProps } from './TurnFold.tsx';
export { WorkingPanel, type WorkingPanelProps } from './WorkingPanel.tsx';
