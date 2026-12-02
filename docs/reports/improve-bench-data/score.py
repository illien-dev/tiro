"""Scores results/<variant>.json against cases.json.

usage: python -I score.py a,b,c [--raw] [--fails] [--cats x,y] [--diff a,b]

A case passes when every `must` matches, no `must_not` matches, `same` holds (the output's
words are the input's, ignoring case, accents and punctuation), `head` matches in the first
40 % of the output, and the length ratio is inside `ratio_min`/`ratio_max`. `--raw` scores
the model's answer before the guards. Failures are tagged:
  miss   a must is absent (a repair not made, a constraint lost)
  leak   a must_not is present (a filler, a retracted idea, a wrong term)
  damage a clean input came back with other words
  order  the request is not at the head
  ratio  too long or too short
"""
import argparse, json, os, re, sys, unicodedata

HERE = os.path.dirname(os.path.abspath(__file__))
CASES = {c["id"]: c for name in ("cases.json", "xl_cases.json") if os.path.exists(os.path.join(HERE, name)) for c in json.load(open(os.path.join(HERE, name), encoding="utf-8"))}


def norm(s):
    s = unicodedata.normalize("NFD", s.lower())
    s = "".join(ch for ch in s if unicodedata.category(ch) != "Mn")
    return re.sub(r"[^0-9a-zñ]+", " ", s).split()


def judge(case, out):
    tags = []
    missing = [m for m in case.get("must", []) if not re.search(m, out, re.I)]
    leaks = [m for m in case.get("must_not", []) if re.search(m, out, re.I)]
    if missing: tags.append("miss")
    if leaks: tags.append("leak")
    if case.get("same") and norm(out) != norm(case["text"]): tags.append("damage")
    if case.get("head") and not re.search(case["head"], out[: max(1, int(len(out) * 0.4))], re.I): tags.append("order")
    ratio = len(out) / max(1, len(case["text"]))
    if ratio < case.get("ratio_min", 0) or ratio > case.get("ratio_max", 99): tags.append("ratio")
    return tags, missing, leaks


def load(name):
    return json.load(open(os.path.join(HERE, "results", name + ".json"), encoding="utf-8"))["results"]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("variants"); ap.add_argument("--raw", action="store_true")
    ap.add_argument("--fails", action="store_true"); ap.add_argument("--cats", default="")
    ap.add_argument("--diff", default="")
    a = ap.parse_args()
    names = a.variants.split(",")
    cats = []
    for c in CASES.values():
        if c["cat"] not in cats: cats.append(c["cat"])
    if a.cats: cats = [c for c in cats if c in a.cats.split(",")]
    table, verdicts = {}, {}
    for name in names:
        rows = load(name)
        per = {c: [0, 0] for c in cats}
        musts = [0, 0]; guard = 0; wall = {1: [], 2: [], 3: []}
        for r in rows:
            case = CASES[r["id"]]
            if case["cat"] not in per: continue
            out = r["raw"] if a.raw and r["raw"] else r["final"]
            tags, missing, leaks = judge(case, out)
            per[case["cat"]][1] += 1
            per[case["cat"]][0] += not tags
            if case["cat"] == "long":
                musts[1] += len(case.get("must", [])); musts[0] += len(case.get("must", [])) - len(missing)
            if r["reason"] not in ("", "tier0"): guard += 1
            if r["tier"] in wall: wall[r["tier"]].append(r["wall_ms"])
            verdicts[(name, r["id"])] = (tags, missing, leaks, out, r["reason"])
        table[name] = (per, musts, guard, wall)
    print(f"{'':12}" + "".join(f"{c[:10]:>11}" for c in cats) + f"{'TOTAL':>10}{'guard':>6}{'long-must':>11}")
    for name in names:
        per, musts, guard, wall = table[name]
        tot = [sum(v[0] for v in per.values()), sum(v[1] for v in per.values())]
        lm = f"{musts[0]}/{musts[1]}" if musts[1] else "-"
        print(f"{name:12}" + "".join(f"{f'{per[c][0]}/{per[c][1]}':>11}" for c in cats) + f"{f'{tot[0]}/{tot[1]}':>10}{guard:>6}{lm:>11}")
    for name in names:
        wall = table[name][3]
        med = lambda xs: sorted(xs)[len(xs) // 2] if xs else 0
        print(f"{name:12} median ms  t1 {med(wall[1])}  t2 {med(wall[2])}  t3 {med(wall[3])}")
    if a.fails:
        for name in names:
            print(f"\n=== {name}")
            for (n, cid), (tags, missing, leaks, out, reason) in verdicts.items():
                if n != name or not tags: continue
                print(f"- {cid} [{','.join(tags)}] guard={reason or '-'} miss={missing} leak={leaks}\n    {out[:400]!r}")
    if a.diff:
        x, y = a.diff.split(",")
        print(f"\n=== flips {x} -> {y}")
        for cid in CASES:
            if (x, cid) not in verdicts or (y, cid) not in verdicts: continue
            px, py = not verdicts[(x, cid)][0], not verdicts[(y, cid)][0]
            if px != py:
                print(f"  {cid}: {'pass' if px else 'FAIL'} -> {'pass' if py else 'FAIL'} {verdicts[(y, cid)][0] or verdicts[(x, cid)][0]}")


main()
