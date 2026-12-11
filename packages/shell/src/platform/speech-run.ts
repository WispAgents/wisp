// speech.ts's listening (ADR-0209): one Web Speech recognition, continuous, its words as they come (`partial`: all of
// them so far), and the mic's loudness for the composer's wave (`level`, 0..1, from a Web Audio analyser on its own mic
// stream). Stop: the recognizer finishes what it heard (`final`), then `end`.
import type { DictationError, DictationEvent, PlatformWindow, SpeechCtor, SpeechRec } from './types.ts';

/** A Web Speech error's name as wisp says it (`shell.mic.*`); `aborted` is our own stop. */
export function speechError(name: string): DictationError | undefined {
  if (name === 'aborted') return undefined;
  if (name === 'not-allowed' || name === 'service-not-allowed') return 'denied';
  if (name === 'no-speech') return 'silence';
  if (name === 'network') return 'network';
  if (name === 'audio-capture') return 'audio';
  return 'failed';
}

/** The words heard so far, from a result list (each result's best guess, in order). */
export function heardOf(results: ArrayLike<ArrayLike<{ readonly transcript: string }>>): string {
  let out = '';
  for (let i = 0; i < results.length; i++) out += results[i]?.[0]?.transcript ?? '';
  return out.replace(/\s+/g, ' ').trim();
}

export function listen(w: PlatformWindow, Ctor: SpeechCtor, emit: (e: DictationEvent) => void): () => void {
  const rec: SpeechRec = new Ctor();
  rec.continuous = true;
  rec.interimResults = true;
  rec.lang = w.navigator.language || 'en-US';
  let heard = '';
  let failed: DictationError | undefined;
  let over = false;
  // the mic's loudness where the page can open the mic beside the recognizer; else (the desktop app's WebKit has no
  // mediaDevices) the recognizer's own pace: a burst as each new word lands, settling back
  let burst = 0;
  const meter = levels(w, (level) => !over && emit({ state: 'level', level }), () => {
    burst *= 0.82;
    return burst;
  });
  rec.onstart = () => emit({ state: 'listening' });
  rec.onresult = (e) => {
    const now = heardOf(e.results);
    if (now.length > heard.length) burst = Math.min(1, 0.45 + (now.length - heard.length) / 30);
    heard = now;
    emit({ state: 'partial', text: heard });
  };
  rec.onerror = (e) => {
    failed ??= speechError(e.error);
  };
  rec.onend = () => {
    if (over) return;
    over = true;
    meter();
    // silence after some words isn't a failure: keep them
    if (failed && !(failed === 'silence' && heard)) emit({ state: 'error', error: failed, ...(heard && { text: heard }) });
    else emit({ state: 'final', text: heard });
    emit({ state: 'end' });
  };
  try {
    rec.start();
  } catch {
    over = true;
    meter();
    emit({ state: 'error', error: 'busy' });
    emit({ state: 'end' });
  }
  return () => {
    if (over) return;
    meter();
    try {
      rec.stop();
    } catch {
      rec.onend?.();
    }
  };
}

/** The mic's loudness, about 30 times a second, until the returned stop. No mic stream (none, refused): `paced`'s. */
function levels(w: PlatformWindow, on: (level: number) => void, paced: () => number): () => void {
  let done = false;
  let off = (): void => undefined;
  const AC = w.AudioContext ?? w.webkitAudioContext;
  const media = w.navigator.mediaDevices;
  const fallback = (): void => {
    if (done) return;
    const tick = setInterval(() => on(paced()), 33);
    off = () => clearInterval(tick);
  };
  if (!AC || !media?.getUserMedia) return fallback(), () => ((done = true), off());
  media.getUserMedia({ audio: true }).then(
    (stream) => {
      const end = (): void => stream.getTracks().forEach((t) => t.stop());
      if (done) return end();
      const ctx = new AC();
      const an = ctx.createAnalyser();
      an.fftSize = 512;
      ctx.createMediaStreamSource(stream).connect(an);
      const buf = new Uint8Array(an.fftSize);
      const tick = setInterval(() => {
        an.getByteTimeDomainData(buf);
        let sum = 0;
        for (const v of buf) sum += (v - 128) * (v - 128);
        // RMS of a voice at a desk is ~0.02..0.3 of full scale: spread it over the wave's height
        on(Math.min(1, Math.sqrt(sum / buf.length) / 128 * 4));
      }, 33);
      off = () => (clearInterval(tick), end(), void ctx.close().catch(() => undefined));
    },
    fallback,
  );
  return () => ((done = true), off());
}
