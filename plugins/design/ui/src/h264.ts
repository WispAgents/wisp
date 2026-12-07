// An Android screen in the page (ADR-0188): wisp.devices passes scrcpy-server's packets through as they come (a
// 12-byte session packet with the screen's size, then H.264 packets each behind a 12-byte header), and the browser's
// own decoder (WebCodecs) paints them on a canvas. Nothing is buffered: a frame is drawn the moment it decodes.

import { createScope, openByteStream } from '@wisp/client';

export type Packet =
  | { readonly kind: 'session'; readonly width: number; readonly height: number }
  | { readonly kind: 'media'; readonly config: boolean; readonly key: boolean; readonly pts: number; readonly data: Uint8Array };

/** The largest packet taken (the host's own cap): a corrupt length can't grow the buffer without bound. */
export const MAX_PACKET = 16 * 1024 * 1024;

/** Splits the stream into packets as bytes come in, in any split. */
export class PacketReader {
  private buf = new Uint8Array(0);

  feed(chunk: Uint8Array): Packet[] {
    // only what's left of a packet is copied with the new bytes; a whole chunk that starts clean is read in place
    const all = this.buf.length === 0 ? chunk : concat(this.buf, chunk);
    const out: Packet[] = [];
    let at = 0;
    const view = new DataView(all.buffer, all.byteOffset, all.byteLength);
    while (all.length - at >= 12) {
      const b0 = all[at] ?? 0;
      if (b0 & 0x80) {
        out.push({ kind: 'session', width: view.getUint32(at + 4), height: view.getUint32(at + 8) });
        at += 12;
        continue;
      }
      const len = view.getUint32(at + 8);
      if (len > MAX_PACKET) throw new Error(`a ${len}-byte packet: the stream is corrupt`);
      if (all.length - at < 12 + len) break;
      const hi = view.getUint32(at) & 0x1fffffff;
      const lo = view.getUint32(at + 4);
      out.push({ kind: 'media', config: (b0 & 0x40) !== 0, key: (b0 & 0x20) !== 0, pts: hi * 2 ** 32 + lo, data: all.slice(at + 12, at + 12 + len) });
      at += 12 + len;
    }
    this.buf = all.slice(at);
    return out;
  }
}

function concat(a: Uint8Array, b: Uint8Array): Uint8Array {
  const all = new Uint8Array(a.length + b.length);
  all.set(a);
  all.set(b, a.length);
  return all;
}

/** The codec string (`avc1.64002a`) from the SPS in a config packet (Annex B), or a safe default. */
export function avcCodec(config: Uint8Array): string {
  for (let i = 0; i + 4 < config.length; i++) {
    const three = config[i] === 0 && config[i + 1] === 0 && config[i + 2] === 1;
    if (!three) continue;
    const nal = config[i + 3] ?? 0;
    if ((nal & 0x1f) === 7 && i + 6 < config.length) {
      const hex = (n: number | undefined): string => (n ?? 0).toString(16).padStart(2, '0');
      return `avc1.${hex(config[i + 4])}${hex(config[i + 5])}${hex(config[i + 6])}`;
    }
  }
  return 'avc1.42e01f';
}

/** Frames waiting to decode before the player starts over. */
const MAX_QUEUE = 30;

export interface Player {
  stop(): void;
}

/** Whether this browser can show an Android screen. */
export const canDecode = (): boolean => typeof VideoDecoder !== 'undefined';

/**
 * Plays `url` on `canvas`: `onSize` with each new screen size (a rotation), `onError` once if it can't go on.
 * A decoder error starts the stream again (the host sends a fresh config and key frame to each new reader).
 */
export function play(url: string, canvas: HTMLCanvasElement, onSize: (w: number, h: number) => void, onError: (why: string) => void): Player {
  let stopped = false;
  let ctl = new AbortController();
  // the restarts' timers, cleared by stop
  const scope = createScope('h264');
  const g = canvas.getContext('2d', { alpha: false });
  let tries = 0;

  const run = async (): Promise<void> => {
    const abort = ctl;
    let decoder: VideoDecoder | undefined;
    let config: Uint8Array | undefined;
    let waitKey = true;
    let broken = false;
    let behind = false;
    const fresh = (codec: string): VideoDecoder => {
      decoder?.state !== 'closed' && decoder?.close();
      const d = new VideoDecoder({
        output: (f) => {
          if (g && !stopped) g.drawImage(f, 0, 0, canvas.width, canvas.height);
          f.close();
          tries = 0;
          // frames painted, for a look in devtools (and the QA scripts)
          canvas.dataset['frames'] = String(Number(canvas.dataset['frames'] ?? 0) + 1);
        },
        error: (e) => {
          canvas.dataset['error'] = e.message;
          broken = true;
          abort.abort();
        },
      });
      d.configure({ codec, optimizeForLatency: true });
      return d;
    };
    try {
      const reader = await openByteStream(url, abort.signal);
      const packets = new PacketReader();
      for (;;) {
        const { value, done } = await reader.read();
        if (done || stopped) break;
        for (const p of packets.feed(value)) {
          if (p.kind === 'session') {
            if (canvas.width !== p.width || canvas.height !== p.height) {
              canvas.width = p.width;
              canvas.height = p.height;
            }
            onSize(p.width, p.height);
            waitKey = true;
            continue;
          }
          if (p.config) {
            config = p.data;
            decoder = fresh(avcCodec(p.data));
            waitKey = true;
            continue;
          }
          if (!decoder || decoder.state !== 'configured') continue;
          if (waitKey && !p.key) continue;
          let data = p.data;
          if (p.key && config) {
            data = new Uint8Array(config.length + p.data.length);
            data.set(config);
            data.set(p.data, config.length);
          }
          // behind (a slow machine, a hidden tab): start again from a fresh key frame instead of queueing more
          if (decoder.decodeQueueSize > MAX_QUEUE) {
            behind = true;
            abort.abort();
            break;
          }
          waitKey = false;
          decoder.decode(new EncodedVideoChunk({ type: p.key ? 'key' : 'delta', timestamp: p.pts, data }));
        }
      }
    } catch (e) {
      if (behind && !stopped) {
        ctl = new AbortController();
        scope.timeout(0, () => void run());
        return;
      }
      if (!broken && (stopped || abort.signal.aborted)) return;
      if (!broken) {
        onError(e instanceof Error ? e.message : String(e));
        return;
      }
    } finally {
      if (decoder && decoder.state !== 'closed') decoder.close();
    }
    // the stream ended or the decoder broke: again, a few times, unless stopped
    if (!stopped && tries++ < 5) {
      ctl = new AbortController();
      scope.timeout(300 * tries, () => void run());
    } else if (!stopped) onError('The screen stopped.');
  };
  void run();
  return {
    stop() {
      stopped = true;
      ctl.abort();
      scope.dispose();
    },
  };
}
