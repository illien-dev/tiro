"""Downloads the candidate models of candidates.json into models/, four at a time, through
svipall; a download cut short is resumed.

usage: python -I fetch_candidates.py <polish|speech>
"""
import json, os, subprocess, sys
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
MODELS = os.path.join(HERE, "models")
kind = sys.argv[1]
jobs = []
for c in json.load(open(os.path.join(HERE, "candidates.json"), encoding="utf-8"))[kind]:
    if c["repo"] == "local":
        continue
    jobs.append((c["repo"], c["file"], c.get("save", c["file"])))
    if c.get("draft_file"):
        jobs.append((c["repo"], c["draft_file"], c["draft"]))


def fetch(job):
    repo, file, save = job
    out = os.path.join(MODELS, save)
    for _ in range(8):
        if os.path.exists(out):
            return f"have {save} {os.path.getsize(out) / 1e6:.0f} MB"
        subprocess.run(["svipall", "fetch", f"https://huggingface.co/{repo}/resolve/main/{file}", "--out", out,
                        "--timeout", "3600000", "--wait", "300"], capture_output=True, text=True)
    return f"FAILED {save}"


os.makedirs(MODELS, exist_ok=True)
with ThreadPoolExecutor(4) as pool:
    for line in pool.map(fetch, jobs):
        print(line, flush=True)
