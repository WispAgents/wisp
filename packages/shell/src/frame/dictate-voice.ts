// The mic's state (dictate.ts's lazy half, ADR-0209): what the button shows (idle, listening with its clock, cleaning,
// the words as said), the press, and the listening itself (dictate-run.ts). Fetched as the mic first shows (only where
// voice is on), so the first screen carries dictate.ts's few lines alone (budget, ADR-0011).
import '../i18n/lazy.ts';
import { createComponent, createSignal, onCleanup } from 'solid-js';
import { VoiceButton, VoiceWave, type VoicePhase, type VoiceProps } from '@wisp/ui';
import type { ShellContext } from '../contract.ts';
import type { Dictation } from '../platform/types.ts';
import { listen } from './dictate-run.ts';
import type { MicBox, Voice, VoiceHooks } from './dictate.ts';

/** The voice for `box` on `d`: what the box draws, and what its mic shows. Made under the box's owner (its cleanup
 *  stops it). */
export function voiceOf(shell: ShellContext, box: MicBox, d: Dictation, onStart?: () => void): Voice {
  const [phase, setPhase] = createSignal<VoicePhase>('idle');
  const [since, setSince] = createSignal(0);
  const [now, setNow] = createSignal(0);
  const [by, setBy] = createSignal('');
  const [landed, setLanded] = createSignal<{ text: string; useRaw: () => void }>();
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
    setPhase('idle');
  };
  onCleanup(() => ((gone = true), stop?.(), skip?.(), done()));
  const hooks: VoiceHooks = {
    level: (v) => (level = v),
    cleaning: (who, s) => ((skip = s), setBy(who), setPhase('cleaning')),
    landed: (text, useRaw) => setLanded(useRaw ? { text, useRaw } : undefined),
    done,
  };
  const toggle = (): void => {
    if (phase() === 'cleaning') return skip?.(); // keep what was said, as heard
    // the recognizer finishes what it heard, then cleans: the spinner shows at once (ADR-0017), nothing heard puts it back
    if (stop) return (setBy(''), setPhase('cleaning'), stop());
    if (phase() === 'listening') return; // still starting
    setPhase('listening'); // at once: the recognizer takes a moment to open
    setLanded(undefined);
    setSince(Date.now());
    setNow(Date.now());
    tick = setInterval(() => setNow(Date.now()), 500);
    onStart?.();
    // a turn later, so the stop paints first (the recognizer takes a moment to open)
    queueMicrotask(() => {
      if (gone || phase() !== 'listening') return;
      const s = listen(shell, box, d, hooks);
      // it may end before it returns (the recognizer failed at once): then there's nothing to stop
      if (phase() === 'listening') stop = s;
    });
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
      ...(p === 'listening' && { elapsed: clock() }),
      ...(p === 'cleaning' && { note: by() ? shell.t('shell.mic.cleaning', { by: by() }) : shell.t('shell.mic.cleaningAny') }),
      ...(raw && { raw: { label: shell.t('shell.mic.raw'), title: shell.t('shell.mic.rawTitle'), act: { onClick: () => (setLanded(undefined), raw.useRaw()) } } }),
    };
  };
  return {
    get listening() {
      return phase() === 'listening';
    },
    props,
    mic: () => createComponent(VoiceButton, { get voice() { return props(); }, part: `${box.part}.mic` }),
    wave: () => createComponent(VoiceWave, { level: () => level, part: `${box.part}.wave` }),
  };
}
