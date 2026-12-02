"""Runs the polish candidates of candidates.json through improve_bench and tabulates them.

usage: python -I matrix.py gpu|cpu [name ...]

gpu: the 186 cases on the discrete GPU (quality, and speed there).
cpu: 16 cases on the laptop stand-in (four cores, eight threads, no AVX-512), with the
     instructions kept on disk; run twice, the second run counts (a server that is not new).
Results: out/m-<gpu|cpu>-<name>.json, and matrix-<gpu|cpu>.tsv with one line per model.
"""
import json, os, re, subprocess, sys

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(HERE))
LOCAL = os.path.join(os.environ["LOCALAPPDATA"], "Tiro", "models")
phase, only = sys.argv[1], sys.argv[2:]
cands = json.load(open(os.path.join(HERE, "candidates.json"), encoding="utf-8-sig"))["polish"]
subset = open(os.path.join(HERE, "subset.txt")).read().strip()


def path(name):
    for d in (os.path.join(HERE, "models"), LOCAL):
        if os.path.exists(os.path.join(d, name)):
            return os.path.join(d, name)
    return None


def bench(out, aff, llama, extra, server):
    exe = os.path.join(REPO, "target", "release", "examples", "improve_bench.exe")
    line = (f'start /b /wait /affinity {aff} {exe} {llama}\\llama-server.exe {HERE}\\cases.json {out} {extra} -- ' + server)
    r = subprocess.run(["cmd", "/c", line], capture_output=True, text=True, encoding="utf-8", errors="replace", cwd=REPO)
    if not os.path.exists(out):
        return None, (r.stdout + r.stderr)[-300:]
    return json.load(open(out, encoding="utf-8")), ""


rows = []
for c in cands:
    if only and c["name"] not in only:
        continue
    if phase == "cpu" and c.get("tier") == "gpu":
        continue
    model = path(c["file"])
    draft = path(c["draft"]) if c.get("draft") else None
    if not model or (c.get("draft") and not draft):
        print(f"{c['name']}: not downloaded yet", flush=True)
        continue
    spec = f"--spec-type draft-mtp -md {draft}" if draft else ""
    out = os.path.join(HERE, "out", f"m-{phase}-{c['name']}.json")
    if os.path.exists(out):
        os.remove(out)
    if phase == "gpu":
        data, err = bench(out, "FF", os.path.join(HERE, "llama-new"), "",
                          f"-m {model} -c 8192 -np 1 -ngl 99 --device Vulkan0 -t 4 {spec}")
    else:
        kv = os.path.join(HERE, f"kv-m-{c['name']}")
        os.makedirs(kv, exist_ok=True)
        server = f"-m {model} -c 8192 -np 1 --device none -t 8 {spec} --slot-save-path {kv}/"
        for _ in range(2):
            data, err = bench(out, "FF0000", os.path.join(HERE, "llama-new-avx2"), f"--only {subset} --keep {kv}", server)
            if data is None:
                break
    if data is None:
        print(f"{c['name']}: FAILED {err}", flush=True)
        continue
    s = data["summary"]
    score = ""
    if phase == "gpu":
        os.makedirs(os.path.join(HERE, "results"), exist_ok=True)
        json.dump(data, open(os.path.join(HERE, "results", f"m-gpu-{c['name']}.json"), "w", encoding="utf-8"))
        r = subprocess.run([sys.executable, "-I", os.path.join(HERE, "score.py"), f"m-gpu-{c['name']}"], capture_output=True, text=True, encoding="utf-8", errors="replace")
        line = next((l for l in r.stdout.splitlines() if l.startswith(f"m-gpu-{c['name']}") and "/" in l), "")
        score = " ".join(line.split()[1:])
    row = [c["name"], f"{os.path.getsize(model) / 1e6:.0f}", score, "/".join(map(str, s["median_ms"])), str(s["wall_ms"]),
           f"{s['prompt_tok_s']:.0f}", f"{s['gen_tok_s']:.1f}", str(s.get("warm_ms", "")), str(s.get("rss_mb", "")), str(s.get("private_mb", "")), c.get("licence", "")]
    rows.append(row)
    print("\t".join(row), flush=True)
    with open(os.path.join(HERE, f"matrix-{phase}.tsv"), "a", encoding="utf-8") as f:
        f.write("\t".join(row) + "\n")
