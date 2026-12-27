#!/usr/bin/env python3
"""Drives a running wisp's voice routes as the web client does: GET /api/voice/:id (SSE), the clip POSTed in 100 ms
pieces at real-time pace (one in flight), 300 ms of silence, then POST .../stop. Prints, per clip: open -> ready, first
words after the audio began, updates and their mean gap, stop -> final (wall). Usage: drive_http.py <base> <clips> [<project folder>]"""
import http.client, json, os, sys, threading, time, urllib.parse, uuid, wave

base, clips = sys.argv[1:3]
about = "?" + urllib.parse.urlencode({"cwd": sys.argv[3]}) if len(sys.argv) > 3 else ""
u = urllib.parse.urlparse(base)

def sse(path, events, opened):
    c = http.client.HTTPConnection(u.hostname, u.port)
    c.request("GET", path, headers={"accept": "text/event-stream"})
    r = c.getresponse()
    opened.set()
    name = None
    while True:
        line = r.readline()
        if not line:
            return
        line = line.decode().rstrip("\n")
        if line.startswith("event:"):
            name = line[6:].strip()
        elif line.startswith("data:"):
            events.append((time.time(), name, json.loads(line[5:].strip() or "{}")))
            if name in ("final", "error"):
                return

post = http.client.HTTPConnection(u.hostname, u.port)
def send(path, body=None):
    # audio is an upload (octet-stream); the stop is JSON, as every other write
    ct = "application/octet-stream" if body is not None else "application/json"
    post.request("POST", path, body=body if body is not None else b"{}", headers={"content-type": ct})
    post.getresponse().read()

for name in sorted(f for f in os.listdir(clips) if f.endswith(".wav")):
    w = wave.open(os.path.join(clips, name))
    pcm = w.readframes(w.getnframes()) + b"\0" * 9600
    sid = uuid.uuid4().hex
    path = f"/api/voice/{sid}"
    events, opened = [], threading.Event()
    t0 = time.time()
    th = threading.Thread(target=sse, args=(path + about, events, opened), daemon=True)
    th.start()
    while not any(e[1] in ("ready", "error") for e in events):
        time.sleep(0.002)
    ready = next(e for e in events if e[1] in ("ready", "error"))
    if ready[1] == "error":
        print(name, "error", ready[2]); continue
    start = time.time()
    worst = 0
    for i in range(0, len(pcm), 3200):
        a = time.time()
        send(f"{path}/audio", pcm[i:i + 3200])
        worst = max(worst, time.time() - a)
        wait = start + (i + 3200) / 32000 - time.time()
        if wait > 0:
            time.sleep(wait)
    stop = time.time()
    send(f"{path}/stop")
    th.join(5)
    parts = [e for e in events if e[1] == "partial"]
    fin = next((e for e in events if e[1] == "final"), None)
    gaps = [b[0] - a[0] for a, b in zip(parts, parts[1:])]
    print(f"{name}: open->ready {int((ready[0]-t0)*1000)} ms | first words +{int((parts[0][0]-start)*1000) if parts else None} ms"
          f" | {len(parts)} updates every {int(sum(gaps)/len(gaps)*1000) if gaps else None} ms | worst POST {int(worst*1000)} ms"
          f" | stop->final {int((fin[0]-stop)*1000) if fin else None} ms | {fin[2]['text'] if fin else ''}")
