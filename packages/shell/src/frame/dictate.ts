// The prompt's mic (v1 dictate.js, F-comp-14; ADR-0209 look A): left of Send. A press listens, the box turns into the
// wave and the mic into a stop; a press on the stop ends it, the words are cleaned by the user's own harness
// (runtime.quick, dictate-run.ts) and typed where the caret was. Never sent: Send stays the user's. An app's own
// recognizer (the Android app's) always shows it (v1); elsewhere Settings → General → Voice turns it on (off by
// default, D-0023) where the page has a speech recognizer. Only the gate is here: the mic's state, the listening and
// the cleaning (dictate-voice.ts, dictate-run.ts) are fetched as the mic first shows (budget, ADR-0011).
import { createSignal, getOwner, runWithOwner } from 'solid-js';
import { useSignal } from '@wisp/ui/pure';
import type { VoiceProps, VoiceSlot } from '@wisp/ui';
import type { ShellContext } from '../contract.ts';

/** Settings → General → Voice (this device's): the mic in every composer */
export const VOICE_KEY = 'shell.voice';
/** who cleans what was said: '' the first signed-in harness on its fastest model, 'off' the words as heard, or
 *  'agent' / 'agent:model' */
export const VOICE_CLEAN_KEY = 'shell.voice.cleanBy';
/** what hears the words (ADR-0220): 'wisp' (the computer's own engine, words typed as you speak; the default where the
 *  page can stream a mic) or 'device' (the platform's recognizer) */
export const VOICE_ENGINE_KEY = 'shell.voice.engine';

/** The box a mic types into: its text, setting it, and the textarea (for the caret). */
export interface MicBox {
  text(): string;
  set(v: string): void;
  el(): HTMLTextAreaElement | undefined;
  /** the computer whose harness cleans the words (the task's; New task's target) */
  peer(): string;
  /** a line that helps name what was said (the task's title): code names, the project */
  hint?(): string;
  /** the box's parts: `composer` (the reply box) or `launcher` (New task) */
  readonly part: 'composer' | 'launcher';
}

/** What the box draws (the kit's VoiceSlot), and what its mic shows now (read by tests and the slot). */
export interface Voice extends VoiceSlot {
  props(): VoiceProps;
}

/** What the listening tells the box (dictate-run.ts drives it). */
export interface VoiceHooks {
  level(v: number): void;
  /** the words are being cleaned by `by` ("Haiku"); `skip` lands them as heard instead */
  cleaning(by: string, skip: () => void): void;
  /** wisp's voice gets ready: its model downloads (0..1), then loads (1); undefined once it listens (ADR-0220) */
  loading?(progress: number | undefined): void;
  /** the words landed: `useRaw` puts them back as said, while the box still holds `text` */
  landed(text: string, useRaw: (() => void) | undefined): void;
  done(): void;
}

/** The voice for `box`, or none where the platform can't dictate or voice is off. Its state and listening are
 *  dictate-voice.ts, fetched (and made under this box's owner) the first time the mic shows. */
export function useMic(shell: ShellContext, box: MicBox, onStart?: () => void): () => Voice | undefined {
  const d = shell.platform.dictation;
  // a page that can stream its mic has wisp's own voice even with no recognizer of its own (Firefox, ADR-0220)
  if (!d && typeof globalThis.navigator?.mediaDevices?.getUserMedia !== 'function') return () => undefined;
  const enabled = useSignal(shell.client.settings.get(VOICE_KEY));
  const owner = getOwner();
  const [voice, setVoice] = createSignal<Voice>();
  let asked = false;
  return () => {
    if (d?.native !== true && enabled() !== true) return undefined;
    if (!asked) {
      asked = true;
      import('./dictate-voice.ts').then(
        (m) => runWithOwner(owner, () => setVoice(m.voiceOf(shell, box, d, onStart))),
        () => (asked = false),
      );
    }
    return voice();
  };
}
