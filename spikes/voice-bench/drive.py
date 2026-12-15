#!/usr/bin/env python3
"""Drives `wisp-voice serve` as a live mic would: each clip in 100 ms chunks at real-time pace, then 300 ms of
silence and a stop. Prints, per clip, the flicker (words on screen a later update changed), when the first words showed (ms after the audio began), how many partial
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
    # flicker: words already on screen that a later update rewrites (past the part both agree on), and how many of
    # the words on screen when Stop is pressed the final changes
    norm = lambda t: [w.strip(".,?!").lower() for w in t.split()]
    def kept(a, b):
        n = 0
        while n < min(len(a), len(b)) and a[n] == b[n]: n += 1
        return n
    shown, flips = [], 0
    for _, e in parts:
        now = norm(e["partial"])
        flips += len(shown) - kept(shown, now)
        shown = now
    fixed = len(shown) - kept(shown, norm(fin["final"]))
    # settle: when each final word was on screen for good (in its place, never changed after), mean ms after the
    # audio began; the speed the user feels, flicker included
    final = norm(fin["final"])
    seq = [(t, norm(e["partial"])) for t, e in parts] + [(fin_t, final)]
    settle = []
    for i, word in enumerate(final):
        at = None
        for t, ws in seq:
            ok = len(ws) > i and ws[:i + 1] == final[:i + 1]
            at = (at if at is not None else t) if ok else None
        settle.append((at - start) * 1000)
    settled = int(sum(settle) / len(settle)) if settle else None
    print(f"{name}: settle {settled} ms | flicker {flips} words, {fixed} at stop | first words +{first} ms | {len(parts)} updates, every {gap} ms | stop->final {int((fin_t - stop) * 1000)} ms (engine {fin['ms']} ms) | {fin['final']}")
    print("   last partial:", parts[-1][1]["partial"] if parts else "")
p.stdin.close(); p.wait()
