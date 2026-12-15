// The mic's state (dictate.ts's lazy half, ADR-0209): what the button shows (idle, listening with its clock, cleaning,
// the words as said), the press, and the listening itself (dictate-run.ts). Fetched as the mic first shows (only where
// voice is on), so the first screen carries dictate.ts's few lines alone (budget, ADR-0011).
import '../i18n/lazy.ts';
import { createComponent, createSignal, onCleanup } from 'solid-js';
import { VoiceButton, VoiceWave, type VoicePhase, type VoiceProps } from '@wisp/ui';
import type { ShellContext } from '../contract.ts';
import type { Dictation } from '../platform/types.ts';
import { listen } from './dictate-run.ts';
import { canStream, wispDictation } from './dictate-wisp.ts';
import { VOICE_ENGINE_KEY, type MicBox, type Voice, type VoiceHooks } from './dictate.ts';
import type { PlatformWindow } from '../platform/types.ts';

/** What hears `box`: wisp's own voice where the page can stream its mic (and the setting doesn't say the device's), the
 *  platform's recognizer behind it (a computer without the engine); else the platform's alone (ADR-0220). */
export function dictationFor(shell: ShellContext, box: MicBox, d: Dictation | undefined, w: PlatformWindow): Dictation | undefined {
  const device = shell.client.settings.get(VOICE_ENGINE_KEY)() === 'device';
  if (device && d) return d;
  return canStream(w) ? wispDictation(shell, w, () => box.peer(), d) : d;
}

/** The voice for `box` on `d`: what the box draws, and what its mic shows. Made under the box's owner (its cleanup
 *  stops it). */
export function voiceOf(shell: ShellContext, box: MicBox, platform: Dictation | undefined, onStart?: () => void): Voice {
  const [phase, setPhase] = createSignal<VoicePhase>('idle');
  const [since, setSince] = createSignal(0);
  const [now, setNow] = createSignal(0);
  const [by, setBy] = createSignal('');
  const [landed, setLanded] = createSignal<{ text: string; useRaw: () => void }>();
  /** wisp's voice getting ready: the model's download (0..1), then its load (1) */
  const [loading, setLoading] = createSignal<number>();
  // which engine is read at each press (Settings may change between two)
  let d: Dictation | undefined;
  let level = 0;
  let stop: (() => void) | undefined;
  let skip: (() => void) | undefined;
  let tick: ReturnType<typeof setInterval> | undefined;
  let gone = false;
  const done = (): void => {
    stop = undefined;
    skip = undefined;
    level = 0;
    if (tick) clearInterval(tick);
    tick = undefined;
    setLoading(undefined);
    setPhase('idle');
  };
  onCleanup(() => ((gone = true), stop?.(), skip?.(), done()));
  const hooks: VoiceHooks = {
    level: (v) => (level = v),
    cleaning: (who, s) => ((skip = s), setBy(who), setPhase('cleaning')),
    landed: (text, useRaw) => setLanded(useRaw ? { text, useRaw } : undefined),
    loading: (p) => setLoading(p),
    done,
  };
  const toggle = (): void => {
    if (phase() === 'cleaning') return skip?.(); // keep what was said, as heard
    // the recognizer finishes what it heard, then cleans: the spinner shows at once (ADR-0017), nothing heard puts it back
    // live words are final as they come: the last ones land within ~0.1 s, with no spinner in between
    if (stop && d?.live) {
      const s = stop;
      stop = undefined;
      return s();
    }
    if (stop) return (setBy(''), setPhase('cleaning'), stop());
    if (phase() === 'listening') return; // still starting
    // the engine first (no I/O): whether the box keeps its text or turns into the wave is known as the phase flips
    d = dictationFor(shell, box, platform, globalThis as unknown as PlatformWindow);
    if (!d) return;
    setPhase('listening'); // at once: the recognizer takes a moment to open
    setLanded(undefined);
    setSince(Date.now());
    setNow(Date.now());
    tick = setInterval(() => setNow(Date.now()), 500);
    onStart?.();
    // a turn later, so the stop paints first (the recognizer takes a moment to open)
    queueMicrotask(() => {
      if (gone || phase() !== 'listening') return;
      if (!d) return done();
      const s = listen(shell, box, d, hooks);
      // it may end before it returns (the recognizer failed at once): then there's nothing to stop
      if (phase() === 'listening') stop = s;
    });
  };
  /** while wisp's voice gets ready, beside the stop: the download's progress, then "Starting voice" */
  const loadingNote = (): string | undefined => {
    const l = loading();
    if (l === undefined) return undefined;
    return l < 1 ? shell.t('shell.mic.download', { pct: Math.floor(l * 100) }) : shell.t('shell.mic.warming');
  };
  const clock = (): string => {
    const s = Math.max(0, Math.floor((now() - since()) / 1000));
    return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
  };
  const props = (): VoiceProps => {
    const p = phase();
    const l = landed();
    const raw = p === 'idle' && l && box.text() === l.text ? l : undefined;
    return {
      phase: p,
      label: shell.t(p === 'listening' ? 'shell.mic.stop' : p === 'cleaning' ? 'shell.mic.keepRaw' : 'shell.mic.start'),
      act: { onClick: toggle },
      level: () => level,
      ...(p === 'listening' && { elapsed: loadingNote() ?? clock() }),
      ...(p === 'cleaning' && { note: by() ? shell.t('shell.mic.cleaning', { by: by() }) : shell.t('shell.mic.cleaningAny') }),
      ...(raw && { raw: { label: shell.t('shell.mic.raw'), title: shell.t('shell.mic.rawTitle'), act: { onClick: () => (setLanded(undefined), raw.useRaw()) } } }),
    };
  };
  return {
    get listening() {
      // live words stay in the box as they come: the box shows them, not the wave
      return phase() === 'listening' && !d?.live;
    },
    props,
    mic: () => createComponent(VoiceButton, { get voice() { return props(); }, part: `${box.part}.mic` }),
    wave: () => createComponent(VoiceWave, { level: () => level, part: `${box.part}.wave` }),
  };
}
