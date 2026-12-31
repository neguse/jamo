"""Convert every benchmark item the way an IME session does, with the conversion model in use.

usage: python3 bench_session.py <jamo-cli> <dict> <model> <AJIMEE evaluation_items.json> <ime-bench-v1-1000.jsonl> <out.json> [workers]

Each item runs `jamo-cli candidates --model`: the item's left context is the session's left
context and the reading is typed in as hiragana. The output has the form of bench_candidates.py,
so `score.py jamo <out.json> ...` scores the first candidate of every clause.
"""
import json
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor

from jamo_candidates import RANKS, hiragana, usable


def convert(jamo, dic, model, context, reading):
    """[[reading characters of the clause, candidates], ...] or None."""
    if not usable(reading):
        return None
    p = subprocess.run([jamo, "candidates", "--dict", dic, "--model", model, "--context", context, "-n", str(RANKS), hiragana(reading)],
                       capture_output=True, text=True, encoding="utf-8")
    try:
        clauses = json.loads(p.stdout)["clauses"]
        assert "".join(c["yomi"] for c in clauses) == hiragana(reading)
        return [[len(c["yomi"]), list(dict.fromkeys(c["candidates"]))[:RANKS]] for c in clauses]
    except Exception:
        return None


if __name__ == "__main__":
    jamo, dic, model, ajimee_path, imebench_path, out_path = sys.argv[1:7]
    workers = int(sys.argv[7]) if len(sys.argv) > 7 else 4
    ajimee = json.load(open(ajimee_path, encoding="utf-8"))
    imebench = [json.loads(line) for line in open(imebench_path, encoding="utf-8")]
    out = {}
    with ThreadPoolExecutor(workers) as pool:
        for name, items, key in (("ajimee", ajimee, "context_text"), ("imebench", imebench, "left_context")):
            out[name] = list(pool.map(lambda it: convert(jamo, dic, model, it.get(key) or "", it["input"]), items))
    json.dump(out, open(out_path, "w", encoding="utf-8"), ensure_ascii=False)
    for name, rows in out.items():
        print(name, sum(r is not None for r in rows), "of", len(rows), "items converted")
