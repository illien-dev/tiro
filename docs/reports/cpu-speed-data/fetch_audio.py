"""Downloads a few read-speech clips with their texts, as 16 kHz mono WAV, through svipall.

usage: python -I fetch_audio.py <out dir>
"""
import json, os, subprocess, sys, urllib.parse

OUT = os.path.abspath(sys.argv[1])
SETS = [
    # (language, dataset, config, split, text field, offsets)
    ("es", "facebook/multilingual_librispeech", "spanish", "test", "transcript", [0, 400, 800, 1200, 1600, 2000]),
    ("en", "openslr/librispeech_asr", "clean", "test", "text", [0, 500, 1000, 1500, 2000, 2500]),
]


def fetch(url, out):
    r = subprocess.run(["svipall", "fetch", url, "--out", out, "--wait", "120"], capture_output=True, text=True)
    return os.path.exists(out) and os.path.getsize(out) > 0, r.stdout[-300:]


os.makedirs(OUT, exist_ok=True)
refs = {}
for lang, dataset, config, split, field, offsets in SETS:
    for off in offsets:
        q = urllib.parse.urlencode({"dataset": dataset, "config": config, "split": split, "offset": off, "length": 2})
        rows_file = os.path.join(OUT, f"rows-{lang}-{off}.json")
        ok, tail = fetch("https://datasets-server.huggingface.co/rows?" + q, rows_file)
        if not ok:
            print("rows failed", lang, off, tail); continue
        try:
            body = open(rows_file, encoding="utf-8-sig").read().strip().strip("`").strip()
            rows = json.loads(body)["rows"]
        except Exception as e:
            print("rows unreadable", lang, off, e, open(rows_file, encoding="utf-8").read()[:200]); continue
        for row in rows:
            r = row["row"]
            name = f"{lang}-{off}-{row['row_idx']}"
            raw = os.path.join(OUT, name + ".bin")
            ok, tail = fetch(r["audio"][0]["src"], raw)
            if not ok:
                print("audio failed", name, tail); continue
            wav = os.path.join(OUT, name + ".wav")
            subprocess.run(["ffmpeg", "-y", "-loglevel", "error", "-i", raw, "-ar", "16000", "-ac", "1", "-c:a", "pcm_s16le", wav])
            if os.path.exists(wav):
                refs[name + ".wav"] = {"lang": lang, "text": r[field]}
                os.remove(raw)
                print("ok", name, os.path.getsize(wav))
        os.remove(rows_file)
json.dump(refs, open(os.path.join(OUT, "refs.json"), "w", encoding="utf-8"), ensure_ascii=False, indent=1)
print(len(refs), "clips")

