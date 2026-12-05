"""Another program beside Tiro, to see what each takes from the other.

usage: python -I other.py <busy processes> <out.json>

It runs until the file <out.json>.stop is there, and then writes its notes.

Busy processes do a fixed piece of work over and over and note when each piece ends: the pieces
a second are what that program gets done. One more process is a program someone is using: every
16 ms (a frame of a 60 Hz screen) it does about 3 ms of work, and notes how long after its
tick the work was done.
"""
import json, multiprocessing, os, sys, time


def piece(n):
    x = 0
    for i in range(n):
        x += i
    return x


def busy(stop, q):
    ends = []
    while not os.path.exists(stop):
        for _ in range(20):
            piece(150_000)
            ends.append(time.time())
    q.put(("busy", ends))


def frames(stop, q):
    rows, nxt = [], time.perf_counter()
    while len(rows) % 30 or not os.path.exists(stop):
        wait = nxt - time.perf_counter()
        if wait > 0:
            time.sleep(wait)
        piece(60_000)
        done = time.perf_counter()
        rows.append((time.time(), (done - nxt) * 1000))
        nxt = max(nxt + 0.016, done)
    q.put(("frames", rows))


if __name__ == "__main__":
    n, out = int(sys.argv[1]), sys.argv[2]
    stop, q = out + ".stop", multiprocessing.Queue()
    ps = [multiprocessing.Process(target=busy, args=(stop, q)) for _ in range(n)] + [multiprocessing.Process(target=frames, args=(stop, q))]
    for p in ps:
        p.start()
    got = [q.get() for _ in ps]
    for p in ps:
        p.join()
    json.dump({"busy": [g[1] for g in got if g[0] == "busy"], "frames": next(g[1] for g in got if g[0] == "frames")}, open(out, "w"))
