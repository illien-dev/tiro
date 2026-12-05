"""A dictation beside another program, by how many CPUs the computer has and how many threads
the speech models are given: what the dictation takes from the other program, and the other
program from it. No polish: that is cores_bench.py's.

usage: python -I speech_beside.py <cores 2|4|6|8|12|16> <threads, 0 for the worker's own count> <light|half|full> [wav]
TIRO_EXE names another worker than target/debug/tiro-engine.exe.

The worker (target/debug/tiro-engine.exe, which puts itself above normal priority) hears the
recording twice as its microphone, cut down to <cores> cores like the other program (other.py).
Prints one line: when the final texts came after the stops; the longest waits between two live
texts; what the busy processes got done during the dictations against before them; the frames
of the program in use before and during. Appends it to speech-beside.tsv.
"""
import json, os, re, subprocess, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(HERE))
cores, threads, load = int(sys.argv[1]), int(sys.argv[2]), sys.argv[3]
wav = sys.argv[4] if len(sys.argv) > 4 else os.path.join(HERE, "audio-long", "en-long-1.wav")
MASK = os.environ.get("TIRO_MASK") or {2: "F0000", 4: "FF0000", 6: "FFF0000", 8: "FFFF0000", 12: "FFFFFF00", 16: "FFFFFFFF"}[cores]
out = os.path.join(HERE, "out", f"beside-{cores}-{threads}-{load}.json")
for f in (out, out + ".stop"):
    if os.path.exists(f):
        os.remove(f)
busy = {"light": 0, "half": max(1, cores // 2), "full": cores * 2}[load]
other = subprocess.Popen(["cmd", "/c", "start", "/b", "/wait", "/affinity", MASK, sys.executable, "-I", os.path.join(HERE, "other.py"), str(busy), out],
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, stdin=subprocess.DEVNULL)
time.sleep(10)
t0 = time.time()
r = subprocess.run(["cmd", "/c", "start", "/b", "/wait", "/affinity", MASK, sys.executable, "-I", os.path.join(HERE, "e2e.py"),
                    os.environ.get("TIRO_EXE") or os.path.join(REPO, "target", "debug", "tiro-engine.exe"), os.path.join(HERE, "home"), os.path.join(HERE, "rt-avx2"), wav,
                    "--dictations", "2", "--no-polish"] + (["--args", f"--threads {threads}"] if threads else []), capture_output=True, text=True, encoding="utf-8", errors="replace")
t1 = time.time()
open(out + ".stop", "w").close()
other.wait(timeout=120)
notes = json.load(open(out))
finals = re.findall(r"final text ([0-9.]+) s after stop", r.stdout)
waits = re.findall(r"longest waits between two ([0-9.]+)", r.stdout)
pct = lambda v, p: sorted(v)[min(len(v) - 1, int(len(v) * p))]
row = [str(cores), str(threads), load, "/".join(finals) or "FAILED " + r.stdout[-120:].replace("\n", " "), "/".join(waits)]
before, during = (t0 - 7, t0 - 0.5), (t0 + 2, t1)
rate = lambda w: sum(sum(w[0] <= e < w[1] for e in ends) for ends in notes["busy"]) / (w[1] - w[0])
row.append(f"{100 * rate(during) / rate(before):.0f} %" if notes["busy"] else "-")
for w in (before, during):
    f = [ms for at, ms in notes["frames"] if w[0] <= at < w[1]]
    row.append(f"{pct(f, 0.5):.1f}/{pct(f, 0.95):.1f}/{max(f):.0f} ms, {100 * sum(ms > 16 for ms in f) / len(f):.1f} % late")
line = chr(9).join(row)
print(line, flush=True)
open(os.path.join(HERE, "speech-beside.tsv"), "a", encoding="utf-8").write(line + chr(10))
