"""Lay jamo's candidates over the reading of every prepared training row.

usage: python pack_candidates.py <data dir>

The folder holds the arrays of prep_data.py and candidates.jsonl.gz (jamo_candidates.py run on
its readings.txt, gzipped). Writes reading_lens.bin (uint16, the reading length of each row),
candidates.bin (uint16, for every reading character one line of RANKS candidate ids and one
clause mark, rows in order) and candidates_meta.json.
"""
import gzip
import json
import os
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from model import IN, RANKS, Codec, overlay

d = sys.argv[1]
codec = Codec(d)
lens = np.fromfile(f"{d}/lens.bin", dtype=np.uint16).astype(np.int64)
outpos = np.fromfile(f"{d}/outpos.bin", dtype=np.uint16).astype(np.int64)
tokens = np.fromfile(f"{d}/tokens.bin", dtype=np.uint16)
starts = np.concatenate([[0], np.cumsum(lens)[:-1]])
with open(f"{d}/readings.txt", encoding="utf-8") as f:
    reading_lens = np.array([len(line) - 1 for line in f], dtype=np.int64)
assert len(reading_lens) == len(lens), (len(reading_lens), len(lens))
reading_starts = np.concatenate([[0], np.cumsum(reading_lens)[:-1]])
assert (tokens[starts + outpos - reading_lens - 1] == IN).all()

candidates = np.zeros((int(reading_lens.sum()), RANKS + 1), dtype=np.uint16)
rows = with_candidates = 0
with open(f"{d}/readings.txt", encoding="utf-8") as fr, gzip.open(f"{d}/candidates.jsonl.gz", "rt", encoding="utf-8") as fc:
    for i, (reading, line) in enumerate(zip(fr, fc)):
        rows += 1
        cand, seg = overlay(codec, reading.rstrip("\n"), json.loads(line))
        if not any(seg):
            continue
        with_candidates += 1
        block = candidates[reading_starts[i]:reading_starts[i] + reading_lens[i]]
        for r in range(RANKS):
            block[:, r] = cand[r]
        block[:, RANKS] = seg
assert rows == len(lens), (rows, len(lens))
reading_lens.astype(np.uint16).tofile(f"{d}/reading_lens.bin")
candidates.tofile(f"{d}/candidates.bin")
meta = dict(rows=rows, with_candidates=with_candidates, share=round(with_candidates / rows, 4), reading_chars=int(reading_lens.sum()))
json.dump(meta, open(f"{d}/candidates_meta.json", "w"))
print(json.dumps(meta))
