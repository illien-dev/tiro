"""Lists the files of Hugging Face model repos (name, MB), through svipall.

usage: python -I hf_ls.py <repo> [<repo> ...] [--grep text]
"""
import json, os, subprocess, sys, tempfile

args = sys.argv[1:]
grep = ""
if "--grep" in args:
    i = args.index("--grep"); grep = args[i + 1].lower(); del args[i:i + 2]
for repo in args:
    out = os.path.join(tempfile.gettempdir(), "hf-ls.json")
    if os.path.exists(out): os.remove(out)
    subprocess.run(["svipall", "fetch", f"https://huggingface.co/api/models/{repo}/tree/main?recursive=1", "--out", out, "--wait", "120"],
                   capture_output=True, text=True)
    try:
        rows = json.loads(open(out, encoding="utf-8-sig").read().strip().strip("`").strip())
    except Exception as e:
        print(repo, "unreadable:", e); continue
    if isinstance(rows, dict):
        print(repo, rows); continue
    print(repo)
    for r in rows:
        if r.get("type") == "file" and grep in r["path"].lower():
            print(f"  {r.get('size', 0) / 1e6:9.1f} MB  {r['path']}  {r.get('lfs', {}).get('oid', '')[:16]}")
