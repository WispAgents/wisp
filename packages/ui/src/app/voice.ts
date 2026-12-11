// The composer's voice (ADR-0209, look A): what the mic left of Send is doing, as the shell's dictation says it.
import type { JSX } from 'solid-js';
import type { Act } from './act.tsx';

/** idle: the mic; listening: the box is the wave and the mic a stop; cleaning: what was said is being cleaned */
export type VoicePhase = 'idle' | 'listening' | 'cleaning';

/** What a prompt box draws for its voice: the shell's lazy half makes it (VoiceButton, VoiceWave), so the first screen
 *  carries none of it (ADR-0011). Stable for the box's life: `listening` is read reactively. */
export interface VoiceSlot {
  /** the box is the wave: its text keeps its place, hidden, under it */
  readonly listening: boolean;
  /** the note and the mic, left of Send */
  mic(): JSX.Element;
  /** the wave over the text, while listening */
  wave(): JSX.Element;
}

export interface VoiceProps {
  readonly phase: VoicePhase;
  /** the button's words: Dictate, Stop dictating, Cleaning… */
  readonly label: string;
  readonly act: Act;
  /** the mic's loudness now, 0..1: the wave reads it each frame (not tracked) */
  readonly level?: () => number;
  /** listening: how long so far ("0:07") */
  readonly elapsed?: string;
  /** cleaning: "Cleaning with Haiku" */
  readonly note?: string;
  /** once the cleaned words landed: the words as said, instead */
  readonly raw?: { readonly label: string; readonly title: string; readonly act: Act };
}
