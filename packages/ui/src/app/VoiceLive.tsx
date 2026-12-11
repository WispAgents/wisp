// The composer's voice (ADR-0209, look A), drawn by the shell's lazy half (VoiceSlot): the mic (a mic, a red stop while it listens, a spinner while the words are
// cleaned), the note beside it, the scrolling wave, and their CSS.
import { Match, Switch, onCleanup, onMount, type JSX } from 'solid-js';
import { Spinner } from '../controls/Spinner.tsx';
import { Icon } from '../content/Icon.tsx';
import { flag, type PartName } from '../core/props.ts';
import { WithAct } from './act.tsx';
import type { VoiceProps } from './voice.ts';
import '../css/voice.css';

/** a bar's width and the gap after it, in CSS px; a new bar every STEP_MS */
const BAR = 3;
const GAP = 3;
const STEP_MS = 60;

/** Bars that enter at the right as the mic hears, the older ones moving left and fading (the mask in voice.css).
 * One canvas, drawn on animation frames: no layout read in the loop (the size is read on resize). */
export function VoiceWave(q: { readonly level: () => number; readonly part: PartName }): JSX.Element {
  let canvas: HTMLCanvasElement | undefined;
  onMount(() => {
    const c = canvas;
    const g = c?.getContext('2d');
    if (!c || !g) return;
    let w = 0;
    let h = 0;
    let dpr = 1;
    const size = (): void => {
      dpr = globalThis.devicePixelRatio || 1;
      w = c.clientWidth;
      h = c.clientHeight;
      c.width = Math.round(w * dpr);
      c.height = Math.round(h * dpr);
    };
    size();
    const ro = typeof ResizeObserver === 'function' ? new ResizeObserver(size) : undefined;
    ro?.observe(c);
    const ink = getComputedStyle(c).color;
    const bars: number[] = [];
    let last = 0;
    let peak = 0;
    let raf = 0;
    const frame = (now: number): void => {
      peak = Math.max(peak, q.level());
      if (now - last >= STEP_MS) {
        last = now;
        bars.push(peak);
        peak = 0;
        const fit = Math.ceil(w / (BAR + GAP)) + 1;
        if (bars.length > fit) bars.splice(0, bars.length - fit);
      }
      g.setTransform(dpr, 0, 0, dpr, 0, 0);
      g.clearRect(0, 0, w, h);
      g.fillStyle = ink;
      const mid = h / 2;
      for (let i = 0; i < bars.length; i++) {
        const x = w - (bars.length - i) * (BAR + GAP);
        // a quiet room is a dotted line, a voice fills the height
        const bh = Math.max(2, (bars[i] ?? 0) * h);
        g.globalAlpha = (bars[i] ?? 0) < 0.04 ? 0.35 : 1;
        g.beginPath();
        g.roundRect(x, mid - bh / 2, BAR, bh, BAR / 2);
        g.fill();
      }
      raf = requestAnimationFrame(frame);
    };
    raf = requestAnimationFrame(frame);
    onCleanup(() => (cancelAnimationFrame(raf), ro?.disconnect()));
  });
  return <canvas data-kit="voice-wave" data-part={q.part} aria-hidden="true" ref={(el) => (canvas = el)} />;
}

/** Beside the mic: how long it has listened, what is cleaning it, then the words as said. */
export function VoiceNote(q: { readonly voice: VoiceProps; readonly part: PartName }): JSX.Element {
  return (
    <Switch>
      <Match when={q.voice.phase === 'listening' && q.voice.elapsed}>
        {(e) => (
          <span data-kit="voice-note" data-part={q.part} data-text="control" data-clock="">
            {e()}
          </span>
        )}
      </Match>
      <Match when={q.voice.phase === 'cleaning' && q.voice.note}>
        {(n) => (
          <span data-kit="voice-note" data-part={q.part} data-text="control">
            {n()}
          </span>
        )}
      </Match>
      <Match when={q.voice.phase === 'idle' && q.voice.raw}>
        {(r) => (
          <WithAct
            act={r().act}
            render={(trigger) => (
              <button type="button" {...trigger()} data-kit="voice-raw" data-part={`${q.part}.raw`} title={r().title} aria-label={r().label}>
                <span data-text="control">{r().label}</span>
              </button>
            )}
          />
        )}
      </Match>
    </Switch>
  );
}

/** The note, then the mic. */
export function VoiceButton(q: { readonly voice: VoiceProps; readonly part: PartName }): JSX.Element {
  return (
    <>
      <VoiceNote voice={q.voice} part={`${q.part}Note`} />
      <WithAct
        act={q.voice.act}
        render={(trigger) => (
          <button
            type="button"
            {...trigger()}
            data-kit="icon-btn"
            data-part={q.part}
            data-voice={q.voice.phase}
            data-on={flag(q.voice.phase !== 'idle')}
            aria-pressed={q.voice.phase === 'listening'}
            title={q.voice.label}
            aria-label={q.voice.label}
          >
            <Switch fallback={<Icon name="mic" />}>
              <Match when={q.voice.phase === 'listening'}>
                <Icon name="stop" />
              </Match>
              <Match when={q.voice.phase === 'cleaning'}>
                <Spinner label={q.voice.label} in="voice" />
              </Match>
            </Switch>
          </button>
        )}
      />
    </>
  );
}
