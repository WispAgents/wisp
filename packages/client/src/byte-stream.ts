// A binary stream the host serves (a device's H.264 video, ADR-0188): not state, so it bypasses the store, but
// it still goes through @wisp/client so the UI packages never call fetch themselves (tools/check `state`).

/** Opens `url` and returns its body's reader; throws with the status and body when it isn't ok. */
export async function openByteStream(url: string, signal: AbortSignal): Promise<ReadableStreamDefaultReader<Uint8Array>> {
  const r = await fetch(url, { signal, cache: 'no-store' });
  if (!r.ok || !r.body) throw new Error(`${r.status} ${await r.text().catch(() => '')}`.trim());
  return r.body.getReader();
}
