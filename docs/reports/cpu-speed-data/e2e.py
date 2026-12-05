"""The worker end to end with its real engines and a WAV played as the microphone: how long
after Stop the final text, the polish and the end come, for a cold process and a warm one.

usage: python -I e2e.py <tiro-engine.exe> <home> <runtime> <wav> [--no-polish] [--dictations N] [--args "<worker args>"] [--above-normal] [--mem]

--mem: the working set and the private memory of the worker and of its polish server, when
the models are ready and after each dictation.
"""
import json, os, subprocess, sys, threading, time, wave

exe, home, runtime, wav = sys.argv[1:5]
polish = "--no-polish" not in sys.argv
n = int(sys.argv[sys.argv.index("--dictations") + 1]) if "--dictations" in sys.argv else 2
with wave.open(wav) as w:
    seconds = w.getnframes() / w.getframerate()

env = dict(os.environ, TIRO_TEST_WAV=os.path.abspath(wav))
log = open(os.path.join(home, "e2e.log"), "w", encoding="utf-8")
spawned = time.time()
extra = sys.argv[sys.argv.index("--args") + 1].split() if "--args" in sys.argv else []
p = subprocess.Popen([exe, "--home", home, "--runtime", runtime] + extra, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                     stderr=log, env=env, text=True, encoding="utf-8",
                     creationflags=0x8000 if "--above-normal" in sys.argv else 0x80 if "--high" in sys.argv else 0)
events = []
lock = threading.Condition()


def read():
    for line in p.stdout:
        e = json.loads(line)
        if e["type"] in ("level", "bands"):
            continue
        with lock:
            events.append((time.time(), e))
            lock.notify_all()


threading.Thread(target=read, daemon=True).start()


def send(cmd):
    p.stdin.write(json.dumps(cmd) + "\n"); p.stdin.flush()


def wait(pred, since, limit=300):
    end = time.time() + limit
    with lock:
        while True:
            for t, e in events:
                if t >= since and pred(e):
                    return t, e
            left = end - time.time()
            if left <= 0:
                raise SystemExit(f"timed out; events: {[e for _, e in events][-6:]}")
            lock.wait(left)


def mem(when):
    if "--mem" not in sys.argv:
        return
    q = ("Get-CimInstance Win32_Process | Where-Object { $_.ProcessId -eq %d -or $_.ParentProcessId -eq %d } | ForEach-Object { $p = Get-Process -Id $_.ProcessId; "
         "'{0}: {1} MB working set, {2} MB private' -f $_.Name, [int]($p.WorkingSet64/1MB), [int]($p.PrivateMemorySize64/1MB) }") % (p.pid, p.pid)
    out = subprocess.run(["powershell", "-NoProfile", "-Command", q], capture_output=True, text=True).stdout.split("\n")
    print(f"   memory {when}: " + "; ".join(l.strip() for l in out if l.strip()))


is_state = lambda s: (lambda e: e["type"] == "state" and e["state"] == s)
is_text = lambda ph: (lambda e: e["type"] == "text" and e["phase"] == ph)
for i in range(n):
    started = time.time()
    send({"type": "start", "utterance": i + 1, "project": None, "polish": polish})
    if i == 0:
        ready, _ = wait(lambda e: e["type"] == "ready", spawned)
        print(f"models ready {ready - spawned:.2f} s after the process started")
        mem("when ready")
    time.sleep(max(0, started + seconds + 0.4 - time.time()))
    stopped = time.time()
    send({"type": "stop"})
    final_at, final = wait(is_text("final"), stopped)
    done_at, _ = wait(lambda e: is_state("done")(e) or is_state("failed")(e) or is_state("cancelled")(e), stopped)
    polished = [(t, e) for t, e in events if t >= stopped and is_text("polished")(e)]
    print(f"dictation {i + 1} ({'cold' if i == 0 else 'warm'}), {seconds:.0f} s of audio: final text {final_at - stopped:.2f} s after stop, "
          f"{'polished ' + format(polished[0][0] - stopped, '.2f') + ' s, ' if polished else 'no polish, '}done {done_at - stopped:.2f} s")
    lives = [started] + [t for t, e in events if started <= t <= stopped and is_text("live")(e)]
    gaps = sorted(b - a for a, b in zip(lives, lives[1:]))
    print(f"   live texts {len(lives) - 1}, longest waits between two {gaps[-1]:.2f} {gaps[-2]:.2f} {gaps[-3]:.2f} s, over 0.7 s: {sum(g > 0.7 for g in gaps)}")
    print("   final:    " + final["committed"][:160].replace("\n", " "))
    if polished:
        print("   polished: " + polished[0][1]["committed"][:160].replace("\n", " "))
    mem(f"after dictation {i + 1}")
send({"type": "shutdown"})
p.wait(timeout=30)
