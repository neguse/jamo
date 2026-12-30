"""jamo's candidates for every benchmark item, in the form train.py and export.py read.

usage: python3 bench_candidates.py <jamo-cli> <dict> <AJIMEE evaluation_items.json> <ime-bench-v1-1000.jsonl> <out.json>
"""
import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from jamo_candidates import stream

jamo, dic, ajimee_path, imebench_path, out_path = sys.argv[1:6]
ajimee = json.load(open(ajimee_path, encoding="utf-8"))
imebench = [json.loads(line) for line in open(imebench_path, encoding="utf-8")]
out = {name: [json.loads(line) for line in stream(jamo, dic, 2, [it["input"] for it in items])]
       for name, items in (("ajimee", ajimee), ("imebench", imebench))}
json.dump(out, open(out_path, "w", encoding="utf-8"), ensure_ascii=False)
for name, rows in out.items():
    print(name, sum(r is not None for r in rows), "of", len(rows), "items have candidates")
