#!/usr/bin/env python3
"""The words `wisp-voice` gets right, on a Mac: sentences spoken by four of `say`'s voices (to files, no sound), fed at
real-time pace, four at a time. Per engine and set: word errors, words rewritten on screen, and each clip got wrong.
For what a change does to the words; `drive.py` times one clip at a time. Usage: words.py <models> <wisp-voice>..."""
import json, os, re, subprocess, sys, tempfile, threading, time, wave
from concurrent.futures import ThreadPoolExecutor

VOICES = ["Samantha", "Daniel", "Karen", "Moira"]
SETS = {
    "repeats": [
        "I am, I am sure the header is wrong.",
        "No, no, no. Keep the old header and change the footer.",
        "It was, it was broken before the merge, so revert it.",
        "Can you, can you check the login page and open a pull request.",
        "This is very very very slow on the phone, look at the list.",
        "I asked it to merge and it said no, no, no.",
        "Run the tests again and again and again.",
    ],
    "plain": [
        "Fix the login page so the rate limiter reads the client IP from the header.",
        "Open a pull request when the build passes, then tell me what changed.",
        "The list on the phone jumps when a new message comes in. Find out why, write a test that fails, and fix it.",
        "Run the tests.",
    ],
}


def norm(t):
    return re.sub(r"[^a-z0-9' ]", " ", t.lower()).split()


def errors(a, b):
    d = list(range(len(b) + 1))
    for i, x in enumerate(a, 1):
        p, d[0] = d[0], i
        for j, y in enumerate(b, 1):
            p, d[j] = d[j], min(d[j] + 1, d[j - 1] + 1, p + (x != y))
    return d[-1]


def hear(exe, models, clips):
    p = subprocess.Popen([exe, "serve", models], stdin=subprocess.PIPE, stdout=subprocess.PIPE)
    p.stdout.readline()
    final, shown, flips, lock = {}, {}, [0], threading.Lock()
    over = [threading.Event() for _ in clips]

    def read():
        for line in p.stdout:
            e = json.loads(line)
            i = int(e["id"][1:])
            now = norm(e.get("partial", e.get("final", "")))
            was = shown.get(i, [])
            kept = next((n for n, (a, b) in enumerate(zip(was, now)) if a != b), min(len(was), len(now)))
            flips[0] += len(was) - kept
            shown[i] = now
            if "final" in e:
                final[i] = e["final"]
                over[i].set()

    def feed(i):
        def send(b):
            with lock:
                p.stdin.write(b)
                p.stdin.flush()

        w = wave.open(clips[i][0])
        pcm = w.readframes(w.getnframes()) + b"\0" * 9600
        send(f"S c{i}\n".encode())
        t = time.time()
        for at in range(0, len(pcm), 3200):
            x = pcm[at : at + 3200]
            send(f"A c{i} {len(x)}\n".encode() + x)
            time.sleep(max(0, t + (at + len(x)) / 32000 - time.time()))
        send(f"E c{i}\n".encode())
        if not over[i].wait(60):
            raise SystemExit(f"{clips[i][0]}: no final words")

    threading.Thread(target=read, daemon=True).start()
    with ThreadPoolExecutor(4) as pool:
        list(pool.map(feed, range(len(clips))))
    p.kill()
    return final, flips[0]


def main():
    models, engines = sys.argv[1], sys.argv[2:]
    with tempfile.TemporaryDirectory() as d:
        clips = [
            (f"{d}/{name}-{n}-{v}.wav", text, v, name)
            for name, texts in SETS.items()
            for n, text in enumerate(texts)
            for v in VOICES
        ]

        def say(c):
            fmt = ["--file-format=WAVE", "--data-format=LEI16@16000"]
            subprocess.run(["say", "-v", c[2], "-o", c[0], *fmt, c[1]], check=True)

        with ThreadPoolExecutor(6) as pool:
            list(pool.map(say, clips))
        for exe in engines:
            for name in SETS:
                own = [c for c in clips if c[3] == name]
                final, flips = hear(exe, models, own)
                bad = [(errors(norm(c[1]), norm(final[i])), c, final[i]) for i, c in enumerate(own)]
                wrong, total = sum(b[0] for b in bad), sum(len(norm(c[1])) for c in own)
                print(f"{exe} {name}: {wrong}/{total} words wrong ({100 * wrong / total:.1f}%), {flips} rewritten on screen")
                for n, c, got in bad:
                    if n:
                        print(f"   {n} {c[2]}: {c[1]}\n      -> {got}")


main()
