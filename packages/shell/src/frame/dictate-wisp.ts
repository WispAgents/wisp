// wisp's own voice (ADR-0220): the page's mic, streamed to the computer's wisp.voice (its engine, wisp-voice), the
// words back while the user speaks. The same in a browser, the desktop app and the phone apps: only the mic is the
// page's. Its audio: 16 kHz mono s16le, ~100 ms a POST, one POST in flight (they arrive in order; what piles up behind
// a slow one goes in the next). Said before the engine is ready (its first start, ~0.3 s; the model's download, once)
// is kept and sent when it is. A computer without the engine: the platform's own recognizer, as before.
import type { PeerId } from '@wisp/client';
import type { ShellContext } from '../contract.ts';
import type { Dictation, DictationEvent, PlatformWindow } from '../platform/types.ts';

export const RATE = 16_000;
/** samples per POST: 100 ms */
const PIECE = 1_600;
/** the most one POST carries when the network is slow: 2 s (the route's cap is 64 KB) */
const MOST = 32_000;

/** Float samples at `from` Hz → s16 at 16 kHz (averaging each output sample's span: no aliasing hiss). */
export function toPcm16(input: Float32Array, from: number): Int16Array {
  const ratio = from / RATE;
  const n = Math.floor(input.length / ratio);
  const out = new Int16Array(n);
  for (let i = 0; i < n; i++) {
    const a = Math.floor(i * ratio);
    const b = Math.max(a + 1, Math.floor((i + 1) * ratio));
    let sum = 0;
    for (let j = a; j < b && j < input.length; j++) sum += input[j] ?? 0;
    const v = Math.max(-1, Math.min(1, sum / (b - a)));
    out[i] = v < 0 ? v * 0x8000 : v * 0x7fff;
  }
  return out;
}

/** A piece's loudness for the wave, 0..1 (RMS, spread as the Web Speech meter does). */
export function levelOf(pcm: Int16Array): number {
  let sum = 0;
  for (const v of pcm) sum += v * v;
  return Math.min(1, (Math.sqrt(sum / Math.max(1, pcm.length)) / 32768) * 4);
}

/** Audio waiting to go, in order: pieces join while one POST is in flight. */
export class Outbox {
  private q: Int16Array[] = [];
  private n = 0;
  push(pcm: Int16Array): void {
    if (pcm.length) (this.q.push(pcm), (this.n += pcm.length));
  }
  get size(): number {
    return this.n;
  }
  /** up to `most` samples, joined, out of the box (undefined when empty) */
  take(most: number): Int16Array | undefined {
    if (!this.n) return undefined;
    const len = Math.min(this.n, most);
    const out = new Int16Array(len);
    let at = 0;
    while (at < len) {
      const head = this.q[0];
      if (!head) break;
      const k = Math.min(head.length, len - at);
      out.set(head.subarray(0, k), at);
      at += k;
      if (k === head.length) this.q.shift();
      else this.q[0] = head.subarray(k);
    }
    this.n -= len;
    return out;
  }
}

const idOf = (w: PlatformWindow): string =>
  w.crypto?.randomUUID?.() ?? `${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 10)}`;

/** Whether this page can hold a mic stream (the desktop app's WebKit may not: then its recognizer only). */
export function canStream(w: PlatformWindow): boolean {
  return typeof w.navigator.mediaDevices?.getUserMedia === 'function' && !!(w.AudioContext ?? w.webkitAudioContext);
}

/** wisp's voice on `peer`, `fallback` (the platform's recognizer) where that computer has no engine. */
export function wispDictation(shell: ShellContext, w: PlatformWindow, peer: () => string, fallback: Dictation | undefined): Dictation {
  let fellBack = false;
  return {
    live: true,
    fellBack: () => fellBack,
    start(emit) {
      fellBack = false;
      let over = false;
      let fell: (() => void) | undefined;
      const ac = new AbortController();
      const http = shell.client.plugin('shell').http(peer() as PeerId);
      const id = idOf(w);
      const path = `/voice/${encodeURIComponent(id)}`;
      const box = new Outbox();
      let ready = false;
      let sending = false;
      let stopping = false;
      let stopped = false;
      let micOff = (): void => undefined;
      let words = '';
      const finish = (e?: DictationEvent): void => {
        if (over) return;
        over = true;
        micOff();
        ac.abort();
        if (e) emit(e);
        emit({ state: 'end' });
      };
      const pump = (): void => {
        if (sending || !ready || over) return;
        const pcm = box.size >= PIECE || stopping ? box.take(MOST) : undefined;
        if (!pcm) {
          if (stopping && !stopped) {
            stopped = true;
            void http.send({ method: 'POST', path: `${path}/stop`, body: '{}', contentType: 'application/json' }).catch(() => finish({ state: 'final', text: words }));
          }
          return;
        }
        sending = true;
        const body = pcm.buffer.slice(pcm.byteOffset, pcm.byteOffset + pcm.byteLength) as ArrayBuffer;
        http.send({ method: 'POST', path: `${path}/audio`, body, contentType: 'application/octet-stream' }).then(
          () => ((sending = false), pump()),
          () => finish({ state: 'error', error: 'network', ...(words && { text: words }) }),
        );
      };
      // the mic first, so nothing said while the stream opens is lost
      const media = w.navigator.mediaDevices;
      const AC = w.AudioContext ?? w.webkitAudioContext;
      if (!media?.getUserMedia || !AC) {
        finish({ state: 'error', error: 'audio' });
        return () => undefined;
      }
      media.getUserMedia({ audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true, autoGainControl: true } }).then(
        (stream) => {
          const end = (): void => stream.getTracks().forEach((t) => t.stop());
          if (over) return end();
          const wire = (ctx: AudioContext): void => {
            // WebKit makes a context outside the press's gesture suspended: no audio would ever come
            void ctx.resume().catch(() => undefined);
            const src = ctx.createMediaStreamSource(stream);
            // 1024 frames: ~64 ms at 16 kHz, ~21 ms at 48 kHz; the outbox groups them into 100 ms POSTs
            const node = ctx.createScriptProcessor(1024, 1, 1);
            node.onaudioprocess = (ev) => {
              if (over || stopping) return;
              const pcm = toPcm16(ev.inputBuffer.getChannelData(0), ctx.sampleRate);
              emit({ state: 'level', level: levelOf(pcm) });
              box.push(pcm);
              pump();
            };
            src.connect(node);
            // a processor only runs while connected to the output; it writes silence
            node.connect(ctx.destination);
            micOff = () => {
              node.onaudioprocess = null;
              src.disconnect();
              node.disconnect();
              end();
              void ctx.close().catch(() => undefined);
            };
          };
          // 16 kHz straight from the browser when it resamples for us; else the device's rate, downsampled here
          // (Firefox makes a 16 kHz context but refuses a mic of another rate in it: createMediaStreamSource throws)
          let first: AudioContext | undefined;
          try {
            first = new AC({ sampleRate: RATE });
            wire(first);
          } catch {
            void first?.close().catch(() => undefined);
            try {
              wire(new AC());
            } catch {
              end();
              return finish({ state: 'error', error: 'audio' });
            }
          }
          emit({ state: 'listening' });
        },
        (err: unknown) => {
          const name = err instanceof Error ? err.name : '';
          finish({ state: 'error', error: name === 'NotAllowedError' || name === 'SecurityError' ? 'denied' : 'audio' });
        },
      );
      // this computer has no engine (or it can't start, or no voice at all): the platform's recognizer takes over,
      // unseen, before the first word; true when it did
      const fallBack = (): boolean => {
        if (ready || !fallback || over || stopping) return false;
        over = true;
        fellBack = true;
        micOff();
        micOff = () => undefined;
        fell = fallback.start(emit);
        return true;
      };
      void (async () => {
        try {
          for await (const ev of http.events(path, ac.signal)) {
            const data = JSON.parse(ev.data || '{}') as { progress?: number; text?: string; message?: string };
            if (ev.event === 'loading') emit({ state: 'loading', progress: data.progress ?? 0 });
            else if (ev.event === 'ready') (ready = true), pump();
            else if (ev.event === 'partial') (words = data.text ?? words), emit({ state: 'partial', text: words });
            else if (ev.event === 'final') return finish({ state: 'final', text: data.text ?? words });
            else if (ev.event === 'error') {
              if (fallBack()) return;
              return finish({ state: 'error', error: 'failed', ...(words && { text: words }) });
            }
          }
          // the stream ended without its words: what came so far
          finish({ state: 'final', text: words });
        } catch {
          // no voice route there (an older wisp, one built without voice, the plugin still starting: a 404 or 503)
          if (!over && !fallBack()) finish({ state: 'error', error: 'network', ...(words && { text: words }) });
        }
      })();
      return () => {
        if (fell) return fell();
        if (over || stopping) return;
        stopping = true;
        micOff();
        micOff = () => undefined;
        // never ready (the stop came during the download): drop it
        if (!ready) {
          void http.send({ method: 'DELETE', path, body: '{}', contentType: 'application/json' }).catch(() => undefined);
          return finish();
        }
        pump();
      };
    },
  };
}
