import { describe, expect, test } from 'vitest';
import { avcCodec, MAX_PACKET, PacketReader } from '../src/h264.ts';

// scrcpy's packets as wisp.devices passes them on: a session packet, then 12-byte-headed media packets
const session = (w: number, h: number): number[] => [0x80, 0, 0, 0, ...be32(w), ...be32(h)];
const be32 = (n: number): number[] => [(n >>> 24) & 255, (n >>> 16) & 255, (n >>> 8) & 255, n & 255];
const media = (config: boolean, key: boolean, pts: number, data: number[]): number[] => {
  const hi = Math.floor(pts / 2 ** 32) | (config ? 0x40000000 : 0) | (key ? 0x20000000 : 0);
  return [...be32(hi), ...be32(pts >>> 0), ...be32(data.length), ...data];
};

describe('an Android screen stream', () => {
  const sps = [0, 0, 0, 1, 0x67, 0x64, 0x00, 0x2a, 0xac];
  const wire = new Uint8Array([...session(720, 1600), ...media(true, false, 0, sps), ...media(false, true, 2 ** 33 + 5, Array(5000).fill(7))]);

  test('reads the same packets however the bytes are split', () => {
    for (const split of [1, 5, 12, 13, 4096, wire.length]) {
      const r = new PacketReader();
      const got = [];
      for (let i = 0; i < wire.length; i += split) got.push(...r.feed(wire.subarray(i, i + split)));
      expect(got.map((p) => (p.kind === 'session' ? `s${p.width}x${p.height}` : `${p.config ? 'c' : p.key ? 'k' : 'd'}${p.pts}:${p.data.length}`)), `split ${split}`).toEqual([
        's720x1600',
        'c0:9',
        `k${2 ** 33 + 5}:5000`,
      ]);
    }
  });

  test('a corrupt length stops the stream instead of growing without end', () => {
    const bad = new Uint8Array([0, 0, 0, 0, 0, 0, 0, 0, ...be32(MAX_PACKET + 1)]);
    expect(() => new PacketReader().feed(bad)).toThrow(/corrupt/);
  });

  test('the codec string comes from the SPS', () => {
    expect(avcCodec(new Uint8Array(sps))).toBe('avc1.64002a');
    expect(avcCodec(new Uint8Array([0, 0, 1, 0x68, 1]))).toBe('avc1.42e01f');
  });
});
