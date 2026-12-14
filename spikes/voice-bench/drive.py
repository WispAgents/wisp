#!/usr/bin/env python3
"""Drives `wisp-voice serve` as a live mic would: each clip in 100 ms chunks at real-time pace, then 300 ms of
silence and a stop. Prints, per clip, when the first words showed (ms after the audio began), how many partial
updates came and their mean gap, and stop -> final words (wall time). Usage: drive.py <wisp-voice> <models> <clips>"""
import json, os, subprocess, sys, threading, time, wave

exe, models, clips = sys.argv[1:4]
p = subprocess.Popen([exe, "serve", models], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
t0 = time.time()
ready = json.loads(p.stdout.readline())
print("ready", ready, f"spawn->ready {int((time.time()-t0)*1000)} ms")
events = []
def read():
    for line in p.stdout:
        events.append((time.time(), json.loads(line)))
threading.Thread(target=read, daemon=True).start()

for name in sorted(f for f in os.listdir(clips) if f.endswith(".wav")):
    w = wave.open(os.path.join(clips, name))
    pcm = w.readframes(w.getnframes())
    pcm += b"\0" * 9600  # 300 ms of silence
    sid = name
    events.clear()
    p.stdin.write(f"S {sid}\n".encode()); p.stdin.flush()
    start = time.time()
    for i in range(0, len(pcm), 3200):
        chunk = pcm[i:i + 3200]
        p.stdin.write(f"A {sid} {len(chunk)}\n".encode() + chunk); p.stdin.flush()
        # real time: the chunk's end
        wait = start + (i + len(chunk)) / 32000 - time.time()
        if wait > 0: time.sleep(wait)
    stop = time.time()
    p.stdin.write(f"E {sid}\n".encode()); p.stdin.flush()
    while not any("final" in e for _, e in events): time.sleep(0.002)
    fin_t, fin = next((t, e) for t, e in events if "final" in e)
    parts = [(t, e) for t, e in events if "partial" in e]
    first = int((parts[0][0] - start) * 1000) if parts else None
    gaps = [b[0] - a[0] for a, b in zip(parts, parts[1:])]
    gap = int(sum(gaps) / len(gaps) * 1000) if gaps else None
    print(f"{name}: first words +{first} ms | {len(parts)} updates, every {gap} ms | stop->final {int((fin_t - stop) * 1000)} ms (engine {fin['ms']} ms) | {fin['final']}")
    print("   last partial:", parts[-1][1]["partial"] if parts else "")
p.stdin.close(); p.wait()
