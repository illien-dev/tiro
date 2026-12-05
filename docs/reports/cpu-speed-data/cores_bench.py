"""The polish beside another program, by how many CPUs the computer has and how many threads
and which priority the polish server is given.

usage: python -I cores_bench.py <cores 4|6|8|12|16> <threads> <normal|belownormal|abovenormal> <none|light|half|full> [--texts id,id]

The computer is this one cut down to <cores> cores and their two threads each (an affinity
mask, for the server and for the other program alike). The other program (other.py): `light`
is someone using a program (a frame of work every 16 ms); `half` adds busy processes on a
quarter of the CPUs, `full` on every CPU. Four texts (two short, a medium and a long one) are polished one after the other
(Gemma 4 E4B + MTP, the app's prompts), each form read beforehand as the app keeps it.
A text not polished in 60 s counts as 60 s, and the line says how many were not.
Prints one line: seconds for the texts; what the busy processes got done while the polish
ran, against before it; and the frames of the program in use (median, 95 %, worst, share
over 16 ms) while the polish ran and before it. Appends it to cores.tsv.
"""
import json, os, socket, subprocess, sys, time, urllib.request

HERE = os.path.dirname(os.path.abspath(__file__))
M = os.path.join(os.environ["LOCALAPPDATA"], "Tiro", "models")
cores, threads, priority, load = int(sys.argv[1]), int(sys.argv[2]), sys.argv[3], sys.argv[4]
ids = (sys.argv[sys.argv.index("--texts") + 1] if "--texts" in sys.argv else "c01,c05,m01,l01").split(",")
MASK = os.environ.get("TIRO_MASK") or {2: "F0000", 4: "FF0000", 6: "FFF0000", 8: "FFFF0000", 12: "FFFFFF00", 16: "FFFFFFFF"}[cores]
cases = {c["id"]: c for c in json.load(open(os.path.join(HERE, "cases.json"), encoding="utf-8"))}
prompts = json.load(open(os.path.join(HERE, "prompts.json"), encoding="utf-8-sig"))
form_of = lambda text: "short" if len(text.split()) <= 40 else "medium" if len(text.split()) <= 150 else "long"
KV = os.path.join(HERE, "kv-cores")
os.makedirs(KV, exist_ok=True)
LIMIT = 60
s = socket.socket(); s.bind(("127.0.0.1", 0)); port = s.getsockname()[1]; s.close()
start = ["cmd", "/c", "start", "/b", "/wait", "/affinity", MASK] + (["/" + priority] if priority != "normal" else [])
child = subprocess.Popen(start + [os.path.join(HERE, "llama-new-avx2", "llama-server.exe"), "--port", str(port), "--no-webui",
                                  "-m", os.path.join(M, "gemma-4-E4B-it-Q4_K_M.gguf"), "-c", "8192", "-np", "1", "--device", "none", "-t", str(threads),
                                  "-md", os.path.join(M, "mtp-gemma-4-E4B-it.gguf"), "--spec-type", "draft-mtp", "--slot-save-path", KV + os.sep],
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, stdin=subprocess.DEVNULL)


def slot(action, form):
    req = urllib.request.Request(f"http://127.0.0.1:{port}/slots/0?action={action}", json.dumps({"filename": form + ".bin"}).encode(), {"Content-Type": "application/json"})
    urllib.request.urlopen(req, timeout=60).read()


def chat(form, text, n=1024, limit=LIMIT):
    body = {"messages": [{"role": "system", "content": prompts[form]}, {"role": "user", "content": f"<dictado>{text}</dictado>"}],
            "temperature": 0, "max_tokens": n, "cache_prompt": True, "chat_template_kwargs": {"enable_thinking": False}}
    req = urllib.request.Request(f"http://127.0.0.1:{port}/v1/chat/completions", json.dumps(body).encode(), {"Content-Type": "application/json"})
    t = time.time()
    try:
        r = json.load(urllib.request.urlopen(req, timeout=limit))
        return time.time() - t, r["timings"]["predicted_n"]
    except Exception:
        return None, 0


def pct(v, p):
    v = sorted(v)
    return v[min(len(v) - 1, int(len(v) * p))] if v else 0.0


other = None
try:
    while True:
        try:
            if urllib.request.urlopen(f"http://127.0.0.1:{port}/health", timeout=2).status == 200: break
        except Exception: time.sleep(0.3)
    for form in ("short", "medium", "long"):
        chat(form, "hola qué tal", 1, 600)
        slot("save", form)                      # the app keeps each form it has read in a file
    out = os.path.join(HERE, "out", f"other-{cores}-{threads}-{priority}-{load}.json")
    for f in (out, out + ".stop"):
        if os.path.exists(f):
            os.remove(f)
    if load != "none":
        busy = {"light": 0, "half": max(1, cores // 2), "full": cores * 2}[load]
        other = subprocess.Popen(["cmd", "/c", "start", "/b", "/wait", "/affinity", MASK, sys.executable, "-I", os.path.join(HERE, "other.py"), str(busy), out],
                                 stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, stdin=subprocess.DEVNULL)
        time.sleep(10)
    walls, late, t0 = [], 0, time.time()
    for form in ("short", "medium", "long"):
        slot("restore", form)                   # and reads it back in a tenth of a second
        for cid in [i for i in ids if form_of(cases[i]["text"]) == form]:
            wall, n = chat(form, cases[cid]["text"])
            late += wall is None
            walls.append((form, wall if wall is not None else float(LIMIT)))
    t1 = time.time()
    notes = None
    if other:
        open(out + ".stop", "w").close()
        other.wait(timeout=120)
        notes = json.load(open(out))
finally:
    q = f"Get-CimInstance Win32_Process | Where-Object {{ $_.CommandLine -match '--port {port} ' -and $_.Name -eq 'llama-server.exe' }} | ForEach-Object {{ Stop-Process -Id $_.ProcessId -Force }}"
    subprocess.run(["powershell", "-NoProfile", "-Command", q], capture_output=True)
    child.wait()
tier = lambda f: sum(w for g, w in walls if g == f)
row = [str(cores), str(threads), priority, load, f"{sum(w for _, w in walls):.1f}", f"{tier('short'):.1f}/{tier('medium'):.1f}/{tier('long'):.1f}", str(late)]
if notes:
    before, during = (t0 - 7, t0 - 0.5), (t0, t1)
    rate = lambda w: sum(sum(w[0] <= e < w[1] for e in ends) for ends in notes["busy"]) / (w[1] - w[0])
    row.append(f"{100 * rate(during) / rate(before):.0f} %" if notes["busy"] else "-")
    for w in (before, during):
        f = [ms for at, ms in notes["frames"] if w[0] <= at < w[1]]
        row.append(f"{pct(f, 0.5):.1f}/{pct(f, 0.95):.1f}/{max(f):.0f} ms, {100 * sum(ms > 16 for ms in f) / len(f):.1f} % late")
line = chr(9).join(row)
print(line, flush=True)
open(os.path.join(HERE, "cores.tsv"), "a", encoding="utf-8").write(line + chr(10))
