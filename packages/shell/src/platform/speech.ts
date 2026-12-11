// The browser's speech recognizer (ADR-0209): the Web Speech API where the page has one (Chrome, Edge, Safari, and the
// desktop and iPhone apps' WebKit when it offers it). Only the check is here, on the first screen; the listening itself
// (speech-run.ts) is fetched on the first start, so a page that never dictates never carries it (budget, ADR-0011).
import type { Dictation, DictationEvent, PlatformWindow, SpeechCtor } from './types.ts';

/** The page's recognizer, or none (Firefox; a WebView without one): then no mic shows. */
export function webDictation(w: PlatformWindow): Dictation | undefined {
  const Ctor: SpeechCtor | undefined = w.SpeechRecognition ?? w.webkitSpeechRecognition;
  if (typeof Ctor !== 'function') return undefined;
  return {
    start(onEvent: (e: DictationEvent) => void): () => void {
      let stop: (() => void) | undefined;
      let stopped = false;
      import('./speech-run.ts').then(
        (m) => {
          if (stopped) return onEvent({ state: 'end' });
          stop = m.listen(w, Ctor, onEvent);
        },
        () => (onEvent({ state: 'error', error: 'failed' }), onEvent({ state: 'end' })),
      );
      return () => ((stopped = true), stop?.());
    },
  };
}
