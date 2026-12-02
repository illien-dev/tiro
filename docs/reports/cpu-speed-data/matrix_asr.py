"""Runs the speech candidates of candidates.json through asr_bench and tabulates them.

usage: python -I matrix_asr.py gpu|cpu [name ...]

gpu: every recording on the discrete GPU: the 24 short ones whole and the 6 long ones in
     pieces of 20 s (accuracy, and speed there).
cpu: 8 short recordings on the laptop stand-in (four cores, eight threads, no AVX-512): speed.
Results: out/a-<phase>-<name>[-long].json and matrix-asr-<phase>.tsv.
"""
import json, os, subprocess, sys

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.dirname(os.path.dirname(HERE))
phase, only = sys.argv[1], sys.argv[2:]
cands = json.load(open(os.path.join(HERE, "candidates.json"), encoding="utf-8-sig"))["speech"]
exe = os.path.join(REPO, "target", "release", "examples", "asr_bench.exe")
LOCAL = os.path.join(os.environ["LOCALAPPDATA"], "Tiro", "models")


def run(out, aff, runtime, audio, model, extra, limit=1800):
    if os.path.exists(out):
        os.remove(out)
    line = f"start /b /wait /affinity {aff} {exe} {runtime} {LOCAL} {audio} --final {model} --final-only --out {out} {extra}"
    try:
        r = subprocess.run(["cmd", "/c", line], capture_output=True, text=True, encoding="utf-8", errors="replace", cwd=REPO, timeout=limit)
    except subprocess.TimeoutExpired:
        subprocess.run(["taskkill", "/f", "/im", "asr_bench.exe"], capture_output=True)
        return None, "too slow"
    if not os.path.exists(out):
        return None, " ".join((r.stdout + r.stderr).split())[-200:]
    return json.load(open(out, encoding="utf-8"))["by_language"], ""


def cell(d, lang, key, fmt="{:.2f}"):
    return fmt.format(d[lang][key]) if d and lang in d else "-"


for c in cands:
    if only and c["name"] not in only:
        continue
    model = os.path.join(HERE, "models", c["file"])
    if not os.path.exists(model):
        print(f"{c['name']}: not downloaded yet", flush=True)
        continue
    size = f"{os.path.getsize(model) / 1e6:.0f}"
    if phase in ("gpu", "cpufull"):
        rt = os.path.join(REPO, "runtime", "transcribe") if phase == "gpu" else os.path.join(HERE, "transcribe-052-avx2")
        aff, how = ("FF", "--gpu --threads 4 --runs 1") if phase == "gpu" else ("FF0000", "--threads 8 --runs 1")
        short, err = run(os.path.join(HERE, "out", f"a-{phase}-{c['name']}.json"), aff, rt, os.path.join(HERE, "audio"), model, how)
        if short is None:
            print(f"{c['name']}: FAILED {err}", flush=True)
            continue
        long, err = run(os.path.join(HERE, "out", f"a-{phase}-{c['name']}-long.json"), aff, rt, os.path.join(HERE, "audio-long"), model, how + " --segment 20")
        row = [c["name"], size,
               cell(short, "es", "wer"), cell(short, "es", "hinted_wer"), cell(short, "en", "wer"), cell(short, "en", "hinted_wer"),
               cell(long, "es", "wer"), cell(long, "es", "hinted_wer"), cell(long, "en", "wer"), cell(long, "en", "hinted_wer"),
               cell(short, "es", "speed", "{:.0f}"), c.get("note", "")]
    else:
        rt = os.path.join(HERE, "transcribe-052-avx2")
        d, err = run(os.path.join(HERE, "out", f"a-cpu-{c['name']}.json"), "FF0000", rt, os.path.join(HERE, "audio-mini"), model, "--threads 8 --runs 1", limit=900)
        if d is None:
            print(f"{c['name']}: FAILED {err}", flush=True)
            continue
        row = [c["name"], size, cell(d, "es", "speed", "{:.1f}"), cell(d, "en", "speed", "{:.1f}"), cell(d, "es", "wer"), cell(d, "es", "hinted_wer"), cell(d, "en", "wer"), cell(d, "en", "hinted_wer"), c.get("note", "")]
    print("\t".join(row), flush=True)
    with open(os.path.join(HERE, f"matrix-asr-{phase}.tsv"), "a", encoding="utf-8") as f:
        f.write("\t".join(row) + "\n")
